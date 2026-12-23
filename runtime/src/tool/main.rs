//! One typed workspace operation on stdin. The trusted parent starts this
//! binary inside work's networkless namespace with Git metadata hidden.
use agents_runtime::native::protocol::{Action, Observation, Task};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, ResolveFlags};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};
type Result<T> = std::result::Result<T, &'static str>;
const MAX_FILE: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 16 * 1024;
const MAX_ENTRIES: usize = 4096;

fn allowed(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|c| match c {
            Component::CurDir => true,
            Component::Normal(name) => {
                let Some(name) = name.to_str() else {
                    return false;
                };
                let lower = name.to_ascii_lowercase();
                !name.chars().any(char::is_control)
                    && !matches!(
                        lower.as_str(),
                        ".git"
                            | ".ssh"
                            | ".gnupg"
                            | ".netrc"
                            | ".npmrc"
                            | ".pypirc"
                            | "credentials"
                            | "secret"
                            | "secrets"
                            | "id_rsa"
                            | "id_ed25519"
                    )
                    && !lower.starts_with(".env")
                    && !lower.ends_with(".pem")
                    && !lower.ends_with(".key")
            }
            _ => false,
        })
}

fn confined(path: &Path, dir: bool) -> Result<File> {
    if !allowed(path) {
        return Err("path-denied");
    }
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    if dir {
        flags |= OFlags::DIRECTORY;
    }
    let fd = fs::openat2(
        fs::CWD,
        path,
        flags,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
    )
    .map_err(|_| "not-accessible")?;
    Ok(File::from(fd))
}

fn open(path: &Path, dir: bool) -> Result<File> {
    let file = confined(path, dir)?;
    if !dir {
        let meta = file.metadata().map_err(|_| "not-accessible")?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() > MAX_FILE as u64 {
            return Err("not-a-small-regular-file");
        }
    }
    Ok(file)
}

fn bounded(mut text: String) -> String {
    if text.len() > MAX_OUTPUT {
        text.truncate(text.floor_char_boundary(MAX_OUTPUT));
        text.push_str("\n[output truncated]");
    }
    text
}

fn read(path: &Path) -> Result<(String, u32)> {
    let file = open(path, false)?;
    let mode = file.metadata().map_err(|_| "file-metadata")?.mode() & 0o777;
    let mut content = String::new();
    file.take(MAX_FILE as u64 + 1)
        .read_to_string(&mut content)
        .map_err(|_| "not-text")?;
    if content.len() > MAX_FILE || content.contains('\0') {
        return Err("not-a-small-text-file");
    }
    Ok((content, mode))
}

fn save(path: &Path, content: &str, replace: Option<u32>) -> Result<String> {
    if !allowed(path) || content.len() > MAX_FILE || content.contains('\0') {
        return Err("invalid-write");
    }
    let name = path.file_name().ok_or("missing-file-name")?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = open(parent, true)?;
    let mut id = [0; 16];
    getrandom::getrandom(&mut id).map_err(|_| "no-stage")?;
    let stage = format!(".agent-{:032x}", u128::from_be_bytes(id));
    let fd = fs::openat(
        &dir,
        &stage,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::from_raw_mode(0o600),
    )
    .map_err(|_| "cannot-stage")?;
    let result = (|| -> Result<String> {
        let mut file = File::from(fd);
        file.write_all(content.as_bytes())
            .map_err(|_| "write-failed")?;
        fs::fchmod(&file, Mode::from_raw_mode(replace.unwrap_or(0o644)))
            .map_err(|_| "mode-failed")?;
        file.sync_all().map_err(|_| "sync-failed")?;
        let flags = if replace.is_some() {
            RenameFlags::empty()
        } else {
            RenameFlags::NOREPLACE
        };
        fs::renameat_with(&dir, &stage, &dir, name, flags)
            .map_err(|_| "cannot-publish-or-already-exists")?;
        dir.sync_all().map_err(|_| "directory-sync-failed")?;
        Ok(format!("{} bytes written", content.len()))
    })();
    if result.is_err() {
        let _ = fs::unlinkat(&dir, &stage, AtFlags::empty());
    }
    result
}

fn entries(path: &Path) -> Result<Vec<(PathBuf, bool)>> {
    scan(path, None)
}

