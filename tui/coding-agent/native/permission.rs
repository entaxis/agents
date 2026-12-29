//! Each proposal travels on one chat's progress channel. Its reply
//! channel is consumed by one decision and never reused by the next tool.
use super::{Instant, Result, Update, mpsc, visible};
use agents_runtime::native::{
    policy,
    protocol::{Action, going},
    sandbox::{Approval, Asker, Look},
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

fn folders(text: &mut String, look: &Look) -> Result<()> {
    for folder in &look.folders {
        let quoted = format!("{folder:?}");
        writeln!(text, "{}", policy::proposal_folder_line(&quoted)?).unwrap();
    }
    Ok(())
}

/// Nobody decides about a delete without the facts.
fn goes(text: &mut String, look: &Look) -> Result<()> {
    for line in going(look.found.as_ref().ok_or("missing-facts")?)? {
        writeln!(text, "{line}").unwrap();
    }
    Ok(())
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
            if let Some(note) =
                policy::line_break_note(before.ends_with('\n'), after.ends_with('\n'))?
            {
                writeln!(text, "{note}").unwrap();
            }
            label("edit_file", path, None, false)?
        }
        Action::WriteFile { path, content } => {
            lines(&mut text, '+', content);
            if let Some(note) =
                policy::write_file_note(content.is_empty(), content.ends_with('\n'))?
            {
                writeln!(text, "{note}").unwrap();
            }
            folders(&mut text, look)?;
            label("write_file", path, None, false)?
        }
        Action::CreateFolder { path } => {
            folders(&mut text, look)?;
            label("create_folder", path, None, true)?
        }
        Action::DeleteFile { path } => {
            goes(&mut text, look)?;
            label("delete_file", path, None, false)?
        }
        Action::DeleteFolder { path } => {
            goes(&mut text, look)?;
            label("delete_folder", path, None, true)?
        }
        Action::MoveFile { path, to } => {
            folders(&mut text, look)?;
            let found = look.found.as_ref().ok_or("missing-facts")?;
            label("move_file", path, Some(to), found.folder)?
        }
        Action::RunShell { command } => {
            text.push_str(&format!(
                "  $ {command}\n  confined: bwrap (secrets masked, 60s timeout, 64 KiB cap)\n"
            ));
            label("run_shell", command, None, false)?
        }
        _ => return Err("unexpected-approval".into()),
    };
    Ok(format!("{text}{label}"))
}

/// The footer of an approval question, with both paths debug-quoted.
fn label(kind: &str, path: &str, to: Option<&str>, is_folder: bool) -> Result<String> {
    let path = format!("{path:?}");
    let to = to.map(|to| format!("{to:?}"));
    policy::proposal_label(kind, &path, to.as_deref(), is_folder)?
        .ok_or_else(|| "unexpected-approval".into())
}

/// One side of a proposal diff after the debug quotes are stripped.
#[cfg(any(feature = "gpu", test))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct DiffLine {
    pub sign: char,
    pub text: String,
    /// Counts each side on its own from one.
    pub number: usize,
}

#[cfg(any(feature = "gpu", test))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ProposalFooter {
    pub path: Option<String>,
    /// The footer exactly as `proposal` wrote it, for the raw copy.
    pub raw: String,
}

#[cfg(any(feature = "gpu", test))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ProposalParts {
    pub entries: Vec<DiffLine>,
    /// What else the person has to know, such as a new folder or a loss.
    pub notes: Vec<String>,
    pub footer: Option<ProposalFooter>,
}

/// Unescape a `{:?}` quoted string such as `"b\\t \\u{1b}"`. Anything that
/// is not a single quoted string returns `None` and keeps its own text.
#[cfg(any(feature = "gpu", test))]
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

#[cfg(any(feature = "gpu", test))]
fn decode_line(rest: &str) -> String {
    unquote(rest).unwrap_or_else(|| rest.to_owned())
}

#[cfg(any(feature = "gpu", test))]
fn parse_footer(line: &str) -> ProposalFooter {
    let path = policy::proposal_footer_raw_path(line)
        .ok()
        .flatten()
        .and_then(|raw| unquote(&raw));
    ProposalFooter {
        path,
        raw: line.to_owned(),
    }
}

