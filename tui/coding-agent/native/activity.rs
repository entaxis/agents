//! Timings are local monotonic observations. Tokens come only from the
//! gateway's cumulative charge for this prompt, never from counting text.
use super::{Duration, Instant, Progress, Result, dollars};
use agents_runtime::native::Usage;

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
    tool: Option<Duration>,
    pub first: Option<Duration>,
    pub last_tool: Option<Duration>,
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
    pub fn observe(&mut self, event: &Progress) {
        match event {
            Progress::Reserved { turn, .. } => {
                self.calls = *turn;
                self.record("Waiting", format!("Model call {turn}"));
            }
            Progress::Charged(usage) => {
                self.usage = *usage;
                self.record("Processing", "Usage received".into());
            }
            Progress::Tool { tool, .. } => {
                self.tools += 1;
                self.tool = Some(self.observed);
                self.last_tool = None;
                self.record("Tool", tool.name().into());
            }
            Progress::Observed { ok } => {
                self.last_tool = self.tool.take().map(|t| self.observed.saturating_sub(t));
                self.failed += usize::from(!ok);
                self.record(
                    "Processing",
                    if *ok { "Tool completed" } else { "Tool failed" }.into(),
                );
            }
            Progress::Delta(_) | Progress::Completed(_) => {}
        }
    }
    pub fn end(&mut self, result: &Result<String>) {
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
    activity.start("Read sample.txt");
    let start = activity.started.unwrap();
    for turn in 1..=2 {
        activity.observe(&Progress::Reserved { turn, ceiling: 100 });
        activity.observe(&Progress::Charged(Usage {
            units: 7 * turn,
            input: 30 * turn,
            output: 4 * turn,
            turns: turn,
        }));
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
