//! JSON traces of a chat or a headless prompt run.
use super::screen::Message;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const SCHEMA: &str = "entaxis-chat-trace/v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceExchange {
    pub prompt: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Trace {
    pub schema: String,
    pub agent: String,
    pub model: String,
    /// The basename of the workspace directory, not its full path.
    pub workspace: Option<String>,
    pub spent_micros: i64,
    pub budget_micros: i64,
    pub exchanges: Vec<TraceExchange>,
    pub changes: Vec<String>,
    pub tool_calls: usize,
    pub refusals: usize,
}

pub fn changes_summary(changes: &[String]) -> String {
    if changes.is_empty() {
        return "No workspace changes in this chat yet.".into();
    }
    let mut text = format!("Workspace changes ({}):", changes.len());
    for item in changes {
        text.push_str(&format!("\n  - {item}"));
    }
    text
}

/// Whether a workspace tool changes a file or folder.
pub(super) fn is_change_tool(name: &str) -> bool {
    matches!(
        name,
        "edit_file" | "write_file" | "delete_file" | "create_folder" | "delete_folder" | "move_file"
    )
}

/// The successful workspace changes that Activity wrote into the log, in
/// order and without repeats.
pub(super) fn workspace_changes(log: &[Message]) -> Vec<String> {
    let mut out = Vec::new();
    for message in log {
        let Message::Tool(call) = message else { continue };
        let Some((name, rest)) = call.text.split_once("  ") else { continue };
        if !is_change_tool(name) || !rest.contains("  ✓") {
            continue;
        }
        let target = rest.split("  ✓").next().unwrap_or(rest).trim();
        let label = format!("{name} {target}");
        if !out.contains(&label) {
            out.push(label);
        }
    }
    out
}

/// How many refusals the turn wrote into the log.
pub(super) fn refusal_count(log: &[Message]) -> usize {
    log.iter()
        .filter(|message| matches!(message, Message::Note(note) if note.starts_with("Refused:")))
        .count()
}

pub fn write_trace(path: &Path, trace: &Trace) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let existed = parent.exists();
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        if !existed {
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
    }
    let body = serde_json::to_vec_pretty(trace).map_err(|e| e.to_string())?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".tmp.{}.{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let temp = PathBuf::from(temp);
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(&body)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        fs::rename(&temp, path)
    })();
    result.map_err(|error| {
        let _ = fs::remove_file(&temp);
        error.to_string()
    })
}

/// Load traces from files or directories. A directory contributes its `*.json`
/// files in file-name order; anything else in it is skipped.
pub fn load_traces(paths: &[PathBuf]) -> Result<Vec<Trace>, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.is_dir() {
            let mut entries: Vec<PathBuf> = Vec::new();
            for entry in fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
                let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
                let entry = entry.path();
                if entry.is_file() && entry.extension().is_some_and(|ext| ext == "json") {
                    entries.push(entry);
                }
            }
            entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
            files.extend(entries);
        } else {
            files.push(path.clone());
        }
    }
    if files.is_empty() {
        return Err("no trace files found".into());
    }
    let mut traces = Vec::with_capacity(files.len());
    for file in &files {
        let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let trace: Trace = serde_json::from_slice(&bytes)
            .map_err(|e| format!("{}: invalid trace JSON: {e}", file.display()))?;
        if trace.schema != SCHEMA {
            return Err(format!(
                "{}: unsupported schema {:?}, expected {SCHEMA:?}",
                file.display(),
                trace.schema
            ));
        }
        traces.push(trace);
    }
    Ok(traces)
}