/// Split the quoted preview that `proposal` wrote into decoded diff lines,
/// notes and its footer, which is the last line. No line is lost.
#[cfg(any(feature = "gpu", test))]
pub(super) fn parse_proposal(text: &str) -> ProposalParts {
    let mut entries = Vec::new();
    let mut notes = Vec::new();
    let mut removed = 0;
    let mut added = 0;
    let mut footer = None;
    for line in text.lines() {
        let kind = policy::proposal_line_kind(line).unwrap_or_else(|_| "other".to_owned());
        if kind == "del" {
            removed += 1;
            entries.push(DiffLine {
                sign: '-',
                text: decode_line(&line[2..]),
                number: removed,
            });
        } else if kind == "add" {
            added += 1;
            entries.push(DiffLine {
                sign: '+',
                text: decode_line(&line[2..]),
                number: added,
            });
        } else if let Some(note) = footer.replace(line) {
            notes.push(note.to_owned());
        }
    }
    ProposalParts {
        entries,
        notes,
        footer: footer.map(parse_footer),
    }
}

impl Approval for Prompt {
    fn confirm(&self, action: &Action, look: &Look, asker: Option<&Asker>) -> Result<bool> {
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let (reply, wait) = mpsc::channel();
        let mut text = proposal(action, look)?;
        let mut deadline = self.deadline;
        if let Some(asker) = asker {
            let title = visible(&asker.title);
            text.push_str(&policy::approval_asker_note(asker.number as i64, &title)?);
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

    fn confirm_extra(&self, name: &str, arguments: &str, asker: Option<&Asker>) -> Result<bool> {
        if self.stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let (reply, wait) = mpsc::channel();
        let mut text = String::new();
        let cut = arguments.floor_char_boundary(256);
        let preview = visible(&arguments[..cut]);
        if !preview.trim().is_empty() {
            writeln!(text, "{preview}").unwrap();
        }
        if cut < arguments.len() {
            writeln!(text, "… arguments cut after 256 bytes").unwrap();
        }
        writeln!(text, "mcp {} · approve or deny", visible(name)).unwrap();
        let mut deadline = self.deadline;
        if let Some(asker) = asker {
            let title = visible(&asker.title);
            text.push_str(&policy::approval_asker_note(asker.number as i64, &title)?);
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
    use agents_runtime::native::sandbox::{Found, Item};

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
    fn question_names_sub_agent_time() {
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
            let asked =
                scope.spawn(|| prompt.confirm(&write, &Look::default(), Some(&asker(hour))));
            let (_, Update::Approval { text, asker, reply }) = rx.recv().unwrap() else {
                panic!("no question")
            };
            assert_eq!(asker, Some(2));
            let label = "write_file \"guide.md\" · create file · asked by sub-agent 2, Guide";
            assert_eq!(text.lines().last(), Some(label));
            reply.send(Decision::Allow).unwrap();
            assert_eq!(asked.join().unwrap(), Ok(true));
        });
        let late = prompt.confirm(&write, &Look::default(), Some(&asker(Instant::now())));
        assert_eq!(late, Err("approval-timeout".into()));
    }

    #[test]
    fn extra_tool_approval_prompt_allows_and_denies() {
        let (tx, rx) = mpsc::sync_channel(2);
        let hour = Instant::now() + std::time::Duration::from_secs(3600);
        let prompt = Prompt {
            tx,
            stop: Arc::default(),
            deadline: hour,
        };
        std::thread::scope(|scope| {
            for (decision, answer) in [(Decision::Allow, true), (Decision::Deny, false)] {
                let asked = scope
                    .spawn(|| prompt.confirm_extra("mcp__alpha__ping", r#"{"msg":"hi"}"#, None));
                let (_, Update::Approval { text, reply, .. }) = rx.recv().unwrap() else {
                    panic!("no question")
                };
                assert!(text.contains("mcp__alpha__ping"), "{text}");
                assert!(text.contains("msg"), "{text}");
                reply.send(decision).unwrap();
                assert_eq!(asked.join().unwrap(), Ok(answer));
            }
        });
    }

    #[test]
    fn edit_preview_escapes_controls() {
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
    fn proposal_names_new_folders() {
        let write = Action::WriteFile {
            path: "a/b\u{202e}/new.txt".into(),
            content: "one\n".into(),
        };
        let look = Look {
            folders: vec!["a".into(), "a/b\u{202e}".into()],
            ..Look::default()
        };
        assert_eq!(
            proposal(&write, &look).unwrap(),
            "+ \"one\"\nnew folder \"a\"\nnew folder \"a/b\\u{202e}\"\nwrite_file \"a/b\\u{202e}/new.txt\" · create file"
        );
    }

    #[test]
    fn folder_proposal_names_ancestors() {
        let create = Action::CreateFolder { path: "a/b".into() };
        let look = Look {
            folders: vec!["a".into(), "a/b".into()],
            ..Look::default()
        };
        assert_eq!(
            proposal(&create, &look).unwrap(),
            "new folder \"a\"\nnew folder \"a/b\"\ncreate_folder \"a/b\" · create folder"
        );
    }

    #[test]
    fn delete_proposal_shows_lost_content() {
        let path = || "docs".to_owned();
        let file = Action::DeleteFile { path: path() };
        let folder = Action::DeleteFolder { path: path() };
        let look = |folder, lost: &[&str]| Look {
            found: Some(Found {
                folder,
                version: "0".into(),
                size: "1.5 KiB".into(),
                lines: (!folder).then_some(12),
                files: ["docs/a\u{202e}", "docs/b"][..if folder { 2 } else { 1 }]
                    .iter()
                    .map(|path| Item {
                        path: path.to_string(),
                        link: false,
                        sum: "0".into(),
                    })
                    .collect(),
                lost: lost.iter().map(|path| path.to_string()).collect(),
            }),
            ..Look::default()
        };
        let label = "delete_file \"docs\" · delete this file";
        assert_eq!(
            proposal(&file, &look(false, &["docs/a"])).unwrap(),
            format!(
                "! Git does not hold this content. Nobody can restore it\n  12 lines, 1.5 KiB\n{label}"
            )
        );
        assert_eq!(
            proposal(&file, &look(false, &[])).unwrap(),
            format!(
                "  12 lines, 1.5 KiB\n  Git holds this content. `git restore` brings it back\n{label}"
            )
        );
        assert_eq!(
            proposal(&folder, &look(true, &["docs/b"])).unwrap(),
            "! Git does not hold 1 of 2 files as they are now. Nobody can restore \"docs/b\"\n  2 files, 1.5 KiB: \"docs/a\\u{202e}\", \"docs/b\"\ndelete_folder \"docs\" · delete the folder with everything in it"
        );
        assert!(proposal(&folder, &Look::default()).is_err());
        // A move names both paths and the folders that it needs.
        let step = Action::MoveFile {
            path: path(),
            to: "old/docs".into(),
        };
        let mut look = look(true, &[]);
        look.folders.push("old".into());
        assert_eq!(
            proposal(&step, &look).unwrap(),
            "new folder \"old\"\nmove_file \"docs\" → \"old/docs\" · move the folder with everything in it"
        );
        assert!(proposal(&step, &Look::default()).is_err());
    }

    #[test]
    fn proposal_describes_trailing_break() {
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

    #[test]
    fn proposal_parser_reads_footer_path() {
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
        assert_eq!(
            footer.raw,
            "edit_file \"a\\u{202e}.txt\" · replace one match"
        );
    }

    #[test]
    fn proposal_parser_keeps_warnings() {
        let text = "+ \"one\"\nno line break at the end of the file\nnew folder \"a b\"\nwrite_file \"a b/c.rs\" · create file · asked by sub-agent 2, Guide";
        let parts = parse_proposal(text);
        assert_eq!(parts.entries.len(), 1);
        assert_eq!(
            parts.notes,
            ["no line break at the end of the file", "new folder \"a b\""]
        );
        let footer = parts.footer.unwrap();
        assert_eq!(footer.path.as_deref(), Some("a b/c.rs"));
        assert!(footer.raw.ends_with("asked by sub-agent 2, Guide"));
        let text = "! Git does not hold this content. Nobody can restore it\n  12 lines, 1.5 KiB\ndelete_file \"docs\" · delete this file";
        let parts = parse_proposal(text);
        assert_eq!((parts.entries.len(), parts.notes.len()), (0, 2));
        assert_eq!(parts.footer.unwrap().path.as_deref(), Some("docs"));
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
