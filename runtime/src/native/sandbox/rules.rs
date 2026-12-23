//! The generated rules for the files that the agent of one chat created.
use crate::native::{Result, live::*, protocol::Action};
use sha2::{Digest, Sha256};

/// Names one state of a file, for the tool that compares before it deletes.
pub fn version(content: &str) -> String {
    format!("{:x}", Sha256::digest(content))
}

/// The files that the agent of one chat created and can take back.
#[derive(Debug)]
pub struct OwnFiles(agents_OwnFiles);

impl Default for OwnFiles {
    fn default() -> Self {
        let empty = Map_::default();
        Self(agents_OwnFiles_New(&empty, &empty, &V2_World(), &V2_None()))
    }
}

impl OwnFiles {
    /// Follow one change that the tool reported as done.
    pub fn record(&mut self, action: &Action) -> Result<()> {
        let (op, fields) = match action {
            Action::WriteFile { path, content } => (
                "wrote",
                args(&[("path", text(path)), ("content", text(content))]),
            ),
            Action::EditFile {
                path,
                before,
                after,
            } => (
                "edited",
                args(&[
                    ("path", text(path)),
                    ("before", text(before)),
                    ("after", text(after)),
                ]),
            ),
            Action::DeleteFile { path } => ("deleted", args(&[("path", text(path))])),
            _ => return Ok(()),
        };
        let (op, facts, world, handle) = (key(op), Map_::default(), V2_World(), V2_None());
        let call = agents_OwnFiles_Call(
            &self.0,
            &op,
            &facts,
            &fields,
            &Map_::default(),
            &Val::default(),
            &world,
            &handle,
        );
        if &*call.outcome != b"moved" {
            return Err(reason(&call.refusal));
        }
        let checked = agents_OwnFiles_Check(
            &call.next,
            &facts,
            true,
            &op,
            &fields,
            &call.after,
            &world,
            &handle,
        );
        if !checked.violations.is_empty() || !checked.unknown.is_empty() || !checked.open.is_empty()
        {
            return Err("invalid-own-files".into());
        }
        self.0 = call.next;
        Ok(())
    }

    /// The text that the file must still have. None for any other file.
    pub fn written(&self, path: &str) -> Result<Option<String>> {
        let call = agents_OwnFiles_Call(
            &self.0,
            &key("written"),
            &Map_::default(),
            &args(&[("path", text(path))]),
            &Map_::default(),
            &Val::default(),
            &V2_World(),
            &V2_None(),
        );
        if &*call.refusal == b"not-created" {
            return Ok(None);
        }
        let known = call.after.get(b"returns".as_slice());
        decode(known.ok_or("missing-own-file")?).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_own_file_keeps_the_version_of_the_last_own_change() {
        let mut own = OwnFiles::default();
        let delete = |path: &str| Action::DeleteFile { path: path.into() };
        assert_eq!(own.written("new.toml").unwrap(), None);
        own.record(&Action::WriteFile {
            path: "new.toml".into(),
            content: "Café\n".into(),
        })
        .unwrap();
        assert_eq!(own.written("./new.toml").unwrap().unwrap(), "Café\n");
        for path in ["new.toml", "README.md"] {
            own.record(&Action::EditFile {
                path: path.into(),
                before: "Café\n".into(),
                after: String::new(),
            })
            .unwrap();
        }
        assert_eq!(own.written("new.toml").unwrap().unwrap(), "");
        assert_eq!(own.written("README.md").unwrap(), None);
        assert_eq!(own.record(&delete("README.md")).unwrap_err(), "not-created");
        own.record(&delete("new.toml")).unwrap();
        assert_eq!(own.written("new.toml").unwrap(), None);
    }
}
