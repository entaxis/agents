//! Local session summaries. Nothing drawn here enters a model prompt.
use super::super::{
    activity::{Kind, Step, duration},
    dollars, price,
};
use super::{
    Activity, Frame,
    Ink::{self, *},
    Layout, Line, Message, View, ask, attention, footer, line, transcript,
};
use agents_runtime::native::{live::*, repl::Need};
use std::time::Duration;

pub(in crate::native) struct SessionRow<'a> {
    pub agent: &'a str,
    pub model: &'a str,
    pub activity: &'a Activity,
    /// What the chat does or waits for. Empty while its reply says it all.
    pub state: String,
    pub log: &'a [Message],
    pub spent: i64,
    pub need: Need,
    pub active: bool,
}

fn phase(a: &Activity) -> Line {
    let (mark, tone) = if a.running() {
        (a.pulse(), Warning)
    } else {
        match a.label() {
            "Failed" => ('!', Error),
            "Done" => ('✓', Accent),
            "Cancelled" | "Limit reached" => ('×', Warning),
            _ => ('○', Quiet),
        }
    };
    line(&format!("{mark} {}", a.label()), tone)
}

pub(super) fn tokens(a: &Activity) -> String {
    if a.usage.turns == 0 && !a.running() {
        "—".into()
    } else if a.usage.turns == 0 {
        "Awaiting usage".into()
    } else {
        format!("{} in  {} out", a.usage.input, a.usage.output)
    }
}

/// The model calls of the prompt, and how many it may use.
fn calls(a: &Activity) -> String {
    if a.most > 0 {
        format!("{} of {}", a.calls, a.most)
    } else {
        a.calls.to_string()
    }
}

pub(super) fn metrics(a: &Activity) -> Vec<(&str, String)> {
    let mut values = vec![
        (
            "First text",
            a.first.map(duration).unwrap_or_else(|| "—".into()),
        ),
        ("Model calls", calls(a)),
        ("Tools", format!("{} · {} failed", a.tools, a.failed)),
    ];
    if a.peak_reads > 1 {
        values.push(("Peak parallel reads", a.peak_reads.to_string()));
    }
    if a.waited.as_secs() > 0 {
        values.push(("Waited for you", duration(a.waited)));
    }
    values.push(("Tokens", tokens(a)));
    let members = a.members.iter();
    values.extend(members.map(|m| (m.title.as_str(), m.state.clone())));
    values
}

pub(super) fn tone(step: &Step) -> Ink {
    match step.kind {
        _ if step.failed => Error,
        Kind::Model => Muted,
        Kind::Tool => Warning,
        Kind::Wait => Quiet,
    }
}

/// A step as its name, its place on the time of the turn and its duration.
fn bar(step: &Step, now: Duration, width: usize) -> Line {
    const CELLS: usize = 9;
    let time = line(&format!("{:>8}", duration(step.time(now))), Quiet);
    let room = width.saturating_sub(CELLS + time.width());
    let ink = if step.failed { Error } else { Body };
    let mut row = line(&step.name, ink).clipped(room.saturating_sub(1));
    row.add(&" ".repeat(room.saturating_sub(row.width())), Body);
    let cell = |at: Duration| {
        let part = at.as_secs_f32() / now.as_secs_f32().max(0.001);
        (part * CELLS as f32) as usize
    };
    let from = cell(step.start).min(CELLS - 1);
    let to = cell(step.end.unwrap_or(now)).clamp(from + 1, CELLS);
    row.add(&"·".repeat(from), Quiet);
    row.add(&"━".repeat(to - from), tone(step));
    row.add(&"·".repeat(CELLS - to), Quiet);
    row.0.extend(time.0);
    row
}

impl SessionRow<'_> {
    pub(super) fn title(&self) -> &str {
        if self.activity.title.is_empty() {
            "New chat"
        } else {
            &self.activity.title
        }
    }

    /// The text of a card: the state on one row, and the turn below it. A
    /// running turn shows its end, so that a card can be read along. A
    /// finished one shows the start of its reply. The text fades where it goes
    /// on, so each row has a strength.
    pub(super) fn text(&self, width: usize, most: usize) -> Vec<(Line, f32)> {
        let prompt = self.log.iter().rposition(|m| matches!(m, Message::User(_)));
        let turn = &self.log[prompt.map_or(0, |n| n + 1)..];
        let live = self.activity.running() && self.need != Need::Approval;
        let head;
        let part = if live {
            turn
        } else {
            let last = turn
                .iter()
                .rfind(|m| !matches!(m, Message::Tool(_) | Message::Summary(_)));
            match last {
                Some(Message::Agent(text)) => {
                    let start = text.split_inclusive('\n').take(2 * most).collect();
                    head = [Message::Agent(start)];
                    &head[..]
                }
                Some(other) => std::slice::from_ref(other),
                None => &[],
            }
        };
        let mut lines = transcript(part, width, None).lines;
        // A row of table borders says nothing in a card, with a bullet or not.
        lines.retain(|row| {
            let border = |c| matches!(c, ' ' | '●' | '\u{2500}'..='\u{257f}');
            row.0.iter().any(|(c, _)| !border(*c))
        });
        let mut rows = Vec::new();
        // With one row, the live text says more than the state.
        if !self.state.is_empty() && !(live && most == 1 && !lines.is_empty()) {
            rows.push((line(&self.state, Quiet), 1.));
        }
        let room = most.saturating_sub(rows.len());
        let cut = lines.len() > room && room > 2;
        let skip = if live {
            lines.len().saturating_sub(room)
        } else {
            0
        };
        for (n, row) in lines.into_iter().skip(skip).take(room).enumerate() {
            let edge = if live { n } else { room - 1 - n };
            let strength = match edge {
                0 if cut => 0.4,
                1 if cut => 0.7,
                _ => 1.,
            };
            rows.push((row, strength));
        }
        if rows.is_empty() {
            rows.push((line("Enter to open this chat", Quiet), 1.));
        }
        rows
    }
}