fn scan(path: &Path, mut budget: Option<&mut usize>) -> Result<Vec<(PathBuf, bool)>> {
    let dir = Dir::new(open(path, true)?).map_err(|_| "cannot-list")?;
    let mut items = Vec::new();
    for entry in dir.take(MAX_ENTRIES + 1) {
        // A build must never silently use a truncated directory listing.
        if let Some(left) = budget.as_deref_mut() {
            *left = left.checked_sub(1).ok_or("too-many-build-entries")?;
        }
        let entry = entry.map_err(|_| "cannot-list")?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if matches!(name, "." | "..") {
            continue;
        }
        let entry_path = path.join(name);
        if !allowed(&entry_path) {
            continue;
        }
        match entry.file_type() {
            FileType::Directory => items.push((entry_path, true)),
            FileType::RegularFile => items.push((entry_path, false)),
            _ => {}
        }
    }
    items.sort();
    Ok(items)
}

fn search(root: &Path, query: &str) -> Result<String> {
    if query.is_empty() {
        return Err("empty-query");
    }
    let mut pending = vec![root.to_owned()];
    let mut examined = 0;
    let mut bytes = 0;
    let mut output = String::new();
    while let Some(path) = pending.pop() {
        if examined >= MAX_ENTRIES
            || bytes >= 32 * MAX_FILE
            || output.len() >= MAX_OUTPUT
            || pending.len() > MAX_ENTRIES
        {
            output.push_str("\n[search truncated]");
            break;
        }
        examined += 1;
        if let Ok(items) = entries(&path) {
            for (p, dir) in items.into_iter().rev() {
                if dir
                    && matches!(
                        p.file_name().and_then(|n| n.to_str()),
                        Some("target" | "node_modules" | ".cache")
                    )
                {
                    continue;
                }
                pending.push(p);
            }
        } else if let Ok((text, _)) = read(&path) {
            bytes += text.len();
            for (n, line) in text.lines().enumerate() {
                if line.contains(query) {
                    output.push_str(&format!("{}:{}: {}\n", path.display(), n + 1, line));
                    if output.len() >= MAX_OUTPUT {
                        break;
                    }
                }
            }
        } else if path == root {
            return Err("not-accessible");
        }
    }
    Ok(output)
}

fn capture(mut input: impl Read) -> Vec<u8> {
    let mut output = Vec::new();
    let _ = input
        .by_ref()
        .take(MAX_OUTPUT as u64)
        .read_to_end(&mut output);
    let _ = std::io::copy(&mut input, &mut std::io::sink());
    output
}

// The original workspace remains mounted read-only. Work gives each invocation a
// fresh tmpfs home, so no build artifact or generated file survives the sandbox.
fn copy_inputs(source: &Path, destination: &Path) -> Result<()> {
    let mut pending = vec![(source.to_owned(), destination.to_owned())];
    let mut entries = MAX_ENTRIES;
    let mut bytes = (32 * MAX_FILE) as u64;
    while let Some((dir, out)) = pending.pop() {
        for (path, directory) in scan(&dir, Some(&mut entries))? {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("bad-input")?;
            if matches!(name, ".hg" | ".svn" | ".bzr" | ".jj")
                || directory
                    && matches!(
                        name,
                        "target"
                            | "build"
                            | "dist"
                            | "node_modules"
                            | ".cache"
                            | ".task"
                            | ".venv"
                            | "__pycache__"
                    )
            {
                continue;
            }
            let target = out.join(name);
            if directory {
                std::fs::create_dir(&target).map_err(|_| "cannot-stage-build")?;
                pending.push((path, target));
                continue;
            }
            let file = confined(&path, false)?;
            let meta = file.metadata().map_err(|_| "file-metadata")?;
            if !meta.is_file() || meta.nlink() != 1 {
                continue;
            }
            let limit = bytes.min(MAX_FILE as u64);
            if meta.len() > limit {
                return Err("build-input-too-large");
            }
            let mut output = File::options()
                .write(true)
                .create_new(true)
                .mode(0o600 | (meta.mode() & 0o100))
                .open(target)
                .map_err(|_| "cannot-stage-build")?;
            let copied = std::io::copy(&mut file.take(limit + 1), &mut output)
                .map_err(|_| "cannot-stage-build")?;
            if copied > limit {
                return Err("build-input-too-large");
            }
            bytes -= copied;
        }
    }
    Ok(())
}

fn program(task: Task) -> [&'static str; 2] {
    match task {
        Task::Check => ["task", "check"],
        Task::Test => ["task", "test"],
        Task::Build => ["task", "build"],
        Task::Validate => ["spec", "check"],
    }
}

