//! One typed workspace operation on stdin. The trusted parent starts this
//! binary inside work's networkless namespace with Git metadata hidden.
use agents_runtime::native::{
    protocol::{Action, Observation, READ_LINES, extent},
    sandbox::{LOOK, Look, rules},
};
use rustix::{
    fs::{self, AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, ResolveFlags},
    io::Errno,
};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
mod list;
mod outline;

type Result<T> = std::result::Result<T, &'static str>;
const MAX_FILE: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 16 * 1024;
const MAX_READ: usize = 32 * 1024;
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

/// Open a path of the project. No link and no other file system is followed.
fn reach(path: &Path, dir: bool) -> rustix::io::Result<File> {
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    if dir {
        flags |= OFlags::DIRECTORY;
    }
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV;
    fs::openat2(fs::CWD, path, flags, Mode::empty(), resolve).map(File::from)
}

fn open(path: &Path, dir: bool) -> Result<File> {
    if !allowed(path) {
        return Err("path-denied");
    }
    let file = reach(path, dir).map_err(|_| "not-accessible")?;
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

/// Whole lines below a first line that says which ones they are. Only a line
/// that is longer than one result is cut itself.
fn passage(content: &str, offset: i64, limit: i64) -> Result<String> {
    if offset < 0 || !(1..=READ_LINES).contains(&limit) {
        return Err("bad-range");
    }
    let (mut text, mut shown, mut split) = (String::new(), 0, false);
    for line in content.lines().skip(offset as usize).take(limit as usize) {
        split = shown == 0 && line.len() >= MAX_READ;
        if !split && text.len() + line.len() >= MAX_READ {
            break;
        }
        text.push('\n');
        text.push_str(&line[..line.floor_char_boundary(MAX_READ - 1)]);
        shown += 1;
        if split {
            break;
        }
    }
    let first = extent(offset, shown, content.lines().count(), split).map_err(|_| "bad-range")?;
    Ok(first + &text)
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

/// The folder that holds a path.
fn above(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// The folders of a path that do not exist yet, the outermost first.
fn missing(folder: &Path) -> Result<Vec<PathBuf>> {
    if !allowed(folder) {
        return Err("path-denied");
    }
    let mut folders = Vec::new();
    for folder in folder.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match reach(folder, true) {
            Ok(_) => break,
            Err(Errno::NOENT) => folders.push(folder.to_owned()),
            Err(_) => return Err("no-folder-can-be-made-there"),
        }
    }
    folders.reverse();
    Ok(folders)
}

/// Make the missing folders of a path. A failure leaves none of them.
fn make(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut made = Vec::new();
    for new in missing(folder)? {
        let step = (|| {
            let dir = open(above(&new), true)?;
            let name = new.file_name().ok_or("missing-folder-name")?;
            match fs::mkdirat(&dir, name, Mode::from_raw_mode(0o755)) {
                Ok(()) => made.push(new.clone()),
                // Someone else made it since.
                Err(Errno::EXIST) => {}
                Err(_) => return Err("cannot-make-folder"),
            }
            dir.sync_all().map_err(|_| "directory-sync-failed")
        })();
        if let Err(reason) = step {
            unmake(&made);
            return Err(reason);
        }
    }
    Ok(made)
}

/// Take back the folders that `make` made. One that is in use by now stays.
fn unmake(made: &[PathBuf]) {
    for folder in made.iter().rev() {
        if let (Ok(dir), Some(name)) = (open(above(folder), true), folder.file_name()) {
            let _ = fs::unlinkat(&dir, name, AtFlags::REMOVEDIR);
        }
    }
}

/// Save a new file and make the missing folders of its path.
fn create(path: &Path, content: &str) -> Result<String> {
    let made = make(above(path))?;
    let mut output = save(path, content, None).inspect_err(|_| unmake(&made))?;
    if !made.is_empty() {
        output.push_str(&format!(". New folders: {}", names(&made).join(", ")));
    }
    Ok(output)
}

fn names(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| p.display().to_string()).collect()
}

fn save(path: &Path, content: &str, replace: Option<u32>) -> Result<String> {
    if !allowed(path) || content.len() > MAX_FILE || content.contains('\0') {
        return Err("invalid-write");
    }
    let name = path.file_name().ok_or("missing-file-name")?;
    let dir = open(above(path), true)?;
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
        // In the words of a listing, whose row for this file is old now.
        let size = list::size(content.len() as u64);
        let lines = list::counted(content.lines().count(), "line", "lines");
        Ok(format!("Written. The file has {size}, {lines} now"))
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
    let dir = open(above(path), true)?;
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
        Action::ListFiles { path } => list::list(Path::new(&path), list::BUDGET)?,
        Action::Outline { path } => outline::outline(&path, &read(Path::new(&path))?.0)?,
        Action::ReadFile {
            path,
            offset,
            limit,
        } => passage(&read(Path::new(&path))?.0, offset, limit)?,
        Action::Search { path, query } => bounded(search(Path::new(&path), &query)?),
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
        Action::WriteFile { path, content } => create(Path::new(&path), &content)?,
        Action::CreateFolder { path } => {
            let made = make(Path::new(&path))?;
            if made.is_empty() {
                "The folder exists already. Nothing changed".into()
            } else {
                format!("Created. New folders: {}", names(&made).join(", "))
            }
        }
        // The parent answers a check itself and starts no tool for it.
        Action::RunCheck { .. } => return Err("no-checks"),
        Action::DeleteFile { path } => return delete(Path::new(&path), version.ok_or(CHANGED)?),
    };
    Ok(Observation { ok: true, output })
}

