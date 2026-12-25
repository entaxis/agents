//! Timings are local monotonic observations. Tokens come only from the
//! gateway's cumulative charge for this prompt, never from counting text.
use super::{
    Duration, FORGOTTEN, Instant, LIMIT, Message, Progress, Result, permission, price, visible,
};
use agents_runtime::native::{
    Usage, delegate,
    protocol::{Tool, held, structure},
};
use std::collections::VecDeque;

pub(super) fn tool_label(tool: Tool, target: &str) -> String {
    format!("{}  {}", tool.name(), visible(target))
}

/// The command of a check. The session runs none and hands it to the user.
pub(super) fn handed(ok: bool, output: &str) -> Option<&str> {
    let command = output.strip_prefix("The app runs no checks. Run this yourself: ")?;
    (!ok).then_some(command)
}

/// The end of the row of an action that the user denied.
pub(super) const DENIED: &str = "  denied by you";

/// The user denied the action, so nothing ran and nothing failed.
pub(super) fn denied(ok: bool, output: &str) -> bool {
    !ok && output == "User denied this action. Do not retry it."
}

/// The tool said no, so nothing ran and nothing failed. The text says why.
pub(super) fn refused(ok: bool, output: &str) -> bool {
    !ok && (output.starts_with("Not done: ") || output == "path-denied")
}

/// The text of a tool result without the escape sequences of a program. A row
/// that a program wrote again shows its last state. Empty results have none.
fn printed(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '\u{1b}' => match rest.next() {
                Some('[') => {
                    rest.by_ref()
                        .find(|c| ('@'..='~').contains(c) || *c == '\n');
                }
                Some(']') => {
                    let end = rest
                        .by_ref()
                        .find(|c| matches!(c, '\u{7}' | '\u{1b}' | '\n'));
                    if end == Some('\u{1b}') {
                        rest.next();
                    }
                }
                _ => {}
            },
            '\r' if rest.peek().is_some_and(|c| *c != '\n') => {
                out.truncate(out.rfind('\n').map_or(0, |at| at + 1));
            }
            '\t' => out.push_str("    "),
            c => out.push(c),
        }
    }
    let out = visible(&out);
    let out = out.trim_end();
    (!out.trim().is_empty()).then(|| out.trim_start_matches('\n').to_owned())
}