fn usd(micros: i64) -> String {
    format!("USD {}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

#[derive(Default)]
struct Totals {
    runs: usize,
    exchanges: usize,
    tool_calls: usize,
    refusals: usize,
    changes: usize,
    spent_micros: i64,
}

impl Totals {
    fn add(&mut self, trace: &Trace) {
        self.runs += 1;
        self.exchanges += trace.exchanges.len();
        self.tool_calls += trace.tool_calls;
        self.refusals += trace.refusals;
        self.changes += trace.changes.len();
        self.spent_micros += trace.spent_micros;
    }
}

/// A model name that is safe to print on a terminal and in a table cell.
fn model_label(model: &str) -> String {
    let mut stripped = String::with_capacity(model.len());
    let mut chars = model.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            stripped.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('[') => {
                // CSI: ESC [ ... final byte 0x40..=0x7E
                chars.next();
                for next in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                // OSC: ESC ] ... BEL or ESC \
                chars.next();
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\x1b' {
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    let clean: String = stripped
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    if clean.is_empty() { "unknown".into() } else { clean }
}

/// A plain-text report of the KPIs over all traces, with a per-model table.
pub fn format_report(traces: &[Trace]) -> String {
    let mut all = Totals::default();
    let mut by_model: BTreeMap<String, Totals> = BTreeMap::new();
    for trace in traces {
        all.add(trace);
        by_model.entry(model_label(&trace.model)).or_default().add(trace);
    }
    let mut out = String::from("Trace report\n");
    out.push_str(&format!("Runs: {}\n", all.runs));
    out.push_str(&format!("Exchanges: {}\n", all.exchanges));
    out.push_str(&format!("Tool calls: {}\n", all.tool_calls));
    if all.tool_calls > 0 {
        out.push_str(&format!(
            "Refusals: {} ({:.1}%)\n",
            all.refusals,
            all.refusals as f64 * 100.0 / all.tool_calls as f64
        ));
    } else {
        out.push_str(&format!("Refusals: {}\n", all.refusals));
    }
    out.push_str(&format!("Workspace changes: {}\n", all.changes));
    let average = if all.runs > 0 {
        all.spent_micros / all.runs as i64
    } else {
        0
    };
    out.push_str(&format!(
        "Spend: {} (average {} per run)\n",
        usd(all.spent_micros),
        usd(average)
    ));
    if by_model.is_empty() {
        return out;
    }
    let header = ["Model", "Runs", "Tool calls", "Refusals", "Changes", "Spend"];
    let rows: Vec<[String; 6]> = by_model
        .iter()
        .map(|(model, totals)| {
            [
                model.clone(),
                totals.runs.to_string(),
                totals.tool_calls.to_string(),
                totals.refusals.to_string(),
                totals.changes.to_string(),
                usd(totals.spent_micros),
            ]
        })
        .collect();
    let mut widths = header.map(|cell| cell.chars().count());
    for row in &rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let line = |cells: [&str; 6]| -> String {
        let mut text = String::new();
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                text.push_str("  ");
            }
            let width = widths[i];
            if i == 0 {
                text.push_str(&format!("{cell:<width$}"));
            } else {
                text.push_str(&format!("{cell:>width$}"));
            }
        }
        text
    };
    out.push_str(&line(header));
    out.push('\n');
    for row in &rows {
        let cells = row.each_ref().map(String::as_str);
        out.push_str(&line(cells));
        out.push('\n');
    }
    out
}

fn sanitize(id: &str) -> String {
    let clean: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' })
        .collect();
    if clean.is_empty() { "session".into() } else { clean }
}

/// ${XDG_STATE_HOME:-~/.local/state}/entaxis/agents/traces/<id>.json
pub fn default_trace_path(session_id: &str) -> Result<PathBuf, String> {
    let base = if let Some(dir) = std::env::var_os("XDG_STATE_HOME") {
        PathBuf::from(dir)
    } else {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        PathBuf::from(home).join(".local/state")
    };
    Ok(base
        .join("entaxis/agents/traces")
        .join(format!("{}.json", sanitize(session_id))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Chat, Intent, asked, sample};

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn exchange() -> Vec<TraceExchange> {
        vec![TraceExchange { prompt: "Q".into(), answer: "A".into() }]
    }

    #[test]
    fn changes_summary_empty_and_listed() {
        assert_eq!(changes_summary(&[]), "No workspace changes in this chat yet.");
        assert_eq!(
            changes_summary(&["edit_file a.rs".into(), "delete_file b".into()]),
            "Workspace changes (2):\n  - edit_file a.rs\n  - delete_file b"
        );
    }

    #[test]
    fn write_trace_round_trips_with_mode_0600() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/traces/t.json");
        let trace = Trace {
            schema: SCHEMA.into(),
            agent: "native".into(),
            model: "code".into(),
            workspace: Some("proj".into()),
            spent_micros: 7,
            budget_micros: 250_000,
            exchanges: exchange(),
            changes: vec!["edit_file a.rs".into()],
            tool_calls: 3,
            refusals: 1,
        };
        write_trace(&path, &trace).unwrap();
        let read = fs::read(&path).unwrap();
        assert_eq!(serde_json::from_slice::<Trace>(&read).unwrap(), trace);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn default_trace_path_uses_xdg_home_and_sanitizes_id() {
        let dir = tempfile::tempdir().unwrap();
        let _guard = ENV_LOCK.lock().unwrap();
        let old = std::env::var_os("XDG_STATE_HOME");
        unsafe { std::env::set_var("XDG_STATE_HOME", dir.path()) };
        let path = default_trace_path("s/weird id..");
        unsafe {
            match old {
                Some(value) => std::env::set_var("XDG_STATE_HOME", value),
                None => std::env::remove_var("XDG_STATE_HOME"),
            }
        }
        assert_eq!(
            path.unwrap(),
            dir.path().join("entaxis/agents/traces/s_weird_id__.json")
        );
    }

    #[test]
    fn chat_changes_and_export_work() {
        let mut chat = Chat::new(sample(), "native".into());
        chat.log.push(Message::Tool("edit_file  src/lib.rs  ✓  2ms".to_owned().into()));
        chat.log.push(Message::Tool("edit_file  src/lib.rs  failed  boom".to_owned().into()));
        chat.log.push(Message::Note("Refused: tool-denied".into()));
        chat.activity.tools = 2;
        chat.ui.insert("/changes").unwrap();
        assert_eq!(chat.enter(false, &[], &[]).unwrap(), Intent::Idle);
        assert_eq!(chat.ui.screen().unwrap().draft, "");
        let Some(Message::Note(note)) = chat.log.last() else { panic!() };
        assert_eq!(note, "Workspace changes (1):\n  - edit_file src/lib.rs");
        asked(&mut chat.ui, "Q", "A");
        let dir = tempfile::tempdir().unwrap();
        let _guard = ENV_LOCK.lock().unwrap();
        let old = std::env::var_os("XDG_STATE_HOME");
        unsafe { std::env::set_var("XDG_STATE_HOME", dir.path()) };
        let path = default_trace_path(&chat.record.id).unwrap();
        chat.ui.insert("/export").unwrap();
        assert_eq!(chat.enter(false, &[], &[]).unwrap(), Intent::Idle);
        unsafe {
            match old {
                Some(value) => std::env::set_var("XDG_STATE_HOME", value),
                None => std::env::remove_var("XDG_STATE_HOME"),
            }
        }
        let trace: Trace = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!((trace.agent.as_str(), trace.model.as_str()), ("native", "code"));
        assert!(
            trace.workspace.as_deref().is_none_or(|name| !name.contains('/')),
            "workspace is not basename-only: {:?}",
            trace.workspace
        );
        assert_eq!((trace.spent_micros, trace.budget_micros), (5, 250_000));
        assert_eq!(trace.changes, ["edit_file src/lib.rs"]);
        assert_eq!((trace.tool_calls, trace.refusals), (2, 1));
        assert_eq!(trace.exchanges, exchange());
        let Some(Message::Note(note)) = chat.log.last() else { panic!() };
        assert!(note.starts_with("Exported trace to "), "{note}");
    }

    fn fixture(
        model: &str,
        spent_micros: i64,
        exchanges: usize,
        tool_calls: usize,
        refusals: usize,
        changes: usize,
    ) -> Trace {
        Trace {
            schema: SCHEMA.into(),
            agent: "native".into(),
            model: model.into(),
            workspace: Some("proj".into()),
            spent_micros,
            budget_micros: 250_000,
            exchanges: (0..exchanges)
                .map(|i| TraceExchange {
                    prompt: format!("Q{i}"),
                    answer: format!("A{i}"),
                })
                .collect(),
            changes: (0..changes).map(|i| format!("edit_file f{i}.rs")).collect(),
            tool_calls,
            refusals,
        }
    }

    #[test]
    fn load_traces_reads_files_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let traces = dir.path().join("traces");
        fs::create_dir_all(&traces).unwrap();
        let first = fixture("a", 1, 1, 2, 1, 1);
        let second = fixture("b", 2, 0, 0, 0, 0);
        write_trace(&traces.join("b.json"), &second).unwrap();
        write_trace(&traces.join("a.json"), &first).unwrap();
        fs::write(traces.join("notes.txt"), "not a trace").unwrap();
        let single = dir.path().join("single.json");
        write_trace(&single, &first).unwrap();

        let from_dir = load_traces(std::slice::from_ref(&traces)).unwrap();
        assert_eq!(from_dir, vec![first.clone(), second.clone()]);
        let from_files = load_traces(&[single, traces.join("b.json")]).unwrap();
        assert_eq!(from_files, vec![first, second]);
    }

    #[test]
    fn load_traces_rejects_wrong_schema_and_missing_traces() {
        let dir = tempfile::tempdir().unwrap();
        let mut wrong = fixture("a", 1, 1, 1, 0, 0);
        wrong.schema = "entaxis-chat-trace/v9".into();
        let wrong_path = dir.path().join("wrong.json");
        write_trace(&wrong_path, &wrong).unwrap();
        let error = load_traces(&[wrong_path]).unwrap_err();
        assert!(error.contains("wrong.json") && error.contains("schema"), "{error}");

        let broken = dir.path().join("broken.json");
        fs::write(&broken, b"{not json").unwrap();
        let error = load_traces(&[broken]).unwrap_err();
        assert!(error.contains("broken.json"), "{error}");

        let empty = tempfile::tempdir().unwrap();
        fs::write(empty.path().join("notes.txt"), "x").unwrap();
        let error = load_traces(&[empty.path().to_path_buf()]).unwrap_err();
        assert!(error.contains("no trace files"), "{error}");
        let error = load_traces(&[]).unwrap_err();
        assert!(error.contains("no trace files"), "{error}");
    }

    #[test]
    fn format_report_aggregates_multi_model_kpis() {
        let a = fixture("a", 1_000_000, 2, 3, 1, 1);
        let b = fixture("b", 3_000_000, 1, 1, 0, 0);
        let c = fixture("b", 2_000_000, 0, 0, 0, 0);
        let report = format_report(&[b.clone(), a.clone(), c.clone()]);
        assert!(!report.contains('\x1b'), "report has ANSI escapes");
        assert!(report.contains("Runs: 3"), "{report}");
        assert!(report.contains("Exchanges: 3"), "{report}");
        assert!(report.contains("Tool calls: 4"), "{report}");
        assert!(report.contains("Refusals: 1 (25.0%)"), "{report}");
        assert!(report.contains("Workspace changes: 1"), "{report}");
        assert!(
            report.contains("Spend: USD 6.000000 (average USD 2.000000 per run)"),
            "{report}"
        );

        let cells = |model: &str| -> Vec<String> {
            report
                .lines()
                .find(|line| line.starts_with(&format!("{model} ")))
                .unwrap_or_else(|| panic!("no {model} row in {report}"))
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(
            cells("a"),
            ["a", "1", "3", "1", "1", "USD", "1.000000"]
        );
        assert_eq!(
            cells("b"),
            ["b", "2", "1", "0", "0", "USD", "5.000000"]
        );
        let a_row = report.find("\na ").unwrap();
        let b_row = report.find("\nb ").unwrap();
        assert!(a_row < b_row, "models are not sorted: {report}");

        let none = format_report(&[]);
        assert!(none.contains("Runs: 0"), "{none}");
        assert!(!none.contains('%'), "{none}");
    }

    #[test]
    fn format_report_sanitizes_model_names() {
        let escaped = fixture("\x1b[31mred\x1b[0m", 1, 1, 1, 0, 0);
        let newline = fixture("mo\ndel", 0, 0, 0, 0, 0);
        let empty = fixture("\x1b\r\n", 0, 0, 0, 0, 0);
        let report = format_report(&[escaped, newline, empty]);
        assert!(
            !report.chars().any(|c| c.is_control() && c != '\n'),
            "report has control characters: {report:?}"
        );
        assert!(!report.contains('\x1b'), "report has ANSI escapes: {report:?}");
        assert!(report.contains("\nred"), "ANSI escapes not stripped: {report}");
        assert!(report.contains("\nmodel"), "newline not stripped: {report}");
        assert!(report.contains("\nunknown"), "empty model not named: {report}");
    }
}
