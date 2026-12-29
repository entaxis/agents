//! A workspace tool gets the task tree and nothing else. The parent keeps
//! the model socket, service environment and budget. Checks run bounded in
//! the project folder.
use super::{
    Result,
    failure::ToolUse,
    os,
    protocol::{Action, Observation, Task},
    work::{self, Walls},
};
use rustix::fs::{Mode, OFlags};
#[cfg(target_os = "linux")]
use rustix::fs::{ResolveFlags, openat2};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

#[cfg(test)]
use std::os::unix::process::CommandExt;

mod check_copy;
mod git;

/// How long a check may run and how much of its end reaches the model.
const CHECK_SECONDS: &str = "600";
const CHECK_OUTPUT: usize = 16 * 1024;

/// The command of a check, word by word. The rules are the query
/// `checkDefaultCommand`.
fn check_command(task: Task) -> Vec<String> {
    crate::native::policy::check_default_command(task.name())
}

/// Keep the last `CHECK_OUTPUT` bytes of a check's text at a character boundary.
fn check_text(mut text: String) -> String {
    if text.len() <= CHECK_OUTPUT {
        return text;
    }
    let mut start = text.len() - CHECK_OUTPUT;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text.drain(..start);
    format!("[earlier output cut; the last {CHECK_OUTPUT} bytes follow]\n{text}")
}

/// Whether the folder has one of the task file names of the policy.
fn has_taskfile(directory: &Path) -> bool {
    crate::native::policy::check_taskfile_names()
        .iter()
        .any(|name| directory.join(name).is_file())
}

/// One `KEY: value` revision line of a `Taskfile.yml`, unquoted.
fn taskfile_rev(directory: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(directory.join("Taskfile.yml")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            let value = rest.trim_start_matches(':').trim();
            let value = value.trim_matches(|c| c == '\'' || c == '"');
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

/// The first subfolder of `root` whose `marker` is a file or folder.
fn first_subdir_with(root: &Path, marker: &str, want_dir: bool) -> Option<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().find(|name| {
        let path = root.join(name).join(marker);
        if want_dir {
            path.is_dir()
        } else {
            path.is_file()
        }
    })
}

/// The pinned spec tool and catalog of a project, as absolute paths (required
/// for `XDG_DATA_HOME` inside bwrap), or empty strings when it pins neither.
struct PinnedSpec {
    spec_bin: String,
    catalog_dir: String,
    /// The shared cache root the tool or catalog came from, to bind read-only.
    shared_cache: Option<PathBuf>,
}

/// The shared cache of the pinned tools: `$XDG_CACHE_HOME/entaxis/agents`, or
/// `$HOME/.cache/entaxis/agents`.
fn shared_cache_root() -> Option<PathBuf> {
    let base = env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".cache"))
        })?;
    Some(base.join("entaxis").join("agents"))
}

fn find_spec_bin(directory: &Path, root: &Path, first_any: bool) -> String {
    taskfile_rev(directory, "SPEC_REV")
        .map(|rev| root.join(rev).join("bin/spec"))
        .filter(|path| path.is_file())
        .or_else(|| {
            first_any
                .then(|| first_subdir_with(root, "bin/spec", false))
                .flatten()
                .map(|name| root.join(name).join("bin/spec"))
        })
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn find_catalog_dir(directory: &Path, root: &Path, first_any: bool) -> String {
    taskfile_rev(directory, "CATALOG_REV")
        .map(|rev| root.join(rev))
        .filter(|path| path.join("spec/packages").is_dir())
        .or_else(|| {
            first_any
                .then(|| first_subdir_with(root, "spec/packages", true))
                .flatten()
                .map(|name| root.join(name))
        })
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The pinned spec tool and catalog, from the workspace's `target` first and
/// the shared cache by pinned rev when a tool or catalog is missing there.
fn pinned_spec(directory: &Path, cache: Option<&Path>) -> PinnedSpec {
    let mut spec_bin = find_spec_bin(directory, &directory.join("target/spec-tool"), true);
    let mut catalog_dir = find_catalog_dir(directory, &directory.join("target/catalog"), true);
    let mut shared_cache = None;
    if let Some(cache) = cache {
        let mut used = false;
        if spec_bin.is_empty() {
            spec_bin = find_spec_bin(directory, &cache.join("spec-tool"), false);
            used |= !spec_bin.is_empty();
        }
        if catalog_dir.is_empty() {
            catalog_dir = find_catalog_dir(directory, &cache.join("catalog"), false);
            used |= !catalog_dir.is_empty();
        }
        if used {
            shared_cache = Some(cache.to_path_buf());
        }
    }
    PinnedSpec {
        spec_bin,
        catalog_dir,
        shared_cache,
    }
}

#[cfg(test)]
fn pinned_spec_validate(directory: &Path) -> (String, String) {
    let pinned = pinned_spec(directory, shared_cache_root().as_deref());
    (pinned.spec_bin, pinned.catalog_dir)
}

fn pinned_spec_validate_full(directory: &Path) -> PinnedSpec {
    pinned_spec(directory, shared_cache_root().as_deref())
}

/// Bind a shared folder read-only inside the sandbox, before `--chdir`.
fn add_ro_bind(argv: &mut Vec<String>, path: &Path) {
    let shown = path.to_string_lossy().into_owned();
    let words = ["--ro-bind", shown.as_str(), shown.as_str()];
    let at = argv
        .iter()
        .position(|word| word == "--chdir")
        .unwrap_or(argv.len());
    argv.splice(at..at, words.into_iter().map(str::to_owned));
}

fn slot_on_path() -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths)
        .map(|dir| dir.join("slot"))
        .find(|candidate| candidate.is_file())
}

/// On hosts that route compilers through `slot`, run checks inside a local
/// `slot --here` job unless we are already inside one (`SLOT_JOB` set).
fn check_argv(words: &[String], in_slot: bool, slot: Option<&Path>) -> Vec<String> {
    let slot = slot.and_then(Path::to_str);
    crate::native::policy::check_argv(words, in_slot, slot).unwrap_or_else(|_| words.to_vec())
}

/// Wait for a check child process, terminating its whole process group if
/// `cancel` becomes true.
fn wait_check(child: &mut Child, cancel: &AtomicBool) -> (bool, std::io::Result<ExitStatus>) {
    os::wait_cancellable(child, cancel)
}