pub(super) fn duration(t: Duration) -> String {
    if t.as_secs() >= 60 {
        format!("{}m {:02}s", t.as_secs() / 60, t.as_secs() % 60)
    } else if !t.is_zero() && t.as_millis() == 0 {
        "<1ms".into()
    } else if t.as_secs() == 0 {
        format!("{}ms", t.as_millis())
    } else {
        format!("{:.1}s", t.as_secs_f32())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Model,
    Tool,
    Wait,
}

/// One thing that the turn did, on the clock of the turn.
#[derive(Debug)]
pub(super) struct Step {
    pub kind: Kind,
    pub name: String,
    pub start: Duration,
    /// When a model call began to answer with text.
    pub text: Option<Duration>,
    pub end: Option<Duration>,
    pub failed: bool,
    pub cost: i64,
}

impl Step {
    pub fn time(&self, now: Duration) -> Duration {
        self.end.unwrap_or(now).saturating_sub(self.start)
    }
}

#[derive(Default)]
pub(super) struct Activity {
    pub title: String,
    started: Option<Instant>,
    ended: Option<Duration>,
    observed: Duration,
    /// The row in the log and the step of each tool that has no result yet.
    pending: VecDeque<(usize, usize)>,
    /// The tool that starts when the user allows it.
    held: Option<Step>,
    /// How long the turn waited for the user.
    pub waited: Duration,
    pub peak_reads: usize,
    pub first: Option<Duration>,
    pub usage: Usage,
    pub calls: i64,
    /// How many model calls the prompt may use.
    pub most: i64,
    pub tools: usize,
    pub failed: usize,
    pub phase: &'static str,
    pub steps: Vec<Step>,
    /// The sub-agents of the newest call of this turn.
    pub members: Vec<delegate::Row>,
    /// How long each prompt took, without the time it waited for the user.
    pub times: Vec<Duration>,
}

impl Activity {
    pub fn stamp(&mut self, at: Instant) {
        self.observed = self
            .started
            .map(|s| at.saturating_duration_since(s))
            .unwrap_or_default();
    }
    pub fn elapsed(&self) -> Duration {
        self.ended
            .or_else(|| self.started.map(|s| s.elapsed().max(self.observed)))
            .unwrap_or_default()
    }
    pub fn running(&self) -> bool {
        self.started.is_some() && self.ended.is_none()
    }
    pub fn label(&self) -> &'static str {
        if self.phase.is_empty() {
            "Ready"
        } else {
            self.phase
        }
    }
    pub fn pulse(&self) -> char {
        let tick = self.elapsed().as_millis() / 100;
        ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'][tick as usize % 10]
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn start(&mut self, prompt: &str) {
        let title = if self.title.is_empty() {
            prompt
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(128)
                .collect()
        } else {
            std::mem::take(&mut self.title)
        };
        *self = Self {
            started: Some(Instant::now()),
            title,
            times: std::mem::take(&mut self.times),
            phase: "Starting",
            ..Self::default()
        };
    }
    fn open(&mut self, kind: Kind, name: String) {
        self.steps.push(Step {
            kind,
            name,
            start: self.observed,
            text: None,
            end: None,
            failed: false,
            cost: 0,
        });
    }
    /// End what still runs. A vendor does not report the end of each tool.
    fn settle(&mut self, failed: bool) {
        for step in self.steps.iter_mut().filter(|step| step.end.is_none()) {
            step.end = Some(self.observed);
            step.failed = failed;
        }
    }
    fn call(&mut self) -> Option<&mut Step> {
        self.steps.iter_mut().rfind(|step| step.kind == Kind::Model)
    }
    pub fn text(&mut self) {
        self.phase = "Streaming";
        let at = self.observed;
        self.first.get_or_insert(at);
        if let Some(call) = self.call().filter(|call| call.end.is_none()) {
            call.text.get_or_insert(at);
        }
    }
    /// The turn stops for a decision of the user. Its tool has not started.
    pub fn ask(&mut self) {
        self.phase = permission::PHASE;
        if let Some((_, step)) = self.pending.back_mut() {
            self.held = self.steps.pop();
            *step += 1;
        }
        self.open(Kind::Wait, "Waiting for you".into());
    }
    /// The user decided, or the time to decide ran out. Returns the wait.
    pub fn resume(&mut self) -> Option<Duration> {
        let at = self.observed;
        let step = self.steps.last_mut()?;
        if step.kind != Kind::Wait || step.end.is_some() {
            return None;
        }
        step.end = Some(at);
        let wait = step.time(at);
        self.waited += wait;
        if let Some(tool) = self.held.take() {
            self.steps.push(Step { start: at, ..tool });
        }
        self.phase = "Tool";
        Some(wait)
    }
    pub fn observe(&mut self, event: &Progress, native: bool, log: &mut Vec<Message>) {
        match event {
            Progress::Reserved { turn, .. } => {
                self.calls = *turn;
                self.phase = "Waiting";
                self.settle(false);
                self.open(Kind::Model, format!("Model call {turn}"));
            }
            Progress::Charged(usage) => {
                self.phase = "Processing";
                let at = self.observed;
                let cost = usage.units - self.usage.units;
                self.usage = *usage;
                // A bill inside an open call is the one of its sub-agents.
                if native
                    && let Some(&(_, step)) = self.pending.front()
                    && let Some(step) = self.steps.get_mut(step)
                {
                    step.cost += cost;
                } else if let Some(call) = self.call() {
                    call.end.get_or_insert(at);
                    call.cost += cost;
                }
            }
            Progress::Tool { tool, target, .. } => {
                self.tools += 1;
                // Native emits all starts, then results in the same order.
                // A vendor can report a start without a matching result.
                if !native {
                    self.pending.clear();
                    self.settle(false);
                }
                self.pending.push_back((log.len(), self.steps.len()));
                if native
                    && matches!(
                        tool,
                        Tool::ListFiles | Tool::ReadFile | Tool::Search | Tool::Outline
                    )
                {
                    self.peak_reads = self.peak_reads.max(self.pending.len());
                }
                let label = tool_label(*tool, target);
                self.phase = "Tool";
                self.open(Kind::Tool, label.replacen("  ", " ", 1));
                log.push(Message::Tool(label.into()));
            }
            Progress::Observed { ok, output } => {
                // Without a decision the wait ends here, and nothing ran.
                self.resume();
                self.phase = "Processing";
                let command = handed(*ok, output);
                let denied = denied(*ok, output);
                let refused = refused(*ok, output);
                let failed = !ok && command.is_none() && !denied && !refused;
                self.failed += usize::from(failed);
                if let Some((index, step)) = self.pending.pop_front()
                    && let Some(Message::Tool(call)) = log.get_mut(index)
                    && let Some(step) = self.steps.get_mut(step)
                {
                    step.end = Some(self.observed);
                    step.failed = failed;
                    if let Some(command) = command {
                        call.text.push_str("  run it yourself");
                        call.command = Some(visible(command));
                        return;
                    }
                    if denied {
                        call.text.push_str(DENIED);
                        return;
                    }
                    let mark = if refused {
                        "refused"
                    } else if *ok {
                        "✓"
                    } else {
                        "failed"
                    };
                    let elapsed = duration(step.time(self.observed));
                    let outline = call.text.starts_with("outline  ");
                    let read = if outline { structure } else { held };
                    let read = read(output).filter(|_| *ok && native);
                    let (lines, text) = read.unwrap_or(("", output));
                    let gap = if lines.is_empty() { "" } else { "  " };
                    call.text
                        .push_str(&format!("  {mark}  {lines}{gap}{elapsed}"));
                    call.output = printed(text);
                    if !ok && let Some(text) = &call.output {
                        // The first line says why. An output with more stays.
                        let first = text.lines().next().unwrap_or_default();
                        let reason: String = first.chars().take(400).collect();
                        let whole = reason.len() == text.len();
                        call.reason = Some(reason);
                        call.output = call.output.take().filter(|_| !whole);
                    }
                }
            }
            Progress::Refused { call, why, .. } => {
                let label = match call {
                    Some((tool, target)) => {
                        self.tools += 1;
                        tool_label(*tool, target)
                    }
                    None => "reply  no valid call".into(),
                };
                self.phase = "Processing";
                self.open(Kind::Tool, label.replacen("  ", " ", 1));
                self.settle(false);
                let row = format!("{label}  refused  not run");
                let note = format!("Refused: {why}");
                // The same refusal again counts up on its row.
                if let [.., Message::Tool(call), Message::Note(last)] = &mut log[..]
                    && *last == note
                    && let Some(count) = call.text.strip_prefix(&row)
                {
                    let count = count.trim_start_matches("  ×").parse().unwrap_or(1);
                    call.text = format!("{row}  ×{}", count + 1);
                    return;
                }
                log.push(Message::Tool(row.into()));
                log.push(Message::Note(note));
            }
            Progress::Forgotten => log.push(Message::Note(FORGOTTEN.into())),
            Progress::Delegated(rows) => self.members = rows.rows.clone(),
            Progress::Delta(_)
            | Progress::Waiting { .. }
            | Progress::Completed(_)
            | Progress::OlderGateway
            | Progress::Sub { .. }
            | Progress::Prompt(_)
            | Progress::Answer(_)
            | Progress::Cut(_) => {}
        }
    }
    pub fn end(&mut self, result: &Result<String>) {
        self.resume();
        self.pending.clear();
        let elapsed = self.observed;
        if result.is_ok() && self.first.is_none() {
            self.first = Some(elapsed);
        }
        self.ended = Some(elapsed);
        if self.times.len() == 20 {
            self.times.remove(0);
        }
        self.times.push(elapsed.saturating_sub(self.waited));
        self.phase = match result {
            Ok(_) => "Done",
            Err(reason) if reason.starts_with("cancelled") => "Cancelled",
            Err(reason) if reason.starts_with(LIMIT) => "Limit reached",
            Err(_) => "Failed",
        };
        self.settle(self.phase == "Failed");
    }
    pub fn summary(&self) -> String {
        let mut text = duration(self.elapsed());
        if self.waited.as_secs() > 0 {
            text.push_str(&format!("  ·  {} waiting for you", duration(self.waited)));
        }
        if self.peak_reads > 1 {
            text.push_str(&format!("  ·  {} parallel reads", self.peak_reads));
        }
        if let Some(first) = self.first {
            text.push_str(&format!("  ·  first text {}", duration(first)));
        }
        if self.usage.turns > 0 {
            text.push_str(&format!(
                "  ·  {} in  {} out  ·  {}",
                self.usage.input,
                self.usage.output,
                price(self.usage.units)
            ));
        }
        text
    }
    pub fn history(&self) -> String {
        let max = self
            .times
            .iter()
            .map(Duration::as_micros)
            .max()
            .unwrap_or(1)
            .max(1);
        self.times
            .iter()
            .map(|t| ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][(t.as_micros() * 7 / max) as usize])
            .collect()
    }
}