/// How many rows of text each card gets. A page without an answer shows one.
pub(super) fn cards(rows: usize, fixed: usize, chats: usize) -> usize {
    let answer = ask(
        "cards",
        &[
            ("rows", V2_Int(rows as i64)),
            ("fixed", V2_Int(fixed as i64)),
            ("chats", V2_Int(chats as i64)),
        ],
    );
    answer
        .ok()
        .and_then(|fields| decode(fields.get(b"returns".as_slice())?).ok())
        .unwrap_or(1)
}

/// How many chats there are and how many of them run.
pub(in crate::native) fn chats(all: usize, running: usize) -> String {
    let plural = if all == 1 { "" } else { "s" };
    let running = match running {
        0 => "none".to_owned(),
        n => n.to_string(),
    };
    format!("{all} chat{plural}  ·  {running} running")
}

pub(super) fn counts(sessions: &[SessionRow<'_>]) -> String {
    let running = sessions.iter().filter(|s| s.activity.running()).count();
    chats(sessions.len(), running)
}

pub(super) fn spent(sessions: &[SessionRow<'_>], compact: bool) -> String {
    let sum = price(sessions.iter().map(|s| s.spent).sum());
    let whose = if compact { "" } else { " in all chats" };
    format!("{sum}{whose}")
}

/// The title of the activity panel. The overview shows the selected chat.
pub(super) fn heading(view: &View<'_>) -> String {
    match view.activity {
        _ if view.sessions.is_some() => format!("Activity · Chat {}", view.selected + 1),
        Some(a) if view.visited.is_some() && !a.title.is_empty() => {
            format!("Activity · {}", a.title)
        }
        _ => "Activity".into(),
    }
}

pub(super) const BUDGET: &str = "Chat budget";

/// A long name gives way to its value.
fn pair(label: &str, value: &str, width: usize) -> Line {
    let value = line(value, Body);
    let name = line(label, Quiet).clipped(width.saturating_sub(value.width() + 2));
    name.right(value, width)
}

fn budget(view: &View<'_>, width: usize) -> Line {
    let safe = view.budget.max(1);
    let chars = width.saturating_sub(13);
    let used = (view.spent.clamp(0, safe) * chars as i64 / safe) as usize;
    let held =
        ((view.spent + view.held.unwrap_or(0)).clamp(0, safe) * chars as i64 / safe) as usize;
    let mut row = line(&"━".repeat(used), Accent);
    row.add(&"━".repeat(held.saturating_sub(used)), Warning);
    row.add(&"─".repeat(chars.saturating_sub(held)), Quiet);
    row.right(
        line(
            &if view.spent > 0 && view.spent * 1000 < safe {
                "<0.1% used".into()
            } else {
                format!("{:.1}% used", view.spent as f64 * 100. / safe as f64)
            },
            Muted,
        ),
        width,
    )
}

pub(super) fn strip(view: &View<'_>, width: usize, height: usize) -> Vec<Line> {
    let mut lines = Vec::new();
    if let Some(a) = view.activity {
        let mut title = line("Activity  ", Strong);
        title.0.extend(phase(a).0);
        lines.push(title.right(line(&duration(a.elapsed()), Muted), width));
        let first = a.first.map(duration).unwrap_or_else(|| "—".into());
        lines.push(line(&tokens(a), Body).right(line(&format!("First {first}"), Quiet), width));
        let mut tools = line(&format!("Calls {}  Tools {}", calls(a), a.tools), Muted);
        if a.peak_reads > 1 && width >= 50 {
            tools.add(&format!("  ·  {} parallel reads", a.peak_reads), Accent);
        }
        if !a.members.is_empty() && width >= 50 {
            tools.add(&format!("  ·  {} sub-agents", a.members.len()), Accent);
        }
        lines.push(tools.right(
            line(
                &format!("{} failed", a.failed),
                if a.failed > 0 { Error } else { Quiet },
            ),
            width,
        ));
        if height > 3 {
            let mut trend = line("Turn times  ", Quiet);
            trend.add(&a.history(), Accent);
            lines.push(trend.right(
                line(
                    &format!("{} of {}", dollars(view.spent), dollars(view.budget)),
                    Body,
                ),
                width,
            ));
            lines.push(budget(view, width));
        }
    }
    lines.resize(height, Line::default());
    lines.into_iter().map(|l| l.clipped(width)).collect()
}

pub(super) fn sidebar(view: &View<'_>, lines: &mut [Line], width: usize, side: usize) {
    let Some(a) = view.activity else { return };
    let n = side - 3;
    let hide = if view.sessions.is_some() {
        ""
    } else {
        "Ctrl+T hide"
    };
    let mut panel = vec![
        line(&heading(view), Strong).right(line(hide, Quiet), n),
        Line::default(),
        phase(a).right(line(&duration(a.elapsed()), Muted), n),
    ];
    panel.extend(metrics(a).iter().map(|(name, value)| pair(name, value, n)));
    panel.extend([
        Line::default(),
        line(BUDGET, Strong),
        budget(view, n),
        pair("Used", &dollars(view.spent), n),
        pair("Limit", &dollars(view.budget), n),
    ]);
    if let Some(held) = view.held {
        panel.push(pair("Reserved", &dollars(held), n));
    }
    if a.times.len() > 1 {
        panel.push(Line::default());
        panel.push(line("Turn times", Strong));
        panel.push(line(&a.history(), Accent));
    }
    panel.push(Line::default());
    panel.push(line("Steps", Strong));
    let room = lines.len().saturating_sub(panel.len());
    if a.steps.is_empty() {
        panel.push(line("Send a prompt to begin", Quiet));
    }
    let skip = a.steps.len().saturating_sub(room);
    panel.extend(a.steps.iter().skip(skip).map(|s| bar(s, a.elapsed(), n)));
    panel.resize(lines.len(), Line::default());
    for (row, info) in lines.iter_mut().zip(panel) {
        row.add(&" ".repeat(width.saturating_sub(row.width())), Body);
        row.add(" │ ", Quiet);
        row.0.extend(info.clipped(n).0);
    }
}

pub(super) fn board(
    sessions: &[SessionRow<'_>],
    view: &View<'_>,
    layout: &Layout,
    rows: usize,
) -> Frame {
    let selected = view.selected;
    let notice = &view.background;
    let width = layout.width;
    let compact = layout.compact;
    let mut lines = vec![Line::default(); rows];
    let mut heading = super::brand();
    heading.add(" ", Body);
    heading.add(&layout.title, Strong);
    // A narrow page has no room for the access.
    let (counts, access) = (counts(sessions), view.access());
    let (mut state, below) = if compact {
        (Line::default(), counts)
    } else {
        (line(&counts, Muted), access)
    };
    if let Some(item) = &layout.attention {
        state.add("   ", Body);
        state.0.extend(attention(item).0);
    }
    lines[0] = heading.right(state, width);
    lines[1] = line(&below, Quiet).right(line(&spent(sessions, compact), Quiet), width);
    let top = if compact { 2 } else { 3 };
    let most = if compact {
        0
    } else {
        cards(rows - top - 2, 3, sessions.len())
    };
    let size = if compact { 2 } else { 3 + most };
    let visible = ((rows - top - 2) / size).max(1);
    let first = (selected + 1).saturating_sub(visible);
    let mut y = top;
    for (index, session) in sessions.iter().enumerate().skip(first).take(visible) {
        let a = session.activity;
        let chosen = index == selected;
        let mut name = line(if chosen { "› " } else { "  " }, Accent);
        name.add(&format!("{:02} ", index + 1), Quiet);
        match session.need {
            Need::None => {}
            Need::Reply => name.add("● ", Accent),
            Need::Failure => name.add("● ", Error),
            Need::Approval => name.add("● ", Warning),
        }
        let status = phase(a);
        name.add(session.title(), if chosen { Strong } else { Body });
        let name = name.clipped(width.saturating_sub(status.width() + 2));
        lines[y] = name.right(status, width);
        let mut route = line(
            &format!("   {} · {}", session.agent, session.model),
            if chosen { Muted } else { Quiet },
        );
        if !compact && session.active {
            route.add("  · current", Accent);
        }
        let mut detail = if a.title.is_empty() {
            String::new()
        } else {
            duration(a.elapsed())
        };
        if !compact && !a.title.is_empty() {
            detail = format!("{}  ·  {}  ·  {detail}", tokens(a), price(session.spent));
        }
        lines[y + 1] = route.right(line(&detail, Quiet), width);
        y += 2;
        if !compact {
            for (row, _) in session.text(width - 3, most) {
                let mut text = line("   ", Body);
                text.0.extend(row.0);
                lines[y] = text.clipped(width);
                y += 1;
            }
            y += 1;
        }
    }
    lines[rows - 2] = if !notice.is_empty() {
        line(notice, Warning).clipped(width)
    } else {
        line(&"─".repeat(width), Quiet)
    };
    lines[rows - 1] = footer(layout, "", Muted, width);
    Frame {
        lines,
        inset: layout.inset,
        ..Frame::default()
    }
}
