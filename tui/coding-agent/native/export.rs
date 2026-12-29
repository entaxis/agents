//! JSON traces of a chat or a headless prompt run.
use super::screen::Message;
use agents_runtime::native::trace::{
    TraceRow, changes_summary as summarize_changes, context_line, count_refusals, format_usd,
    status_row, summarize, trace_file_path, workspace_changes as trace_workspace_changes,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = "entaxis-chat-trace/v1";
pub const STATUS_SCHEMA: &str = "entaxis-chat-status/v1";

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
    /// Model replies and token totals from `Progress::Charged`. Older trace
    /// files lack these fields and load with zeroes.
    #[serde(default)]
    pub turns: usize,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub peak_input_tokens: u64,
}

/// The live status of one parallel worker, rewritten atomically as it runs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkerStatus {
    pub schema: String,
    pub worker: String,
    /// `"running"`, `"done"` or `"error"`.
    pub phase: String,
    pub turn: usize,
    pub max_turns: usize,
    pub tool_calls: usize,
    pub refusals: usize,
    pub changes: usize,
    pub spent_micros: i64,
    pub active_tool: Option<String>,
    pub error: Option<String>,
}

pub fn changes_summary(changes: &[String]) -> String {
    summarize_changes(changes).unwrap_or_else(|_| {
        if changes.is_empty() {
            return "No workspace changes in this chat yet.".into();
        }
        let mut text = format!("Workspace changes ({}):", changes.len());
        for item in changes {
            text.push_str(&format!("\n  - {item}"));
        }
        text
    })
}

/// Whether a workspace tool changes a file or folder.
pub(super) fn is_change_tool(name: &str) -> bool {
    matches!(
        name,
        "edit_file"
            | "write_file"
            | "delete_file"
            | "create_folder"
            | "delete_folder"
            | "move_file"
    )
}

/// The successful workspace changes that Activity wrote into the log, in
/// order and without repeats.
pub(super) fn workspace_changes(log: &[Message]) -> Vec<String> {
    let rows: Vec<String> = log
        .iter()
        .filter_map(|message| match message {
            Message::Tool(call) => Some(call.text.to_string()),
            _ => None,
        })
        .collect();
    trace_workspace_changes(&rows).unwrap_or_default()
}

/// How many refusals the turn wrote into the log.
pub(super) fn refusal_count(log: &[Message]) -> usize {
    let notes: Vec<String> = log
        .iter()
        .filter_map(|message| match message {
            Message::Note(note) => Some(note.to_string()),
            _ => None,
        })
        .collect();
    count_refusals(&notes).unwrap_or_default()
}

pub fn write_trace(path: &Path, trace: &Trace) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(trace).map_err(|e| e.to_string())?;
    agents_runtime::native::os::write_private_atomic(path, &bytes)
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
    format_usd(micros)
        .unwrap_or_else(|_| format!("USD {}.{:06}", micros / 1_000_000, micros % 1_000_000))
}

/// Write one worker status atomically with mode 0600, so a poller never sees a
/// half-written file.
pub fn write_status(path: &Path, status: &WorkerStatus) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(status).map_err(|e| e.to_string())?;
    agents_runtime::native::os::write_private_atomic(path, &bytes)
}

/// Load worker statuses from files or directories. A directory contributes its
/// `*.status.json` files in file-name order.
pub fn load_statuses(paths: &[PathBuf]) -> Result<Vec<WorkerStatus>, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.is_dir() {
            let mut entries: Vec<PathBuf> = Vec::new();
            for entry in fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
                let entry = entry.map_err(|e| format!("{}: {e}", path.display()))?;
                let entry = entry.path();
                if entry.is_file()
                    && entry
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().ends_with(".status.json"))
                {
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
        return Err("no status files found".into());
    }
    let mut statuses = Vec::with_capacity(files.len());
    for file in &files {
        let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let status: WorkerStatus = serde_json::from_slice(&bytes)
            .map_err(|e| format!("{}: invalid status JSON: {e}", file.display()))?;
        if status.schema != STATUS_SCHEMA {
            return Err(format!(
                "{}: unsupported schema {:?}, expected {STATUS_SCHEMA:?}",
                file.display(),
                status.schema
            ));
        }
        statuses.push(status);
    }
    Ok(statuses)
}

/// A plain-text report of parallel workers, one row per worker. Each row comes
/// from the Spec query `statusRow`.
pub fn format_status_report(statuses: &[WorkerStatus]) -> Result<String, String> {
    let mut out = String::new();
    for status in statuses {
        let active = status.active_tool.as_deref().map(model_label);
        let row = status_row(
            &model_label(&status.worker),
            &model_label(&status.phase),
            status.turn as i64,
            status.max_turns as i64,
            status.tool_calls as i64,
            status.changes as i64,
            status.spent_micros,
            active.as_deref(),
        )?;
        out.push_str(&row);
        out.push('\n');
    }
    Ok(out)
}

