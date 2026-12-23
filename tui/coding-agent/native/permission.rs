//! Each proposal travels on one chat's progress channel. Its reply
//! channel is consumed by one decision and never reused by the next tool.
use super::{Instant, Result, Update, mpsc};
use agents_runtime::native::{
    protocol::Action,
    sandbox::{Approval, Look},
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::{
    fmt::Write,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) const STATUS: &str = "Awaiting approval";
pub(super) const PHASE: &str = "Awaiting approval";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Allow,
    Deny,
}

pub(super) fn decision(key: KeyEvent) -> Option<Decision> {
    if key.kind != KeyEventKind::Press || key.modifiers != KeyModifiers::CONTROL {
        return None;
    }
    match key.code {
        KeyCode::Char('y') => Some(Decision::Allow),
        KeyCode::Char('x') => Some(Decision::Deny),
        _ => None,
    }
}

#[derive(Debug)]
pub(super) struct Prompt {
    pub tx: mpsc::SyncSender<(Instant, Update)>,
    pub stop: Arc<AtomicBool>,
    pub deadline: Instant,
}

// Quoting each line shows tabs, controls, empty lines and trailing spaces.
// The line break at the end is no line of its own. Words name it where it
// matters.
fn lines(text: &mut String, sign: char, value: &str) {
    if value.is_empty() {
        return;
    }
    for line in value.strip_suffix('\n').unwrap_or(value).split('\n') {
        writeln!(text, "{sign} {line:?}").unwrap();
    }
}

fn folders(text: &mut String, look: &Look) {
    for folder in &look.folders {
        writeln!(text, "new folder {folder:?}").unwrap();
    }
}

fn proposal(action: &Action, look: &Look) -> Result<String> {
    let mut text = String::new();
    let label = match action {
        Action::EditFile {
            path,
            before,
            after,
        } => {
            lines(&mut text, '-', before);
            lines(&mut text, '+', after);
            match (before.ends_with('\n'), after.ends_with('\n')) {
                (true, false) => text.push_str("removes the line break at the end\n"),
                (false, true) => text.push_str("adds a line break at the end\n"),
                _ => {}
            }
            format!("edit_file {path:?} · replace one match")
        }
        Action::WriteFile { path, content } => {
            lines(&mut text, '+', content);
            if content.is_empty() {
                text.push_str("an empty file\n");
            } else if !content.ends_with('\n') {
                text.push_str("no line break at the end of the file\n");
            }
            folders(&mut text, look);
            format!("write_file {path:?} · create file")
        }
        Action::CreateFolder { path } => {
            folders(&mut text, look);
            format!("create_folder {path:?} · create folder")
        }
        Action::DeleteFile { path } => {
            format!("delete_file {path:?} · delete the file created in this chat")
        }
        _ => return Err("unexpected-approval".into()),
    };
    Ok(format!("{text}{label}"))
}

impl Approval for Prompt {
    fn confirm(&self, action: &Action, look: &Look) -> Result<bool> {
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let (reply, wait) = mpsc::channel();
        let update = Update::Approval {
            text: proposal(action, look)?,
            reply,
        };
        self.tx
            .send((Instant::now(), update))
            .map_err(|_| "cancelled")?;
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        let response = wait.recv_timeout(remaining);
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        if Instant::now() >= self.deadline {
            return Err("approval-timeout".into());
        }
        match response {
            Ok(Decision::Allow) => Ok(true),
            Ok(Decision::Deny) => Ok(false),
            Err(_) => Err("cancelled".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dedicated_control_presses_decide() {
        let control = KeyModifiers::CONTROL;
        let allow = KeyEvent::new(KeyCode::Char('y'), control);
        assert_eq!(decision(allow), Some(Decision::Allow));
        assert_eq!(
            decision(KeyEvent::new(KeyCode::Char('x'), control)),
            Some(Decision::Deny)
        );
        assert_eq!(decision(KeyEvent::new(KeyCode::Enter, control)), None);
        assert_eq!(
            decision(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            decision(KeyEvent {
                kind: KeyEventKind::Repeat,
                ..allow
            }),
            None
        );
    }

    #[test]
    fn edit_preview_quotes_controls_and_shows_both_sides() {
        let edit = Action::EditFile {
            path: "a\u{202e}.txt".into(),
            before: "a\n".into(),
            after: "b\t \u{1b}".into(),
        };
        let text = proposal(&edit, &Look::default()).unwrap();
        assert!(!text.contains(['\u{202e}', '\u{1b}']));
        let change = "- \"a\"\n+ \"b\\t \\u{1b}\"\nremoves the line break at the end\n";
        assert!(text.starts_with(change), "{text}");
    }

    #[test]
    fn a_proposal_names_each_folder_that_a_new_file_brings() {
        let write = Action::WriteFile {
            path: "a/b\u{202e}/new.txt".into(),
            content: "one\n".into(),
        };
        let look = Look {
            folders: vec!["a".into(), "a/b\u{202e}".into()],
        };
        assert_eq!(
            proposal(&write, &look).unwrap(),
            "+ \"one\"\nnew folder \"a\"\nnew folder \"a/b\\u{202e}\"\nwrite_file \"a/b\\u{202e}/new.txt\" · create file"
        );
    }

    #[test]
    fn a_proposal_for_a_folder_names_it_and_those_above() {
        let create = Action::CreateFolder { path: "a/b".into() };
        let look = Look {
            folders: vec!["a".into(), "a/b".into()],
        };
        assert_eq!(
            proposal(&create, &look).unwrap(),
            "new folder \"a\"\nnew folder \"a/b\"\ncreate_folder \"a/b\" · create folder"
        );
    }

    #[test]
    fn a_proposal_names_the_line_break_at_the_end_in_words() {
        let write = |content: &str| {
            let (path, content) = ("a.txt".into(), content.into());
            proposal(&Action::WriteFile { path, content }, &Look::default()).unwrap()
        };
        let label = "write_file \"a.txt\" · create file";
        for (content, change) in [
            ("one\n\ntwo\n", "+ \"one\"\n+ \"\"\n+ \"two\"\n"),
            ("one\n\n", "+ \"one\"\n+ \"\"\n"),
            ("one", "+ \"one\"\nno line break at the end of the file\n"),
            ("\n", "+ \"\"\n"),
            ("", "an empty file\n"),
        ] {
            assert_eq!(write(content), format!("{change}{label}"));
        }
        let edit = |before: &str, after: &str| {
            let (path, before, after) = ("a.txt".into(), before.into(), after.into());
            let edit = Action::EditFile {
                path,
                before,
                after,
            };
            proposal(&edit, &Look::default()).unwrap()
        };
        let label = "edit_file \"a.txt\" · replace one match";
        for (before, after, change) in [
            ("a", "b", "- \"a\"\n+ \"b\"\n"),
            ("a\n", "b\n", "- \"a\"\n+ \"b\"\n"),
            ("a", "", "- \"a\"\n"),
            (
                "a",
                "a\n",
                "- \"a\"\n+ \"a\"\nadds a line break at the end\n",
            ),
        ] {
            assert_eq!(edit(before, after), format!("{change}{label}"));
        }
    }
}
