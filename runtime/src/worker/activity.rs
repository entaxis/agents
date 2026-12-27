//! Append what a run did to its record, one line at a time. `Activity` in
//! `runtime/native/activity.spec` decides what a line holds.
use agents_runtime::native::{Progress, Result, live::*, protocol::Tool, work::Task};
use serde_json::value::RawValue;
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Activity {
    file: File,
    state: live_Activity,
    world: V2_W,
    handle: V2_H,
}

/// The bytes up to the last line end. The rest is a line still being written.
fn whole(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    &bytes[..end]
}

fn tool_value(tool: Tool) -> Val {
    member("agentic-sdk::Tool", tool.name())
}

impl Activity {
    fn over(file: File) -> Self {
        let (world, handle) = (V2_World(), V2_None());
        let state = live_Activity_New(&Map_::default(), &Map_::default(), &world, &handle);
        Self {
            file,
            state,
            world,
            handle,
        }
    }

    pub fn create(path: &Path, model: &str, turns: i64, task: &Task) -> Result<Self> {
        let file = File::options()
            .append(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|_| "state-create")?;
        let mut activity = Self::over(file);
        let limits = record(
            "live::Limits",
            &[
                ("turns", V2_Int(turns)),
                ("cents", V2_Int(task.ceiling)),
                ("deadline", V2_Int(task.deadline)),
            ],
        );
        activity.fire("start", &[("model", text(model)), ("limits", limits)])?;
        Ok(activity)
    }

    pub fn note(&mut self, event: &Progress) -> Result<()> {
        match event {
            Progress::Reserved { turn, .. } => self.fire("ask", &[("turn", V2_Int(*turn))]),
            Progress::Charged(usage) => {
                let used = record(
                    "live::Used",
                    &[
                        ("turns", V2_Int(usage.turns)),
                        ("units", V2_Int(usage.units)),
                        ("input", V2_Int(usage.input)),
                        ("output", V2_Int(usage.output)),
                        ("thinking", usage.thinking.map_or_else(none, V2_Int)),
                    ],
                );
                self.fire("answer", &[("used", used)])
            }
            Progress::Tool { tool, target, .. } => self.fire(
                "call",
                &[("tool", tool_value(*tool)), ("text", text(target))],
            ),
            // A check can run, but Progress still carries no exit code here.
            Progress::Observed { ok, .. } => {
                self.fire("observe", &[("ok", ValBool(*ok)), ("exit", none())])
            }
            Progress::Refused {
                call,
                reason,
                fault,
                ..
            } => {
                let (tool, target) = match call {
                    Some((tool, target)) => (tool_value(*tool), text(target)),
                    None => (none(), none()),
                };
                let fault = match fault {
                    Some(fault) => member("live::Fault", fault.name()),
                    None => none(),
                };
                self.fire(
                    "deny",
                    &[
                        ("tool", tool),
                        ("text", target),
                        ("fault", fault),
                        ("reason", text(reason)),
                    ],
                )
            }
            Progress::Delta(text) if !text.trim().is_empty() => self.fire("remark", &[]),
            // A task has no sub-agents, and its text is no answer.
            Progress::Delta(_)
            | Progress::Cut(_)
            | Progress::Waiting { .. }
            | Progress::Completed(_)
            | Progress::Forgotten
            | Progress::OlderGateway
            | Progress::Delegated(_)
            | Progress::Sub { .. }
            | Progress::Prompt(_)
            | Progress::Answer(_) => Ok(()),
        }
    }

    /// End what the engine left open when it returned.
    pub fn leave(&mut self) -> Result<()> {
        self.fire("leave", &[])
    }

    fn fire(&mut self, op: &str, fields: &[(&str, Val)]) -> Result<()> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "no-clock")?;
        let (op, facts) = (key(op), Map_::default());
        let mut values = args(fields);
        values.insert(key("at"), V2_Int(now.as_millis() as i64));
        let call = live_Activity_Call(
            &self.state,
            &op,
            &facts,
            values.clone(),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*call.outcome != b"moved" {
            return Err(reason(&call.refusal));
        }
        let checked = live_Activity_Check(
            &call.next,
            &facts,
            true,
            &op,
            &values,
            &call.after,
            &self.world,
            &self.handle,
        );
        if !checked.violations.is_empty() || !checked.unknown.is_empty() || !checked.open.is_empty()
        {
            return Err("invalid-activity".into());
        }
        self.state = call.next;
        let added: Vec<Box<RawValue>> = decode(&live_Activity_Let(
            &self.state,
            &key("added"),
            &self.world,
            &self.handle,
        ))?;
        let lines: String = added.iter().map(|line| format!("{line}\n")).collect();
        self.file
            .write_all(lines.as_bytes())
            .map_err(|_| "state-write".into())
    }
}