/// Run one named check of the project in a copy of its folder, behind bwrap,
/// with a small environment of its own. Time and output are bounded. A check
/// never asks a person.
fn run_check(workspace: &Workspace, task: Task, cancel: &AtomicBool) -> Observation {
    let (words, shared_cache) = if task == Task::Validate {
        let pinned = pinned_spec_validate_full(&workspace.directory);
        let words =
            crate::native::policy::check_validate_argv(&pinned.spec_bin, &pinned.catalog_dir)
                .unwrap_or_else(|_| check_command(task));
        (words, pinned.shared_cache)
    } else {
        (check_command(task), None)
    };
    let label = check_command(task).join(" ");
    if !workspace.directory.is_dir() {
        return refused(format!(
            "The check `{label}` did not run: the project folder is not available."
        ));
    }
    if task != Task::Validate && !has_taskfile(&workspace.directory) {
        return refused(format!(
            "The check `{label}` did not run: no Taskfile.yml in the project folder."
        ));
    }
    let in_slot = env::var_os("SLOT_JOB").is_some();
    let slot = (!in_slot).then(slot_on_path).flatten();
    // The check gets a copy of the project, never the project itself.
    let copy = match check_copy::stage_check_copy(&workspace.directory) {
        Ok(copy) => copy,
        Err(msg) => return refused(format!("The check `{label}` did not run: {msg}.")),
    };
    let mut bwrap = check_copy::check_bwrap_argv(
        &workspace.directory,
        copy.path(),
        home().ok().as_deref(),
        &words,
    );
    if let Some(shared) = shared_cache.as_deref().filter(|path| path.is_dir()) {
        add_ro_bind(&mut bwrap, shared);
    }
    // `slot --here` stays on the trusted side; bwrap confines what it starts.
    let argv = check_argv(&bwrap, in_slot, slot.as_deref());
    let timeout_secs = CHECK_SECONDS.parse().unwrap_or(600);
    let timeout_args = crate::native::policy::check_timeout_argv(timeout_secs, &argv)
        .unwrap_or_else(|_| {
            let mut args = vec!["--kill-after=5".to_owned(), CHECK_SECONDS.to_owned()];
            args.extend(argv);
            args
        });
    let mut command =
        os::setpriv_command("/usr/bin/timeout", &timeout_args, &check_copy::check_env());
    command
        .current_dir(&workspace.directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    os::close_extra_fds();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => {
            return refused(format!(
                "The check `{label}` could not start: `{}` is not available.",
                words[0]
            ));
        }
    };
    let out = child.stdout.take();
    let err = child.stderr.take();
    let out = std::thread::spawn(move || {
        out.map_or_else(Vec::new, |pipe| os::drain_tail(pipe, CHECK_OUTPUT))
    });
    let err = std::thread::spawn(move || {
        err.map_or_else(Vec::new, |pipe| os::drain_tail(pipe, CHECK_OUTPUT))
    });
    let (cancelled, status) = wait_check(&mut child, cancel);
    // The copy only has to outlast the check that writes in it.
    drop(copy);
    let mut bytes = err.join().unwrap_or_default();
    bytes.extend_from_slice(&out.join().unwrap_or_default());
    let tail = check_text(String::from_utf8_lossy(&bytes).into_owned());
    let (ok, end) = if cancelled {
        (false, "was cancelled".to_owned())
    } else {
        match status {
            Ok(status) if status.success() => (true, "passed".to_owned()),
            Ok(status) if status.code() == Some(124) => (
                false,
                format!("took longer than {CHECK_SECONDS} s and was stopped"),
            ),
            Ok(status) => match status.code() {
                Some(code) => (false, format!("failed with exit code {code}")),
                None => (false, "was killed before it ended".to_owned()),
            },
            Err(_) => (false, "ended without a status".to_owned()),
        }
    };
    let output = if tail.trim().is_empty() {
        format!("`{label}` {end}. No output.")
    } else {
        format!("`{label}` {end}.\n{tail}")
    };
    Observation { ok, output }
}

/// Run an opt-in shell command in `workspace`, behind bwrap with the person's
/// secrets masked. The workspace is writable only when `writable` is true.
/// Time and output are bounded; nothing here asks a person.
pub fn run_shell_confined(
    workspace: &Path,
    command: &str,
    writable: bool,
    cancel: &AtomicBool,
) -> Observation {
    if command.trim().is_empty() {
        return refused("The confined shell command is empty.");
    }
    if !Path::new("/usr/bin/bwrap").is_file() {
        return refused("The confined shell did not run: `/usr/bin/bwrap` is not available.");
    }
    if !workspace.is_dir() {
        return refused("The confined shell did not run: the workspace folder is not available.");
    }
    let home = match home() {
        Ok(home) => home,
        Err(_) => return refused("The confined shell did not run: the home folder is not known."),
    };
    let existing = |sub: String| {
        let hidden = home.join(&sub);
        fs::symlink_metadata(&hidden)
            .ok()
            .map(|_| hidden.to_string_lossy().into_owned())
    };
    let dirs: Vec<String> = crate::native::policy::masked_home_dirs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(existing)
        .collect();
    let files: Vec<String> = crate::native::policy::masked_home_files()
        .unwrap_or_default()
        .into_iter()
        .filter_map(existing)
        .collect();
    let root = workspace.to_string_lossy();
    let argv =
        match crate::native::policy::shell_bwrap_argv(&root, writable, &dirs, &files, command) {
            Ok(argv) => argv,
            Err(_) => return refused("The confined shell could not build its sandbox command."),
        };
    let timeout_args = crate::native::policy::check_timeout_argv(60, &argv).unwrap_or_else(|_| {
        let mut args = vec!["--kill-after=5".to_owned(), "60".to_owned()];
        args.extend(argv);
        args
    });
    let env = check_copy::filter_env(env::vars_os());
    let mut process = os::setpriv_command("/usr/bin/timeout", &timeout_args, &env);
    process
        .current_dir(workspace)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    os::close_extra_fds();
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(_) => return refused("The confined shell could not start."),
    };
    let out = child.stdout.take();
    let err = child.stderr.take();
    let out = std::thread::spawn(move || {
        out.map_or_else(Vec::new, |pipe| os::drain_tail(pipe, CHECK_OUTPUT))
    });
    let err = std::thread::spawn(move || {
        err.map_or_else(Vec::new, |pipe| os::drain_tail(pipe, CHECK_OUTPUT))
    });
    let (cancelled, status) = wait_check(&mut child, cancel);
    let mut bytes = err.join().unwrap_or_default();
    bytes.extend_from_slice(&out.join().unwrap_or_default());
    let tail = check_text(String::from_utf8_lossy(&bytes).into_owned());
    let ok = !cancelled && matches!(status, Ok(status) if status.success());
    Observation { ok, output: tail }
}

/// Maximum bytes retained by `run_shell_with_receipt` for a confined shell command.
pub const SHELL_OUTPUT_CAP_BYTES: usize = 64 * 1024;

/// Structured evidence receipt recorded for an opt-in confined shell execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellReceipt {
    pub command: String,
    pub ok: bool,
    pub output_bytes: usize,
    pub truncated: bool,
    pub confined: bool,
    pub writable: bool,
}

