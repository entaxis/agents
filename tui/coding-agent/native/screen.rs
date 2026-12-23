//! Cell drawing for the interactive client. Repl.layout apportions the terminal.
//! All text, including paths and tool names, passes through the same cell writer.
mod markdown;
mod overview;
#[cfg(test)]
mod tests;

use super::activity::Activity;
use agents_runtime::native::live::*;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    queue,
    style::{Attribute, Color, SetAttribute, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
pub(super) use overview::SessionRow;
use serde::Deserialize;
use std::io::{self, Write};
use unicode_width::UnicodeWidthChar;

pub(super) enum Message {
    User(String),
    Agent(String),
    Tool(String),
    Note(String),
    Error(String),
    Summary(String),
}

pub(super) struct View<'a> {
    pub activity: Option<&'a Activity>,
    pub details: bool,
    pub spent: i64,
    pub budget: i64,
    pub held: Option<i64>,
    pub sessions: Option<&'a [SessionRow<'a>]>,
    pub background: String,
    pub agent: &'a str,
    pub model: &'a str,
    pub workspace: Option<&'a str>,
    pub read_only: bool,
    pub usage: &'a str,
    pub status: &'a str,
    pub messages: &'a [Message],
    pub draft: &'a str,
    pub cursor: usize,
    pub busy: bool,
    pub menu: &'a [String],
    pub selected: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Layout {
    width: usize,
    sidebar: usize,
    stats: usize,
    inset: usize,
    pane: usize,
    draft_limit: usize,
    menu_rows: usize,
    header_gap: usize,
    compact: bool,
    hints: String,
}