/// Add the last line after the process that saw the run is gone.
pub fn finish(path: &Path, reason: &str) -> Result<()> {
    let mut file = File::options()
        .read(true)
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "state-write")?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|_| "state-read")?;
    let kept = whole(&bytes);
    file.set_len(kept.len() as u64).map_err(|_| "state-write")?;
    let lines = kept.iter().filter(|b| **b == b'\n').count();
    Activity::over(file).fire(
        "finish",
        &[("lines", V2_Int(lines as i64)), ("reason", text(reason))],
    )
}

/// The whole lines so far. A worker that has not begun has none.
pub fn read(path: &Path) -> Result<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) => Ok(whole(&bytes).to_vec()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err("state-read".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents_runtime::native::{
        Usage,
        protocol::{Action, Objection},
        work::{Fields, Given},
    };
    use serde_json::{Value, json};
    use std::{os::unix::fs::PermissionsExt, path::PathBuf};

    const PLANTED: &str = "planted-text-5521";

    struct Log {
        path: PathBuf,
        activity: Activity,
        _dir: tempfile::TempDir,
    }

    impl Log {
        fn new() -> Self {
            let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
            let path = dir.path().join("activity.jsonl");
            let task = Task {
                key: "k1".into(),
                role: "agent".into(),
                goal: PLANTED.into(),
                directory: "/planted".into(),
                returns: Vec::new(),
                ceiling: 100,
                deadline: 1800,
            };
            let activity = Activity::create(&path, "code", 64, &task).unwrap();
            Self {
                path,
                activity,
                _dir: dir,
            }
        }

        fn note(&mut self, event: Progress) {
            self.activity.note(&event).unwrap();
        }

        fn turn(&mut self, turn: i64, units: i64, input: i64, output: i64) {
            self.note(Progress::Reserved { turn, ceiling: 50 });
            self.note(Progress::Charged(Usage {
                units,
                input,
                output,
                turns: turn,
                thinking: (turn == 2).then_some(12),
            }));
        }

        fn call(&mut self, action: Action) {
            self.note(Progress::Tool {
                tool: action.tool(),
                target: action.target().to_owned(),
                to: None,
            });
        }

        fn observe(&mut self, ok: bool) {
            let output = PLANTED.into();
            self.note(Progress::Observed { ok, output });
        }

        fn text(&self) -> String {
            String::from_utf8(read(&self.path).unwrap()).unwrap()
        }

        /// Every line without its time, which has to run forward.
        fn events(&self) -> Vec<Value> {
            let mut last = 0;
            self.text()
                .lines()
                .map(|line| {
                    let mut line: Value = serde_json::from_str(line).unwrap();
                    let at = line["at"].as_i64().unwrap();
                    assert!(at >= last && at > 1_700_000_000_000);
                    last = at;
                    assert_eq!(line.as_object().unwrap().len(), 2);
                    line["event"].take()
                })
                .collect()
        }
    }

    fn read_file(path: &str) -> Action {
        Action::ReadFile {
            path: path.into(),
            offset: 0,
            limit: 1,
        }
    }

    #[test]
    fn a_read_a_failed_edit_and_a_finish() {
        let mut log = Log::new();
        log.turn(1, 11, 91, 9);
        log.call(read_file("src/main.rs"));
        assert_eq!(log.events().len(), 4);
        log.observe(true);
        log.turn(2, 36, 210, 25);
        log.call(Action::EditFile {
            path: "src/main.rs".into(),
            before: PLANTED.into(),
            after: "b".into(),
        });
        log.observe(false);
        log.turn(3, 40, 300, 30);
        log.note(Progress::Completed(Fields::new()));
        log.activity.leave().unwrap();
        finish(&log.path, "completed").unwrap();
        let (read, edit) = ("read_file", "edit_file");
        let target = json!({"path":"src/main.rs"});
        assert_eq!(
            log.events(),
            [
                json!({"run_begun":{"model":"code","limits":{"turns":64,"cents":100,"deadline":1800}}}),
                json!({"turn_begun":{"turn":1}}),
                json!({"turn_ended":{"turn":1,"input":91,"output":9,"thinking":null,"cents":0.0011}}),
                json!({"tool_begun":{"turn":1,"call":1,"tool":read,"target":target}}),
                json!({"tool_ended":{"turn":1,"call":1,"tool":read,"target":target,"ok":true,"exit":null}}),
                json!({"turn_begun":{"turn":2}}),
                json!({"turn_ended":{"turn":2,"input":119,"output":16,"thinking":12,"cents":0.0025}}),
                json!({"tool_begun":{"turn":2,"call":2,"tool":edit,"target":target}}),
                json!({"tool_ended":{"turn":2,"call":2,"tool":edit,"target":target,"ok":false,"exit":null}}),
                json!({"turn_begun":{"turn":3}}),
                json!({"turn_ended":{"turn":3,"input":90,"output":5,"thinking":null,"cents":0.0004}}),
                json!({"run_ended":{"reason":"completed"}}),
            ]
        );
        let mode = fs::metadata(&log.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_worker_killed_between_two_calls_leaves_whole_lines() {
        let mut log = Log::new();
        log.turn(1, 11, 91, 9);
        log.call(read_file("a"));
        log.observe(true);
        log.note(Progress::Reserved {
            turn: 2,
            ceiling: 50,
        });
        let written = log.text();
        assert_eq!(written.lines().count(), 6);
        // A reader meets the next line while it is being written.
        let mut file = File::options().append(true).open(&log.path).unwrap();
        file.write_all(b"{\"at\":1").unwrap();
        assert_eq!(log.text(), written);
        finish(&log.path, "stopped").unwrap();
        let ended = log.text();
        assert!(ended.starts_with(&written));
        assert_eq!(log.events().len(), 7);
        assert_eq!(log.events()[6], json!({"run_ended":{"reason":"stopped"}}));
        assert_eq!(fs::read(&log.path).unwrap(), ended.as_bytes());
    }

    #[test]
    fn a_full_record_still_tells_the_end() {
        let mut log = Log::new();
        for turn in 1..=300 {
            log.turn(turn, turn * 11, turn * 91, turn * 9);
            log.call(read_file("a"));
            log.observe(true);
        }
        log.activity.leave().unwrap();
        assert_eq!(log.events().len(), 999);
        assert_eq!(log.events()[998], json!("full"));
        finish(&log.path, "turn-limit").unwrap();
        assert_eq!(log.events().len(), 1000);
        assert_eq!(
            log.events()[999],
            json!({"run_ended":{"reason":"turn-limit"}})
        );
    }

    /// The engine ends a run whose tools only break. The reader sees why.
    #[test]
    fn a_run_whose_tools_break_tells_it_at_its_end() {
        let mut log = Log::new();
        for turn in 1..=3 {
            log.turn(turn, turn * 11, turn * 91, turn * 9);
            log.call(read_file("a"));
            log.observe(false);
        }
        log.activity.leave().unwrap();
        finish(&log.path, "sandbox-failed").unwrap();
        let ended = json!({"run_ended":{"reason":"sandbox-failed"}});
        assert_eq!(log.events().last(), Some(&ended));
    }

    #[test]
    fn a_planted_text_reaches_no_line() {
        let mut log = Log::new();
        log.turn(1, 11, 91, 9);
        log.note(Progress::Delta(PLANTED.into()));
        let planted = || PLANTED.to_string();
        for action in [
            Action::Search {
                path: "src".into(),
                query: planted(),
            },
            Action::EditFile {
                path: "a".into(),
                before: planted(),
                after: planted(),
            },
            Action::WriteFile {
                path: "b".into(),
                content: planted(),
            },
            read_file(&format!("/etc/{PLANTED}")),
            read_file(&format!("a\n{PLANTED}")),
            read_file(&PLANTED.repeat(60_000)),
            read_file(&format!("a\u{202e}{PLANTED}")),
        ] {
            log.call(action);
            log.observe(true);
        }
        log.note(Progress::Completed(Fields::from([(
            planted(),
            Given::Text(planted()),
        )])));
        let sentence = || format!("{PLANTED} is no name");
        log.note(Progress::Refused {
            call: Some((Tool::WriteFile, format!("../{PLANTED}"))),
            reason: sentence(),
            fault: None,
            why: PLANTED.into(),
        });
        log.note(Progress::Refused {
            call: None,
            reason: sentence(),
            fault: None,
            why: PLANTED.into(),
        });
        log.activity.leave().unwrap();
        finish(&log.path, &sentence()).unwrap();
        assert!(!log.text().contains(PLANTED));
        let events = log.events();
        assert_eq!(events.len(), 21);
        assert_eq!(events[3], json!({"remarked":{"turn":1}}));
        let target = |i: usize| events[i]["tool_begun"]["target"].clone();
        assert_eq!(
            [4, 6, 8, 10, 12, 14, 16].map(target),
            [
                json!({"path":"src"}),
                json!({"path":"a"}),
                json!({"path":"b"}),
                json!("outside"),
                json!("unprintable"),
                json!("unprintable"),
                json!("unprintable"),
            ]
        );
        assert_eq!(
            events[18..],
            [
                json!({"tool_denied":{"turn":1,"call":8,"tool":"write_file","target":"outside","fault":null,"reason":"refused"}}),
                json!({"tool_denied":{"turn":1,"call":null,"tool":null,"target":null,"fault":null,"reason":"refused"}}),
                json!({"run_ended":{"reason":"worker-failed"}}),
            ]
        );
    }

    #[test]
    fn a_refused_call_keeps_the_name_of_its_reason_however_the_run_ends() {
        for (reason, end) in [
            ("tool-denied", "tool-denied"),
            ("invalid-call", "deadline"),
            ("invalid-call", "stopped"),
        ] {
            let mut log = Log::new();
            log.turn(1, 11, 91, 9);
            log.note(Progress::Refused {
                call: Some((Tool::WriteFile, "b".into())),
                reason: reason.into(),
                fault: None,
                why: "this tool is not offered".into(),
            });
            let denied = json!({"tool_denied":{"turn":1,"call":1,"tool":"write_file","target":{"path":"b"},"fault":null,"reason":reason}});
            assert_eq!(log.events().last(), Some(&denied));
            // A stopped worker is gone before the engine returns.
            if end != "stopped" {
                log.activity.leave().unwrap();
            }
            finish(&log.path, end).unwrap();
            let ended = json!({"run_ended":{"reason":end}});
            assert_eq!(log.events()[3..], [denied, ended]);
        }
    }

    #[test]
    fn a_refused_argument_leaves_its_kind_and_none_of_its_text() {
        let mut log = Log::new();
        log.turn(1, 11, 91, 9);
        let edit = |before: &str, after: &str| Action::EditFile {
            path: "a".into(),
            before: before.into(),
            after: after.into(),
        };
        let nothing = Action::ReadFile {
            path: "a".into(),
            offset: 0,
            limit: 0,
        };
        let search = Action::Search {
            path: "a".into(),
            query: " ".into(),
        };
        for (action, kind) in [
            (read_file(" "), "empty_path"),
            (read_file(&format!("/etc/{PLANTED}")), "absolute_path"),
            (read_file(&format!("../{PLANTED}")), "parent_folder"),
            (read_file(&format!(".git/{PLANTED}")), "protected_folder"),
            (read_file(&format!("{PLANTED}/")), "extra_slash"),
            (nothing, "line_range"),
            (search, "empty_query"),
            (edit("", PLANTED), "empty_text"),
            (edit(PLANTED, PLANTED), "same_text"),
        ] {
            let Objection { fault, why } = action.objection().unwrap();
            log.note(Progress::Refused {
                call: Some((action.tool(), action.target().to_owned())),
                reason: "invalid-call".into(),
                fault,
                why,
            });
            let line = log.events().pop().unwrap();
            assert_eq!(line["tool_denied"]["fault"], kind);
        }
        assert!(!log.text().contains(PLANTED));
    }

    /// A worker of an earlier version wrote no `fault`.
    #[test]
    fn an_older_record_stays_readable() {
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let path = dir.path().join("activity.jsonl");
        let old = "{\"at\":1766480004100,\"event\":{\"tool_denied\":{\"call\":2,\"reason\":\"invalid-call\",\"target\":\"outside\",\"tool\":\"write_file\",\"turn\":2}}}\n";
        fs::write(&path, old).unwrap();
        assert_eq!(read(&path).unwrap(), old.as_bytes());
        finish(&path, "stopped").unwrap();
        let text = String::from_utf8(read(&path).unwrap()).unwrap();
        assert!(text.starts_with(old));
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn a_failed_check_and_a_charge_nobody_measured() {
        let mut log = Log::new();
        log.turn(1, 11, 91, 9);
        log.note(Progress::Tool {
            tool: Tool::RunCheck,
            target: "test".into(),
            to: None,
        });
        log.observe(false);
        log.note(Progress::Reserved {
            turn: 2,
            ceiling: 50,
        });
        log.activity.leave().unwrap();
        assert_eq!(
            log.events()[4..],
            [
                json!({"tool_ended":{"turn":1,"call":1,"tool":"run_check","target":{"check":"test"},"ok":false,"exit":null}}),
                json!({"turn_begun":{"turn":2}}),
                json!({"turn_ended":{"turn":2,"input":null,"output":null,"thinking":null,"cents":null}}),
            ]
        );
    }

    #[test]
    fn a_worker_that_never_began_has_only_its_end() {
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let path = dir.path().join("activity.jsonl");
        assert!(read(&path).unwrap().is_empty());
        finish(&path, "worker-failed").unwrap();
        assert_eq!(
            read(&path).unwrap().iter().filter(|b| **b == b'\n').count(),
            1
        );
    }
}