/// Run an opt-in confined shell command and return both the bounded `Observation`
/// and a structured `ShellReceipt` capped at `SHELL_OUTPUT_CAP_BYTES`.
pub fn run_shell_with_receipt(
    workspace: &Path,
    command: &str,
    writable: bool,
    cancel: &AtomicBool,
) -> (Observation, ShellReceipt) {
    let mut obs = run_shell_confined(workspace, command, writable, cancel);
    let raw_bytes = obs.output.len();
    let truncated = raw_bytes > SHELL_OUTPUT_CAP_BYTES;
    if truncated {
        let mut cut = SHELL_OUTPUT_CAP_BYTES;
        while cut > 0 && !obs.output.is_char_boundary(cut) {
            cut -= 1;
        }
        obs.output.truncate(cut);
        obs.output.push_str("\n[output truncated at 64 KiB]");
    }
    let receipt = ShellReceipt {
        command: command.to_owned(),
        ok: obs.ok,
        output_bytes: raw_bytes,
        truncated,
        confined: true,
        writable,
    };
    (obs, receipt)
}
pub const LOOK: &str = "look";

/// What a change would meet in the project. The approval shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// The folders that a new file needs and that do not exist yet.
    pub folders: Vec<String>,
    /// What a delete takes away and a move takes along.
    pub found: Option<Found>,
}

/// A file or a folder in the state that a person decides about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Found {
    pub folder: bool,
    /// Names this state. The tool deletes no other one.
    pub version: String,
    pub size: String,
    /// The lines of a single text file.
    pub lines: Option<usize>,
    pub files: Vec<Item>,
    /// The files that nobody can bring back. The parent fills them in.
    pub lost: Vec<String>,
}

/// One file or link with the sum of its content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub path: String,
    pub link: bool,
    pub sum: String,
}

/// The sub-agent that asks, and until when it can use an answer.
#[derive(Clone, Debug)]
pub struct Asker {
    pub number: usize,
    pub title: String,
    pub until: Instant,
}

/// A decision applies only to the action passed to this invocation. Without
/// an `asker` the agent of the chat asks.
pub trait Approval: Send + Sync + std::fmt::Debug {
    fn confirm(&self, action: &Action, look: &Look, asker: Option<&Asker>) -> Result<bool>;

    fn confirm_extra(&self, _name: &str, _arguments: &str, _asker: Option<&Asker>) -> Result<bool> {
        Ok(true)
    }
}

#[derive(Clone, Debug)]
pub struct Workspace {
    directory: PathBuf,
    metadata_dir: bool,
    program: PathBuf,
    pub(crate) writes: bool,
    approval: Option<Arc<dyn Approval>>,
    asker: Option<Asker>,
}

fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os("HOME").ok_or("no-home")?))
}

/// The answer for a tool that did not end by itself. The agent goes on, so it
/// has to know. `timeout` exits with 124 after its deadline. When the sandbox
/// ignores that, `timeout` kills its whole group, itself too. A tool that was
/// killed inside the sandbox gives 137.
fn stopped(status: ExitStatus, changes: bool) -> Option<Observation> {
    let end = match (status.code(), status.signal()) {
        (Some(124), _) => "took longer than 30 s and was stopped",
        (Some(137), _) | (_, Some(9)) => "was killed before it ended",
        _ => return None,
    };
    let mut answer = broken(end, changes);
    if !changes {
        let less = " Ask for less, such as a folder further down, one file or fewer lines.";
        answer.output.push_str(less);
    }
    Some(answer)
}

/// The answer for a tool that gave no result. Nobody knows how far a change came.
fn broken(end: &str, changes: bool) -> Observation {
    if !changes {
        return refused(format!("The tool {end}. It changed nothing."));
    }
    refused(format!(
        "The tool {end}. If it was a change, a part of it may be done. Look at the path, \
         and in the folders above it for a name with `.agent-` or `.deleted-by-agent-`."
    ))
}

/// Whether the tool may change the project. A look never does, also not the one
/// before a change.
fn changes(action: &Action, word: Option<&str>) -> bool {
    matches!(
        action,
        Action::EditFile { .. }
            | Action::WriteFile { .. }
            | Action::DeleteFile { .. }
            | Action::CreateFolder { .. }
            | Action::DeleteFolder { .. }
            | Action::MoveFile { .. }
    ) && word != Some(LOOK)
}

