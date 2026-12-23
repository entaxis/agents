//! Timings are local monotonic observations. Tokens come only from the
//! gateway's cumulative charge for this prompt, never from counting text.
use super::{Duration, Instant, Message, Progress, Result, dollars, visible};
use agents_runtime::native::{Usage, protocol::Tool};
use std::collections::VecDeque;

pub(super) fn tool_label(tool: Tool, target: &str) -> String {
    format!("{}  {}", tool.name(), visible(target))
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

#[derive(Default)]
pub(super) struct Activity {
    pub title: String,
    started: Option<Instant>,
    ended: Option<Duration>,
    observed: Duration,
    pending: VecDeque<(usize, Duration)>,
    pub peak_reads: usize,
    pub first: Option<Duration>,
    pub usage: Usage,
    pub calls: i64,
    pub tools: usize,
    pub failed: usize,
    pub phase: &'static str,
    pub events: Vec<(Duration, String)>,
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
            .or_else(|| self.started.map(|s| s.elapsed()))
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
            ..Self::default()
        };
        self.record("Starting", "Prompt sent".into());
    }
    fn record(&mut self, phase: &'static str, text: String) {
        self.phase = phase;
        if self.events.len() == 32 {
            self.events.remove(0);
        }
        self.events.push((self.observed, text));
    }
    pub fn text(&mut self) {
        if self.first.is_none() {
            self.first = Some(self.observed);
            self.record("Streaming", "First text".into());
        } else {
            self.phase = "Streaming";
        }
    }
    pub fn observe(&mut self, event: &Progress, native: bool, log: &mut Vec<Message>) {
        match event {
            Progress::Reserved { turn, .. } => {
                self.calls = *turn;
                self.record("Waiting", format!("Model call {turn}"));
            }
            Progress::Charged(usage) => {
                self.usage = *usage;
                self.record("Processing", "Usage received".into());
            }
            Progress::Tool { tool, target } => {
                self.tools += 1;
                // Native emits all starts, then results in the same order.
                // A vendor can report a start without a matching result.
                if !native {
                    self.pending.clear();
                }
                self.pending.push_back((log.len(), self.observed));
                if native && matches!(tool, Tool::ListFiles | Tool::ReadFile | Tool::Search) {
                    self.peak_reads = self.peak_reads.max(self.pending.len());
                }
                log.push(Message::Tool(tool_label(*tool, target).into()));
                self.record("Tool", tool.name().into());
            }
            Progress::Observed { ok, output } => {
                if let Some((index, start)) = self.pending.pop_front()
                    && let Some(Message::Tool(call)) = log.get_mut(index)
                {
                    let mark = if *ok { "✓" } else { "failed" };
                    let elapsed = duration(self.observed.saturating_sub(start));
                    call.text.push_str(&format!("  {mark}  {elapsed}"));
                    call.output = printed(output);
                }
                self.failed += usize::from(!ok);
                self.record(
                    "Processing",
                    if *ok { "Tool completed" } else { "Tool failed" }.into(),
                );
            }
            Progress::Refused { call, why } => {
                let label = match call {
                    Some((tool, target)) => {
                        self.tools += 1;
                        self.failed += 1;
                        tool_label(*tool, target)
                    }
                    None => "reply  no valid call".into(),
                };
                log.push(Message::Tool(format!("{label}  failed  not run").into()));
                log.push(Message::Note(format!("Refused: {why}")));
                self.record("Processing", "Reply refused".into());
            }
            Progress::Delta(_) | Progress::Completed(_) => {}
        }
    }
    pub fn end(&mut self, result: &Result<String>) {
        self.pending.clear();
        let elapsed = self.observed;
        if result.is_ok() && self.first.is_none() {
            self.first = Some(elapsed);
        }
        self.ended = Some(elapsed);
        if self.times.len() == 20 {
            self.times.remove(0);
        }
        self.times.push(elapsed);
        let phase = match result {
            Ok(_) => "Done",
            Err(reason) if reason.starts_with("cancelled") => "Cancelled",
            Err(_) => "Failed",
        };
        self.record(phase, phase.into());
    }
    pub fn summary(&self) -> String {
        let mut text = duration(self.elapsed());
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
                dollars(self.usage.units)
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
fn program_output_keeps_its_text_and_no_escape_sequence() {
    let raw = "\n\u{1b}[1;31merror\u{1b}[0m: a\tb\r\n\u{1b}]8;;file://x\u{7}link\u{1b}]8;;\u{1b}\\ 1%\r 99%\n  done\n\n";
    assert_eq!(printed(raw).as_deref(), Some("error: a    b\n 99%\n  done"));
    assert_eq!(printed("\u{1b}[2K\r\n"), None);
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
            Message::Tool(call) => (call.text.as_str(), call.output.as_deref()),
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