#[test]
fn the_same_refusal_again_is_one_row_with_a_count() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Look");
    let mut refuse = |target: &str| {
        let event = Progress::Refused {
            call: Some((Tool::ReadFile, target.into())),
            reason: "tool-denied".into(),
            fault: None,
            why: "this request offered no tool".into(),
        };
        activity.observe(&event, true, &mut log);
    };
    for target in ["a", "a", "a", "b"] {
        refuse(target);
    }
    let rows: Vec<_> = log
        .iter()
        .filter_map(|message| match message {
            Message::Tool(call) => Some(call.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        rows,
        [
            "read_file  a  refused  not run  ×3",
            "read_file  b  refused  not run"
        ]
    );
    assert_eq!(log.len(), 4);
    assert_eq!((activity.tools, activity.failed), (4, 0));
}

#[test]
fn timing_and_usage_follow_worker_events_across_turns() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Read sample.txt");
    let start = activity.started.unwrap();
    for turn in 1..=2 {
        activity.observe(&Progress::Reserved { turn, ceiling: 100 }, true, &mut log);
        activity.observe(
            &Progress::Charged(Usage {
                units: 7 * turn,
                input: 30 * turn,
                output: 4 * turn,
                turns: turn,
                thinking: None,
            }),
            true,
            &mut log,
        );
    }
    activity.stamp(start + Duration::from_millis(24));
    activity.text();
    activity.stamp(start + Duration::from_millis(85));
    activity.text();
    activity.end(&Ok("ok".into()));
    assert_eq!(activity.calls, 2);
    assert_eq!(
        activity.summary(),
        "85ms  ·  first text 24ms  ·  60 in  8 out  ·  USD 0.000014"
    );
    activity.start("Explain that");
    assert_eq!(activity.first, None);
    assert_eq!(activity.usage.units, 0);
    activity.stamp(activity.started.unwrap() + Duration::from_millis(1));
    activity.end(&Err("cancelled".into()));
    assert_eq!(activity.title, "Read sample.txt");
    assert_eq!(activity.label(), "Cancelled");
    assert_eq!(activity.history(), "█▁");
    assert_eq!(activity.summary(), "1ms");
}