/// Nothing ran, or nothing came of it. The words go to the agent.
fn refused(output: impl Into<String>) -> Observation {
    Observation {
        ok: false,
        output: output.into(),
    }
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

/// Open a file of the project as the workspace tool does. This runs outside the
/// sandbox, so a path that the tool refuses stays closed, no link is followed
/// and opening never waits.
#[cfg(target_os = "linux")]
fn reach(directory: &Path, path: &str) -> Option<fs::File> {
    if !super::paths::allowed(Path::new(path)) {
        return None;
    }
    let root = fs::File::open(directory).ok()?;
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let within = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV;
    let file = openat2(&root, path, flags, Mode::empty(), within).ok()?;
    Some(file.into())
}

/// Without `openat2`, walk the path one name at a time below the folder. An
/// absolute path, a `..` part and a link are refused.
#[cfg(not(target_os = "linux"))]
fn reach(directory: &Path, path: &str) -> Option<fs::File> {
    use std::path::Component;
    if !super::paths::allowed(Path::new(path)) {
        return None;
    }
    let mut names = Vec::new();
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => names.push(name.to_owned()),
            _ => return None,
        }
    }
    let (last, parents) = names.split_last()?;
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let mut dir: rustix::fd::OwnedFd = fs::File::open(directory).ok()?.into();
    for name in parents {
        dir = rustix::fs::openat(
            &dir,
            name.as_os_str(),
            flags | OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .ok()?;
    }
    let file = rustix::fs::openat(
        &dir,
        last.as_os_str(),
        flags | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .ok()?;
    Some(file.into())
}

/// Hash a workspace file. Both the content digest and the `(ino, mtime)`
/// identity guard the gap between asking and writing.
fn edit_snapshot(directory: &Path, path: &str) -> EditSnapshot {
    use std::os::unix::fs::MetadataExt;
    let absent = EditSnapshot {
        digest: None,
        identity: None,
    };
    let Some(mut file) = reach(directory, path) else {
        return absent;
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

/// Start a program that gets its own three handles and no variable. What this app holds open
/// stays with the app.
pub(super) fn alone(command: &mut Command) -> Result<Child> {
    command
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    os::close_extra_fds();
    command.spawn().map_err(|_| "sandbox-unavailable".into())
}

/// Start a tool behind the walls of these words.
fn launch(words: &[String]) -> Result<Child> {
    // `timeout` ends a tool that hangs, and a sandbox that hangs. `setpriv` lets
    // the kernel end `timeout` with this thread, and `bwrap` then ends itself and
    // the tool.
    alone(
        Command::new("/usr/bin/setpriv")
            .args(["--pdeathsig", "KILL", "/usr/bin/timeout"])
            .args(["--kill-after=3", "30", "/usr/bin/bwrap"])
            .args(words),
    )
}

impl Workspace {
    pub fn open(root: &Path, writes: bool) -> Result<Self> {
        let dir = root.canonicalize().map_err(|_| "not-a-worktree")?;
        let home = home()?;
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
            asker: None,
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
            program: "/opt/agents-tool".into(),
            writes: true,
            approval: None,
            asker: None,
        }
    }

    /// A workspace whose tool is a program of the test.
    #[cfg(test)]
    pub(super) fn with_tool(root: &Path, program: &Path) -> Self {
        Self {
            program: program.into(),
            ..Self::without_tools(root)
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

    /// The same workspace for a sub-agent. Each question names it.
    pub(super) fn asked_by(self, asker: Asker) -> Self {
        Self {
            asker: Some(asker),
            ..self
        }
    }

    /// A person approves each change in this workspace.
    pub fn asks(&self) -> bool {
        self.approval.is_some()
    }

    pub fn confirm_extra(&self, name: &str, arguments: &str) -> Result<bool> {
        if let Some(approval) = &self.approval {
            return approval.confirm_extra(name, arguments, self.asker.as_ref());
        }
        Ok(true)
    }

    pub fn root(&self) -> &Path {
        &self.directory
    }

    /// The words that start the sandbox of a tool.
    fn words(
        &self,
        home: &Path,
        ways: &Path,
        changes: bool,
        rest: impl IntoIterator<Item = String>,
    ) -> Result<Vec<String>> {
        let tool = path(&self.program)?.to_owned();
        let mut command = vec![tool.clone()];
        command.extend(rest);
        work::sandbox(
            path(home)?,
            path(&self.directory)?,
            path(&self.directory.join(".git"))?,
            path(ways)?,
            self.writes && changes,
            std::slice::from_ref(&tool),
            &command,
        )
    }

    /// What a tool of this workspace can reach. `changes` names a tool that
    /// changes a file.
    pub fn walls(&self, changes: bool) -> Result<Walls> {
        let home = home()?;
        let ways = home.join(".local/state/ways-…");
        Walls::of(&self.words(&home, &ways, changes, None)?)
    }

    /// Start the tool in the sandbox of this action. `rest` is its command line.
    /// The tool ends with the thread that calls this, so wait for it there.
    pub(super) fn start(
        &self,
        action: &Action,
        ways: &Path,
        rest: impl IntoIterator<Item = String>,
    ) -> Result<Child> {
        let rest: Vec<_> = rest.into_iter().collect();
        let changes = changes(action, rest.first().map(String::as_str));
        launch(&self.words(&home()?, ways, changes, rest)?)
    }

    pub fn execute(&self, action: &Action) -> Result<Observation> {
        self.attempt(action, &AtomicBool::new(false))
            .map(|(_, answer)| answer)
    }

    /// Execute an action. The answer comes with what its tool did.
    pub(super) fn attempt(
        &self,
        action: &Action,
        cancel: &AtomicBool,
    ) -> Result<(ToolUse, Observation)> {
        // The engine runs sub-agents itself. They are no tool of the sandbox.
        if let Action::Delegate { .. } = action {
            return Err("no-sub-agents".into());
        }
        if let Action::RunCheck { task } = action {
            if !self.writes {
                return Err("read-only".into());
            }
            return Ok((ToolUse::Idle, run_check(self, *task, cancel)));
        }
        if let Action::RunShell { command } = action {
            if !self.writes {
                return Err("read-only".into());
            }
            if !self.asks() {
                let answer = "Not done: a person has to approve this, and nobody is there to ask.";
                return Ok((ToolUse::Idle, refused(answer)));
            }
            if let Some(approval) = &self.approval
                && !approval.confirm(action, &Look::default(), self.asker.as_ref())?
            {
                let answer = refused("User denied this action. Do not retry it.");
                return Ok((ToolUse::Gave, answer));
            }
            let (obs, _receipt) =
                run_shell_with_receipt(&self.directory, command, self.writes, cancel);
            return Ok((ToolUse::Gave, obs));
        }
        let mut version = None;
        if !matches!(
            action,
            Action::ListFiles { .. }
                | Action::ReadFile { .. }
                | Action::Search { .. }
                | Action::Outline { .. }
        ) {
            if !self.writes {
                return Err("read-only".into());
            }
            if action.tool().needs_person() && !self.asks() {
                let answer = "Not done: a person has to approve this, and nobody is there to ask.";
                return Ok((ToolUse::Idle, refused(answer)));
            }
            // An approved edit must not write over a file that changed while
            // the person was reading the question.
            let snapshot = match action {
                Action::EditFile { path, .. } if self.asks() => {
                    Some(edit_snapshot(&self.directory, path))
                }
                _ => None,
            };
            // Say what cannot work before a person has to decide about it.
            if let Some(approval) = &self.approval {
                let look = match self.look(action) {
                    Ok(look) => look,
                    Err(answer) => return Ok(answer),
                };
                if !approval.confirm(action, &look, self.asker.as_ref())? {
                    let answer = refused("User denied this action. Do not retry it.");
                    return Ok((ToolUse::Gave, answer));
                }
                version = look.found.map(|found| found.version);
            }
            if let Some(snapshot) = snapshot
                && let Action::EditFile { path, .. } = action
                && edit_snapshot(&self.directory, path) != snapshot
            {
                let answer = "File changed on disk while awaiting approval. Re-read the file before editing.";
                return Ok((ToolUse::Gave, refused(answer)));
            }
        }
        // The tool broke, not the turn. The agent decides what is next.
        Ok(match self.run(action, version) {
            Ok(answer) => (ToolUse::Gave, answer),
            Err(code) => {
                let end = format!("ended without a result ({code})");
                let answer = broken(&end, changes(action, None));
                (ToolUse::Broke, answer)
            }
        })
    }

    /// What the change would meet, or the answer when a person has nothing to
    /// decide.
    fn look(&self, action: &Action) -> std::result::Result<Look, (ToolUse, Observation)> {
        // A test without a tool has nothing that could look.
        if cfg!(test) && !self.program.exists() {
            return Ok(Look::default());
        }
        let unseen = |code: String| {
            let answer = format!(
                "Not done: the tool could not run, so nothing changed and nobody was asked ({code})."
            );
            (ToolUse::Broke, refused(answer))
        };
        let seen = self.run(action, Some(LOOK.into())).map_err(unseen)?;
        if !seen.ok {
            return Err((ToolUse::Gave, seen));
        }
        let mut look: Look =
            serde_json::from_str(&seen.output).map_err(|_| unseen("invalid-tool-output".into()))?;
        // Nothing is lost in a move.
        if let Some(found) = &mut look.found
            && !matches!(action, Action::MoveFile { .. })
        {
            found.lost = git::lost(&self.directory, action.target(), &found.files);
        }
        if matches!(action, Action::CreateFolder { .. }) && look.folders.is_empty() {
            let answer = Observation {
                ok: true,
                output: "The folder exists already. Nothing changed".into(),
            };
            return Err((ToolUse::Gave, answer));
        }
        Ok(look)
    }

    /// Run the tool once in its sandbox.
    fn run(&self, action: &Action, word: Option<String>) -> Result<Observation> {
        // A look at a folder names each file in it.
        let most = match word.as_deref() {
            Some(LOOK) => 4 * 1024 * 1024,
            _ => 256 * 1024,
        };
        let changes = changes(action, word.as_deref());
        let home = home()?;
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
        let mut child = self.start(action, ways.path(), word)?;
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
                .take(most + 1)
                .read_to_end(&mut output)
                .map_err(|_| "sandbox-output")?;
            if output.len() as u64 > most {
                return Err("oversized-tool-output".into());
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|_| "tool-exit-unknown")?;
        result?;
        if let Some(answer) = stopped(status, changes) {
            return Ok(answer);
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
    use rustix::{
        event::{PollFd, PollFlags, Timespec, poll},
        fs::{CWD, mkfifoat, openat},
    };
    use std::{thread, time::Duration};

    #[derive(Debug)]
    struct Unasked;
    impl Approval for Unasked {
        fn confirm(&self, action: &Action, _: &Look, _: Option<&Asker>) -> Result<bool> {
            panic!("the user was asked about {action:?}")
        }
    }

    fn workspace(root: &Path) -> Workspace {
        Workspace::without_tools(root)
            .with_approval(Unasked)
            .unwrap()
    }

    #[test]
    fn pinned_spec_revs_fallback() {
        let folder = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
        let project = folder.path();
        assert_eq!(
            pinned_spec_validate(project),
            (String::new(), String::new())
        );
        fs::write(
            project.join("Taskfile.yml"),
            "vars:\n  SPEC_REV: \"abc123\"\n  CATALOG_REV: 'def456'\n",
        )
        .unwrap();
        // Pinned revs without their tool and catalog folders stay empty.
        assert_eq!(
            pinned_spec_validate(project),
            (String::new(), String::new())
        );
        fs::create_dir_all(project.join("target/spec-tool/abc123/bin")).unwrap();
        fs::write(project.join("target/spec-tool/abc123/bin/spec"), "").unwrap();
        fs::create_dir_all(project.join("target/catalog/def456/spec/packages")).unwrap();
        let expected_spec = project
            .join("target/spec-tool/abc123/bin/spec")
            .to_string_lossy()
            .into_owned();
        let expected_catalog = project
            .join("target/catalog/def456")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            pinned_spec_validate(project),
            (expected_spec.clone(), expected_catalog.clone())
        );
        // Missing pinned folders fall back to the first built revision.
        fs::write(project.join("Taskfile.yml"), "SPEC_REV: \"unbuilt\"\n").unwrap();
        assert_eq!(
            pinned_spec_validate(project),
            (expected_spec, expected_catalog)
        );
    }

    #[test]
    fn folder_delete_needs_person() {
        // Without its tool this workspace could start nothing.
        let alone = Workspace::without_tools(Path::new("/nowhere"));
        let reading = Workspace {
            writes: false,
            ..alone.clone()
        };
        let path = || "docs".to_owned();
        for action in [
            Action::CreateFolder { path: path() },
            Action::DeleteFile { path: path() },
            Action::DeleteFolder { path: path() },
            Action::MoveFile {
                path: path(),
                to: "guide".into(),
            },
        ] {
            let result = alone.execute(&action).unwrap();
            assert!(!result.ok && result.output.starts_with("Not done: a person"));
            assert_eq!(reading.execute(&action).unwrap_err(), "read-only");
        }
    }

    #[test]
    fn stopped_tool_reports_end() {
        let end = |words: &[&str]| {
            Command::new("timeout")
                .args(["--kill-after=0.2", "0.2"])
                .args(words)
                .stderr(Stdio::null())
                .status()
                .unwrap()
        };
        let stubborn = "trap '' TERM; while :; do sleep 0.1; done";
        for (words, reason) in [
            (&["sleep", "9"][..], "took longer than 30 s and was stopped"),
            (&["sh", "-c", stubborn], "was killed before it ended"),
            (&["sh", "-c", "exit 137"], "was killed before it ended"),
        ] {
            for (changes, state) in [
                (true, "If it was a change, a part of it may be done."),
                (false, "It changed nothing. Ask for less"),
            ] {
                let answer = stopped(end(words), changes).expect(reason);
                assert!(!answer.ok);
                let start = format!("The tool {reason}. {state}");
                assert!(answer.output.starts_with(&start), "{answer:?}");
            }
        }
        for code in ["exit 0", "exit 1"] {
            let end = end(&["sh", "-c", code]);
            assert!(stopped(end, true).is_none(), "{code}");
        }
    }

    #[test]
    fn partial_change_report() {
        let path = || "docs".to_owned();
        let edit = Action::EditFile {
            path: path(),
            before: "a".into(),
            after: "b".into(),
        };
        let looks = [
            reading("docs"),
            Action::ListFiles { path: path() },
            Action::Outline { path: path() },
            Action::Search {
                path: path(),
                query: "a".into(),
            },
        ];
        for look in &looks {
            assert!(!changes(look, None), "{look:?}");
        }
        assert!(changes(&edit, None) && !changes(&edit, Some(LOOK)));

        // There is no tool, so each of them breaks.
        let folder = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
        let alone = Workspace::without_tools(folder.path());
        let told = |action| alone.execute(action).unwrap().output;
        assert!(told(&edit).contains("). If it was a change, a part of it may be done."));
        for look in &looks {
            let told = told(look);
            assert!(told.ends_with("). It changed nothing."), "{told}");
        }
    }

    /// A project and a tool that runs this script. Both go with the folder.
    fn scripted(script: &str) -> (tempfile::TempDir, PathBuf, Workspace) {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
        let project = folder.path().join("project");
        fs::create_dir_all(project.join(".git")).unwrap();
        let program = folder.path().join("tool");
        fs::write(&program, format!("#!/usr/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let workspace = Workspace::with_tool(&project, &program);
        (folder, project, workspace)
    }

    fn reading(path: &str) -> Action {
        Action::ReadFile {
            path: path.into(),
            offset: 1,
            limit: 1,
        }
    }

    /// A named pipe in the project. To open it like this does not wait.
    fn pipe(project: &Path, name: &str, flags: OFlags) -> fs::File {
        let path = project.join(name);
        mkfifoat(CWD, &path, Mode::from_raw_mode(0o600)).unwrap();
        let flags = flags | OFlags::NONBLOCK | OFlags::CLOEXEC;
        openat(CWD, &path, flags, Mode::empty()).unwrap().into()
    }

    /// What the pipe says within these seconds.
    fn heard(pipe: &fs::File, seconds: i64) -> PollFlags {
        let wait = Timespec {
            tv_sec: seconds,
            tv_nsec: 0,
        };
        let mut pipes = [PollFd::new(pipe, PollFlags::IN)];
        poll(&mut pipes, Some(&wait)).unwrap();
        pipes[0].revents()
    }

    /// Waits until somebody says in this pipe that it began.
    fn begun(alive: &mut fs::File) {
        assert!(heard(alive, 10).contains(PollFlags::IN), "nothing began");
        assert_eq!(alive.read(&mut [0; 16]).unwrap(), "begun\n".len());
    }

    /// Whether nobody holds this pipe any more. Who holds it may end within these seconds.
    fn closed(alive: &fs::File, seconds: i64) -> bool {
        heard(alive, seconds).contains(PollFlags::HUP)
    }

    /// The line of a tool that starts a process in a session of its own, for which nobody
    /// waits. That process holds the pipe `alive`. It ends at the latest with the test, which
    /// alone holds the other end of `go`, or after 60 s.
    const CHILD: &str = "(setsid -f timeout 60 sh -c \
                         'exec 3> alive 4< go; echo begun >&3; read -r word <&4' \
                         > /dev/null 2>&1 &)";

    /// The words of a sandbox with one wall replaced, to show that a test sees the difference.
    fn opened(words: &[String], wall: &[&str], instead: &[&str]) -> Vec<String> {
        let mut parts = words.windows(wall.len());
        let at = parts.position(|part| part == wall).expect("no such wall");
        let instead = instead.iter().map(|word| word.to_string());
        let mut words = words.to_vec();
        words.splice(at..at + wall.len(), instead);
        words
    }

    /// The words of the sandbox of a tool that may change the project or not.
    fn words(folder: &Path, workspace: &Workspace, changes: bool) -> Vec<String> {
        let ways = folder.join("ways");
        fs::create_dir_all(ways.join("empty")).unwrap();
        let words = workspace.words(&home().unwrap(), &ways, changes, None);
        words.unwrap()
    }

    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients, and 30 s"]
    fn hanging_tool_stops_30s() {
        let (_folder, project, workspace) = scripted(&format!("{CHILD}\nexec sleep 90"));
        let mut alive = pipe(&project, "alive", OFlags::RDONLY);
        let _go = pipe(&project, "go", OFlags::RDWR);
        let start = Instant::now();
        let answer = workspace.execute(&reading("a")).unwrap();
        let words = "longer than 30 s and was stopped. It changed nothing.";
        assert!(answer.output.contains(words), "{answer:?}");
        assert!((29..36).contains(&start.elapsed().as_secs()));
        begun(&mut alive);
        assert!(closed(&alive, 5), "a process of the tool runs on");
    }

    /// An app that runs a tool for the tests below and prints its answer.
    #[test]
    #[ignore = "the tests below start it"]
    fn app() {
        let mut paths = env::args().skip(1).filter(|word| word.starts_with('/'));
        if let (Some(project), Some(program)) = (paths.next(), paths.next()) {
            let workspace = Workspace::with_tool(Path::new(&project), Path::new(&program));
            let answer = workspace.execute(&reading("a")).unwrap();
            println!("\nanswer: {}", answer.output);
        }
    }

    /// The command line of that app. Other programs can stand before it.
    fn with_app(before: &[&str], workspace: &Workspace) -> Command {
        let name = concat!(module_path!(), "::app").split_once("::").unwrap().1;
        let program = env::current_exe().unwrap();
        let mut words: Vec<_> = before.iter().map(PathBuf::from).collect();
        words.push(program);
        let mut app = Command::new(&words[0]);
        app.args(&words[1..])
            .args(["--ignored", "--exact", "--nocapture", name])
            .args([&workspace.directory, &workspace.program]);
        app
    }

    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_ends_with_app() {
        let (_folder, project, workspace) =
            scripted(&format!("exec 4> alive\n{CHILD}\nexec sleep 90"));
        // The tool and its process hold the pipe, so it closes when both are gone.
        let mut alive = pipe(&project, "alive", OFlags::RDONLY);
        let _go = pipe(&project, "go", OFlags::RDWR);
        let mut app = with_app(&[], &workspace)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        begun(&mut alive);
        app.kill().unwrap();
        app.wait().unwrap();
        assert!(closed(&alive, 5), "the tool or its process runs on");
    }

    /// The tool ends by itself, or its app ends it. Without a space of its own for processes
    /// what it started goes on.
    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_leaves_no_process() {
        let (folder, project, workspace) = scripted(&format!("{CHILD}\nread -r word < end"));
        let go = pipe(&project, "go", OFlags::RDWR);
        let mut end = pipe(&project, "end", OFlags::RDWR);
        let mut run = |words: &[String], killed: bool| {
            let _ = fs::remove_file(project.join("alive"));
            let mut alive = pipe(&project, "alive", OFlags::RDONLY);
            let mut tool = launch(words).unwrap();
            begun(&mut alive);
            assert!(!closed(&alive, 0), "its process ended before the tool");
            if killed {
                tool.kill().unwrap();
            } else {
                end.write_all(b"now\n").unwrap();
            }
            assert_eq!(tool.wait().unwrap().success(), !killed);
            alive
        };
        let words = words(folder.path(), &workspace, false);
        for killed in [false, true] {
            assert!(closed(&run(&words, killed), 5), "killed: {killed}");
        }

        let shared = opened(&words, &["--unshare-pid"], &[]);
        let shared = opened(
            &shared,
            &["--proc", "/proc"],
            &["--ro-bind", "/proc", "/proc"],
        );
        let alive = run(&shared, false);
        assert!(!closed(&alive, 1), "this test sees no process");
        drop(go);
        assert!(closed(&alive, 5));
    }

    /// With a second name in the project a later change would reach the file outside.
    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_no_second_name() {
        use std::os::unix::fs::MetadataExt;
        let (folder, project, workspace) = scripted(
            "exec 3< \"$0\"\nln \"$0\" shown\nln -L /proc/self/fd/3 held\n\
             ln ../outside hidden\nln own second",
        );
        for file in ["outside", "project/own"] {
            fs::write(folder.path().join(file), "text").unwrap();
        }
        // The names of the program of the tool, of a file that it cannot see and of its own.
        let names = |words: &[String]| {
            launch(words).unwrap().wait().unwrap();
            ["tool", "outside", "project/own"]
                .map(|file| fs::metadata(folder.path().join(file)).unwrap().nlink())
        };
        let words = words(folder.path(), &workspace, true);
        assert_eq!(names(&words), [1, 1, 2]);

        fs::remove_file(project.join("second")).unwrap();
        let [all, own, tool] =
            [folder.path(), &project, &workspace.program].map(|place| path(place).unwrap());
        let wide = opened(&words, &["--ro-bind", tool, tool], &[]);
        let wide = opened(&wide, &["--bind", own, own], &["--bind", all, all]);
        assert_eq!(names(&wide), [3, 2, 2]);
    }

    /// The handles of a tool and of a vendor client, while this program holds one more, for
    /// itself or for all that it starts.
    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_gets_three_handles() {
        // The fourth one is the folder that `ls` reads.
        let (folder, project, workspace) = scripted("exec ls /proc/self/fd");
        let ways = folder.path().join("ways");
        fs::create_dir_all(ways.join("empty")).unwrap();
        let program = [path(&workspace.program).unwrap().to_owned()];
        let seen = ["tool", "vendor client"].map(|start| {
            [OFlags::CLOEXEC, OFlags::empty()].map(|flags| {
                let _held = openat(CWD, folder.path(), flags, Mode::empty()).unwrap();
                let child = match start {
                    "tool" => workspace.start(&reading("a"), &ways, None),
                    _ => crate::native::vendor::start(&project, &ways, &program, &program),
                };
                let done = child.unwrap().wait_with_output().unwrap();
                String::from_utf8(done.stdout).unwrap()
            })
        });
        assert_eq!(seen, [["0\n1\n2\n3\n"; 2]; 2]);
    }

    /// The programs that make the walls, and the right to make them. The outer sandbox takes
    /// one away.
    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_missing_wall_refused() {
        let (_folder, project, workspace) = scripted(
            "cat > /dev/null\necho begun > alive\necho '{\"ok\":true,\"output\":\"done\"}'",
        );
        let mut alive = pipe(&project, "alive", OFlags::RDWR);
        let mut told = |without: &[&str]| {
            let mut before = vec!["/usr/bin/bwrap", "--die-with-parent"];
            before.extend(["--dev-bind", "/", "/", "--unshare-user"]);
            before.extend(without);
            let app = with_app(&before, &workspace).output().unwrap();
            let began = heard(&alive, 0).contains(PollFlags::IN);
            if began {
                begun(&mut alive);
            }
            (began, String::from_utf8(app.stdout).unwrap())
        };
        let (began, answer) = told(&[]);
        assert!(began && answer.contains("\nanswer: done\n"), "{answer}");
        for without in [
            &["--ro-bind", "/dev/null", "/usr/bin/setpriv"][..],
            &["--ro-bind", "/dev/null", "/usr/bin/timeout"],
            &["--ro-bind", "/dev/null", "/usr/bin/bwrap"],
            &["--disable-userns"],
        ] {
            let (began, answer) = told(without);
            assert!(!began, "{without:?}");
            let refused = "\nanswer: The tool ended without a result (sandbox-";
            assert!(answer.contains(refused), "{without:?}: {answer}");
        }
    }

    /// The kernel counts the end of the thread that started the tool as the end
    /// of the app. The other threads of a group of reads do not matter.
    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_ends_with_own_thread() {
        let (folder, project, workspace) = scripted(
            "case \"$(cat)\" in *slow*) echo begun > begun; read -r word < go ;; esac\n\
             echo '{\"ok\":true,\"output\":\"done\"}'",
        );
        let mut slow_begun = pipe(&project, "begun", OFlags::RDWR);
        let mut go = pipe(&project, "go", OFlags::RDWR);
        let mut slow_began = || begun(&mut slow_begun);
        thread::scope(|scope| {
            let slow = scope.spawn(|| workspace.execute(&reading("slow")));
            slow_began();
            for _ in 0..3 {
                let quick = scope.spawn(|| workspace.execute(&reading("quick")));
                assert_eq!(quick.join().unwrap().unwrap().output, "done");
            }
            go.write_all(b"go\n").unwrap();
            assert_eq!(slow.join().unwrap().unwrap().output, "done");
        });

        let ways = folder.path().join("ways");
        fs::create_dir_all(ways.join("empty")).unwrap();
        let start = || {
            let action = reading("slow");
            let mut child = workspace.start(&action, &ways, None).unwrap();
            serde_json::to_writer(child.stdin.take().unwrap(), &action).unwrap();
            slow_began();
            child
        };
        let mut left = thread::scope(|scope| scope.spawn(start).join()).unwrap();
        assert_eq!(left.wait().unwrap().signal(), Some(9));
    }

    #[test]
    #[ignore = "needs the sandbox of a machine that runs the clients"]
    fn tool_refuses_before_ask() {
        let (_folder, _, workspace) =
            scripted(": \"$(cat)\"\necho '{\"ok\":false,\"output\":\"Not done: '$1'\"}'");
        let workspace = workspace.with_approval(Unasked).unwrap();
        for action in [
            Action::EditFile {
                path: "file".into(),
                before: "old".into(),
                after: "new".into(),
            },
            Action::WriteFile {
                path: "file".into(),
                content: "new".into(),
            },
        ] {
            let answer = workspace.execute(&action).unwrap();
            assert_eq!(answer.output, "Not done: look");
        }
    }

    /// The page takes its facts from the words that start a tool, so a wider
    /// sandbox shows there. A word that nobody has read yet is refused.
    #[test]
    fn tool_walls_match_sandbox() {
        let root = "/nowhere/project";
        let reader = Workspace {
            writes: false,
            ..Workspace::without_tools(Path::new(root))
        };
        let asking = workspace(Path::new(root));
        let home = home().unwrap();
        for (workspace, changes, writes) in [
            (&reader, false, false),
            (&reader, true, false),
            (&asking, false, false),
            (&asking, true, true),
        ] {
            let walls = workspace.walls(changes).unwrap();
            assert!(!walls.network);
            let scratch = path(&home.join(".local/state/ways-…")).unwrap().to_owned();
            assert!(walls.read.contains(&scratch));
            let written: Vec<_> = writes.then(|| root.to_owned()).into_iter().collect();
            assert_eq!(walls.write, written);
            assert_eq!(walls.read.contains(&root.to_owned()), !writes);
            assert!(walls.read.contains(&"/opt/agents-tool".into()));
            assert!(walls.empty.contains(&format!("{root}/.git")));
            assert!(walls.empty.contains(&path(&home).unwrap().to_owned()));
        }

        let ways = home.join(".local/state/ways-…");
        let words = asking.words(&home, &ways, true, None).unwrap();
        let narrow = Walls::of(&words).unwrap();
        let open: Vec<_> = words
            .iter()
            .filter(|word| *word != "--unshare-net")
            .cloned()
            .collect();
        assert!(Walls::of(&open).unwrap().network);
        let with = |more: &[&str]| {
            let more = more.iter().map(|word| word.to_string());
            Walls::of(&more.chain(words.clone()).collect::<Vec<_>>())
        };
        let wide = with(&["--bind", "/srv", "/srv"]).unwrap();
        assert_eq!(wide.write.len(), narrow.write.len() + 1);
        assert!(wide.write.contains(&"/srv".to_owned()));
        assert_eq!(with(&["--share-net"]).unwrap_err(), "unknown-sandbox-word");
    }

    /// Each path of the sandbox is on the page, under what a tool may do
    /// with it.
    #[test]
    fn settings_page_matches_walls() {
        use crate::native::settings::{Facts, Settings};
        let asking = workspace(Path::new("/nowhere/project"));
        let (reading, changing) = (asking.walls(false).unwrap(), asking.walls(true).unwrap());
        let facts = Facts {
            project: Some("/nowhere/project".into()),
            asks: asking.asks(),
            reading: Some(reading.clone()),
            changing: Some(changing.clone()),
            agent: "native".into(),
            ..Facts::default()
        };
        let page = Settings::default().page(&facts).unwrap();
        let value = |label: &str| {
            let row = page.rows().find(|row| row.label == label);
            row.unwrap_or_else(|| panic!("{label}")).value.clone()
        };
        assert_eq!(value("A tool can read"), reading.read.join(", "));
        assert!(reading.write.is_empty());
        assert_eq!(value("A tool can write"), "nothing");
        assert_eq!(value("Empty for a tool"), reading.empty.join(", "));
        assert_eq!(value("Network of a tool"), "none");
        assert_eq!(
            value("An approved change can write"),
            changing.write.join(", ")
        );
        assert_eq!(value("Who approves a change"), "you, each one by itself");
        assert!(!reading.write.contains(&"/nowhere/project".into()));
        assert!(changing.write.contains(&"/nowhere/project".into()));

        // The same rows tell of a sandbox that is open.
        let open = Facts {
            reading: Some(Walls {
                network: true,
                ..reading
            }),
            asks: false,
            changing: None,
            ..facts
        };
        let page = Settings::default().page(&open).unwrap();
        let shows = |label: &str, value: &str| {
            let mut rows = page.rows();
            rows.any(|row| row.label == label && row.value == value)
        };
        assert!(shows("Network of a tool", "yes"));
        assert!(shows("An approved change can write", "nothing"));
    }

    #[test]
    fn check_without_project_runs_nothing() {
        // Without its folder this workspace could start no check and asks no
        // person. The output names the check and carries no old refusal.
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("project");
        let worker = Workspace::without_tools(&missing);
        let chat = workspace(&missing);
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
                    format!(
                        "The check `{command}` did not run: the project folder is not available."
                    )
                );
                assert!(result.output.contains(command));
                assert!(!result.output.contains("The app runs no checks"));
            }
        }
    }

    #[test]
    fn check_needs_writable_taskfile() {
        let folder = tempfile::tempdir().unwrap();
        let reader = Workspace {
            writes: false,
            ..Workspace::without_tools(folder.path())
        };
        assert_eq!(
            reader
                .execute(&Action::RunCheck { task: Task::Test })
                .unwrap_err(),
            "read-only"
        );
        // Without a Taskfile in the project folder, `task` must not walk up
        // to a parent directory's Taskfile.
        fs::write(
            folder.path().join("Taskfile.yml"),
            "version: '3'\ntasks:\n  test:\n    cmds: ['echo parent']\n",
        )
        .unwrap();
        let child = folder.path().join("sub");
        fs::create_dir(&child).unwrap();
        let writer = Workspace::without_tools(&child);
        let result = writer
            .execute(&Action::RunCheck { task: Task::Test })
            .unwrap();
        assert!(!result.ok);
        assert_eq!(
            result.output,
            "The check `task test` did not run: no Taskfile.yml in the project folder."
        );
    }

    #[test]
    fn edit_refuses_concurrent_change() {
        #[derive(Debug)]
        struct Clobber {
            directory: PathBuf,
        }
        impl Approval for Clobber {
            fn confirm(&self, action: &Action, _: &Look, _: Option<&Asker>) -> Result<bool> {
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

    #[test]
    fn refused_path_stays_unopened_before_approval() {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("project");
        let outside = folder.path().join("outside");
        fs::create_dir(&project).unwrap();
        for file in [&outside, &project.join(".env"), &project.join("a")] {
            fs::write(file, "text").unwrap();
        }
        std::os::unix::fs::symlink(folder.path(), project.join("above")).unwrap();
        std::os::unix::fs::symlink("a", project.join("link")).unwrap();
        for path in [
            "../outside",
            outside.to_str().unwrap(),
            ".env",
            "above/outside",
            "link",
        ] {
            assert_eq!(edit_snapshot(&project, path).digest, None, "{path}");
        }
        assert!(edit_snapshot(&project, "a").digest.is_some());
    }

    #[test]
    fn change_needs_write_and_yes() {
        #[derive(Debug)]
        struct Denied;
        impl Approval for Denied {
            fn confirm(&self, _: &Action, _: &Look, _: Option<&Asker>) -> Result<bool> {
                Ok(false)
            }
        }
        // Without its tool and its folder this workspace could start nothing.
        let asking = Workspace::without_tools(Path::new("/nowhere"))
            .with_approval(Denied)
            .unwrap();
        let reading = Workspace {
            writes: false,
            ..asking.clone()
        };
        for change in [
            Action::EditFile {
                path: "file".into(),
                before: "old".into(),
                after: "new".into(),
            },
            Action::WriteFile {
                path: "file".into(),
                content: "new".into(),
            },
        ] {
            assert_eq!(reading.execute(&change).unwrap_err(), "read-only");
            let result = asking.execute(&change).unwrap();
            assert!(!result.ok);
            assert_eq!(result.output, "User denied this action. Do not retry it.");
        }
    }

    #[test]
    fn slot_wrap_only_outside_job() {
        let slot = Path::new("/usr/local/bin/slot");
        let words = vec!["task".to_owned(), "build".to_owned()];
        assert_eq!(
            check_argv(&words, false, Some(slot)),
            vec!["/usr/local/bin/slot", "--here", "--", "task", "build"]
        );
        assert_eq!(check_argv(&words, true, Some(slot)), vec!["task", "build"]);
        assert_eq!(check_argv(&words, false, None), vec!["task", "build"]);
    }

    #[test]
    fn wait_check_cancels_promptly() {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut child = Command::new("/usr/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let flag = Arc::clone(&cancel);
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            flag.store(true, std::sync::atomic::Ordering::Release);
        });
        let started = Instant::now();
        let (cancelled, status) = wait_check(&mut child, &cancel);
        trigger.join().unwrap();
        assert!(cancelled);
        assert!(status.is_ok());
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "cancellation took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn shell_confined_rejects_empty() {
        let folder = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);
        let answer = run_shell_confined(folder.path(), "echo ok", true, &cancel);
        assert!(answer.ok, "{answer:?}");
        assert!(answer.output.contains("ok"), "{answer:?}");
        let empty = run_shell_confined(folder.path(), "   ", true, &cancel);
        assert!(!empty.ok, "{empty:?}");
    }

    #[test]
    fn shell_receipt_records_confined() {
        let folder = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);
        let (obs, receipt) =
            run_shell_with_receipt(folder.path(), "echo receipt-ok", false, &cancel);
        assert!(obs.ok, "{obs:?}");
        assert!(obs.output.contains("receipt-ok"), "{obs:?}");
        assert!(receipt.ok);
        assert!(receipt.confined);
        assert!(!receipt.writable);
        assert!(!receipt.truncated);
        assert_eq!(receipt.command, "echo receipt-ok");
        assert!(receipt.output_bytes >= "receipt-ok".len());
    }
}
