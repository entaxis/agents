//! Takes a file or a folder away, but only in the state that a person saw, or
//! gives it another path.
//! Nothing here follows a link: a link in a folder goes as the link it is.
use super::{
    MAX_FILE, Observation, Result, above, allowed, make, missing, names, open, reach, unmake,
};
use agents_runtime::native::sandbox::{Found, Item};
use rustix::{
    fs::{self, AtFlags, Dir, FileType, RenameFlags},
    io::Errno,
};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// A folder with more files and folders in it is work for a person.
const ENTRIES: usize = 1000;
const BYTES: u64 = 256 * 1024 * 1024;

pub(super) const CHANGED: &str =
    "Not done: it changed after the user saw it. Look at it again before you ask once more.";
const MANY: &str = "Not done: the folder holds more than 1000 files and folders, or more than 256 MiB. Ask the user to do it.";
const CLOSED: &str = "Not done: the folder holds something that is closed to you, such as a Git repository or a secret. Ask the user to do it.";
const TAKEN: &str = "Not done: something has the new path already, and nothing is overwritten. Choose another path.";
const KIND: &str = "Not done: only files, folders and links in a folder can go.";
const SHARED: &str =
    "Not done: a file has a second name elsewhere, as a hard link. Ask the user to do it.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Link,
    Folder,
}

/// One thing that goes. `path` starts at the place itself, which is empty.
struct Entry {
    path: PathBuf,
    kind: Kind,
    sum: String,
}

/// All that a file or a folder holds.
struct Survey {
    entries: Vec<Entry>,
    bytes: u64,
    lines: Option<usize>,
}

fn sum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Survey {
    fn of(place: &Path, folder: bool) -> Result<Self> {
        if !allowed(place) || place.file_name().is_none() {
            return Err("path-denied");
        }
        let mut survey = Self {
            entries: Vec::new(),
            bytes: 0,
            lines: None,
        };
        if folder {
            survey.folder(place)?;
        } else {
            survey.file(place, PathBuf::new(), true)?;
        }
        survey.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(survey)
    }

    fn folder(&mut self, place: &Path) -> Result<()> {
        let (mut pending, mut held) = (vec![PathBuf::new()], 0);
        while let Some(folder) = pending.pop() {
            // `join` with an empty path would end in a slash.
            let at = |path: &Path| {
                place
                    .components()
                    .chain(path.components())
                    .collect::<PathBuf>()
            };
            let dir = reach(&at(&folder), true).map_err(|reason| match reason {
                Errno::NOTDIR => "Not done: this is not a folder. delete_file takes a file.",
                _ => "not-accessible",
            })?;
            let open = dir
                .metadata()
                .is_ok_and(|meta| meta.mode() & 0o300 == 0o300);
            let names = Dir::read_from(&dir).map_err(|_| "cannot-list")?;
            for entry in names {
                let entry = entry.map_err(|_| "cannot-list")?;
                let name = entry.file_name().to_str().map_err(|_| KIND)?;
                if matches!(name, "." | "..") {
                    continue;
                }
                if !allowed(Path::new(name)) {
                    return Err(CLOSED);
                }
                if !open {
                    return Err("Not done: a folder in it is protected against changes.");
                }
                if held == ENTRIES {
                    return Err(MANY);
                }
                held += 1;
                let path = folder.join(name);
                let stat = fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)
                    .map_err(|_| "not-accessible")?;
                match FileType::from_raw_mode(stat.st_mode) {
                    FileType::Directory => pending.push(path),
                    FileType::RegularFile => self.file(&at(&path), path, false)?,
                    FileType::Symlink => {
                        let target =
                            fs::readlinkat(&dir, name, Vec::new()).map_err(|_| "not-accessible")?;
                        self.entries.push(Entry {
                            path,
                            kind: Kind::Link,
                            sum: sum(target.as_bytes()),
                        });
                    }
                    _ => return Err(KIND),
                }
            }
            self.entries.push(Entry {
                path: folder,
                kind: Kind::Folder,
                sum: String::new(),
            });
        }
        Ok(())
    }

    /// `alone`: a person reads the number of its lines.
    fn file(&mut self, place: &Path, path: PathBuf, alone: bool) -> Result<()> {
        let mut file = reach(place, false).map_err(|_| "not-accessible")?;
        let meta = file.metadata().map_err(|_| "file-metadata")?;
        if !meta.is_file() {
            return Err("Not done: this is not a file. delete_folder takes a folder.");
        }
        if meta.nlink() != 1 {
            return Err(SHARED);
        }
        let (mut hash, mut size, mut part) = (Sha256::new(), 0, vec![0; 64 * 1024]);
        let mut start = Vec::new();
        loop {
            let count = file.read(&mut part).map_err(|_| "not-accessible")?;
            if count == 0 {
                break;
            }
            hash.update(&part[..count]);
            size += count as u64;
            if alone && start.len() <= MAX_FILE {
                start.extend_from_slice(&part[..count]);
            }
            if self.bytes + size > BYTES {
                return Err(MANY);
            }
        }
        if alone && size <= MAX_FILE as u64 && !start.contains(&0) {
            self.lines = std::str::from_utf8(&start).ok().map(|t| t.lines().count());
        }
        self.bytes += size;
        self.entries.push(Entry {
            path,
            kind: Kind::File,
            sum: format!("{:x}", hash.finalize()),
        });
        Ok(())
    }

    /// Names this state. Each part ends where no path or sum can go on.
    fn version(&self) -> String {
        let mut hash = Sha256::new();
        for entry in &self.entries {
            hash.update([entry.kind as u8]);
            hash.update(entry.path.as_os_str().as_encoded_bytes());
            hash.update(b"\0");
            hash.update(entry.sum.as_bytes());
            hash.update(b"\0");
        }
        format!("{:x}", hash.finalize())
    }

    fn files(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.kind != Kind::Folder)
    }
}

