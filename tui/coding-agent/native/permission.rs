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
    Ok(format!("{text}{label}"))
}

/// One side of a proposal diff after the debug quotes are stripped.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct DiffLine {
    pub sign: char,
    pub text: String,
    /// Counts each side on its own from one.
    pub number: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ProposalFooter {
    pub path: Option<String>,
    /// The footer exactly as `proposal` wrote it, for the raw copy.
    pub raw: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ProposalParts {
    pub entries: Vec<DiffLine>,
    pub footer: Option<ProposalFooter>,
}

/// Unescape a `{:?}` quoted string such as `"b\\t \\u{1b}"`. Anything that
/// is not a single quoted string returns `None` and keeps its own text.
fn unquote(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            'x' => {
                let hi = chars.next()?.to_digit(16)?;
                let lo = chars.next()?.to_digit(16)?;
                out.push(char::from_u32((hi << 4) | lo)?);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let mut value = 0_u32;
                let mut closed = false;
                for ch in chars.by_ref() {
                    if ch == '}' {
                        closed = true;
                        break;
                    }
                    value = value.checked_mul(16)?.checked_add(ch.to_digit(16)?)?;
                }
                if !closed {
                    return None;
                }
                out.push(char::from_u32(value)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn decode_line(rest: &str) -> String {
    unquote(rest).unwrap_or_else(|| rest.to_owned())
}

fn parse_footer(line: &str) -> ProposalFooter {
    let rest = line
        .strip_prefix("edit_file ")
        .or_else(|| line.strip_prefix("write_file "))
        .or_else(|| line.strip_prefix("run_check "))
        .unwrap_or(line);
    let path = rest.split_whitespace().next().and_then(unquote);
    ProposalFooter {
        path,
        raw: line.to_owned(),
    }
}

/// Split the quoted preview that `proposal` wrote into decoded diff lines and
/// its footer. Unrecognised or already readable lines are kept as they are.
pub(super) fn parse_proposal(text: &str) -> ProposalParts {
    let mut entries = Vec::new();
    let mut removed = 0;
    let mut added = 0;
    let mut footer = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("- ") {
            removed += 1;
            entries.push(DiffLine {
                sign: '-',
                text: decode_line(rest),
                number: removed,
            });
        } else if let Some(rest) = line.strip_prefix("+ ") {
            added += 1;
            entries.push(DiffLine {
                sign: '+',
                text: decode_line(rest),
                number: added,
            });
        } else if line.starts_with("edit_file ")
            || line.starts_with("write_file ")
            || line.starts_with("run_check ")
        {
            footer = Some(parse_footer(line));
        }
    }
    ProposalParts { entries, footer }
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

    #[test]
    fn proposal_parser_decodes_lines_and_reads_the_footer_path() {
        let parts = parse_proposal(
            "- \"a\"\n- \"\"\n+ \"b\\t \\u{1b}\"\nedit_file \"a\\u{202e}.txt\" · replace one match",
        );
        assert_eq!(
            parts.entries,
            vec![
                DiffLine {
                    sign: '-',
                    text: "a".into(),
                    number: 1,
                },
                DiffLine {
                    sign: '-',
                    text: String::new(),
                    number: 2,
                },
                DiffLine {
                    sign: '+',
                    text: "b\t \u{1b}".into(),
                    number: 1,
                },
            ]
        );
        let footer = parts.footer.unwrap();
        assert_eq!(footer.path.as_deref(), Some("a\u{202e}.txt"));
        assert_eq!(footer.raw, "edit_file \"a\\u{202e}.txt\" · replace one match");
    }

    #[test]
    fn proposal_parser_keeps_plain_lines_human_readable() {
        let parts = parse_proposal("- old\n+ new");
        assert!(parts.footer.is_none());
        assert_eq!(
            parts
                .entries
                .iter()
                .map(|l| (l.sign, l.text.as_str(), l.number))
                .collect::<Vec<_>>(),
            vec![('-', "old", 1), ('+', "new", 1)]
        );
    }
}