#[test]
fn the_wait_for_a_decision_is_no_time_of_the_tool() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Change the file");
    let start = activity.started.unwrap();
    let at = |ms| start + Duration::from_millis(ms);
    activity.stamp(at(10));
    let call = Progress::Reserved {
        turn: 1,
        ceiling: 100,
    };
    activity.observe(&call, true, &mut log);
    activity.stamp(at(900));
    let usage = Usage {
        units: 7,
        input: 30,
        output: 4,
        turns: 1,
        thinking: None,
    };
    activity.observe(&Progress::Charged(usage), true, &mut log);
    let tool = || Progress::Tool {
        tool: Tool::EditFile,
        target: "a.rs".into(),
        to: None,
    };
    let result = |ok| Progress::Observed {
        ok,
        output: String::new(),
    };
    activity.stamp(at(1000));
    activity.observe(&tool(), true, &mut log);
    activity.ask();
    assert_eq!(activity.label(), "Awaiting approval");
    activity.stamp(at(48_200));
    assert_eq!(activity.resume(), Some(Duration::from_millis(47_200)));
    assert_eq!(activity.resume(), None);
    activity.stamp(at(48_900));
    activity.observe(&result(false), true, &mut log);
    // Nobody decides on the next one.
    activity.observe(&tool(), true, &mut log);
    activity.ask();
    activity.stamp(at(50_900));
    activity.observe(&result(false), true, &mut log);
    activity.end(&Ok("ok".into()));

    let rows = log.iter().map(|message| match message {
        Message::Tool(call) => call.text.as_str(),
        _ => panic!("not a tool"),
    });
    let rows: Vec<_> = rows.collect();
    assert_eq!(
        rows,
        [
            "edit_file  a.rs  failed  700ms",
            "edit_file  a.rs  failed  0ms"
        ]
    );
    let now = activity.elapsed();
    let steps = activity.steps.iter();
    let steps: Vec<_> = steps
        .map(|step| (step.name.as_str(), step.time(now).as_millis(), step.cost))
        .collect();
    assert_eq!(
        steps,
        [
            ("Model call 1", 890, 7),
            ("Waiting for you", 47_200, 0),
            ("edit_file a.rs", 700, 0),
            ("Waiting for you", 2000, 0),
            ("edit_file a.rs", 0, 0),
        ]
    );
    assert_eq!(activity.times, [Duration::from_millis(1700)]);
    assert!(activity.summary().starts_with("50.9s  ·  49.2s waiting"));
}

