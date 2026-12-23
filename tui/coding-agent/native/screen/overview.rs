//! Local session summaries. Nothing drawn here enters a model prompt.
use super::super::{activity::duration, dollars};
use super::{Activity, Frame, Ink::*, Layout, Line, View, attention, line};
use agents_runtime::native::repl::Need;

pub(in crate::native) struct SessionRow<'a> {
    pub agent: &'a str,
    pub model: &'a str,
    pub activity: &'a Activity,
    pub last: String,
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
            "Cancelled" => ('×', Warning),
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

pub(super) fn metrics(a: &Activity) -> Vec<(&'static str, String)> {
    let mut values = vec![
        (
            "First text",
            a.first.map(duration).unwrap_or_else(|| "—".into()),
        ),
        ("Model calls", a.calls.to_string()),
        ("Tools", format!("{} · {} failed", a.tools, a.failed)),
    ];
    if a.peak_reads > 1 {
        values.push(("Peak parallel reads", a.peak_reads.to_string()));
    }
    values.push(("Tokens", tokens(a)));
    values
}

impl SessionRow<'_> {
    pub(super) fn title(&self) -> &str {
        if self.activity.title.is_empty() {
            "New chat"
        } else {
            &self.activity.title
        }
    }
}

pub(super) fn counts(sessions: &[SessionRow<'_>]) -> String {
    let running = sessions.iter().filter(|s| s.activity.running()).count();
    format!("{running} running")
}

fn pair(label: &str, value: &str, width: usize) -> Line {
    line(label, Quiet).right(line(value, Body), width)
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
        let mut tools = line(&format!("Calls {}  Tools {}", a.calls, a.tools), Muted);
        if a.peak_reads > 1 && width >= 50 {
            tools.add(&format!("  ·  {} parallel reads", a.peak_reads), Accent);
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
    let mut panel = vec![
        line("Activity", Strong).right(
            line(
                if view.sessions.is_some() {
                    "Selected chat"
                } else {
                    "^T hide"
                },
                Quiet,
            ),
            n,
        ),
        Line::default(),
        phase(a).right(line(&duration(a.elapsed()), Muted), n),
    ];
    panel.extend(metrics(a).iter().map(|(name, value)| pair(name, value, n)));
    panel.extend([
        Line::default(),
        line("Session budget", Strong),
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
    panel.push(line("Latest events", Strong));
    let room = lines.len().saturating_sub(panel.len());
    if a.events.is_empty() {
        panel.push(line("Send a prompt to begin", Quiet));
    }
    for (time, name) in a.events.iter().skip(a.events.len().saturating_sub(room)) {
        let mut row = line(&format!("{:>8}  ", duration(*time)), Quiet);
        row.add(
            name,
            if name.contains("fail") || name == "Failed" {
                Error
            } else {
                Body
            },
        );
        panel.push(row);
    }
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
    let mut heading = line("[•] ", Accent);
    heading.add(&layout.title, Strong);
    let mut state = line(&counts(sessions), Muted);
    match &layout.attention {
        // A narrow page has room for one of the two.
        Some(item) if compact => state = attention(item),
        Some(item) => {
            state.add("   ", Body);
            state.0.extend(attention(item).0);
        }
        None => {}
    }
    lines[0] = heading.right(state, width);
    let mut summary = line(
        &format!(
            "{} session{}",
            sessions.len(),
            if sessions.len() == 1 { "" } else { "s" }
        ),
        Quiet,
    );
    if !compact {
        summary.add(
            if view.workspace.is_some() {
                if view.read_only {
                    "  ·  read only"
                } else {
                    "  ·  ask before changes"
                }
            } else {
                "  ·  chat only"
            },
            Quiet,
        );
    }
    let spent = sessions.iter().map(|s| s.spent).sum();
    lines[1] = summary.right(line(&dollars(spent), Quiet), width);
    let top = if compact { 2 } else { 3 };
    let size = if compact { 2 } else { 4 };
    let visible = ((rows - top - 2) / size).max(1);
    let first = (selected + 1).saturating_sub(visible);
    for (index, session) in sessions.iter().enumerate().skip(first).take(visible) {
        let y = top + (index - first) * size;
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
            detail = format!("{}  ·  {}  ·  {detail}", tokens(a), dollars(session.spent));
        }
        lines[y + 1] = route.right(line(&detail, Quiet), width);
        if !compact {
            let last = super::markdown::brief(&session.last);
            lines[y + 2] = line(&format!("   {last}"), Quiet).clipped(width);
        }
    }
    lines[rows - 2] = if !notice.is_empty() {
        line(notice, Warning).clipped(width)
    } else {
        line(&"─".repeat(width), Quiet)
    };
    lines[rows - 1] = line(&layout.hints, Muted).clipped(width);
    Frame {
        lines,
        inset: layout.inset,
        ..Frame::default()
    }
}