/// The live batch-watch dashboard: a Spec-backed header line, then an aligned
/// table of every worker's state, turn, tools, changes, spend and last tool.
pub fn format_watch_frame(statuses: &[WorkerStatus], elapsed_secs: u64) -> String {
    let total = statuses.len();
    let running = statuses
        .iter()
        .filter(|status| status.phase == "running")
        .count();
    let done = statuses
        .iter()
        .filter(|status| status.phase == "done")
        .count();
    let failed = statuses
        .iter()
        .filter(|status| status.phase == "error" || status.error.is_some())
        .count();
    let total_micros: i64 = statuses.iter().map(|status| status.spent_micros).sum();
    let spent_text = format_usd(total_micros).unwrap_or_else(|_| {
        format!(
            "USD {}.{:06}",
            total_micros / 1_000_000,
            total_micros % 1_000_000
        )
    });
    let mut out = agents_runtime::native::trace::watch_header(
        total,
        running,
        done,
        failed,
        &spent_text,
        elapsed_secs,
    );
    out.push('\n');
    let summary = agents_runtime::native::trace::watch_summary_line(
        done + failed,
        total,
        elapsed_secs,
        &spent_text,
    );
    if statuses.is_empty() {
        out.push_str(&summary);
        out.push('\n');
        return out;
    }
    let columns = [
        "Worker",
        "State",
        "Turn",
        "Tools",
        "Changes",
        "Spend",
        "Last tool",
    ];
    let rows: Vec<[String; 7]> = statuses
        .iter()
        .map(|status| {
            [
                model_label(&status.worker),
                model_label(&status.phase),
                format!("{}/{}", status.turn, status.max_turns),
                status.tool_calls.to_string(),
                status.changes.to_string(),
                usd(status.spent_micros),
                status
                    .active_tool
                    .as_deref()
                    .map(model_label)
                    .unwrap_or_else(|| "-".into()),
            ]
        })
        .collect();
    let mut widths = columns.map(|cell| cell.chars().count());
    for row in &rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let line = |cells: [&str; 7]| -> String {
        let mut text = String::new();
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                text.push_str("  ");
            }
            let width = widths[i];
            if matches!(i, 2..=4) {
                text.push_str(&format!("{cell:>width$}"));
            } else {
                text.push_str(&format!("{cell:<width$}"));
            }
        }
        text.trim_end().to_string()
    };
    out.push_str(&line(columns));
    out.push('\n');
    for row in &rows {
        let cells = row.each_ref().map(String::as_str);
        out.push_str(&line(cells));
        out.push('\n');
    }
    out.push_str(&summary);
    out.push('\n');
    out
}

#[cfg(test)]
mod status_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn worker(worker: &str, phase: &str, active: Option<&str>) -> WorkerStatus {
        WorkerStatus {
            schema: STATUS_SCHEMA.into(),
            worker: worker.into(),
            phase: phase.into(),
            turn: 2,
            max_turns: 16,
            tool_calls: 3,
            refusals: 0,
            changes: 1,
            spent_micros: 1_500_000,
            active_tool: active.map(str::to_owned),
            error: None,
        }
    }

    #[test]
    fn write_status_round_trips_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/workers/w1.status.json");
        let status = worker("w1", "running", Some("edit_file"));
        write_status(&path, &status).unwrap();
        assert_eq!(
            load_statuses(std::slice::from_ref(&path)).unwrap(),
            vec![status.clone()]
        );
        let dir_statuses =
            load_statuses(std::slice::from_ref(&dir.path().join("state/workers"))).unwrap();
        assert_eq!(dir_statuses, vec![status]);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn format_status_report_formats_parallel_workers() {
        let running = worker("\x1b[31mw1\x1b[0m", "running", Some("edit_file"));
        let done = worker("w2", "done", None);
        let report = format_status_report(&[running, done]).unwrap();
        assert!(
            !report.contains('\x1b'),
            "report has ANSI escapes: {report:?}"
        );
        assert_eq!(
            report,
            "w1  running  turn 2/16  3 tools  1 changes  USD 1.500000  [edit_file]\n\
             w2  done  turn 2/16  3 tools  1 changes  USD 1.500000\n"
        );
    }

    #[test]
    fn watch_frame_shows_aligned_workers() {
        let running = worker("\x1b[31mw1\x1b[0m", "running", Some("edit_file"));
        let done = worker("w2", "done", None);
        let frame = format_watch_frame(&[running, done], 42);
        assert!(!frame.contains('\x1b'), "frame has ANSI escapes: {frame:?}");
        assert_eq!(
            frame,
            "Batch watch  2 workers (1 running, 1 done, 0 failed)  spend USD 3.000000  elapsed 42s\n\
             Worker  State    Turn  Tools  Changes  Spend         Last tool\n\
             w1      running  2/16      3        1  USD 1.500000  edit_file\n\
             w2      done     2/16      3        1  USD 1.500000  -\n\
             Summary: 1/2 done · spend USD 3.000000 · elapsed 42s · ETA 42s\n"
        );
        let mut failed = worker("w3", "error", None);
        failed.error = Some("boom".into());
        let failed_frame = format_watch_frame(&[failed], 7);
        assert!(failed_frame.starts_with(
            "Batch watch  1 workers (0 running, 0 done, 1 failed)  spend USD 1.500000  elapsed 7s\n"
        ), "{failed_frame}");
        assert_eq!(
            format_watch_frame(&[], 0),
            "Batch watch  0 workers (0 running, 0 done, 0 failed)  spend USD 0.000000  elapsed 0s\n\
             Summary: 0/0 done · spend USD 0.000000 · elapsed 0s · ETA --\n"
        );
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
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    if clean.is_empty() {
        "unknown".into()
    } else {
        clean
    }
}