#[test]
fn the_page_says_that_the_oldest_prompts_are_gone() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Go on");
    activity.observe(&Progress::Forgotten, true, &mut log);
    assert!(matches!(&log[..], [Message::Note(text)] if text == FORGOTTEN));
}

#[test]
fn a_check_is_handed_over_and_has_not_failed() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Run the tests");
    let output = "The app runs no checks. Run this yourself: task test";
    for ok in [false, true] {
        let tool = Progress::Tool {
            tool: Tool::RunCheck,
            target: "test".into(),
            to: None,
        };
        activity.observe(&tool, true, &mut log);
        let output = output.into();
        activity.observe(&Progress::Observed { ok, output }, true, &mut log);
    }
    let [Message::Tool(handed), Message::Tool(other)] = &log[..] else {
        panic!("not two tools")
    };
    assert_eq!(handed.text, "run_check  test  run it yourself");
    assert_eq!(handed.command.as_deref(), Some("task test"));
    assert_eq!(handed.output, None);
    assert_eq!(other.command, None);
    assert_eq!((activity.tools, activity.failed), (2, 0));
    assert!(activity.steps.iter().all(|step| !step.failed));
}

#[test]
fn a_denied_action_has_not_failed_and_a_refused_one_says_why() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Change the files");
    for output in [
        "User denied this action. Do not retry it.",
        "Not done: ask the user",
        "Not changed\nline 2",
    ] {
        let tool = Progress::Tool {
            tool: Tool::EditFile,
            target: "a.rs".into(),
            to: None,
        };
        activity.observe(&tool, true, &mut log);
        let (ok, output) = (false, output.into());
        activity.observe(&Progress::Observed { ok, output }, true, &mut log);
    }
    let rows = log.iter().map(|message| match message {
        Message::Tool(call) => (
            call.text.as_str(),
            call.reason.as_deref(),
            call.output.as_deref(),
        ),
        _ => panic!("not a tool"),
    });
    let rows: Vec<_> = rows.collect();
    let failed = "edit_file  a.rs  failed  0ms";
    assert_eq!(
        rows,
        [
            ("edit_file  a.rs  denied by you", None, None),
            (
                "edit_file  a.rs  refused  0ms",
                Some("Not done: ask the user"),
                None,
            ),
            (failed, Some("Not changed"), Some("Not changed\nline 2")),
        ]
    );
    let failures: Vec<_> = activity.steps.iter().map(|step| step.failed).collect();
    assert_eq!(failures, [false, false, true]);
    assert_eq!((activity.tools, activity.failed), (3, 1));
}

#[test]
fn program_output_keeps_its_text_and_no_escape_sequence() {
    let raw = "\n\u{1b}[1;31merror\u{1b}[0m: a\tb\r\n\u{1b}]8;;file://x\u{7}link\u{1b}]8;;\u{1b}\\ 1%\r 99%\n  done\n\n";
    assert_eq!(printed(raw).as_deref(), Some("error: a    b\n 99%\n  done"));
    assert_eq!(printed("\u{1b}[2K\r\n"), None);
}

#[test]
fn a_read_shows_its_lines_in_its_row_and_only_the_text_below() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("Read a.md");
    let results = [
        "[lines 1 to 2 of 3. The rest starts at offset 2]\none\ntwo",
        "[lines 3 to 3 of 3]\nthree",
        "[no line after offset 9. Lines in the file: 3]",
    ];
    for (native, output) in results
        .map(|output| (true, output))
        .into_iter()
        .chain([(false, "[lines 1 to 1 of 1]\na vendor wrote this")])
    {
        let tool = Progress::Tool {
            tool: Tool::ReadFile,
            target: "a.md".into(),
            to: None,
        };
        activity.observe(&tool, native, &mut log);
        let (ok, output) = (true, output.into());
        activity.observe(&Progress::Observed { ok, output }, native, &mut log);
    }
    let rows: Vec<_> = log
        .iter()
        .map(|message| match message {
            Message::Tool(call) => {
                let shown = call.output.as_deref().or(call.reason.as_deref());
                (call.text.as_str(), shown.unwrap())
            }
            _ => panic!("not a tool"),
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("read_file  a.md  ✓  lines 1 to 2 of 3  0ms", "one\ntwo"),
            ("read_file  a.md  ✓  lines 3 to 3 of 3  0ms", "three"),
            ("read_file  a.md  ✓  0ms", results[2]),
            (
                "read_file  a.md  ✓  0ms",
                "[lines 1 to 1 of 1]\na vendor wrote this"
            ),
        ]
    );
}

