//! One typed workspace operation on stdin. The trusted parent starts this
//! binary inside work's networkless namespace with Git metadata hidden.
use agents_runtime::native::{
    protocol::{Action, Observation},
    sandbox::rules,
};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, ResolveFlags};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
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

fn open(path: &Path, dir: bool) -> Result<File> {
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
    let file = File::from(fd);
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

const CHANGED: &str =
    "Not deleted: the file changed after you last wrote it. Ask the user to delete it.";

/// Delete a file that still has the version that the trusted parent named.
fn delete(path: &Path, version: &str) -> Result<Observation> {
    let (content, _) = read(path)?;
    if rules::version(&content) != version {
        return Err(CHANGED);
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = open(parent, true)?;
    let aside = set_aside(&dir, path)?;
    settle(&dir, path, &aside, version)
}

/// Whoever writes under the name from now on writes another file. After a crash the text is still
/// there, and the hidden name says whose file it was.
fn set_aside(dir: &File, path: &Path) -> Result<PathBuf> {
    let name = path.file_name().ok_or("missing-file-name")?;
    let mut id = [0; 4];
    getrandom::getrandom(&mut id).map_err(|_| "no-stage")?;
    let mut aside = format!(".deleted-by-agent-{:08x}-", u32::from_be_bytes(id));
    aside.push_str(name.to_str().ok_or("path-denied")?);
    fs::renameat_with(dir, name, dir, &aside, RenameFlags::NOREPLACE)
        .map_err(|_| "cannot-delete")?;
    Ok(path.with_file_name(aside))
}

/// Delete the file aside in the named version. Put any other one back, but never over a file.
fn settle(dir: &File, path: &Path, aside: &Path, version: &str) -> Result<Observation> {
    let known = read(aside).is_ok_and(|(content, _)| rules::version(&content) == version);
    let name = path.file_name().ok_or("missing-file-name")?;
    let hidden = aside.file_name().ok_or("missing-file-name")?;
    if known && fs::unlinkat(dir, hidden, AtFlags::empty()).is_ok() {
        dir.sync_all().map_err(|_| "directory-sync-failed")?;
        return Ok(Observation {
            ok: true,
            output: "deleted".into(),
        });
    }
    match fs::renameat_with(dir, hidden, dir, name, RenameFlags::NOREPLACE) {
        Ok(()) if known => Err("cannot-delete"),
        Ok(()) => Err(CHANGED),
        Err(reason) => Ok(Observation {
            ok: false,
            output: format!(
                "Not deleted, and the file could not get its name back ({reason}). Its text is now in {}. Nothing was overwritten. Tell the user about both names.",
                aside.display()
            ),
        }),
    }
}

fn entries(path: &Path) -> Result<Vec<(PathBuf, bool)>> {
    let dir = Dir::new(open(path, true)?).map_err(|_| "cannot-list")?;
    let mut items = Vec::new();
    for entry in dir.take(MAX_ENTRIES + 1) {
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

fn execute(action: Action, version: Option<&str>) -> Result<Observation> {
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
        // The parent answers a check itself and starts no tool for it.
        Action::RunCheck { .. } => return Err("no-checks"),
        Action::DeleteFile { path } => return delete(Path::new(&path), version.ok_or(CHANGED)?),
    };
    Ok(Observation {
        ok: true,
        output: bounded(output),
    })
}

fn main() {
    // The version of a file to delete comes from the parent, never from a model.
    let version = std::env::args().nth(1);
    let result = serde_json::from_reader(std::io::stdin().lock().take(2 * 1024 * 1024))
        .map_err(|_| "invalid-action")
        .and_then(|action| execute(action, version.as_deref()))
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
    fn a_file_goes_only_in_the_version_that_the_agent_wrote() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let file = root.join("new.toml");
        fs::write(&file, "from the agent").unwrap();
        let known = rules::version("from the agent");
        symlink("new.toml", root.join("alias")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".git/config"), "from the agent").unwrap();
        fs::write(root.join("one"), "from the agent").unwrap();
        fs::hard_link(root.join("one"), root.join("two")).unwrap();
        let before = names(root);
        for other in ["alias", ".git/config", ".git", "missing", "two"] {
            assert!(delete(&root.join(other), &known).is_err(), "{other}");
        }
        assert!(delete(Path::new("/etc/hosts"), &known).is_err());
        fs::write(&file, "from the user").unwrap();
        assert_eq!(delete(&file, &known).unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(&file).unwrap(), "from the user");
        assert_eq!(names(root), before);
        fs::write(&file, "from the agent").unwrap();
        assert!(delete(&file, &known).unwrap().ok);
        assert_eq!(names(root), [".git", "alias", "one", "two"]);
        assert!(root.join(".git/config").exists());
    }

    fn names(root: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    // The two tests below start where `delete` has read the agent's text already.
    #[test]
    fn a_file_changed_between_the_question_and_the_delete_keeps_its_name() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let (file, dir) = (root.join("new.toml"), open(root, true).unwrap());
        fs::write(&file, "from the user").unwrap();
        let aside = set_aside(&dir, &file).unwrap();
        // What a crash leaves here.
        let left = names(root);
        assert!(left.len() == 1 && left[0].starts_with(".deleted-by-agent-"));
        assert!(left[0].ends_with("-new.toml"));
        let result = settle(&dir, &file, &aside, &rules::version("from the agent"));
        assert_eq!(result.unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(&file).unwrap(), "from the user");
        assert_eq!(names(root), ["new.toml"]);
    }

    #[test]
    fn a_name_that_is_taken_again_loses_no_text() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let (file, dir) = (root.join("new.toml"), open(root, true).unwrap());
        for text in ["from the user", "from the agent"] {
            fs::write(&file, text).unwrap();
            let aside = set_aside(&dir, &file).unwrap();
            fs::write(&file, "a second file").unwrap();
            let result = settle(&dir, &file, &aside, &rules::version("from the agent")).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), "a second file");
            // The agent's own text goes, and the user's stays under the name that the answer gives.
            assert_eq!(result.ok, text == "from the agent");
            assert_eq!(aside.exists(), !result.ok);
            if !result.ok {
                assert_eq!(fs::read_to_string(&aside).unwrap(), text);
                assert!(result.output.contains(aside.to_str().unwrap()));
            }
        }
    }
}