fn layout(cols: usize, rows: usize, menu: usize, details: bool) -> io::Result<Option<Layout>> {
    let (world, handle) = (V2_World(), V2_None());
    let repl = live_Repl_New(&Map_::default(), &Map_::default(), &world, &handle);
    let response = live_Repl_Call(
        &repl,
        &key("layout"),
        &Map_::default(),
        args(&[
            ("cols", V2_Int(cols as i64)),
            ("rows", V2_Int(rows as i64)),
            ("menu", V2_Int(menu as i64)),
            ("details", ValBool(details)),
        ]),
        &Map_::default(),
        &Val::default(),
        &world,
        &handle,
    );
    if &*response.outcome == b"refused" && &*response.refusal == b"too-small" {
        return Ok(None);
    }
    decode_record("live::ChatLayout", response.after)
        .map(Some)
        .map_err(|_| io::Error::other("invalid terminal layout"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    Body,
    Strong,
    Quiet,
    Accent,
    Muted,
    Warning,
    Error,
    Keyword,
    Literal,
    Number,
}
use Ink::*;

impl Ink {
    fn apply(self, out: &mut impl Write, colors: bool) -> io::Result<()> {
        queue!(out, SetAttribute(Attribute::Reset))?;
        let color = match self {
            Body | Strong => Color::Reset,
            Quiet => Color::AnsiValue(245),
            Accent => Color::AnsiValue(79),
            Literal => Color::AnsiValue(150),
            Muted => Color::AnsiValue(110),
            Warning | Number => Color::AnsiValue(221),
            Error => Color::AnsiValue(210),
            Keyword => Color::AnsiValue(177),
        };
        if colors && color != Color::Reset {
            queue!(out, SetForegroundColor(color))?;
        }
        if matches!(self, Strong | Accent | Error) {
            queue!(out, SetAttribute(Attribute::Bold))?;
        }
        Ok(())
    }
}

fn printable(ch: char) -> char {
    if ch.is_control()
        || matches!(ch, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    {
        '�'
    } else {
        ch
    }
}

fn cells(ch: char) -> usize {
    ch.width().unwrap_or(0)
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Line(Vec<(char, Ink)>);

fn line(text: &str, ink: Ink) -> Line {
    let mut row = Line::default();
    row.add(text, ink);
    row
}

impl Line {
    fn add(&mut self, text: &str, ink: Ink) {
        self.0.extend(text.chars().map(|c| (printable(c), ink)));
    }

    fn width(&self) -> usize {
        self.0.iter().map(|&(c, _)| cells(c)).sum()
    }

    fn clipped(mut self, width: usize) -> Self {
        if self.width() > width {
            let mut used = 0;
            let fit = self
                .0
                .iter()
                .take_while(|(c, _)| {
                    used += cells(*c);
                    used < width
                })
                .count();
            self.0.truncate(fit);
            if width > 0 {
                self.add("…", Quiet);
            }
        }
        self
    }

    fn right(mut self, rhs: Line, width: usize) -> Self {
        let total = self.width() + rhs.width();
        if total + 2 <= width {
            self.add(&" ".repeat(width - total), Body);
            self.0.extend(rhs.0);
        }
        self.clipped(width)
    }

    fn wrap(
        &self,
        out: &mut Vec<Line>,
        width: usize,
        prefix: Line,
        continuation: Line,
        words: bool,
    ) {
        let mut rest = self.0.as_slice();
        let mut row = prefix;
        loop {
            let mut used = row.width();
            let mut last_space = 0;
            let fit = rest
                .iter()
                .enumerate()
                .take_while(|(i, (c, _))| {
                    used += cells(*c);
                    if used > width {
                        return false;
                    }
                    if *c == ' ' {
                        last_space = i + 1;
                    }
                    true
                })
                .count();
            let count = if words && fit < rest.len() && last_space > 0 {
                last_space
            } else {
                fit
            };
            row.0.extend_from_slice(&rest[..count]);
            out.push(row);
            if count == 0 || count == rest.len() {
                break;
            }
            rest = &rest[count..];
            row = continuation.clone();
        }
    }
}

fn transcript(messages: &[Message], width: usize) -> Vec<Line> {
    let mut lines = Vec::new();
    for message in messages {
        if !lines.is_empty() && matches!(message, Message::User(_) | Message::Agent(_)) {
            lines.push(Line::default());
        }
        match message {
            Message::User(text) => {
                for (i, part) in text.split('\n').enumerate() {
                    let prefix = if i == 0 { "› " } else { "  " };
                    line(part, Strong).wrap(
                        &mut lines,
                        width,
                        line(prefix, Accent),
                        line("  ", Body),
                        true,
                    );
                }
            }
            Message::Agent(text) => markdown::render(text, width, &mut lines),
            Message::Summary(text) => lines.push(line(&format!("  {text}"), Quiet).clipped(width)),
            Message::Note(text) | Message::Error(text) => {
                let (prefix, ink) = if matches!(message, Message::Error(_)) {
                    ("! ", Error)
                } else {
                    ("· ", Quiet)
                };
                for part in text.split('\n') {
                    line(part, Body).wrap(
                        &mut lines,
                        width,
                        line(prefix, ink),
                        line("  ", Body),
                        true,
                    );
                }
            }
            Message::Tool(text) => {
                let mut row = line("  ↳ ", Quiet);
                row.add(text, Muted);
                lines.push(row.clipped(width));
            }
        }
    }
    lines
}

/// Preserve a character-indexed cursor even when the previous glyph used
/// two cells or a combining mark used none. A full row has no cursor cell.
fn editor(draft: &str, cursor: usize, width: usize) -> (Vec<Line>, (usize, usize)) {
    let mut lines = Vec::new();
    let mut row = line("› ", Accent);
    let mut x = 2;
    let mut point = None;
    for (i, c) in draft.chars().enumerate() {
        let size = cells(printable(c));
        if c != '\n' && x + size > width {
            lines.push(row);
            row = line("  ", Body);
            x = 2;
        }
        if i == cursor {
            point = Some((x, lines.len()));
        }
        if c == '\n' {
            lines.push(row);
            row = line("  ", Body);
            x = 2;
        } else {
            row.0.push((printable(c), Body));
            x += size;
        }
    }
    if x == width && point.is_none() {
        lines.push(row);
        row = line("  ", Body);
        x = 2;
    }
    let cursor = point.unwrap_or((x, lines.len()));
    lines.push(row);
    (lines, cursor)
}

fn welcome(area: &mut [Line], width: usize, compact: bool) {
    let entries = [
        ("/agent", "Choose an agent"),
        ("/model", "Select a route"),
        ("/agents", "Browse sessions"),
    ];
    let greeting = "What should we work on?";
    if area.len() < 5 {
        if let Some(row) = area.first_mut() {
            *row = line(greeting, Strong).clipped(width);
        }
        return;
    }
    let top = (area.len() - 5) / 2;
    let (left, mark) = if compact {
        (width.saturating_sub(25) / 2, ["", "", ""])
    } else {
        (
            width.saturating_sub(38) / 2,
            ["┏━      ━┓   ", "┃   ●    ┃   ", "┗━      ━┛   "],
        )
    };
    let indent = " ".repeat(left);
    let mut title = line(&indent, Body);
    title.add(&" ".repeat(mark[0].chars().count()), Body);
    title.add(greeting, Strong);
    area[top] = title.clipped(width);
    for (n, (cmd, label)) in entries.iter().enumerate() {
        let mut row = line(&indent, Body);
        row.add(mark[n], Accent);
        row.add(cmd, Muted);
        row.add(&" ".repeat(9 - cmd.len()), Body);
        row.add(label, Body);
        area[top + 2 + n] = row.clipped(width);
    }
}

#[derive(Default)]
struct Frame {
    lines: Vec<Line>,
    inset: usize,
    cursor: Option<(usize, usize)>,
    overflow: usize,
}

fn compose(
    view: &View<'_>,
    cols: usize,
    rows: usize,
    scroll: &mut usize,
    prior: usize,
) -> io::Result<Frame> {
    let Some(layout) = layout(
        cols,
        rows,
        view.menu.len(),
        view.details || view.sessions.is_some(),
    )?
    else {
        let mut frame = Frame::default();
        frame.lines.resize(rows, Line::default());
        if let Some(row) = frame.lines.first_mut() {
            *row = line("Enlarge terminal", Warning).clipped(cols.saturating_sub(1));
        }
        return Ok(frame);
    };
    if let Some(sessions) = view.sessions {
        let mut frame = overview::board(sessions, view, &layout, rows);
        if layout.sidebar > 0 {
            overview::sidebar(view, &mut frame.lines, layout.width, layout.sidebar);
        }
        return Ok(frame);
    }
    let width = layout.width;
    let mut header = line("[•]", Accent);
    let mut route = line(view.agent, Strong);
    route.add(" · ", Quiet);
    route.add(view.model, Muted);
    if width >= route.width() + 14 {
        header.add(" Entaxis", Strong);
    }
    if !view.background.is_empty()
        && width >= header.width() + view.background.chars().count() + route.width() + 5
    {
        header.add("   ", Body);
        header.add(&view.background, Accent);
    }
    let route = route.clipped(width.saturating_sub(header.width() + 2));
    let mut lines = vec![header.right(route, width)];
    lines.resize(1 + layout.header_gap, Line::default());

    let (mut draft, (x, y)) = editor(view.draft, view.cursor, width);
    if view.draft.is_empty() {
        let mut placeholder = line("› ", Accent);
        placeholder.add(
            if view.busy {
                "Waiting for reply…"
            } else {
                "Ask anything…"
            },
            Quiet,
        );
        draft[0] = placeholder.clipped(width);
    }
    let top = (y + 1).saturating_sub(layout.draft_limit);
    let draft = &draft[top..draft.len().min(top + layout.draft_limit)];
    let height = layout.pane - draft.len();
    let messages = if view.details && matches!(view.messages.last(), Some(Message::Summary(_))) {
        &view.messages[..view.messages.len() - 1]
    } else {
        view.messages
    };
    let log = transcript(messages, width);
    let overflow = log.len().saturating_sub(height);
    if *scroll != 0 {
        *scroll = scroll
            .saturating_add(overflow)
            .saturating_sub(prior)
            .min(overflow);
    }
    let start = overflow - *scroll;
    let offset = lines.len();
    lines.extend(log.into_iter().skip(start).take(height));
    lines.resize(offset + height, Line::default());
    if view.messages.is_empty() && view.menu.is_empty() {
        welcome(&mut lines[offset..], width, layout.compact);
    }
    if layout.stats > 0 {
        lines.extend(overview::strip(view, width, layout.stats));
    }
    let mut status = if *scroll != 0 {
        line(&format!("↑ {} rows above latest", *scroll), Muted)
    } else if view.busy {
        line(
            &format!("{} ", view.activity.map_or('◌', Activity::pulse)),
            Warning,
        )
    } else {
        Line::default()
    };
    if *scroll == 0 {
        if view.busy
            && let Some(activity) = view.activity
        {
            status.add(
                &format!("{}  ", super::activity::duration(activity.elapsed())),
                Muted,
            );
        }
        status.add(view.status, if view.busy { Warning } else { Quiet });
    }
    let access = match view.workspace {
        Some(path) => {
            let mode = if view.read_only { "read only" } else { "write" };
            format!("{} · {mode}", path.rsplit('/').next().unwrap_or(path))
        }
        None => "Chat only".to_owned(),
    };
    lines.push(status.right(line(&access, Quiet), width));
    let first = (view.selected + 1).saturating_sub(layout.menu_rows);
    for (n, item) in view
        .menu
        .iter()
        .enumerate()
        .skip(first)
        .take(layout.menu_rows)
    {
        let mut row = if n == view.selected {
            line("› ", Accent)
        } else {
            line("  ", Body)
        };
        row.add(item, if n == view.selected { Strong } else { Quiet });
        lines.push(row.clipped(width));
    }
    let rule = line(&"─".repeat(width), Quiet);
    lines.push(rule.clone());
    let cursor = (!view.busy).then_some((x + layout.inset, lines.len() + y - top));
    lines.extend_from_slice(draft);
    lines.push(rule);
    let hints = if view.busy {
        "Esc cancels   ^O agents   ^T stats"
    } else {
        &layout.hints
    };
    lines.push(line(hints, Quiet).right(line(view.usage, Quiet), width));
    if layout.sidebar > 0 {
        overview::sidebar(view, &mut lines, width, layout.sidebar);
    }
    Ok(Frame {
        lines,
        inset: layout.inset,
        cursor,
        overflow,
    })
}

pub(super) fn plain(view: &View<'_>, cols: usize, rows: usize) -> String {
    match compose(view, cols, rows, &mut 0, 0) {
        Ok(frame) => frame
            .lines
            .iter()
            .map(|row| {
                let mut text = " ".repeat(frame.inset);
                text.extend(row.0.iter().map(|&(c, _)| c));
                text.truncate(text.trim_end().len());
                text
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Err(e) => e.to_string(),
    }
}

#[derive(Default)]
pub(super) struct Painter {
    size: Option<(u16, u16)>,
    frame: Frame,
}

impl Painter {
    pub(super) fn draw(
        &mut self,
        view: &View<'_>,
        scroll: &mut usize,
        prior: usize,
    ) -> io::Result<usize> {
        let size = terminal::size()?;
        let frame = compose(view, size.0.into(), size.1.into(), scroll, prior)?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        self.paint(&mut out, size, frame)?;
        Ok(self.frame.overflow)
    }

    fn paint(&mut self, out: &mut impl Write, size: (u16, u16), frame: Frame) -> io::Result<()> {
        let colors = std::env::var_os("NO_COLOR").is_none();
        let resized = self.size != Some(size);
        let mut changed = false;
        for (index, row) in frame.lines.iter().enumerate() {
            if !resized && self.frame.lines.get(index) == Some(row) {
                continue;
            }
            if !changed {
                queue!(out, Hide)?;
                changed = true;
            }
            queue!(out, MoveTo(0, index as u16), Clear(ClearType::CurrentLine))?;
            if row.0.is_empty() {
                continue;
            }
            queue!(out, MoveTo(frame.inset as u16, index as u16))?;
            let mut ink = None;
            for &(ch, tone) in &row.0 {
                if ink != Some(tone) {
                    tone.apply(out, colors)?;
                    ink = Some(tone);
                }
                write!(out, "{ch}")?;
            }
            queue!(out, SetAttribute(Attribute::Reset))?;
        }
        if changed || frame.cursor != self.frame.cursor {
            if let Some((x, y)) = frame.cursor {
                queue!(out, MoveTo(x as u16, y as u16), Show)?;
            } else {
                queue!(out, Hide)?;
            }
            out.flush()?;
        }
        self.frame = frame;
        self.size = Some(size);
        Ok(())
    }
}