fn check(task: Task) -> Result<Observation> {
    // Work clears the inherited environment. A missing job here means slot
    // could not admit the runner through its gate. Never run the task then.
    let job = std::env::var("SLOT_JOB")
        .ok()
        .and_then(|id| id.parse::<u64>().ok());
    if job.is_none() {
        return Err("slot-admission-required");
    }
    let [binary, arg] = program(task);
    let mut command = Command::new(binary);
    let scratch;
    if task == Task::Build {
        let home = std::env::var_os("HOME").ok_or("no-home")?;
        scratch = tempfile::tempdir_in(home).map_err(|_| "no-build-directory")?;
        copy_inputs(Path::new("."), scratch.path())?;
        command.current_dir(scratch.path());
    }
    let mut child = command
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "check-unavailable")?;
    let stderr = child.stderr.take().ok_or("no-stderr")?;
    let errors = std::thread::spawn(move || capture(stderr));
    let stdout = capture(child.stdout.take().ok_or("no-stdout")?);
    let status = child.wait().map_err(|_| "check-exit-unknown")?;
    let errors = errors.join().map_err(|_| "missing-check-output")?;
    Ok(Observation {
        ok: status.success(),
        output: bounded(format!(
            "{status}\n{}\n{}",
            String::from_utf8_lossy(&errors),
            String::from_utf8_lossy(&stdout)
        )),
    })
}

fn execute(action: Action) -> Result<Observation> {
    let output = match action {
        Action::ListFiles { path } => entries(Path::new(&path))?
            .into_iter()
            .map(|(p, dir)| format!("{}{}", p.display(), if dir { "/" } else { "" }))
            .collect::<Vec<_>>()
            .join("\n"),
        Action::ReadFile {
            path,
            offset,
            limit,
        } => {
            if offset < 0 || !(1..=1000).contains(&limit) {
                return Err("bad-range");
            }
            read(Path::new(&path))?
                .0
                .lines()
                .skip(offset as usize)
                .take(limit as usize)
                .collect::<Vec<_>>()
                .join("\n")
        }
        Action::Search { path, query } => search(Path::new(&path), &query)?,
        Action::EditFile {
            path,
            before,
            after,
        } => {
            let path = Path::new(&path);
            let (original, mode) = read(path)?;
            if before.is_empty() || original.matches(&before).count() != 1 || before == after {
                return Err("need-one-exact-match");
            }
            save(path, &original.replacen(&before, &after, 1), Some(mode))?
        }
        Action::WriteFile { path, content } => save(Path::new(&path), &content, None)?,
        Action::RunCheck { task } => return check(task),
    };
    Ok(Observation {
        ok: true,
        output: bounded(output),
    })
}

fn main() {
    let result = serde_json::from_reader(std::io::stdin().lock().take(2 * 1024 * 1024))
        .map_err(|_| "invalid-action")
        .and_then(execute)
        .unwrap_or_else(|e| Observation {
            ok: false,
            output: e.into(),
        });
    if serde_json::to_writer(std::io::stdout().lock(), &result).is_err() {
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn fixed_slot_programs() {
        assert_eq!(program(Task::Check), ["task", "check"]);
        assert_eq!(program(Task::Test), ["task", "test"]);
        assert_eq!(program(Task::Build), ["task", "build"]);
        assert_eq!(program(Task::Validate), ["spec", "check"]);
    }

    #[test]
    fn build_inputs_are_bounded_and_disposable() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let scratch = tempfile::tempdir_in(&base).unwrap();
        let out = scratch.path();
        for dir in ["src", ".git", ".hg", "build", "target", "node_modules"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        for name in [".spec", ".env", "src/input", "src/key.pem", "linked"] {
            fs::write(root.join(name), "original").unwrap();
        }
        symlink("src/input", root.join("alias")).unwrap();
        fs::hard_link(root.join("linked"), root.join("second")).unwrap();
        copy_inputs(root, out).unwrap();
        assert_eq!(fs::read_to_string(out.join(".spec")).unwrap(), "original");
        assert_eq!(
            fs::read_to_string(out.join("src/input")).unwrap(),
            "original"
        );
        for skipped in [
            ".git",
            ".hg",
            "build",
            "target",
            "node_modules",
            ".env",
            "src/key.pem",
            "alias",
            "linked",
            "second",
        ] {
            assert!(!out.join(skipped).exists(), "{skipped}");
        }
        fs::write(out.join("src/input"), "generated").unwrap();
        fs::write(out.join("result"), "artifact").unwrap();
        assert!(!root.join("result").exists());
        assert_eq!(
            fs::read_to_string(root.join("src/input")).unwrap(),
            "original"
        );

        assert_eq!(scan(root, Some(&mut 1)), Err("too-many-build-entries"));
        let large = tempfile::tempdir_in(&base).unwrap();
        let input = large.path().strip_prefix(&base).unwrap();
        File::create(input.join("large"))
            .unwrap()
            .set_len(MAX_FILE as u64 + 1)
            .unwrap();
        assert_eq!(copy_inputs(input, out), Err("build-input-too-large"));
    }
}
