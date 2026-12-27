//! JSON traces of a chat or a headless prompt run.
use super::screen::Message;
use serde::{Deserialize, Serialize};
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
}
