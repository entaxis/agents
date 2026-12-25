//! What a directory holds, with the size and the lines of each file. The path
//! ends a row, so a name with spaces stays whole.
use super::{MAX_FILE, MAX_OUTPUT, Result, entries, open, read, unfinished};
use rustix::fs::{self, AtFlags, FileType};
use std::path::Path;

/// Counting stops after this many bytes. An entry of a directory costs as much
/// as this much text.
pub(super) const BUDGET: usize = 32 * MAX_FILE;
const ENTRY: usize = 512;

pub(super) fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..0x10_0000 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.),
    }
}

pub(super) fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// A file that no read opens, such as a binary or a large one, has no lines.
pub(super) fn list(path: &Path, budget: usize) -> Result<String> {
    let (items, more) = entries(path)?;
    if items.is_empty() {
        return Ok("[0 entries]".into());
    }
    let here = open(path, true)?;
    let (mut left, mut all) = (budget, true);
    let mut spend = |cost: usize| {
        all &= cost <= left;
        left = if all { left - cost } else { 0 };
        all
    };
    let rows: Vec<_> = items
        .iter()
        .map(|(entry, dir)| {
            if *dir {
                let inside = spend(ENTRY)
                    .then(|| entries(entry).ok())
                    .flatten()
                    .filter(|(inside, _)| spend(inside.len() * ENTRY))
                    .map(|(inside, more)| {
                        let count = counted(inside.len(), "entry", "entries");
                        if more { count + " or more" } else { count }
                    });
                return [
                    String::new(),
                    inside.unwrap_or("-".into()),
                    format!("{}/", entry.display()),
                ];
            }
            let name = entry.file_name().unwrap_or_default();
            let bytes = fs::statat(&here, name, AtFlags::SYMLINK_NOFOLLOW)
                .ok()
                .filter(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile)
                .map(|stat| stat.st_size as u64);
            let lines = bytes
                .filter(|bytes| *bytes <= MAX_FILE as u64 && spend(*bytes as usize))
                .and_then(|_| read(entry).ok())
                .map(|(text, _)| counted(text.lines().count(), "line", "lines"));
            [
                bytes.map_or("-".into(), size),
                lines.unwrap_or("-".into()),
                entry.display().to_string(),
            ]
        })
        .collect();
    let widest = |n: usize| rows.iter().map(|row| row[n].len()).max().unwrap_or(0);
    let (first, second) = (widest(0), widest(1));
    let mut body: Vec<_> = rows
        .iter()
        .map(|[size, count, path]| format!("{size:>first$}  {count:>second$}  {path}"))
        .collect();
    let mut head = counted(items.len(), "entry", "entries");
    // Names count more than sizes when both do not fit.
    let room = MAX_OUTPUT - 256;
    if body.iter().map(|row| row.len() + 1).sum::<usize>() > room {
        body = rows.into_iter().map(|[_, _, path]| path).collect();
        head.push_str(". Too many to show sizes and lines");
    } else {
        head.push_str(": size, lines, path");
        if !all {
            head.push_str(". Counting lines stopped at a limit, so the rest shows sizes only");
        }
    }
    if more {
        head.push_str(". The directory holds more");
    }
    let mut names = items
        .iter()
        .filter_map(|(path, _)| path.file_name()?.to_str());
    if names.any(unfinished) {
        head.push_str(". A name .agent-… or .deleted-by-agent-… is from a change that has not finished. Tell the user about it");
    }
    let mut output = format!("[{head}]");
    let count = body.len();
    for (n, row) in body.into_iter().enumerate() {
        if output.len() + row.len() > room {
            output.push_str(&format!(
                "\n[the output is full: {} more entries]",
                count - n
            ));
            break;
        }
        output.push('\n');
        output.push_str(&row);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, execute};
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn a_listing_shows_sizes_lines_and_entries_until_the_budget_ends() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        assert_eq!(list(root, BUDGET).unwrap(), "[0 entries]");
        fs::write(root.join("a  name.txt"), "one\r\ntwo").unwrap();
        fs::write(root.join("big.txt"), "x\n".repeat(MAX_FILE / 2 + 1)).unwrap();
        fs::write(root.join("bin.dat"), [0, 159, 146, 150]).unwrap();
        fs::write(root.join("empty.txt"), "").unwrap();
        fs::write(root.join(".env"), "hidden").unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/one"), "1").unwrap();
        fs::write(root.join("sub/two"), "2").unwrap();
        // No row and no count follows a link.
        symlink("a  name.txt", root.join("alias")).unwrap();
        symlink("/etc", root.join("outside")).unwrap();
        symlink("/etc/hosts", root.join("sub/three")).unwrap();

        let shown = |budget| {
            let text = list(root, budget).unwrap();
            text.replace(&format!("{}/", root.display()), "")
        };
        let whole = [
            "[5 entries: size, lines, path]",
            "    8 B    2 lines  a  name.txt",
            "1.0 MiB          -  big.txt",
            "    4 B          -  bin.dat",
            "    0 B    0 lines  empty.txt",
            "         2 entries  sub/",
        ];
        assert_eq!(shown(BUDGET), whole.join("\n"));
        let cut = [
            "[5 entries: size, lines, path. Counting lines stopped at a limit, so the rest shows sizes only]",
            "    8 B  2 lines  a  name.txt",
            "1.0 MiB        -  big.txt",
            "    4 B        -  bin.dat",
            "    0 B        -  empty.txt",
            "               -  sub/",
        ];
        assert_eq!(shown(10), cut.join("\n"));
        assert!(list(&root.join("outside"), BUDGET).is_err());
        assert!(list(Path::new("/etc"), BUDGET).is_err());
    }

    #[test]
    fn a_listing_explains_what_an_unfinished_change_left() {
        let base = std::env::current_dir().unwrap();
        for (name, explained) in [
            (".agent-0123456789abcdef0123456789abcdef", true),
            (".deleted-by-agent-89abcdef-notes.txt", true),
            // Names that a person can have chosen.
            (".agent-notes", false),
            (".agent-0123456789ABCDEF0123456789ABCDEF", false),
            (".deleted-by-agent-notes-89abcdef", false),
            ("agent", false),
        ] {
            for folder in [false, true] {
                let workspace = tempfile::tempdir_in(&base).unwrap();
                let root = workspace.path().strip_prefix(&base).unwrap();
                if folder {
                    fs::create_dir(root.join(name)).unwrap();
                } else {
                    fs::write(root.join(name), "text").unwrap();
                }
                let text = list(root, BUDGET).unwrap();
                let head = text.lines().next().unwrap();
                assert_eq!(head.contains("has not finished"), explained, "{head}");
                assert!(text.lines().last().unwrap().contains(name), "{text}");
                assert!(root.join(name).exists());
            }
        }
    }

    #[test]
    fn a_change_names_the_size_and_lines_that_a_new_listing_shows() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        let path = root.join("a.txt").to_str().unwrap().to_owned();
        let create = Action::WriteFile {
            path: path.clone(),
            content: "one\n".into(),
        };
        let edit = Action::EditFile {
            path,
            before: "one".into(),
            after: "one\ntwo".into(),
        };
        for (action, said, row) in [
            (create, "4 B, 1 line now", "\n4 B  1 line  "),
            (edit, "8 B, 2 lines now", "\n8 B  2 lines  "),
        ] {
            let result = execute(action, None).unwrap();
            assert_eq!(result.output, format!("Written. The file has {said}"));
            assert!(list(root, BUDGET).unwrap().contains(row));
        }
    }

    #[test]
    fn many_entries_keep_their_names_and_lose_their_sizes() {
        let base = std::env::current_dir().unwrap();
        let workspace = tempfile::tempdir_in(&base).unwrap();
        let root = workspace.path().strip_prefix(&base).unwrap();
        for n in 0..400 {
            fs::write(root.join(format!("{n:03}-a-longer-name")), "x").unwrap();
        }
        let text = list(root, BUDGET).unwrap();
        let first = "[400 entries. Too many to show sizes and lines]";
        assert_eq!(text.lines().next(), Some(first));
        assert_eq!(text.lines().count(), 401);
        for n in 400..900 {
            fs::write(root.join(format!("{n:03}-a-longer-name")), "x").unwrap();
        }
        let text = list(root, BUDGET).unwrap();
        assert!(text.len() <= MAX_OUTPUT);
        let last = text.lines().last().unwrap();
        let rows = text.lines().count() - 2;
        assert_eq!(
            last,
            format!("[the output is full: {} more entries]", 900 - rows)
        );
    }
}