#[test]
fn an_outline_shows_its_number_of_items_and_opens_like_a_read() {
    let mut activity = Activity::default();
    let mut log = Vec::new();
    activity.start("What is in a.rs?");
    let output = "[9 lines, 1.2 KiB, 2 items. Each row: lines, offset, limit, item]\n1 to 4  0  4  fn a()\n6 to 9  5  4  fn b()";
    let none = "[9 lines, 80 B. There is no outline for this type of file. Read it with read_file]";
    for (native, tool, ok, output) in [
        (true, Tool::Outline, true, output),
        (true, Tool::Outline, true, none),
        (true, Tool::Outline, false, "not-accessible"),
        // Only an outline speaks about items.
        (true, Tool::ReadFile, true, output),
        (false, Tool::Outline, true, output),
    ] {
        let target = "a.rs".into();
        let to = None;
        activity.observe(&Progress::Tool { tool, target, to }, native, &mut log);
        let output = output.into();
        activity.observe(&Progress::Observed { ok, output }, native, &mut log);
    }
    let rows: Vec<_> = log
        .iter()
        .map(|message| match message {
            Message::Tool(call) => {
                let shown = call.output.as_deref().or(call.reason.as_deref());
                (call.text.as_str(), shown.unwrap())
            }
            _ => panic!("not a tool"),
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "outline  a.rs  ✓  2 items  0ms",
                "1 to 4  0  4  fn a()\n6 to 9  5  4  fn b()"
            ),
            ("outline  a.rs  ✓  0ms", none),
            ("outline  a.rs  failed  0ms", "not-accessible"),
            ("read_file  a.rs  ✓  0ms", output),
            ("outline  a.rs  ✓  0ms", output),
        ]
    );
}

#[test]
fn native_reads_finish_on_their_own_rows_in_dispatch_order() {
    let mut activity = Activity::default();
    activity.start("Compare three files");
    let start = activity.started.unwrap();
    let mut log = vec![Message::User("Compare three files".into())];
    let read = |tool| Progress::Tool {
        tool,
        target: "src".into(),
        to: None,
    };
    for (ms, tool) in [(1, Tool::ListFiles), (3, Tool::ReadFile), (7, Tool::Search)] {
        activity.stamp(start + Duration::from_millis(ms));
        activity.observe(&read(tool), true, &mut log);
    }
    let results = [
        (11, true, "a.rs\nb.rs\n"),
        (15, false, "not-found"),
        (21, true, " \n"),
    ];
    for (ms, ok, output) in results {
        activity.stamp(start + Duration::from_millis(ms));
        let output = output.into();
        activity.observe(&Progress::Observed { ok, output }, true, &mut log);
    }
    let rows: Vec<_> = log[1..]
        .iter()
        .map(|message| match message {
            Message::Tool(call) => (
                call.text.as_str(),
                call.output.as_deref().or(call.reason.as_deref()),
            ),
            _ => panic!("not a tool"),
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("list_files  src  ✓  10ms", Some("a.rs\nb.rs")),
            ("read_file  src  failed  12ms", Some("not-found")),
            ("search  src  ✓  14ms", None),
        ]
    );
    assert_eq!((activity.tools, activity.failed), (3, 1));
    activity.observe(&read(Tool::ReadFile), true, &mut log);
    activity.end(&Err("cancelled".into()));
    assert!(activity.pending.is_empty());
    assert!(activity.summary().contains("3 parallel reads"));

    activity.start("Next");
    for _ in 0..3 {
        activity.observe(&read(Tool::ReadFile), false, &mut log);
    }
    assert_eq!(activity.pending.len(), 1);
    assert!(!activity.summary().contains("parallel"));
    activity.start("Fresh");
    assert!(activity.pending.is_empty());
}
