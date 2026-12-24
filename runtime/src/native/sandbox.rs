//! A workspace tool gets the task tree and, for checks, a slot gate.
//! The parent keeps the model socket, service environment and budget.
use super::{
    Result,
    protocol::{Action, Observation, Task},
    work,
};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{fs::FileTypeExt, net::UnixStream},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};

/// The result of every check. The agent hands the command to the person.
fn command_for(task: Task) -> String {
    let command = match task {
        Task::Validate => "spec check".into(),
        _ => format!("task {}", task.name()),
    };
    format!("The app runs no checks. Run this yourself: {command}")
}

/// A decision applies only to the action passed to this invocation.
pub trait Approval: Send + Sync + std::fmt::Debug {
    fn confirm(&self, action: &Action) -> Result<bool>;
}

#[derive(Clone, Debug)]
pub struct Workspace {
    directory: PathBuf,
    metadata_dir: bool,
    program: PathBuf,
    pub(crate) writes: bool,
    approval: Option<Arc<dyn Approval>>,
    allow_checks: bool,
}

fn path(p: &Path) -> Result<&str> {
    p.to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| "invalid-path".into())
}

/// The identity of the file an edit targets, taken before the person approves
/// the write. A missing or non-regular target snapshots as absent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EditSnapshot {
    digest: Option<[u8; 32]>,
    identity: Option<(u64, i64)>,
}

/// Hash a workspace file without following a symlink. Both the content digest
/// and the `(ino, mtime)` identity guard the gap between asking and writing.
fn edit_snapshot(directory: &Path, path: &str) -> EditSnapshot {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let target = directory.join(path);
    let absent = EditSnapshot {
        digest: None,
        identity: None,
    };
    let mut file = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&target)
    {
        Ok(file) => file,
        Err(_) => return absent,
    };
    let Ok(metadata) = file.metadata() else {
        return absent;
    };
    if !metadata.is_file() {
        return absent;
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(_) => return absent,
        }
    }
    EditSnapshot {
        digest: Some(hasher.finalize().into()),
        identity: Some((metadata.ino(), metadata.mtime())),
    }
}

struct Gate {
    child: Child,
    diagnostics: UnixStream,
}

