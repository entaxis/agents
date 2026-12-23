//! Each proposal travels on one chat's progress channel. Its reply
//! channel is consumed by one decision and never reused by the next tool.
use super::{Instant, Result, Update, mpsc, visible};
use agents_runtime::native::{
    protocol::Action,
    sandbox::{Approval, Asker},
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

fn proposal(action: &Action) -> Result<String> {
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
            format!("write_file {path:?} · create file")
        }
        Action::DeleteFile { path } => {
            format!("delete_file {path:?} · delete the file created in this chat")
        }
        _ => return Err("unexpected-approval".into()),
    };
    Ok(format!("{text}{label}"))
}

impl Approval for Prompt {
    fn confirm(&self, action: &Action, asker: Option<&Asker>) -> Result<bool> {
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let (reply, wait) = mpsc::channel();
        let mut text = proposal(action)?;
        let mut deadline = self.deadline;
        if let Some(asker) = asker {
            let title = visible(&asker.title);
            text.push_str(&format!(" · asked by sub-agent {}, {title}", asker.number));
            deadline = deadline.min(asker.until);
        }
        let update = Update::Approval {
            text,
            asker: asker.map(|asker| asker.number),
            reply,
        };
        self.tx
            .send((Instant::now(), update))
            .map_err(|_| "cancelled")?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let response = wait.recv_timeout(remaining);
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        if Instant::now() >= deadline {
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
    fn a_question_names_the_sub_agent_and_ends_with_its_time() {
        let (tx, rx) = mpsc::sync_channel(2);
        let hour = Instant::now() + std::time::Duration::from_secs(3600);
        let prompt = Prompt {
            tx,
            stop: Arc::default(),
            deadline: hour,
        };
        let write = Action::WriteFile {
            path: "guide.md".into(),
            content: "text\n".into(),
        };
        let asker = |until| Asker {
            number: 2,
            title: "Guide".into(),
            until,
        };
        std::thread::scope(|scope| {
            let asked = scope.spawn(|| prompt.confirm(&write, Some(&asker(hour))));
            let (_, Update::Approval { text, asker, reply }) = rx.recv().unwrap() else {
                panic!("no question")
            };
            assert_eq!(asker, Some(2));
            let label = "write_file \"guide.md\" · create file · asked by sub-agent 2, Guide";
            assert_eq!(text.lines().last(), Some(label));
            reply.send(Decision::Allow).unwrap();
            assert_eq!(asked.join().unwrap(), Ok(true));
        });
        let late = prompt.confirm(&write, Some(&asker(Instant::now())));
        assert_eq!(late, Err("approval-timeout".into()));
    }

    #[test]
    fn edit_preview_quotes_controls_and_shows_both_sides() {
        let text = proposal(&Action::EditFile {
            path: "a\u{202e}.txt".into(),
            before: "a\n".into(),
            after: "b\t \u{1b}".into(),
        })
        .unwrap();
        assert!(!text.contains(['\u{202e}', '\u{1b}']));
        let change = "- \"a\"\n+ \"b\\t \\u{1b}\"\nremoves the line break at the end\n";
        assert!(text.starts_with(change), "{text}");
    }

    #[test]
    fn a_proposal_names_the_line_break_at_the_end_in_words() {
        let write = |content: &str| {
            let (path, content) = ("a.txt".into(), content.into());
            proposal(&Action::WriteFile { path, content }).unwrap()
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
            proposal(&Action::EditFile {
                path,
                before,
                after,
            })
            .unwrap()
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