/// What a person has to know before this goes.
pub(super) fn found(place: &Path, folder: bool) -> Result<Found> {
    let survey = Survey::of(place, folder)?;
    let files = survey.files().map(|entry| Item {
        path: place
            .components()
            .chain(entry.path.components())
            .collect::<PathBuf>()
            .display()
            .to_string(),
        link: entry.kind == Kind::Link,
        sum: entry.sum.clone(),
    });
    Ok(Found {
        folder,
        version: survey.version(),
        size: super::list::size(survey.bytes),
        lines: survey.lines,
        files: files.collect(),
        lost: Vec::new(),
    })
}

/// Delete what still has the version that the trusted parent named.
pub(super) fn delete(place: &Path, folder: bool, version: &str) -> Result<Observation> {
    if Survey::of(place, folder)?.version() != version {
        return Err(CHANGED);
    }
    let dir = open(above(place), true)?;
    let aside = set_aside(&dir, place)?;
    settle(&dir, place, folder, &aside, version)
}

/// What can move, when its new path is free. The limits of a delete hold too.
pub(super) fn movable(place: &Path, to: &Path) -> Result<Found> {
    if !allowed(place) || !allowed(to) || to.file_name().is_none() {
        return Err("path-denied");
    }
    let kind = reach(place, false).and_then(|file| Ok(fs::fstat(&file)?.st_mode));
    let kind = FileType::from_raw_mode(kind.map_err(|_| "not-accessible")?);
    missing(above(to))?;
    free(to)?;
    found(place, kind == FileType::Directory)
}

/// Whether nothing has this path yet.
pub(super) fn free(path: &Path) -> Result<()> {
    match reach(path, false) {
        Err(Errno::NOENT) => Ok(()),
        _ => Err(TAKEN),
    }
}

/// Give a file or a folder its new path. A failure leaves everything in place.
pub(super) fn relocate(place: &Path, to: &Path) -> Result<String> {
    movable(place, to)?;
    // A kill after this leaves the new folders empty. To move into them before they
    // have their names could leave what the person has under a hidden one.
    let (made, ()) = make(above(to), |_| Ok(()))?;
    let step = || {
        let (old, new) = (open(above(place), true)?, open(above(to), true)?);
        let name = place.file_name().ok_or("missing-file-name")?;
        let other = to.file_name().ok_or("missing-file-name")?;
        fs::renameat_with(&old, name, &new, other, RenameFlags::NOREPLACE).map_err(|reason| {
            match reason {
                Errno::EXIST => TAKEN,
                _ => "cannot-move",
            }
        })?;
        old.sync_all().map_err(|_| "directory-sync-failed")?;
        new.sync_all().map_err(|_| "directory-sync-failed")
    };
    step().inspect_err(|_| unmake(&made))?;
    let mut output = format!("Moved to {}", to.display());
    if !made.is_empty() {
        output.push_str(&format!(". New folders: {}", names(&made).join(", ")));
    }
    Ok(output)
}

