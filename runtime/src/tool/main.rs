//! One typed workspace operation on stdin. The trusted parent starts this
//! binary inside work's networkless namespace with Git metadata hidden.
use agents_runtime::native::{
    paths::allowed,
    protocol::{Action, Observation, READ_LINES, extent},
    sandbox::{LOOK, Look},
};
use rustix::{
    fs::{self, AtFlags, Dir, FileType, Mode, OFlags, RenameFlags},
    io::Errno,
};
#[cfg(target_os = "linux")]
use rustix::fs::ResolveFlags;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
mod list;
mod outline;
mod remove;

type Result<T> = std::result::Result<T, &'static str>;
const MAX_FILE: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 16 * 1024;
const MAX_READ: usize = 32 * 1024;
/// How much of a line a search shows.
const MAX_LINE: usize = 1024;
const MAX_ENTRIES: usize = 4096;
// Why a file is closed. An answer to a search also names files under these words.
const LARGE: &str = "larger than 1 MiB";
const LINKED: &str = "with a second name, as a hard link";
const FOREIGN: &str = "not UTF-8 text";
const BINARY: &str = "not text, because it holds zero bytes";
const BUILT: &str = "builds and caches, but you can search each one by its path";
const MANY: &str = "a part of each folder with more than 4096 entries";

/// Open a path of the project. No link and no other file system is followed.
#[cfg(target_os = "linux")]
fn reach(path: &Path, dir: bool) -> rustix::io::Result<File> {
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    if dir {
        flags |= OFlags::DIRECTORY;
    }
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV;
    fs::openat2(fs::CWD, path, flags, Mode::empty(), resolve).map(File::from)
}

/// Without `openat2`, open without following a link and make sure that the
/// canonical path stays below the current folder.
#[cfg(not(target_os = "linux"))]
fn reach(path: &Path, dir: bool) -> rustix::io::Result<File> {
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
    if dir {
        flags |= OFlags::DIRECTORY;
    }
    let file = fs::openat(fs::CWD, path, flags, Mode::empty()).map(File::from)?;
    let cwd = std::env::current_dir()
        .and_then(|cwd| cwd.canonicalize())
        .map_err(|_| Errno::NOENT)?;
    let resolved = path.canonicalize().map_err(|_| Errno::NOENT)?;
    if !resolved.starts_with(&cwd) {
        return Err(Errno::EXDEV);
    }
    Ok(file)
}