/// What a change would meet. A person reads it before the change starts.
fn look(action: Action) -> Result<Observation> {
    let folders = match action {
        Action::WriteFile { path, .. } => missing(above(Path::new(&path))),
        Action::CreateFolder { path } => missing(Path::new(&path)),
        _ => Err("nothing-to-look-at"),
    }?;
    let look = Look {
        folders: names(&folders),
    };
    let output = serde_json::to_string(&look).map_err(|_| "invalid-look")?;
    Ok(Observation { ok: true, output })
}

fn main() {
    // The version of a file to delete comes from the parent, never from a model.
    let word = std::env::args().nth(1);
    let result = serde_json::from_reader(std::io::stdin().lock().take(2 * 1024 * 1024))
        .map_err(|_| "invalid-action")
        .and_then(|action| match word.as_deref() {
            Some(LOOK) => look(action),
            version => execute(action, version),
        })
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
    fn a_read_takes_the_whole_file_and_says_where_a_cut_one_goes_on() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let file = root.join("text");
        let call = |range: &str| {
            let path = file.display();
            let action = format!(r#"{{"read_file":{{"path":"{path}"{range}}}}}"#);
            execute(serde_json::from_str(&action).unwrap(), None).unwrap()
        };
        let read = |range: &str| {
            let result = call(range);
            assert!(result.ok);
            result.output
        };
        fs::write(&file, "one\ntwo\n\nfour").unwrap();
        for range in ["", r#","offset":null,"limit":null"#] {
            assert_eq!(read(range), "[lines 1 to 4 of 4]\none\ntwo\n\nfour");
        }
        // A call from before this rule names both numbers.
        assert_eq!(
            read(r#","offset":1,"limit":2"#),
            "[lines 2 to 3 of 4. The rest starts at offset 3]\ntwo\n"
        );
        assert_eq!(
            read(r#","offset":9,"limit":1000"#),
            "[no line after offset 9. Lines in the file: 4]"
        );
        fs::write(&file, "").unwrap();
        assert_eq!(read(""), "[the file is empty]");

        // 126 lines of 100 bytes and one break fit. 900 do not.
        let line = "é".repeat(50);
        let lines = |n| vec![line.as_str(); n].join("\n");
        fs::write(&file, lines(126)).unwrap();
        assert_eq!(read(""), format!("[lines 1 to 126 of 126]\n{}", lines(126)));
        fs::write(&file, lines(900)).unwrap();
        let first = "[lines 1 to 324 of 900. The rest starts at offset 324]";
        assert_eq!(read(""), format!("{first}\n{}", lines(324)));
        let last = "[lines 649 to 900 of 900]";
        let rest = read(r#","offset":648"#);
        assert_eq!(rest, format!("{last}\n{}", lines(252)));

        // One line that is longer than a result. The next one still has an offset.
        fs::write(&file, format!("{}\nlast", "é".repeat(MAX_READ))).unwrap();
        let output = read("");
        let (first, text) = output.split_once('\n').unwrap();
        assert_eq!(
            first,
            "[lines 1 to 1 of 2. Line 1 is cut. The rest starts at offset 1]"
        );
        assert_eq!(text.len(), MAX_READ - 2);
        assert_eq!(read(r#","offset":1"#), "[lines 2 to 2 of 2]\nlast");
    }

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
        let before = files(root);
        for other in ["alias", ".git/config", ".git", "missing", "two"] {
            assert!(delete(&root.join(other), &known).is_err(), "{other}");
        }
        assert!(delete(Path::new("/etc/hosts"), &known).is_err());
        fs::write(&file, "from the user").unwrap();
        assert_eq!(delete(&file, &known).unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(&file).unwrap(), "from the user");
        assert_eq!(files(root), before);
        fs::write(&file, "from the agent").unwrap();
        assert!(delete(&file, &known).unwrap().ok);
        assert_eq!(files(root), [".git", "alias", "one", "two"]);
        assert!(root.join(".git/config").exists());
    }

    #[test]
    fn a_new_file_brings_the_missing_folders_of_its_path() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let write = |path: &str| {
            let path = root.join(path).to_str().unwrap().to_owned();
            let content = "text\n".to_owned();
            Action::WriteFile { path, content }
        };
        let seen = |path: &str| -> Result<Vec<String>> {
            let output = look(write(path))?.output;
            Ok(serde_json::from_str::<Look>(&output).unwrap().folders)
        };
        let under = |path: &str| root.join(path).to_str().unwrap().to_owned();

        // A look changes nothing, and it names what the write then makes.
        let both = [under("a"), under("a/b")];
        assert_eq!(seen("a/b/new.txt").unwrap(), both);
        assert!(files(root).is_empty());
        let result = execute(write("a/b/new.txt"), None).unwrap();
        let ending = format!("1 line now. New folders: {}, {}", both[0], both[1]);
        assert!(result.output.ends_with(&ending), "{}", result.output);
        assert_eq!(
            fs::read_to_string(root.join("a/b/new.txt")).unwrap(),
            "text\n"
        );
        assert!(seen("a/b/other.txt").unwrap().is_empty());
        let result = execute(write("a/b/other.txt"), None).unwrap();
        assert!(result.output.ends_with("1 line now"), "{}", result.output);

        // No folder below a file, through a link, in Git's own or outside.
        fs::write(root.join("file"), "").unwrap();
        symlink("a", root.join("link")).unwrap();
        symlink("nowhere", root.join("dangling")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        for path in [
            "file/c/new",
            "link/c/new",
            "dangling/c/new",
            ".git/c/new",
            "../c/new",
        ] {
            assert!(seen(path).is_err(), "{path}");
            assert!(execute(write(path), None).is_err(), "{path}");
        }
        assert!(!root.join("nowhere").exists());
        assert_eq!(files(&root.join("a")), ["b"]);
        assert!(files(&root.join(".git")).is_empty());

        // A write that fails leaves no folder. One that holds a file stays.
        let bad = Action::WriteFile {
            path: under("c/d/new"),
            content: "\0".into(),
        };
        assert!(execute(bad, None).is_err());
        assert!(!root.join("c").exists());
        let made = make(&root.join("c/d")).unwrap();
        fs::write(root.join("c/kept"), "").unwrap();
        unmake(&made);
        assert_eq!(files(&root.join("c")), ["kept"]);
    }

    #[test]
    fn a_new_folder_brings_those_above_it() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let under = |path: &str| root.join(path).to_str().unwrap().to_owned();
        let create = |path: &str| Action::CreateFolder { path: under(path) };
        let seen = |path: &str| -> Result<Vec<String>> {
            let output = look(create(path))?.output;
            Ok(serde_json::from_str::<Look>(&output).unwrap().folders)
        };
        let both = [under("a"), under("a/b")];
        assert_eq!(seen("a/b").unwrap(), both);
        assert!(files(root).is_empty());
        let result = execute(create("a/b"), None).unwrap();
        let text = format!("Created. New folders: {}, {}", both[0], both[1]);
        assert!(result.ok && result.output == text);
        // A folder that is there is fine, and nobody has to decide about it.
        assert!(seen("a/b").unwrap().is_empty());
        let result = execute(create("a/b"), None).unwrap();
        assert!(result.ok && result.output == "The folder exists already. Nothing changed");
        fs::write(root.join("file"), "").unwrap();
        symlink("a", root.join("link")).unwrap();
        for path in ["file", "file/c", "link", "link/c", ".git", ".git/c", "../c"] {
            assert!(seen(path).is_err(), "{path}");
            assert!(execute(create(path), None).is_err(), "{path}");
        }
        assert_eq!(files(root), ["a", "file", "link"]);
    }

    fn files(root: &Path) -> Vec<String> {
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
        let left = files(root);
        assert!(left.len() == 1 && left[0].starts_with(".deleted-by-agent-"));
        assert!(left[0].ends_with("-new.toml"));
        let result = settle(&dir, &file, &aside, &rules::version("from the agent"));
        assert_eq!(result.unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(&file).unwrap(), "from the user");
        assert_eq!(files(root), ["new.toml"]);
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