/// Whoever writes under the name from now on writes something else. After a crash the content is
/// still there, and the hidden name says whose it was.
fn set_aside(dir: &File, place: &Path) -> Result<PathBuf> {
    let name = place.file_name().ok_or("missing-file-name")?;
    let mut id = [0; 4];
    getrandom::getrandom(&mut id).map_err(|_| "no-stage")?;
    let mut aside = format!(".deleted-by-agent-{:08x}-", u32::from_be_bytes(id));
    aside.push_str(name.to_str().ok_or("path-denied")?);
    fs::renameat_with(dir, name, dir, &aside, RenameFlags::NOREPLACE)
        .map_err(|_| "cannot-delete")?;
    Ok(place.with_file_name(aside))
}

/// Delete what is aside in the named version. Put anything else back, but never over a new one.
fn settle(
    dir: &File,
    place: &Path,
    folder: bool,
    aside: &Path,
    version: &str,
) -> Result<Observation> {
    let known = Survey::of(aside, folder)
        .ok()
        .filter(|found| found.version() == version);
    let same = known.is_some();
    if let Some(found) = known {
        let gone = take(aside, &found.entries);
        if gone > 0 {
            dir.sync_all().map_err(|_| "directory-sync-failed")?;
            let left = found.entries.len() - gone;
            let output = if left == 0 {
                "deleted".into()
            } else {
                format!(
                    "Deleted, but {left} of {} files and folders in it could not go. They are in {} now. Tell the user about that name.",
                    found.entries.len(),
                    aside.display()
                )
            };
            return Ok(Observation { ok: true, output });
        }
    }
    let name = place.file_name().ok_or("missing-file-name")?;
    let hidden = aside.file_name().ok_or("missing-file-name")?;
    match fs::renameat_with(dir, hidden, dir, name, RenameFlags::NOREPLACE) {
        Ok(()) if same => Err("cannot-delete"),
        Ok(()) => Err(CHANGED),
        Err(reason) => Ok(Observation {
            ok: false,
            output: format!(
                "Not deleted, and it could not get its name back ({reason}). It is now in {}. Nothing was overwritten. Tell the user about both names.",
                aside.display()
            ),
        }),
    }
}

/// Take back a folder that this run of the tool made under a name of its own.
pub(super) fn discard(place: &Path) {
    if let Ok(survey) = Survey::of(place, true) {
        take(place, &survey.entries);
    }
}

