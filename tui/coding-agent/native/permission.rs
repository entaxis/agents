//! Each proposal travels on one chat's progress channel. Its reply
//! channel is consumed by one decision and never reused by the next tool.
use super::{Instant, Result, Update, mpsc};
use agents_runtime::native::{
    protocol::{Action, Task},
    sandbox::Approval,
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::{
    fmt::Write,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) const STATUS: &str = "Awaiting approval · ^Y allow once · ^X deny";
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
// A trailing newline gives a final empty line, distinct from no newline.
fn lines(text: &mut String, sign: char, value: &str) {
    for line in value.split('\n') {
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
            format!("edit_file {path:?} · replace one match")
        }
        Action::WriteFile { path, content } => {
            lines(&mut text, '+', content);
            format!("write_file {path:?} · create file")
        }
        Action::RunCheck { task } => {
            let detail = match task {
                Task::Check => "task check · runs project code",
                Task::Test => "task test · runs project code",
                Task::Build => "task build · runs project code in a disposable copy",
                Task::Validate => "spec check · validate the project",
            };
            format!("run_check {} · {detail}", task.name())
        }
        _ => return Err("unexpected-approval".into()),
    };
    Ok(format!(
        "{text}{label}\nCtrl+Y allow once · Ctrl+X deny · Esc cancel turn"
    ))
}

impl Approval for Prompt {
    fn confirm(&self, action: &Action) -> Result<bool> {
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let (reply, wait) = mpsc::channel();
        let update = Update::Approval {
            text: proposal(action)?,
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
        let text = proposal(&Action::EditFile {
            path: "a\u{202e}.txt".into(),
            before: "a\n".into(),
            after: "b\t \u{1b}".into(),
        })
        .unwrap();
        assert!(!text.contains(['\u{202e}', '\u{1b}']));
        assert!(text.contains("- \"a\"\n- \"\"\n+ \"b\\t \\u{1b}\""));
    }
}