/// A plain-text report of the KPIs over all traces, with a per-model table.
/// The KPIs and the rows of the table come from the Spec rule `summarizeTraces`.
pub fn format_report(traces: &[Trace]) -> String {
    let trace_rows: Vec<TraceRow> = traces
        .iter()
        .map(|trace| TraceRow {
            model: model_label(&trace.model),
            exchanges: trace.exchanges.len() as i64,
            tool_calls: trace.tool_calls as i64,
            refusals: trace.refusals as i64,
            changes: trace.changes.len() as i64,
            spent_micros: trace.spent_micros,
        })
        .collect();
    let summary = summarize(&trace_rows).unwrap_or_default();
    let mut out = String::from("Trace report\n");
    out.push_str(&format!("Runs: {}\n", summary.runs));
    out.push_str(&format!("Exchanges: {}\n", summary.exchanges));
    out.push_str(&format!("Tool calls: {}\n", summary.tool_calls));
    if summary.tool_calls > 0 {
        out.push_str(&format!(
            "Refusals: {} ({}.{}%)\n",
            summary.refusals,
            summary.refusal_tenths / 10,
            summary.refusal_tenths % 10
        ));
    } else {
        out.push_str(&format!("Refusals: {}\n", summary.refusals));
    }
    out.push_str(&format!("Workspace changes: {}\n", summary.changes));
    out.push_str(&format!(
        "Spend: {} (average {} per run)\n",
        usd(summary.spent_micros),
        usd(summary.average_micros)
    ));
    if traces
        .iter()
        .any(|trace| trace.input_tokens > 0 || trace.output_tokens > 0 || trace.turns > 0)
    {
        let total_turns: usize = traces.iter().map(|trace| trace.turns).sum();
        let total_in: u64 = traces.iter().map(|trace| trace.input_tokens).sum();
        let total_out: u64 = traces.iter().map(|trace| trace.output_tokens).sum();
        let max_peak: u64 = traces
            .iter()
            .map(|trace| trace.peak_input_tokens)
            .max()
            .unwrap_or(0);
        let line = context_line(
            total_turns,
            total_in,
            total_out,
            max_peak,
            summary.changes as usize,
        )
        .unwrap_or_else(|_| {
            let mut text = format!(
                "Context: {total_turns} turns · {total_in} in / {total_out} out · peak {max_peak} in"
            );
            if total_turns > 0 {
                text.push_str(&format!(" · avg {} in/turn", total_in / total_turns as u64));
            }
            if summary.changes > 0 {
                text.push_str(&format!(
                    " · {} in/change",
                    total_in / summary.changes as u64
                ));
            }
            text
        });
        out.push_str(&line);
        out.push('\n');
    }
    if summary.models.is_empty() {
        return out;
    }
    let header = [
        "Model",
        "Runs",
        "Tool calls",
        "Refusals",
        "Changes",
        "Spend",
    ];
    let rows: Vec<[String; 6]> = summary
        .models
        .iter()
        .map(|totals| {
            [
                totals.model.clone(),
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
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// ${XDG_STATE_HOME:-~/.local/state}/entaxis/agents/traces/<id>.json
pub fn default_trace_path(session_id: &str) -> Result<PathBuf, String> {
    let id = sanitize(session_id);
    let xdg = std::env::var("XDG_STATE_HOME").ok();
    let home = std::env::var("HOME").ok();
    trace_file_path(&id, xdg.as_deref(), home.as_deref())?
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".into())
}

#[cfg(test)]
mod tests {
    use super::super::{Chat, Intent, asked, sample};
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn exchange() -> Vec<TraceExchange> {
        vec![TraceExchange {
            prompt: "Q".into(),
            answer: "A".into(),
        }]
    }

    #[test]
    fn changes_summary_empty_and_listed() {
        assert_eq!(
            changes_summary(&[]),
            "No workspace changes in this chat yet."
        );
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
            turns: 2,
            input_tokens: 4500,
            output_tokens: 320,
            peak_input_tokens: 3000,
        };
        write_trace(&path, &trace).unwrap();
        let read = fs::read(&path).unwrap();
        assert_eq!(serde_json::from_slice::<Trace>(&read).unwrap(), trace);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }

    #[test]
    fn default_trace_xdg_sanitizes_id() {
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
        chat.log.push(Message::Tool(
            "edit_file  src/lib.rs  ✓  2ms".to_owned().into(),
        ));
        chat.log.push(Message::Tool(
            "edit_file  src/lib.rs  failed  boom".to_owned().into(),
        ));
        chat.log.push(Message::Note("Refused: tool-denied".into()));
        chat.activity.tools = 2;
        chat.ui.insert("/changes").unwrap();
        assert_eq!(chat.enter(false, &[], &[]).unwrap(), Intent::Idle);
        assert_eq!(chat.ui.screen().unwrap().draft, "");
        let Some(Message::Note(note)) = chat.log.last() else {
            panic!()
        };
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
        assert_eq!(
            (trace.agent.as_str(), trace.model.as_str()),
            ("native", "code")
        );
        assert!(
            trace
                .workspace
                .as_deref()
                .is_none_or(|name| !name.contains('/')),
            "workspace is not basename-only: {:?}",
            trace.workspace
        );
        assert_eq!((trace.spent_micros, trace.budget_micros), (5, 250_000));
        assert_eq!(trace.changes, ["edit_file src/lib.rs"]);
        assert_eq!((trace.tool_calls, trace.refusals), (2, 1));
        assert_eq!(trace.exchanges, exchange());
        let Some(Message::Note(note)) = chat.log.last() else {
            panic!()
        };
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
            turns: 0,
            input_tokens: 0,
            output_tokens: 0,
            peak_input_tokens: 0,
        }
    }

    #[test]
    fn legacy_trace_json_reports_context() {
        let old_json = serde_json::json!({
            "schema": SCHEMA,
            "agent": "native",
            "model": "code",
            "workspace": "proj",
            "spent_micros": 1000,
            "budget_micros": 250000,
            "exchanges": [],
            "changes": [],
            "tool_calls": 2,
            "refusals": 0
        });
        let legacy: Trace = serde_json::from_value(old_json).unwrap();
        assert_eq!(legacy.turns, 0);
        assert_eq!(legacy.input_tokens, 0);
        assert_eq!(legacy.output_tokens, 0);
        assert_eq!(legacy.peak_input_tokens, 0);
        assert!(!format_report(&[legacy]).contains("Context:"));

        let mut measured = fixture("code", 2500, 1, 5, 0, 1);
        measured.turns = 4;
        measured.input_tokens = 24_000;
        measured.output_tokens = 1_200;
        measured.peak_input_tokens = 9_500;
        let report = format_report(&[measured]);
        assert!(report.contains(
            "Context: 4 turns · 24000 in / 1200 out · peak 9500 in · avg 6000 in/turn · 24000 in/change"
        ));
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
    fn load_traces_rejects_invalid_input() {
        let dir = tempfile::tempdir().unwrap();
        let mut wrong = fixture("a", 1, 1, 1, 0, 0);
        wrong.schema = "entaxis-chat-trace/v9".into();
        let wrong_path = dir.path().join("wrong.json");
        write_trace(&wrong_path, &wrong).unwrap();
        let error = load_traces(&[wrong_path]).unwrap_err();
        assert!(
            error.contains("wrong.json") && error.contains("schema"),
            "{error}"
        );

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
        assert_eq!(cells("a"), ["a", "1", "3", "1", "1", "USD", "1.000000"]);
        assert_eq!(cells("b"), ["b", "2", "1", "0", "0", "USD", "5.000000"]);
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
        assert!(
            !report.contains('\x1b'),
            "report has ANSI escapes: {report:?}"
        );
        assert!(
            report.contains("\nred"),
            "ANSI escapes not stripped: {report}"
        );
        assert!(report.contains("\nmodel"), "newline not stripped: {report}");
        assert!(
            report.contains("\nunknown"),
            "empty model not named: {report}"
        );
    }
}