impl Gate {
    fn open(slot: &Path, dir: &Path) -> Result<Self> {
        let (reader, writer) = UnixStream::pair().map_err(|_| "slot-gate-pipe")?;
        reader
            .set_read_timeout(Some(Duration::from_secs(8)))
            .map_err(|_| "slot-gate-pipe")?;
        let child = Command::new(slot)
            .args(["gate", "--dir"])
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(OwnedFd::from(writer))
            .spawn()
            .map_err(|_| "slot-gate-unavailable")?;
        let gate = Self {
            child,
            diagnostics: reader,
        };
        // The server announces readiness only after opening the request FIFO.
        // Starting bwrap immediately after spawn races that first open.
        let mut line = Vec::new();
        BufReader::new((&gate.diagnostics).take(8192))
            .read_until(b'\n', &mut line)
            .map_err(|_| "slot-gate-timeout")?;
        if !line.starts_with(b"slot gate: serving ")
            || !["requests.fifo", "jobserver.fifo"].iter().all(|file| {
                fs::symlink_metadata(dir.join(file)).is_ok_and(|m| m.file_type().is_fifo())
            })
        {
            return Err("slot-gate-not-ready".into());
        }
        Ok(gate)
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Workspace {
    pub fn open(root: &Path, writes: bool) -> Result<Self> {
        let dir = root.canonicalize().map_err(|_| "not-a-worktree")?;
        let home = PathBuf::from(env::var_os("HOME").ok_or("no-home")?);
        let metadata = fs::symlink_metadata(dir.join(".git")).map_err(|_| "not-a-worktree")?;
        if home.starts_with(&dir)
            || dir.starts_with("/usr")
            || dir.starts_with("/proc")
            || dir.starts_with("/dev")
            || !(metadata.is_file() || metadata.is_dir())
        {
            return Err("not-a-worktree".into());
        }
        let program = env::current_exe()
            .map_err(|_| "no-executable")?
            .with_file_name("agents-tool")
            .canonicalize()
            .map_err(|_| "install-agents-tool")?;
        let workspace = Self {
            directory: dir,
            metadata_dir: metadata.is_dir(),
            program,
            writes,
            approval: None,
            allow_checks: false,
        };
        if writes && !workspace.can_write() {
            return Err("use-tools-outside-the-workspace".into());
        }
        Ok(workspace)
    }

    /// A workspace for a test that runs no tool, so none has to be installed.
    #[cfg(test)]
    pub(super) fn without_tools(root: &Path) -> Self {
        Self {
            directory: root.into(),
            metadata_dir: true,
            program: PathBuf::new(),
            writes: true,
            approval: None,
            allow_checks: false,
        }
    }

    pub fn can_write(&self) -> bool {
        !self.program.starts_with(&self.directory)
    }

    /// Only the interactive turn gets a writable copy. The source remains
    /// read-only for other chats, vendor processes and future requests.
    pub fn with_approval(&self, approval: impl Approval + 'static) -> Result<Self> {
        if !self.can_write() {
            return Err("use-tools-outside-the-workspace".into());
        }
        Ok(Self {
            writes: true,
            approval: Some(Arc::new(approval)),
            ..self.clone()
        })
    }

    /// Run checks in the sandbox through the slot gate instead of handing the
    /// command back to the person. The default keeps checks non-executing.
    pub fn with_checks(mut self, allow: bool) -> Self {
        self.allow_checks = allow;
        self
    }

    pub fn root(&self) -> &Path {
        &self.directory
    }

    pub fn execute(&self, action: &Action) -> Result<Observation> {
        if let Action::RunCheck { task } = action
            && !self.allow_checks
        {
            return Ok(Observation {
                ok: false,
                output: command_for(*task),
            });
        }
        if !matches!(
            action,
            Action::ListFiles { .. } | Action::ReadFile { .. } | Action::Search { .. }
        ) {
            // Checks run in a read-only mount, so opt-in checks do not need a
            // writable workspace. Every other non-read action does.
            let check = matches!(action, Action::RunCheck { .. });
            if !self.writes && !check {
                return Err("read-only".into());
            }
            // An approved edit must not write over a file that changed while
            // the person was reading the prompt.
            let snapshot = match action {
                Action::EditFile { path, .. } if self.approval.is_some() => {
                    Some(edit_snapshot(&self.directory, path))
                }
                _ => None,
            };
            if let Some(approval) = &self.approval
                && !approval.confirm(action)?
            {
                return Ok(Observation {
                    ok: false,
                    output: "User denied this action. Do not retry it.".into(),
                });
            }
            if let Some(snapshot) = snapshot
                && let Action::EditFile { path, .. } = action
                && edit_snapshot(&self.directory, path) != snapshot
            {
                return Ok(Observation {
                    ok: false,
                    output: "File changed on disk while awaiting approval. Re-read the file before editing."
                        .into(),
                });
            }
        }
        let home = PathBuf::from(env::var_os("HOME").ok_or("no-home")?);
        let ways = tempfile::Builder::new()
            .prefix("ways-")
            .tempdir_in(home.join(".local/state"))
            .map_err(|_| "no-ways")?;
        let empty = ways.path().join("empty");
        if self.metadata_dir {
            fs::create_dir(&empty)
        } else {
            fs::write(&empty, [])
        }
        .map_err(|_| "no-cover")?;
        let gate = ways.path().join("gate");
        fs::create_dir(&gate).map_err(|_| "no-gate")?;
        let tool = path(&self.program)?.to_owned();
        let is_check = matches!(action, Action::RunCheck { .. });
        let mut command = vec![tool.clone()];
        let _gate = if is_check {
            let slot = home.join(".local/bin/slot");
            let server = Gate::open(&slot, &gate)?;
            // Admit the trusted runner itself so it can check its job before
            // launching any project code. Work starts it in an empty environment.
            command = vec![
                "/usr/bin/timeout".into(),
                "--kill-after=5".into(),
                "300".into(),
                path(&slot)?.to_owned(),
                tool.clone(),
            ];
            Some(server)
        } else {
            None
        };
        let sandbox_words = work::sandbox(
            path(&home)?,
            path(&self.directory)?,
            path(&self.directory.join(".git"))?,
            path(ways.path())?,
            self.writes && matches!(action, Action::EditFile { .. } | Action::WriteFile { .. }),
            std::slice::from_ref(&tool),
            &command,
        )?;
        // `timeout` guards every bwrap so a hung sandboxed process, or a hung
        // bwrap itself, is always reaped: 30s for tools, 300s for checks.
        let mut words = vec![
            "--kill-after=3".into(),
            if is_check { "300" } else { "30" }.into(),
            "/usr/bin/bwrap".into(),
        ];
        words.extend(sandbox_words);
        let mut child = Command::new("/usr/bin/timeout")
            .args(words)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "sandbox-unavailable")?;
        let mut output = Vec::new();
        let result = (|| -> Result<()> {
            let bytes = serde_json::to_vec(action).map_err(|_| "invalid-tool-input")?;
            child
                .stdin
                .take()
                .ok_or("no-tool-input")?
                .write_all(&bytes)
                .map_err(|_| "sandbox-input")?;
            child
                .stdout
                .take()
                .ok_or("no-tool-output")?
                .take(256 * 1024 + 1)
                .read_to_end(&mut output)
                .map_err(|_| "sandbox-output")?;
            if output.len() > 256 * 1024 {
                return Err("oversized-tool-output".into());
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|_| "tool-exit-unknown")?;
        result?;
        // GNU timeout exits 124 after its deadline and 137 when --kill-after
        // had to send SIGKILL.
        if matches!(status.code(), Some(124 | 137)) {
            return Err("tool-timeout".into());
        }
        if !status.success() {
            return Err("sandbox-failed".into());
        }
        serde_json::from_slice(&output).map_err(|_| "invalid-tool-output".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_gives_its_command_and_asks_nobody() {
        #[derive(Debug)]
        struct Unasked;
        impl Approval for Unasked {
            fn confirm(&self, action: &Action) -> Result<bool> {
                panic!("the user was asked about {action:?}")
            }
        }
        // Without its tool and its folder this workspace could start nothing.
        let worker = Workspace::without_tools(Path::new("/nowhere"));
        let chat = worker.with_approval(Unasked).unwrap();
        for workspace in [worker, chat] {
            for (task, command) in [
                (Task::Check, "task check"),
                (Task::Test, "task test"),
                (Task::Build, "task build"),
                (Task::Validate, "spec check"),
            ] {
                let result = workspace.execute(&Action::RunCheck { task }).unwrap();
                assert!(!result.ok);
                assert_eq!(
                    result.output,
                    format!("The app runs no checks. Run this yourself: {command}")
                );
            }
        }
    }

    #[test]
    fn with_checks_asks_approval_instead_of_short_circuiting() {
        #[derive(Debug)]
        struct Denied;
        impl Approval for Denied {
            fn confirm(&self, action: &Action) -> Result<bool> {
                assert!(matches!(action, Action::RunCheck { task: Task::Test }));
                Ok(false)
            }
        }
        let workspace = Workspace::without_tools(Path::new("/nowhere"))
            .with_checks(true)
            .with_approval(Denied)
            .unwrap();
        let observation = workspace
            .execute(&Action::RunCheck { task: Task::Test })
            .unwrap();
        assert!(!observation.ok);
        assert_eq!(
            observation.output,
            "User denied this action. Do not retry it."
        );
    }

    #[test]
    fn edit_refuses_a_file_that_changes_while_approving() {
        #[derive(Debug)]
        struct Clobber {
            directory: PathBuf,
        }
        impl Approval for Clobber {
            fn confirm(&self, action: &Action) -> Result<bool> {
                if let Action::EditFile { path, .. } = action {
                    fs::write(self.directory.join(path), "changed").unwrap();
                }
                Ok(true)
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let path = "sample.txt".to_owned();
        fs::write(directory.path().join(&path), "original").unwrap();
        let workspace = Workspace::without_tools(directory.path())
            .with_approval(Clobber {
                directory: directory.path().to_owned(),
            })
            .unwrap();
        let observation = workspace
            .execute(&Action::EditFile {
                path,
                before: "original".into(),
                after: "edited".into(),
            })
            .unwrap();
        assert!(!observation.ok);
        assert_eq!(
            observation.output,
            "File changed on disk while awaiting approval. Re-read the file before editing."
        );
    }
}