fn open(path: &Path, dir: bool) -> Result<File> {
    if !allowed(path) {
        return Err("path-denied");
    }
    let file = reach(path, dir).map_err(|_| "not-accessible")?;
    if !dir {
        let meta = file.metadata().map_err(|_| "not-accessible")?;
        if !meta.is_file() {
            return Err("not-a-regular-file");
        }
        if meta.nlink() != 1 {
            return Err(LINKED);
        }
        if meta.len() > MAX_FILE as u64 {
            return Err(LARGE);
        }
    }
    Ok(file)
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
        .map_err(|_| FOREIGN)?;
    if content.len() > MAX_FILE {
        return Err(LARGE);
    }
    if content.contains('\0') {
        return Err(BINARY);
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

/// A name of its own for what has not finished.
fn hidden() -> Result<String> {
    let mut id = [0; 16];
    getrandom::getrandom(&mut id).map_err(|_| "no-stage")?;
    Ok(format!(".agent-{:032x}", u128::from_be_bytes(id)))
}

/// Whether a change gives such a name to what has not finished. This explains
/// a name and allows nothing: a person can have put something of theirs there.
fn unfinished(name: &str) -> bool {
    let id = |text: &str, length| {
        text.len() == length && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    match name.strip_prefix(".deleted-by-agent-") {
        Some(rest) => rest.split_once('-').is_some_and(|(first, _)| id(first, 8)),
        None => name
            .strip_prefix(".agent-")
            .is_some_and(|rest| id(rest, 32)),
    }
}

/// Make the missing folders of a path and fill the last one. They get their
/// names in one step. Until then all of it is below one hidden name, so a kill
/// leaves no folder that looks finished. A failure leaves nothing.
fn make<T>(folder: &Path, fill: impl FnOnce(&Path) -> Result<T>) -> Result<(Vec<PathBuf>, T)> {
    let folders = missing(folder)?;
    let Some((top, inner)) = folders.split_first() else {
        return Ok((folders, fill(folder)?));
    };
    let stage = top.with_file_name(hidden()?);
    let step = || -> Result<T> {
        let mut last = stage.clone();
        make_one(&last)?;
        for folder in inner {
            last.push(folder.file_name().ok_or("missing-folder-name")?);
            make_one(&last)?;
        }
        let filled = fill(&last)?;
        let dir = open(above(top), true)?;
        let name = top.file_name().ok_or("missing-folder-name")?;
        let stage = stage.file_name().ok_or("missing-folder-name")?;
        fs::renameat_with(&dir, stage, &dir, name, RenameFlags::NOREPLACE).map_err(|reason| {
            match reason {
                Errno::EXIST => {
                    "Not done: something else made the new folder meanwhile. Try again."
                }
                _ => "cannot-make-folder",
            }
        })?;
        dir.sync_all().map_err(|_| "directory-sync-failed")?;
        Ok(filled)
    };
    let filled = step().inspect_err(|_| remove::discard(&stage))?;
    Ok((folders, filled))
}

fn make_one(folder: &Path) -> Result<()> {
    let dir = open(above(folder), true)?;
    let name = folder.file_name().ok_or("missing-folder-name")?;
    fs::mkdirat(&dir, name, Mode::from_raw_mode(0o755)).map_err(|_| "cannot-make-folder")?;
    dir.sync_all().map_err(|_| "directory-sync-failed")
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
    let name = path.file_name().ok_or("missing-file-name")?;
    let (made, mut output) = make(above(path), |folder| {
        save(&folder.join(name), content, None)
    })?;
    if !made.is_empty() {
        output.push_str(&format!(". New folders: {}", names(&made).join(", ")));
    }
    Ok(output)
}

fn names(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| p.display().to_string()).collect()
}

/// Whether a file of the project can hold this text.
fn writable(path: &Path, content: &str) -> Result<()> {
    if !allowed(path) {
        return Err("path-denied");
    }
    if content.len() > MAX_FILE || content.contains('\0') {
        return Err("Not done: a file takes up to 1 MiB of text, without zero bytes.");
    }
    Ok(())
}

/// The text of a file after an edit, and the mode that it keeps. A read shows no
/// `\r` at the end of a line. So in a file where each line has one, this edits
/// what a read shows and puts them back.
fn edited(path: &Path, before: &str, after: &str) -> Result<(String, u32)> {
    let (mut original, mode) = read(path)?;
    let ends = original.matches("\r\n").count();
    let hidden = ends > 0 && ends == original.matches('\n').count() && !before.contains('\r');
    if hidden {
        original = original.replace("\r\n", "\n");
    }
    if before.is_empty() || before == after {
        return Err("Not done: before is empty, or it is the same as after.");
    }
    match original.matches(before).count() {
        0 if ends > 0 && !hidden => {
            return Err(
                "Not done: the file does not hold the text of before. Some of its lines end in a carriage return, which a read does not show. Take a part of one line.",
            );
        }
        0 => return Err("Not done: the file does not hold the text of before. Read it again."),
        1 => {}
        _ => {
            return Err(
                "Not done: the file holds the text of before more than once. Take more lines around it.",
            );
        }
    }
    let text = if hidden {
        let after = after.replace("\r\n", "\n");
        original.replacen(before, &after, 1).replace('\n', "\r\n")
    } else {
        original.replacen(before, after, 1)
    };
    writable(path, &text)?;
    Ok((text, mode))
}

fn save(path: &Path, content: &str, replace: Option<u32>) -> Result<String> {
    writable(path, content)?;
    let name = path.file_name().ok_or("missing-file-name")?;
    let dir = open(above(path), true)?;
    let stage = hidden()?;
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

/// What a folder holds, and whether it holds more than this reads.
fn entries(path: &Path) -> Result<(Vec<(PathBuf, bool)>, bool)> {
    let dir = Dir::new(open(path, true)?).map_err(|_| "cannot-list")?;
    let mut dir = dir.filter(|entry| {
        let name = entry.as_ref().map(|entry| entry.file_name().to_bytes());
        !matches!(name, Ok(b"." | b".."))
    });
    let mut items = Vec::new();
    for entry in dir.by_ref().take(MAX_ENTRIES) {
        let entry = entry.map_err(|_| "cannot-list")?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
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
    Ok((items, dir.next().is_some()))
}

/// `skip:N ` in front of a query asks for the matches after the first N.
fn skipped(raw: &str) -> (usize, &str) {
    raw.strip_prefix("skip:")
        .and_then(|rest| rest.split_once(' '))
        .and_then(|(count, query)| Some((count.parse().ok()?, query)))
        .unwrap_or((0, raw))
}

/// The matches of one search. All of them count, and the rows that fit into one
/// answer stay.
#[derive(Default)]
struct Matches {
    skip: usize,
    count: usize,
    rows: Vec<String>,
    size: usize,
}

impl Matches {
    fn add(&mut self, path: &Path, number: usize, line: &str, at: usize) {
        self.count += 1;
        if self.count > self.skip && self.size < MAX_OUTPUT {
            let row = format!("{}:{number}: {}", path.display(), around(line, at));
            self.size += row.len();
            self.rows.push(row);
        }
    }

    /// The first line says which matches follow, as the one of a read does.
    fn answer(mut self, notes: &str) -> String {
        let Self { skip, count, .. } = self;
        let mut room = MAX_OUTPUT.saturating_sub(notes.len() + 160);
        let fits = self.rows.iter().take_while(|row| {
            let fits = row.len() < room;
            room = room.saturating_sub(row.len() + 1);
            fits
        });
        let last = skip + fits.count().max(1).min(self.rows.len());
        self.rows.truncate(last - skip);
        let head = match (count, self.rows.is_empty()) {
            (0, _) => "no match".into(),
            (_, true) => format!("no match after skip:{skip}. Matches: {count}"),
            _ if last < count => format!(
                "matches {} to {last} of {count}. For the rest put skip:{last} and a space in front of the query",
                skip + 1
            ),
            _ => format!("matches {} to {last} of {count}", skip + 1),
        };
        self.rows.insert(0, format!("[{head}]"));
        if !notes.is_empty() {
            self.rows.insert(1, notes.into());
        }
        self.rows.join("\n")
    }
}

/// The three accepted search shapes: a plain substring, a case-insensitive
/// substring (`i:` prefix) and a filename glob plus a substring (`glob:` prefix).
enum Query {
    Plain(String),
    Fold(String),
    Glob { pattern: String, needle: String },
}

impl Query {
    fn parse(raw: &str) -> Result<Query> {
        if let Some(rest) = raw.strip_prefix("i:") {
            if rest.is_empty() {
                return Err("empty-query");
            }
            return Ok(Query::Fold(rest.to_lowercase()));
        }
        if let Some(rest) = raw.strip_prefix("glob:") {
            let (pattern, needle) = rest.split_once(' ').ok_or("empty-query")?;
            let needle = needle.trim();
            if pattern.is_empty() || needle.is_empty() {
                return Err("empty-query");
            }
            return Ok(Query::Glob {
                pattern: pattern.to_owned(),
                needle: needle.to_owned(),
            });
        }
        if raw.is_empty() {
            return Err("empty-query");
        }
        Ok(Query::Plain(raw.to_owned()))
    }

    /// Where a line matches. Small letters can have another length, so the place
    /// of a `Fold` is only near.
    fn find(&self, line: &str) -> Option<usize> {
        match self {
            Query::Fold(needle) => line.to_lowercase().find(needle.as_str()),
            Query::Plain(needle) | Query::Glob { needle, .. } => line.find(needle.as_str()),
        }
    }
}

/// Simple `*` (any run) and `?` (one byte) filename wildcard match.
fn glob_matches(pattern: &str, name: &str) -> bool {
    let pattern = pattern.as_bytes();
    let name = name.as_bytes();
    let (mut pi, mut ni) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ni < name.len() {
        if pi < pattern.len() && (pattern[pi] == b'?' || pattern[pi] == name[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < pattern.len() && pattern[pi] == b'*' {
            star = Some(pi);
            pi += 1;
            mark = ni;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == b'*' {
        pi += 1;
    }
    pi == pattern.len()
}

/// Streams one matching file line by line, adding hits to `found` and
/// charging consumed bytes to `bytes`. `Ok(())` means the file was searched
/// (or filtered out by a glob) regardless of how many lines matched.
fn search_file(path: &Path, query: &Query, bytes: &mut usize, found: &mut Matches) -> Result<()> {
    if let Query::Glob { pattern, .. } = query {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("bad-input")?;
        if !glob_matches(pattern, name) {
            return Ok(());
        }
    }
    search_lines(open(path, false)?, path, query, bytes, found)
}

/// The file can grow while this reads it, and one line can be all of it. So the
/// read has an end of its own.
fn search_lines(
    file: impl Read,
    path: &Path,
    query: &Query,
    bytes: &mut usize,
    found: &mut Matches,
) -> Result<()> {
    let mut reader = BufReader::new(file.take(MAX_FILE as u64 + 1));
    let first = reader.fill_buf().map_err(|_| "not-accessible")?;
    if first.contains(&0) {
        return Err(BINARY);
    }
    let mut line = String::new();
    let (mut number, mut read) = (0usize, 0);
    loop {
        line.clear();
        let consumed = reader.read_line(&mut line).map_err(|_| FOREIGN)?;
        if consumed == 0 {
            break;
        }
        *bytes += consumed;
        read += consumed;
        if read > MAX_FILE {
            return Err(LARGE);
        }
        number += 1;
        let text = line.strip_suffix('\n').unwrap_or(&line);
        let text = text.strip_suffix('\r').unwrap_or(text);
        if let Some(at) = query.find(text) {
            found.add(path, number, text, at);
        }
    }
    Ok(())
}

/// The part of a long line where it matches. A whole one would leave no room
/// for the other matches.
fn around(line: &str, at: usize) -> String {
    if line.len() <= MAX_LINE {
        return line.into();
    }
    let from = line.floor_char_boundary(at.saturating_sub(MAX_LINE / 4));
    let to = line.floor_char_boundary(from + MAX_LINE);
    let whole = list::size(line.len() as u64);
    format!("{} [cut from a line of {whole}]", &line[from..to])
}

/// Whether a file starts as text does. Nobody searches a picture.
fn starts_as_text(path: &Path) -> bool {
    let mut start = [0; 4096];
    reach(path, false).is_ok_and(|mut file| {
        file.read(&mut start)
            .is_ok_and(|count| !start[..count].contains(&0))
    })
}

fn search(root: &Path, query: &str) -> Result<String> {
    let (skip, query) = skipped(query);
    let query = Query::parse(query)?;
    let mut pending = vec![root.to_owned()];
    let mut left = BTreeMap::<_, Vec<_>>::new();
    let mut examined = 0;
    let mut bytes = 0;
    let mut stop = None;
    let mut found = Matches {
        skip,
        ..Matches::default()
    };
    while let Some(path) = pending.pop() {
        if examined >= MAX_ENTRIES || bytes >= 32 * MAX_FILE || pending.len() > MAX_ENTRIES {
            stop = Some(format!(
                "[stopped at a limit, not searched from {} on. Search smaller folders]",
                path.display()
            ));
            break;
        }
        examined += 1;
        if let Ok((items, more)) = entries(&path) {
            if more {
                left.entry(MANY).or_default().push(path);
            }
            for (p, dir) in items.into_iter().rev() {
                if dir
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(skipped_directory)
                {
                    left.entry(BUILT).or_default().push(p);
                    continue;
                }
                pending.push(p);
            }
            continue;
        }
        match search_file(&path, &query, &mut bytes, &mut found) {
            Ok(()) => {}
            Err(reason) if path == root => return Err(reason),
            Err(BINARY) => {}
            Err(LARGE) if !starts_as_text(&path) => {}
            Err(reason) => left.entry(reason).or_default().push(path),
        }
    }
    let notes: Vec<_> = stop.into_iter().chain(notes(&left)).collect();
    Ok(found.answer(&notes.join("\n")))
}

/// What a search left out, by the reason.
fn notes(left: &BTreeMap<&str, Vec<PathBuf>>) -> Vec<String> {
    let note = |(reason, paths): (&&str, &Vec<PathBuf>)| {
        let mut some = names(&paths[..paths.len().min(3)]).join(", ");
        if paths.len() > 3 {
            some.push_str(&format!(" and {} more", paths.len() - 3));
        }
        format!("[not searched, {reason}: {some}]")
    };
    left.iter().map(note).collect()
}

/// Folders of builds and of other version controls. A search stays out of them.
fn skipped_directory(name: &str) -> bool {
    matches!(
        name,
        "target"
            | "build"
            | "dist"
            | "node_modules"
            | ".cache"
            | ".task"
            | ".venv"
            | "__pycache__"
            | ".hg"
            | ".svn"
            | ".bzr"
            | ".jj"
    )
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
        Action::Search { path, query } => search(Path::new(&path), &query)?,
        Action::EditFile {
            path,
            before,
            after,
        } => {
            let path = Path::new(&path);
            let (text, mode) = edited(path, &before, &after)?;
            save(path, &text, Some(mode))?
        }
        Action::WriteFile { path, content } => create(Path::new(&path), &content)?,
        Action::CreateFolder { path } => {
            let (made, ()) = make(Path::new(&path), |_| Ok(()))?;
            if made.is_empty() {
                "The folder exists already. Nothing changed".into()
            } else {
                format!("Created. New folders: {}", names(&made).join(", "))
            }
        }
        // The parent answers a check itself and starts no tool for it.
        Action::RunCheck { .. } => return Err("no-checks"),
        Action::RunShell { .. } => return Err("no-shell"),
        Action::MoveFile { path, to } => remove::relocate(Path::new(&path), Path::new(&to))?,
        Action::DeleteFile { path } => {
            return remove::delete(Path::new(&path), false, version.ok_or(remove::CHANGED)?);
        }
        Action::DeleteFolder { path } => {
            return remove::delete(Path::new(&path), true, version.ok_or(remove::CHANGED)?);
        }
        // The parent runs sub-agents, and no tool can start one.
        Action::Delegate { .. } => return Err("no-sub-agents"),
    };
    Ok(Observation { ok: true, output })
}

/// What a change would meet. A person reads it before the change starts, and
/// nobody asks for one that cannot work.
fn look(action: Action) -> Result<Observation> {
    let (mut folders, mut found) = (Vec::new(), None);
    match action {
        Action::EditFile {
            path,
            before,
            after,
        } => drop(edited(Path::new(&path), &before, &after)?),
        Action::WriteFile { path, content } => {
            let path = Path::new(&path);
            writable(path, &content)?;
            folders = missing(above(path))?;
            if remove::free(path).is_err() {
                return Err(
                    "Not done: this path exists already, and write_file replaces nothing. Use edit_file, or another path.",
                );
            }
        }
        Action::CreateFolder { path } => folders = missing(Path::new(&path))?,
        Action::DeleteFile { path } => found = Some(remove::found(Path::new(&path), false)?),
        Action::DeleteFolder { path } => found = Some(remove::found(Path::new(&path), true)?),
        Action::MoveFile { path, to } => {
            let (path, to) = (Path::new(&path), Path::new(&to));
            found = Some(remove::movable(path, to)?);
            folders = missing(above(to))?;
        }
        _ => return Err("nothing-to-look-at"),
    }
    let look = Look {
        folders: names(&folders),
        found,
    };
    let output = serde_json::to_string(&look).map_err(|_| "invalid-look")?;
    Ok(Observation { ok: true, output })
}

fn main() {
    // What a delete compares comes from the parent, never from a model.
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
        let before = files(root);
        assert!(execute(bad, None).is_err());
        assert_eq!(files(root), before);
        let (made, ()) = make(&root.join("c/d"), |_| Ok(())).unwrap();
        fs::write(root.join("c/kept"), "").unwrap();
        unmake(&made);
        assert_eq!(files(&root.join("c")), ["kept"]);

        // Someone makes the folder meanwhile. Theirs stays, and nothing of ours.
        let before = files(root);
        let late = make(&root.join("e/f"), |folder| {
            fs::create_dir(root.join("e")).unwrap();
            save(&folder.join("new"), "text", None)
        });
        assert!(late.unwrap_err().ends_with("Try again."));
        assert!(files(&root.join("e")).is_empty());
        fs::remove_dir(root.join("e")).unwrap();
        assert_eq!(files(root), before);
    }

    #[test]
    fn a_look_refuses_a_change_that_cannot_work() {
        let (root, _keep) = workspace(&[("a.txt", "one two two\n"), ("b/c.txt", "")]);
        let path = |name: &str| root.join(name).to_str().unwrap().to_owned();
        let edit = |before: &str, after: &str| Action::EditFile {
            path: path("a.txt"),
            before: before.into(),
            after: after.into(),
        };
        let write = |name: &str, content: &str| Action::WriteFile {
            path: path(name),
            content: content.into(),
        };
        let large = "x".repeat(MAX_FILE);
        for (action, reason) in [
            (edit("three", "3"), "does not hold the text"),
            (edit("two", "2"), "more than once"),
            (edit("one", "one"), "the same as after"),
            (edit("one", &large), "up to 1 MiB"),
            (write("a.txt", "new"), "exists already"),
            (write("b", "new"), "exists already"),
            (write("new", "\0"), "without zero bytes"),
        ] {
            let answer = look(action).unwrap_err();
            assert!(answer.starts_with("Not done: "), "{answer}");
            assert!(answer.contains(reason), "{reason}: {answer}");
        }
        for action in [edit("one", "1"), write("new", "text"), write("d/new", "")] {
            assert!(look(action).unwrap().ok);
        }
        assert_eq!(files(&root), ["a.txt", "b"]);
        let same = fs::read_to_string(root.join("a.txt")).unwrap();
        assert_eq!(same, "one two two\n");
    }

    #[test]
    fn an_edit_takes_the_lines_of_a_read_and_keeps_their_ends() {
        let (root, _keep) = workspace(&[]);
        let path = root.join("a.txt");
        let edit = |text: &str, before: &str, after: &str| {
            fs::write(&path, text).unwrap();
            let action = Action::EditFile {
                path: path.to_str().unwrap().into(),
                before: before.into(),
                after: after.into(),
            };
            execute(action, None).map(|_| fs::read_to_string(&path).unwrap())
        };
        let text = "one\r\ntwo\r\nthree\r\n";
        for (before, after, result) in [
            ("one\ntwo", "1\n2\n2.5", "1\r\n2\r\n2.5\r\nthree\r\n"),
            ("two\n", "", "one\r\nthree\r\n"),
            ("\ntwo", ", two", "one, two\r\nthree\r\n"),
            ("two", "2\n2.5", "one\r\n2\r\n2.5\r\nthree\r\n"),
            ("one\ntwo", "1\r\n2", "1\r\n2\r\nthree\r\n"),
            ("one\r\ntwo", "1\r\n2", "1\r\n2\r\nthree\r\n"),
        ] {
            assert_eq!(edit(text, before, after).as_deref(), Ok(result), "{before}");
        }
        assert!(edit("a\r\nb\r\na\r\nb\r\n", "a\nb", "c").is_err());
        // Every other file keeps each byte that the edit does not name.
        let mixed = "one\r\ntwo\nthree\n";
        let kept = edit(mixed, "two\nthree", "2\n3");
        assert_eq!(kept.as_deref(), Ok("one\r\n2\n3\n"));
        let reason = edit(mixed, "one\ntwo", "1\n2").unwrap_err();
        assert!(reason.contains("carriage return"), "{reason}");
        assert_eq!(edit("one\ntwo\n", "one\ntwo", "1").as_deref(), Ok("1\n"));
    }

    /// The other name can lie outside the project. There the walls do not help: the file is
    /// in the project too.
    #[test]
    fn a_file_with_a_second_name_is_neither_read_nor_changed() {
        let (root, _keep) = workspace(&[("project/own", "text\n"), ("outside", "text\n")]);
        let outside = root.join("outside");
        fs::hard_link(&outside, root.join("project/linked")).unwrap();
        let tried = |name: &str| {
            let path = root.join("project").join(name).display().to_string();
            let edit = Action::EditFile {
                path: path.clone(),
                before: "text".into(),
                after: "changed".into(),
            };
            let read = Action::ReadFile {
                path,
                offset: 0,
                limit: 1,
            };
            [
                execute(read, None).map(|_| ()),
                look(edit.clone()).map(|_| ()),
                execute(edit, None).map(|_| ()),
            ]
        };
        assert_eq!(tried("own"), [Ok(()); 3]);
        assert_eq!(tried("linked"), [Err(LINKED); 3]);
        assert_eq!(fs::read_to_string(&outside).unwrap(), "text\n");
        assert_eq!(fs::metadata(&outside).unwrap().nlink(), 2);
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

    /// Whatever a change makes under its own name can stay there after a kill,
    /// and nobody knows then why it is there.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_change_gives_no_name_before_all_is_in_it() {
        use rustix::fs::inotify::{CreateFlags, ReadFlags, Reader, WatchFlags, add_watch, init};
        let (root, _keep) = workspace(&[]);
        let under = |path: &str| root.join(path).to_str().unwrap().to_owned();
        let watch = init(CreateFlags::NONBLOCK).unwrap();
        add_watch(&watch, &root, WatchFlags::CREATE | WatchFlags::MOVED_TO).unwrap();
        let write = |path: &str| Action::WriteFile {
            path: under(path),
            content: "text".into(),
        };
        for action in [
            write("file"),
            write("a/b/file"),
            Action::CreateFolder { path: under("c/d") },
            Action::MoveFile {
                path: under("a/b/file"),
                to: under("e/f/file"),
            },
        ] {
            assert!(execute(action, None).unwrap().ok);
        }
        let mut buffer = [std::mem::MaybeUninit::uninit(); 4096];
        let mut events = Reader::new(&watch, &mut buffer);
        let mut finished = Vec::new();
        while let Ok(event) = events.next() {
            let name = event.file_name().unwrap().to_str().unwrap();
            if event.events().contains(ReadFlags::CREATE) {
                assert!(name.starts_with(".agent-"), "{name}");
            } else {
                finished.push(name.to_owned());
            }
        }
        assert_eq!(finished, ["file", "a", "c", "e"]);
        assert_eq!(files(&root), ["a", "c", "e", "file"]);
        assert_eq!(files(&root.join("e/f")), ["file"]);
    }

    fn files(root: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn workspace(files: &[(&str, &str)]) -> (std::path::PathBuf, tempfile::TempDir) {
        let base = std::env::current_dir().unwrap();
        let dir = tempfile::tempdir_in(&base).unwrap();
        for (name, content) in files {
            let path = dir.path().join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, content).unwrap();
        }
        (dir.path().strip_prefix(&base).unwrap().to_owned(), dir)
    }

    #[test]
    fn search_skips_blacklisted_directories_and_binaries() {
        let (root, keep) = workspace(&[
            ("src/keep.txt", "needle here\n"),
            ("src/binary.bin", "needle\0junk\n"),
            ("src/plain.txt", "nothing\n"),
        ]);
        let skipped = [
            "target",
            "build",
            "dist",
            "node_modules",
            ".cache",
            ".task",
            ".venv",
            "__pycache__",
            ".hg",
            ".svn",
            ".bzr",
            ".jj",
        ];
        for dir in skipped {
            let path = keep.path().join(dir);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("needle.txt"), "needle here\n").unwrap();
        }
        let result = search(&root, "needle").unwrap();
        assert!(result.contains("src/keep.txt:1: needle here"), "{result}");
        for dir in skipped {
            assert!(!result.contains(&format!("{dir}/")), "{dir}: {result}");
        }
        assert!(result.contains(" and 9 more]"), "{result}");
        assert!(!result.contains("binary.bin"), "{result}");
        assert!(!result.contains("plain.txt"), "{result}");
    }

    #[test]
    fn a_search_names_what_it_leaves_out() {
        let (root, _keep) = workspace(&[
            ("src/a.txt", "needle\n"),
            ("src/linked.txt", "needle\n"),
            ("src/build/b.txt", "needle\n"),
            ("target/c.txt", "needle\n"),
            ("picture.png", "\0needle\n"),
        ]);
        fs::write(root.join("latin.txt"), b"needle\ncaf\xe9 needle\n").unwrap();
        fs::hard_link(root.join("src/linked.txt"), root.join("src/other.txt")).unwrap();
        let at = |name: &str| root.join(name).display().to_string();
        let both = |one: &str, two: &str| format!("{}, {}", at(one), at(two));
        let result = search(&root, "needle").unwrap();
        for note in [
            format!(
                "[not searched, builds and caches, but you can search each one by its path: {}]",
                both("target", "src/build")
            ),
            format!("[not searched, not UTF-8 text: {}]", at("latin.txt")),
            format!(
                "[not searched, with a second name, as a hard link: {}]",
                both("src/linked.txt", "src/other.txt")
            ),
        ] {
            assert!(result.contains(&note), "{note}\n{result}");
        }
        assert!(!result.contains("picture.png"), "{result}");
        let built = search(&root.join("target"), "needle").unwrap();
        assert!(built.contains(&format!("{}:1: needle", at("target/c.txt"))));
        assert!(!built.contains("not searched"), "{built}");
        // A pattern leaves files out by their names, and nobody has to hear that.
        let some = search(&root, "glob:a.* needle").unwrap();
        assert!(!some.contains("latin.txt"), "{some}");
        assert_eq!(
            search(&root.join("latin.txt"), "needle"),
            Err("not UTF-8 text")
        );
    }

    #[test]
    fn search_supports_case_insensitive_and_glob_queries() {
        let (root, _keep) = workspace(&[
            ("src/a.rs", "fn main() {}\n"),
            ("src/b.rs", "let Needle = 1;\n"),
            ("src/c.txt", "fn main() {}\n"),
        ]);

        let folded = search(&root, "i:needle").unwrap();
        assert!(folded.contains("src/b.rs:1: let Needle = 1;"), "{folded}");
        assert!(!folded.contains("a.rs"), "{folded}");

        let globbed = search(&root, "glob:*.rs fn main").unwrap();
        assert!(globbed.contains("src/a.rs:1: fn main() {}"), "{globbed}");
        assert!(!globbed.contains("c.txt"), "{globbed}");

        let globbed = search(&root, "glob:c.??? fn main").unwrap();
        assert!(globbed.contains("c.txt"), "{globbed}");
        assert!(!globbed.contains("a.rs"), "{globbed}");
    }

    #[test]
    fn search_plain_substring_keeps_line_numbers() {
        let (root, _keep) = workspace(&[("src/x.txt", "hello world\nsecond line\n")]);
        let result = search(&root, "world").unwrap();
        let row = format!("{}:1: hello world", root.join("src/x.txt").display());
        assert_eq!(result, format!("[matches 1 to 1 of 1]\n{row}"));

        assert_eq!(search(&root, "missing").unwrap(), "[no match]");
        assert_eq!(search(&root, ""), Err("empty-query"));
        assert_eq!(search(&root, "i:"), Err("empty-query"));
        assert_eq!(search(&root, "glob:*.rs"), Err("empty-query"));
    }

    #[test]
    fn a_huge_line_hides_no_other_match() {
        let (before, after) = ("x".repeat(MAX_FILE / 4), "é".repeat(MAX_FILE / 4));
        let huge = format!("{before}Needle{after}\nneedle here\n");
        let (root, _keep) = workspace(&[("a.json", &huge), ("b.txt", "a needle\n")]);
        let result = search(&root, "i:needle").unwrap();
        let mut rows: Vec<_> = result.lines().collect();
        let at = |name: &str| root.join(name).display().to_string();
        assert_eq!(rows.remove(0), "[matches 1 to 3 of 3]");
        assert_eq!(rows.len(), 3, "{result}");
        assert!(rows[0].starts_with(&format!("{}:1: ", at("a.json"))));
        assert!(rows[0].contains("xNeedleé") && rows[0].len() < 2 * MAX_LINE);
        assert!(rows[0].ends_with(" [cut from a line of 768.0 KiB]"));
        assert_eq!(rows[1], format!("{}:2: needle here", at("a.json")));
        assert_eq!(rows[2], format!("{}:1: a needle", at("b.txt")));
    }

    #[test]
    fn a_search_ends_in_a_file_that_grows_on() {
        let more = std::io::repeat(b'x').take(16 * MAX_FILE as u64);
        let file = "needle\n".as_bytes().chain(more);
        let query = Query::parse("needle").unwrap();
        let (mut bytes, mut found) = (0, Matches::default());
        let result = search_lines(file, Path::new("log"), &query, &mut bytes, &mut found);
        assert_eq!(result, Err(LARGE));
        assert_eq!(
            (bytes, found.rows),
            (MAX_FILE + 1, vec!["log:1: needle".to_owned()])
        );
    }

    #[test]
    fn a_full_search_says_how_to_get_the_rest() {
        let text = format!("needle {}\n", "x".repeat(90)).repeat(400);
        let (root, _keep) = workspace(&[("a.txt", &text), ("b.txt", "the last needle\n")]);
        let ask = |query: &str| {
            let path = root.to_str().unwrap().to_owned();
            let query = query.to_owned();
            execute(Action::Search { path, query }, None)
                .unwrap()
                .output
        };
        let (mut rows, mut query) = (Vec::new(), "needle".to_owned());
        loop {
            let output = ask(&query);
            assert!(output.len() <= MAX_OUTPUT, "{}", output.len());
            let (head, body) = output.split_once('\n').unwrap();
            let first = rows.len() + 1;
            rows.extend(body.lines().map(str::to_owned));
            let count = format!("matches {first} to {} of 401", rows.len());
            if rows.len() == 401 {
                assert_eq!(head, format!("[{count}]"));
                break;
            }
            let skip = format!("skip:{}", rows.len());
            let rest = format!("For the rest put {skip} and a space in front of the query");
            assert_eq!(head, format!("[{count}. {rest}]"));
            query = format!("{skip} needle");
        }
        for (n, row) in rows[..400].iter().enumerate() {
            assert!(row.contains(&format!("a.txt:{}: needle x", n + 1)), "{row}");
        }
        assert!(rows[400].ends_with("b.txt:1: the last needle"));
        assert!(ask("skip:400 i:NEEDLE").starts_with("[matches 401 to 401 of 401]\n"));
        assert_eq!(
            ask("skip:401 needle"),
            "[no match after skip:401. Matches: 401]"
        );
        // Without a number it is a text like any other.
        assert_eq!(ask("skip:all needle"), "[no match]");
    }

    #[test]
    fn a_search_says_that_a_huge_folder_was_not_searched_whole() {
        let (above, _keep) = workspace(&[]);
        let root = above.join("many");
        fs::create_dir(&root).unwrap();
        let row = || {
            let text = list::list(&above, list::BUDGET).unwrap();
            text.lines().last().unwrap().trim_start().to_owned()
        };
        for n in 0..4095 {
            fs::write(root.join(format!("{n:04}")), "").unwrap();
        }
        let note = "[not searched, a part of each folder with more than 4096 entries: ";
        let more = "The directory holds more";
        let whole = search(&root, "needle").unwrap();
        assert!(!whole.contains("searched"), "{whole}");
        let listed = list::list(&root, 0).unwrap();
        assert!(row().starts_with("4095 entries  "), "{}", row());
        // A name that nobody sees counts too.
        for name in [".env", "4095", "4096"] {
            fs::write(root.join(name), "").unwrap();
        }
        let part = search(&root, "needle").unwrap();
        assert!(part.contains(note), "{part}");
        assert!(!listed.contains(more));
        assert!(list::list(&root, 0).unwrap().contains(more));
        assert!(row().contains(" entries or more  "), "{}", row());
    }

    #[test]
    fn a_search_names_the_files_that_are_too_large_for_it() {
        let large = format!("needle\n{}\nneedle\n", "x".repeat(MAX_FILE));
        let binary = format!("\0{large}");
        let (root, _keep) = workspace(&[
            ("a.log", &large),
            ("picture.png", &binary),
            ("small.txt", "needle\n"),
        ]);
        let at = |name: &str| root.join(name).display().to_string();
        let found = format!("{}:1: needle", at("small.txt"));
        let answer = |names: &str| {
            let note = format!("[not searched, larger than 1 MiB: {names}]");
            format!("[matches 1 to 1 of 1]\n{note}\n{found}")
        };
        let result = search(&root, "needle").unwrap();
        assert_eq!(result, answer(&at("a.log")));
        for name in ["b.log", "c.log", "d.log", "e.log"] {
            fs::write(root.join(name), &large).unwrap();
        }
        let names = ["a.log", "b.log", "c.log"].map(at).join(", ");
        let result = search(&root, "needle").unwrap();
        assert_eq!(result, answer(&format!("{names} and 2 more")));
        let alone = search(&root.join("a.log"), "needle");
        assert_eq!(alone, Err("larger than 1 MiB"));
    }
}
