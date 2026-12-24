//! What Git can bring back after a delete. Only the parent asks Git, because
//! every tool finds its folder empty. Git opens no file of the project here:
//! the tool gives the sum of each file, and Git gives the content it holds.
use super::Item;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

/// Git without the settings of the person, the network and any helper program.
fn git(root: &Path) -> Command {
    let mut command = Command::new("/usr/bin/git");
    command
        .arg("-C")
        .arg(root)
        .args(["--literal-pathspecs", "--no-optional-locks"])
        .args(["-c", "core.fsmonitor=false"])
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap_or(root))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// The files whose exact content Git does not hold under their name. When Git
/// gives no clear answer, that is all of them.
pub(super) fn lost(root: &Path, path: &str, files: &[Item]) -> Vec<String> {
    let held = held(root, path, files).unwrap_or(vec![false; files.len()]);
    let files = files.iter().zip(held);
    files
        .filter(|(_, held)| !held)
        .map(|(file, _)| file.path.clone())
        .collect()
}

/// `git restore` takes a file from the index, so the index has to name it.
fn held(root: &Path, path: &str, files: &[Item]) -> Option<Vec<bool>> {
    if files.is_empty() {
        return Some(Vec::new());
    }
    let listed = git(root)
        .args(["ls-files", "--stage", "-z", "--", path])
        .output()
        .ok()
        .filter(|listed| listed.status.success())?;
    let listed = String::from_utf8(listed.stdout).ok()?;
    // Each row is `mode id stage<tab>path`. Any stage but 0 is an open conflict.
    let index: HashMap<&str, (&str, &str)> = listed
        .split('\0')
        .filter_map(|row| {
            let (head, path) = row.split_once('\t')?;
            let (mode, rest) = head.split_once(' ')?;
            let (id, stage) = rest.split_once(' ')?;
            (stage == "0").then_some((path, (mode, id)))
        })
        .collect();
    let mut child = git(root).args(["cat-file", "--batch"]).spawn().ok()?;
    let mut ask = child.stdin.take()?;
    let mut tell = BufReader::new(child.stdout.take()?);
    let held = files
        .iter()
        .map(|file| {
            let path = file.path.strip_prefix("./").unwrap_or(&file.path);
            match index.get(path) {
                Some((mode, id)) if (*mode == "120000") == file.link => {
                    writeln!(ask, "{id}").ok()?;
                    content(&mut tell).map(|sum| sum.as_ref() == Some(&file.sum))
                }
                _ => Some(false),
            }
        })
        .collect();
    drop(ask);
    let _ = child.kill();
    let _ = child.wait();
    held
}

/// The sum of the next object, or no sum for one that Git has lost itself.
fn content(tell: &mut impl BufRead) -> Option<Option<String>> {
    let mut head = String::new();
    tell.read_line(&mut head).ok()?;
    let words: Vec<_> = head.split_ascii_whitespace().collect();
    let size: u64 = match words[..] {
        [_, "missing"] => return Some(None),
        [_, "blob", size] => size.parse().ok()?,
        _ => return None,
    };
    let mut hash = Sha256::new();
    let count = io::copy(&mut tell.by_ref().take(size), &mut hash).ok()?;
    let mut end = [0];
    tell.read_exact(&mut end).ok()?;
    (count == size && end == *b"\n").then(|| Some(format!("{:x}", hash.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn git_holds_only_the_exact_content() {
        let base = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let root = base.path().join("project");
        fs::create_dir_all(root.join("docs")).unwrap();
        let run = |words: &[&str]| {
            let done = git(&root).args(words).output().unwrap();
            assert!(done.status.success(), "{words:?}");
        };
        let write = |path: &str, text: &str| fs::write(root.join(path), text).unwrap();
        let item = |path: &str, text: &str| Item {
            path: path.into(),
            link: path.ends_with("link"),
            sum: format!("{:x}", Sha256::digest(text)),
        };
        run(&["init", "-q"]);
        for path in ["docs/a b.md", "docs/[a]*", "docs/changed", "docs/gone"] {
            write(path, "text\n");
        }
        symlink("a b.md", root.join("docs/link")).unwrap();
        run(&["add", "."]);
        write("docs/untracked", "text\n");
        write("docs/changed", "TEXT\n");
        let files = [
            item("docs/a b.md", "text\n"),
            item("./docs/[a]*", "text\n"),
            item("docs/changed", "TEXT\n"),
            item("docs/link", "a b.md"),
            item("docs/untracked", "text\n"),
        ];
        let expected = ["docs/changed", "docs/untracked"];
        assert_eq!(lost(&root, "docs", &files), expected);
        assert_eq!(lost(&root, "./docs", &files), expected);
        // A link is not a file with the same text.
        let link = [
            item("docs/a b.md", "text\n"),
            Item {
                link: false,
                ..item("docs/link", "a b.md")
            },
        ];
        assert_eq!(lost(&root, "docs", &link), ["docs/link"]);
        // The version that a person added last counts, not an older one.
        run(&["add", "docs/changed"]);
        assert_eq!(lost(&root, "docs", &files), ["docs/untracked"]);
        // An object that is gone brings nothing back.
        let objects = root.join(".git/objects");
        fs::rename(&objects, root.join(".git/away")).unwrap();
        fs::create_dir(&objects).unwrap();
        assert_eq!(lost(&root, "docs", &files).len(), files.len());

        // Without a repository of its own, a project gets no answer from above.
        run(&["init", "-q", base.path().to_str().unwrap()]);
        fs::remove_dir_all(root.join(".git")).unwrap();
        assert_eq!(lost(&root, "docs", &files).len(), files.len());
    }
}