/// Remove these entries and no other, each folder after what it holds. What
/// someone adds meanwhile stays, and its folder with it. Returns how many went.
fn take(place: &Path, entries: &[Entry]) -> usize {
    let mut gone = 0;
    // A path sorts before everything below it.
    for entry in entries.iter().rev() {
        let path: PathBuf = place.components().chain(entry.path.components()).collect();
        let flags = match entry.kind {
            Kind::Folder => AtFlags::REMOVEDIR,
            _ => AtFlags::empty(),
        };
        let (Ok(dir), Some(name)) = (reach(above(&path), true), path.file_name()) else {
            break;
        };
        if fs::unlinkat(&dir, name, flags).is_err() {
            break;
        }
        gone += 1;
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, execute, look};
    use agents_runtime::native::sandbox::Look;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    fn names(root: &Path) -> Vec<String> {
        let entries = fs::read_dir(root).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    type Change = fn(&Path);

    /// A folder below the current one, which is the project of these tests.
    fn project() -> (tempfile::TempDir, PathBuf) {
        let base = std::env::current_dir().unwrap();
        let project = tempfile::tempdir_in(&base).unwrap();
        let root = project.path().strip_prefix(&base).unwrap().to_owned();
        (project, root)
    }

    fn action(place: &Path, folder: bool) -> Action {
        let path = place.to_str().unwrap().to_owned();
        if folder {
            Action::DeleteFolder { path }
        } else {
            Action::DeleteFile { path }
        }
    }

    fn seen(place: &Path, folder: bool) -> Result<Found> {
        let output = look(action(place, folder))?.output;
        let look: Look = serde_json::from_str(&output).unwrap();
        Ok(look.found.unwrap())
    }

    fn goes(place: &Path, folder: bool, version: &str) -> Result<Observation> {
        execute(action(place, folder), Some(version))
    }

    #[test]
    fn a_file_goes_only_in_the_state_that_a_person_saw() {
        let (_project, root) = project();
        let file = root.join("notes.txt");
        fs::write(&file, "one\ntwo").unwrap();
        let found = seen(&file, false).unwrap();
        assert_eq!((found.lines, found.size.as_str()), (Some(2), "7 B"));
        assert_eq!(found.files.len(), 1);
        assert_eq!(found.files[0].path, file.to_str().unwrap());
        assert_eq!(found.files[0].sum, sum(b"one\ntwo"));
        // A look changes nothing, and no delete runs without its version.
        assert_eq!(execute(action(&file, false), None).unwrap_err(), CHANGED);
        fs::write(&file, "changed since").unwrap();
        assert_eq!(goes(&file, false, &found.version).unwrap_err(), CHANGED);
        assert_eq!(fs::read_to_string(&file).unwrap(), "changed since");
        assert_eq!(names(&root), ["notes.txt"]);
        let found = seen(&file, false).unwrap();
        assert!(goes(&file, false, &found.version).unwrap().ok);
        assert!(names(&root).is_empty());
        // A binary and a large file have no lines, and they go too.
        for content in [vec![0, 159, 146, 150], vec![b'a'; MAX_FILE + 1]] {
            fs::write(&file, content).unwrap();
            let found = seen(&file, false).unwrap();
            assert_eq!(found.lines, None);
            assert!(goes(&file, false, &found.version).unwrap().ok);
        }
    }

    #[test]
    fn what_is_closed_is_refused_before_a_person_is_asked() {
        let (project, root) = project();
        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        fs::write(outside.path().join("kept"), "kept").unwrap();
        fs::create_dir_all(root.join(".git/hooks")).unwrap();
        fs::create_dir_all(root.join("nested/.git")).unwrap();
        fs::create_dir_all(root.join("private/deep")).unwrap();
        fs::write(root.join("private/deep/.env"), "x").unwrap();
        fs::write(root.join("one"), "x").unwrap();
        fs::hard_link(root.join("one"), root.join("two")).unwrap();
        fs::create_dir(root.join("shared")).unwrap();
        fs::hard_link(root.join("one"), root.join("shared/three")).unwrap();
        symlink("one", root.join("link")).unwrap();
        symlink(outside.path(), root.join("away")).unwrap();
        fs::create_dir(root.join("locked")).unwrap();
        fs::write(root.join("locked/file"), "x").unwrap();
        let mode =
            |mode| fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(mode));
        mode(0o500).unwrap();
        let before = names(&root);
        for (path, folder) in [
            (".git", true),
            (".git/hooks", true),
            ("nested", true),
            ("private", true),
            ("private/deep/.env", false),
            ("shared", true),
            ("two", false),
            ("link", false),
            ("link", true),
            ("away", true),
            ("away/kept", false),
            ("locked", true),
            ("one", true),
            ("shared", false),
            ("missing", false),
            ("missing", true),
            ("..", true),
            ("../other", false),
        ] {
            assert!(seen(&root.join(path), folder).is_err(), "{path}");
            assert!(goes(&root.join(path), folder, "").is_err(), "{path}");
        }
        for path in ["/etc/hosts", ".", "./."] {
            assert!(
                seen(Path::new(path), path != "/etc/hosts").is_err(),
                "{path}"
            );
        }
        assert_eq!(names(&root), before);
        assert!(outside.path().join("kept").exists());
        mode(0o700).unwrap();
        drop(project);
    }

    #[test]
    fn a_folder_goes_with_all_that_a_person_saw() {
        let (_project, root) = project();
        let folder = root.join("docs");
        let outside = root.join("outside");
        fs::create_dir_all(folder.join("guide/empty")).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("kept"), "kept").unwrap();
        fs::write(folder.join("a b.md"), "text").unwrap();
        fs::write(folder.join("guide/c.md"), "more").unwrap();
        symlink("../outside", folder.join("link")).unwrap();
        symlink("nowhere", folder.join("guide/dangling")).unwrap();
        let found = seen(&folder, true).unwrap();
        let paths: Vec<_> = found
            .files
            .iter()
            .map(|f| (f.path.clone(), f.link))
            .collect();
        let at = |path: &str| folder.join(path).to_str().unwrap().to_owned();
        assert_eq!(
            paths,
            [
                (at("a b.md"), false),
                (at("guide/c.md"), false),
                (at("guide/dangling"), true),
                (at("link"), true)
            ]
        );
        assert_eq!((found.size.as_str(), found.lines), ("8 B", None));

        // Any difference keeps the whole folder.
        let changes: [(&str, Change); 5] = [
            ("a new file", |f| fs::write(f.join("new"), "").unwrap()),
            ("another text", |f| {
                fs::write(f.join("a b.md"), "TEXT").unwrap()
            }),
            ("a new empty folder", |f| {
                fs::create_dir(f.join("more")).unwrap()
            }),
            ("a file less", |f| {
                fs::remove_file(f.join("guide/c.md")).unwrap()
            }),
            ("another link", |f| {
                fs::remove_file(f.join("link")).unwrap();
                symlink("../else", f.join("link")).unwrap();
            }),
        ];
        for (name, change) in changes {
            let version = seen(&folder, true).unwrap().version;
            change(&folder);
            let before = names(&folder);
            let result = goes(&folder, true, &version);
            assert_eq!(result.unwrap_err(), CHANGED, "{name}");
            assert_eq!(names(&folder), before, "{name}");
            assert_eq!(names(&root), ["docs", "outside"], "{name}");
        }
        let version = seen(&folder, true).unwrap().version;
        let result = goes(&folder, true, &version).unwrap();
        assert!(result.ok && result.output == "deleted");
        assert_eq!(names(&root), ["outside"]);
        assert_eq!(names(&outside), ["kept"]);
    }

    #[test]
    fn a_large_folder_is_left_to_a_person() {
        let (_project, root) = project();
        let folder = root.join("many");
        fs::create_dir(&folder).unwrap();
        for n in 0..ENTRIES {
            fs::write(folder.join(n.to_string()), "").unwrap();
        }
        assert_eq!(seen(&folder, true).unwrap().files.len(), ENTRIES);
        fs::create_dir(folder.join("one more")).unwrap();
        assert_eq!(seen(&folder, true).unwrap_err(), MANY);
        assert!(MANY.contains(&ENTRIES.to_string()));
        assert!(MANY.contains(&format!("{} MiB", BYTES >> 20)));
    }

    #[test]
    fn a_move_brings_the_folders_and_never_replaces_anything() {
        let (_project, root) = project();
        let step = |path: &str, to: &str| Action::MoveFile {
            path: root.join(path).to_str().unwrap().into(),
            to: root.join(to).to_str().unwrap().into(),
        };
        let seen = |path: &str, to: &str| -> Result<Look> {
            let output = look(step(path, to))?.output;
            Ok(serde_json::from_str(&output).unwrap())
        };
        let write = |path: &str| fs::write(root.join(path), path).unwrap();
        fs::create_dir_all(root.join("docs/deep")).unwrap();
        for path in ["a.md", "docs/b.md", "docs/deep/c.md", "taken"] {
            write(path);
        }
        symlink("nowhere", root.join("link")).unwrap();
        symlink("nowhere", root.join("docs/link")).unwrap();

        // A look names the new folders and changes nothing.
        let look = seen("a.md", "new/deep/a.md").unwrap();
        assert_eq!(look.folders.len(), 2);
        assert!(!look.found.unwrap().folder && !root.join("new").exists());
        let result = execute(step("a.md", "new/deep/a.md"), None).unwrap();
        assert!(result.ok && result.output.starts_with("Moved to "));
        assert!(result.output.contains(". New folders: "));
        assert_eq!(names(&root), ["docs", "link", "new", "taken"]);
        // A folder goes as it is, with the links in it.
        assert!(seen("docs", "guide").unwrap().found.unwrap().folder);
        assert!(execute(step("docs", "guide"), None).unwrap().ok);
        assert_eq!(names(&root.join("guide")), ["b.md", "deep", "link"]);
        let text = fs::read_to_string(root.join("guide/deep/c.md")).unwrap();
        assert_eq!(text, "docs/deep/c.md");

        for to in ["taken", "link", "new", "guide/b.md"] {
            assert_eq!(seen("new/deep/a.md", to).unwrap_err(), TAKEN, "{to}");
            let result = execute(step("new/deep/a.md", to), None);
            assert_eq!(result.unwrap_err(), TAKEN, "{to}");
        }
        fs::create_dir_all(root.join("nested/.git")).unwrap();
        for (path, to) in [
            ("missing", "other/one"),
            ("link", "other/one"),
            ("nested", "other/one"),
            ("nested/.git", "other/one"),
            ("taken", ".git/config"),
            ("taken", "../other"),
            ("taken", "taken/one"),
            ("taken", "link/one"),
            ("guide", "guide/other/one"),
        ] {
            assert!(execute(step(path, to), None).is_err(), "{path} {to}");
        }
        assert_eq!(names(&root), ["guide", "link", "nested", "new", "taken"]);
        assert_eq!(names(&root.join("guide")), ["b.md", "deep", "link"]);
    }

    // The tests below start where `delete` has compared the state already.
    #[test]
    fn what_changed_between_the_question_and_the_delete_keeps_its_name() {
        for folder in [false, true] {
            let (_project, root) = project();
            let (place, dir) = (root.join("new.toml"), open(&root, true).unwrap());
            let write = |text: &str| {
                if folder {
                    fs::create_dir_all(&place).unwrap();
                    fs::write(place.join("file"), text).unwrap();
                } else {
                    fs::write(&place, text).unwrap();
                }
            };
            write("from the agent");
            let version = seen(&place, folder).unwrap().version;
            write("from the user");
            let aside = set_aside(&dir, &place).unwrap();
            // What a crash leaves here.
            let left = names(&root);
            assert!(left.len() == 1 && left[0].starts_with(".deleted-by-agent-"));
            assert!(left[0].ends_with("-new.toml"));
            let result = settle(&dir, &place, folder, &aside, &version);
            assert_eq!(result.unwrap_err(), CHANGED);
            let file = if folder {
                place.join("file")
            } else {
                place.clone()
            };
            assert_eq!(fs::read_to_string(file).unwrap(), "from the user");
            assert_eq!(names(&root), ["new.toml"]);
        }
    }

    #[test]
    fn a_name_that_is_taken_again_loses_no_text() {
        let (_project, root) = project();
        let (file, dir) = (root.join("new.toml"), open(&root, true).unwrap());
        fs::write(&file, "from the agent").unwrap();
        let version = seen(&file, false).unwrap().version;
        for text in ["from the user", "from the agent"] {
            fs::write(&file, text).unwrap();
            let aside = set_aside(&dir, &file).unwrap();
            fs::write(&file, "a second file").unwrap();
            let result = settle(&dir, &file, false, &aside, &version).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), "a second file");
            // The text that a person saw goes, and any other stays under the name that the answer gives.
            assert_eq!(result.ok, text == "from the agent");
            assert_eq!(aside.exists(), !result.ok);
            if !result.ok {
                assert_eq!(fs::read_to_string(&aside).unwrap(), text);
                assert!(result.output.contains(aside.to_str().unwrap()));
            }
        }
    }

    /// The folder is either whole in its place or away from it, never a part.
    #[test]
    fn a_folder_that_fails_halfway_leaves_no_part_in_its_place() {
        let (_project, root) = project();
        let (place, dir) = (root.join("docs"), open(&root, true).unwrap());
        fs::create_dir_all(place.join("b")).unwrap();
        fs::write(place.join("a"), "a").unwrap();
        fs::write(place.join("b/c"), "c").unwrap();
        let version = seen(&place, true).unwrap().version;
        let mode = |path: &Path, mode| {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap()
        };
        // Protected before the first file goes: it gets its name back.
        let aside = set_aside(&dir, &place).unwrap();
        mode(&aside.join("b"), 0o500);
        let result = settle(&dir, &place, true, &aside, &version);
        assert_eq!(result.unwrap_err(), CHANGED);
        assert_eq!(names(&place), ["a", "b"]);
        assert_eq!(names(&place.join("b")), ["c"]);
        mode(&place.join("b"), 0o700);
        // A file that comes while the others go stays, and so do the folders above it.
        let entries = Survey::of(&place, true).unwrap().entries;
        fs::write(place.join("b/late"), "late").unwrap();
        assert_eq!(take(&place, &entries), 1);
        assert_eq!(names(&place), ["a", "b"]);
        assert_eq!(names(&place.join("b")), ["late"]);
    }
}
