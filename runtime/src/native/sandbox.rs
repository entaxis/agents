//! A workspace tool gets the task tree and, for checks, a slot gate.
//! The parent keeps the model socket, service environment and budget.
use super::{
    Result,
    protocol::{Action, Observation},
    work,
};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
};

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
}

fn path(p: &Path) -> Result<&str> {
    p.to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| "invalid-path".into())
}

struct Gate(Child);
impl Drop for Gate {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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
        };
        if writes && !workspace.can_write() {
            return Err("use-tools-outside-the-workspace".into());
        }
        Ok(workspace)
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

    pub fn root(&self) -> &Path {
        &self.directory
    }

    pub fn execute(&self, action: &Action) -> Result<Observation> {
        if !matches!(
            action,
            Action::ListFiles { .. } | Action::ReadFile { .. } | Action::Search { .. }
        ) {
            if !self.writes {
                return Err("read-only".into());
            }
            if let Some(approval) = &self.approval
                && !approval.confirm(action)?
            {
                return Ok(Observation {
                    ok: false,
                    output: "User denied this action. Do not retry it.".into(),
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
        let _gate = if matches!(action, Action::RunCheck { .. }) {
            Some(Gate(
                Command::new(home.join(".local/bin/slot"))
                    .args(["gate", "--dir"])
                    .arg(&gate)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|_| "slot-gate-unavailable")?,
            ))
        } else {
            None
        };
        let tool = path(&self.program)?.to_owned();
        let words = work::sandbox(
            path(&home)?,
            path(&self.directory)?,
            path(&self.directory.join(".git"))?,
            path(ways.path())?,
            self.writes && matches!(action, Action::EditFile { .. } | Action::WriteFile { .. }),
            std::slice::from_ref(&tool),
            std::slice::from_ref(&tool),
        )?;
        let mut child = Command::new("/usr/bin/bwrap")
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
        if !status.success() {
            return Err("sandbox-failed".into());
        }
        serde_json::from_slice(&output).map_err(|_| "invalid-tool-output".into())
    }
}
