//! The live display binds a View and the generated Repl.layout page.
//! Terminal cells and window shapes are separate projections of those inputs.
mod highlight;
mod markdown;
mod overview;
mod scroll;
mod settings;
mod sight;
#[cfg(test)]
mod tests;
mod theme;
#[cfg(feature = "gpu")]
pub(super) mod window;

use super::{activity::Activity, audio::Sound};
use agents_runtime::native::{audio::Phase, live::*, settings::Page as SettingsPage};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    queue,
    style::{Attribute, SetAttribute},
    terminal::{Clear, ClearType},
};
pub(super) use overview::{SessionRow, chats};
use scroll::Scrollbar;
use serde::{Deserialize, Deserializer, Serialize};
pub(super) use sight::sight;
use std::io::{self, Write};
pub(super) use theme::Theme;
use unicode_width::UnicodeWidthChar;

/// A tool call on one row, and what came back from it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Call {
    pub text: String,
    pub output: Option<String>,
    /// The command of a check, which the user runs.
    pub command: Option<String>,
    /// Why the call failed, in one line.
    pub reason: Option<String>,
    /// The sub-agent that this row is about, counted over all of the chat.
    pub subagent: Option<usize>,
    /// The row is about a sub-agent of a saved chat, which has no page.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub past: bool,
}

/// What a click on a row opens. Both count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Opens {
    /// The output of a tool call, among the calls that have one.
    Output(usize),
    /// The page of a sub-agent.
    Subagent(usize),
}

impl From<String> for Call {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

impl Call {
    fn failed(&self) -> bool {
        self.text.contains("  failed  ")
    }

    fn refused(&self) -> bool {
        self.text.contains("  refused  ")
    }

    /// The row is about a sub-agent, not about a call.
    #[cfg(feature = "gpu")]
    fn delegated(&self) -> bool {
        self.subagent.is_some() || self.past
    }

    /// `outputs` is the number of calls above this one that have an output.
    fn opens(&self, outputs: usize) -> Option<Opens> {
        let output = self.output.is_some().then_some(Opens::Output(outputs));
        self.subagent.map(Opens::Subagent).or(output)
    }
}

/// The part of an output that a page shows.
fn excerpt(output: &str, most: usize) -> (String, &str) {
    let total = output.lines().count();
    if total <= most {
        let plural = if total == 1 { "" } else { "s" };
        return (format!("{total} line{plural}"), output);
    }
    let end = output
        .match_indices('\n')
        .nth(most - 1)
        .map_or(output.len(), |(at, _)| at);
    (format!("first {most} of {total} lines"), &output[..end])
}

/// The indexes of the tool calls that have an output to read.
pub(super) fn outputs(messages: &[Message]) -> impl Iterator<Item = usize> + '_ {
    messages.iter().enumerate().filter_map(|(n, message)| {
        matches!(message, Message::Tool(call) if call.output.is_some()).then_some(n)
    })
}

/// A chat that was saved before a call kept its output holds one line for it.
fn saved<'de, D: Deserializer<'de>>(from: D) -> std::result::Result<Call, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Line(String),
        Call(Call),
    }
    Ok(match Saved::deserialize(from)? {
        Saved::Line(text) => text.into(),
        Saved::Call(call) => call,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Message {
    User(String),
    Agent(String),
    Tool(#[serde(deserialize_with = "saved")] Call),
    Proposal(String),
    Note(String),
    Error(String),
    Summary(String),
}

impl Message {
    /// One line that names this message. A proposal ends with its action.
    #[cfg(feature = "gpu")]
    fn headline(&self) -> &str {
        match self {
            Self::Proposal(text) => text.lines().last(),
            Self::Tool(call) => call.text.lines().next(),
            Self::User(text)
            | Self::Agent(text)
            | Self::Note(text)
            | Self::Error(text)
            | Self::Summary(text) => text.lines().next(),
        }
        .unwrap_or_default()
    }
}

pub(super) struct View<'a> {
    pub activity: Option<&'a Activity>,
    pub audio: Option<&'a Sound>,
    pub details: bool,
    pub spent: i64,
    pub budget: i64,
    pub held: Option<i64>,
    pub sessions: Option<&'a [SessionRow<'a>]>,
    /// The settings page covers the chat and the overview.
    pub settings: Option<&'a SettingsPage>,
    /// How many chats want something from the user.
    pub needs: usize,
    pub background: String,
    pub agent: &'a str,
    pub model: &'a str,
    pub workspace: Option<&'a str>,
    pub read_only: bool,
    pub usage: &'a str,
    pub status: &'a str,
    pub messages: &'a [Message],
    /// How many sub-agents the chat has.
    pub subagents: usize,
    /// The sub-agent whose messages these are.
    pub visited: Option<usize>,
    /// The open tool output, counted over the calls that have one.
    pub opened: Option<usize>,
    /// Bring the open output into view with this frame.
    pub reveal: bool,
    pub draft: &'a str,
    pub cursor: usize,
    pub busy: bool,
    pub approval: bool,
    pub menu: &'a [String],
    pub selected: usize,
    pub theme_picker: Option<usize>,
    pub ghost: &'a str,
}

impl View<'_> {
    fn access(&self) -> String {
        match self.workspace {
            Some(path) => {
                let mode = if self.read_only {
                    "read only"
                } else {
                    "ask before changes"
                };
                format!("{} · {mode}", path.rsplit('/').next().unwrap_or(path))
            }
            None => "Chat only".to_owned(),
        }
    }

    /// The message whose output is open.
    fn opened(&self) -> Option<usize> {
        outputs(self.messages).nth(self.opened?)
    }

    fn transcript(&self) -> &[Message] {
        if self.details && matches!(self.messages.last(), Some(Message::Summary(_))) {
            &self.messages[..self.messages.len() - 1]
        } else {
            self.messages
        }
    }
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum LivePage {
    Chat,
    Agents,
    Settings,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum PageFocus {
    Editor,
    Choices,
    Sessions,
    Palette,
    Waiting,
    Review,
    Settings,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum ScreenAction {
    Agents,
    Stats,
    Settings,
    Theme,
    Back,
    Create,
    Cancel,
    Send,
    Select,
    Save,
    Approve,
    Deny,
    Attend,
    Reset,
    Record,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
struct Button {
    action: ScreenAction,
    label: String,
    shortcut: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    command: String,
    label: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Layout {
    page: LivePage,
    focus: PageFocus,
    title: String,
    greeting: String,
    placeholder: String,
    welcome: Vec<Suggestion>,
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    toolbar: Vec<Button>,
    attention: Option<Button>,
    decisions: Vec<Button>,
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    primary: Button,
    lead: Option<String>,
    width: usize,
    sidebar: usize,
    stats: usize,
    inset: usize,
    pane: usize,
    draft_limit: usize,
    menu_rows: usize,
    header_gap: usize,
    compact: bool,
    hints: Vec<String>,
    more: Vec<String>,
}

/// The answer of a rule that needs no state.
fn ask(rule: &str, fields: &[(&str, Val)]) -> Result<Map_<Val>, String> {
    let (world, handle) = (V2_World(), V2_None());
    let repl = live_Repl_New(&Map_::default(), &Map_::default(), &world, &handle);
    let response = live_Repl_Call(
        &repl,
        &key(rule),
        &Map_::default(),
        args(fields),
        &Map_::default(),
        &Val::default(),
        &world,
        &handle,
    );
    if &*response.outcome == b"refused" {
        return Err(reason(&response.refusal));
    }
    Ok(response.after)
}

fn layout(view: &View<'_>, cols: usize, rows: usize) -> io::Result<Option<Layout>> {
    let subagents = match view.visited {
        Some(_) => "open",
        None if view.subagents > 0 => "some",
        None => "none",
    };
    let answer = ask(
        "layout",
        &[
            ("cols", V2_Int(cols as i64)),
            ("rows", V2_Int(rows as i64)),
            ("menu", V2_Int(view.menu.len() as i64)),
            ("details", ValBool(view.details)),
            ("browsing", ValBool(view.sessions.is_some())),
            ("busy", ValBool(view.busy)),
            ("palette", ValBool(view.theme_picker.is_some())),
            ("approval", ValBool(view.approval)),
            ("outputs", ValBool(outputs(view.messages).next().is_some())),
            ("needs", V2_Int(view.needs as i64)),
            ("settings", ValBool(view.settings.is_some())),
            (
                "resets",
                ValBool(view.settings.is_some_and(|page| page.asks)),
            ),
            ("subagents", member("live::Subagents", subagents)),
        ],
    );
    if answer.as_ref().is_err_and(|reason| reason == "too-small") {
        return Ok(None);
    }
    answer
        .and_then(|fields| decode_record("live::ChatLayout", fields))
        .map(Some)
        .map_err(|_| io::Error::other("invalid terminal layout"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    Ghost,
    Selected,
    Emphasis,
    Struck,
    Link,
}
use Ink::*;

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

/// A place that a reader looks for. Where two meet, the later kind wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Landmark {
    Prompt,
    Action,
    Failure,
}

impl Landmark {
    fn of(message: &Message) -> Option<Self> {
        match message {
            Message::User(_) => Some(Self::Prompt),
            Message::Proposal(_) => Some(Self::Action),
            Message::Error(_) => Some(Self::Failure),
            Message::Tool(call) if call.failed() => Some(Self::Failure),
            Message::Tool(call) if call.command.is_some() || call.refused() => Some(Self::Action),
            _ => None,
        }
    }

    fn ink(self) -> Ink {
        match self {
            Self::Prompt => Muted,
            Self::Action => Warning,
            Self::Failure => Error,
        }
    }
}

/// The marks on a track of `cells` for a log of `total` rows. Each place has
/// its row, its kind and what a click on the mark has to know.
fn chart(
    places: impl Iterator<Item = (usize, Landmark, usize)>,
    total: usize,
    cells: usize,
) -> Vec<Option<(Landmark, usize)>> {
    let mut marks = vec![None; cells];
    for (row, kind, target) in places {
        if let Some(mark) = marks.get_mut(row * cells / total.max(1)) {
            *mark = (*mark).max(Some((kind, target)));
        }
    }
    marks
}

struct Log {
    lines: Vec<Line>,
    /// The line of each row that opens something.
    calls: Vec<(usize, Opens)>,
    places: Vec<(usize, Landmark)>,
}

/// The wrapped messages.
fn transcript(messages: &[Message], width: usize, opened: Option<usize>) -> Log {
    let mut lines = Vec::new();
    let mut calls = Vec::new();
    let mut outputs = 0;
    let mut places = Vec::new();
    for (n, message) in messages.iter().enumerate() {
        if !lines.is_empty() && matches!(message, Message::User(_) | Message::Agent(_)) {
            lines.push(Line::default());
        }
        places.extend(Landmark::of(message).map(|kind| (lines.len(), kind)));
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
            Message::Proposal(text) => {
                for part in text.lines() {
                    line(part, proposal_ink(part)).wrap(
                        &mut lines,
                        width,
                        line("  ", Body),
                        line("    ", Body),
                        false,
                    );
                }
            }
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
            Message::Tool(call) => {
                let open = opened == Some(n);
                let opens = call.opens(outputs);
                let mark = match opens {
                    None => "  ↳ ",
                    Some(_) if open => "  ▾ ",
                    Some(_) => "  ▸ ",
                };
                let mut row = line(mark, if open { Accent } else { Quiet });
                row.add(&call.text, Muted);
                calls.extend(opens.map(|opens| (lines.len(), opens)));
                outputs += usize::from(call.output.is_some());
                lines.push(row.clipped(width));
                if let Some(reason) = &call.reason {
                    let indent = line("    ", Body);
                    line(reason, Body).wrap(&mut lines, width, indent.clone(), indent, true);
                }
                if let Some(output) = call.output.as_ref().filter(|_| open) {
                    let (size, text) = excerpt(output, 40);
                    lines.push(line(&format!("    {size}"), Quiet).clipped(width));
                    let rows = highlight::outline(&call.text, text)
                        .unwrap_or_else(|| text.lines().map(|part| vec![(part, Body)]).collect());
                    for parts in rows {
                        let mut row = line("    │ ", Quiet);
                        for (part, ink) in parts {
                            row.add(part, ink);
                        }
                        lines.push(row.clipped(width));
                    }
                }
                if let Some(command) = &call.command {
                    lines.push(line(&format!("    {command}"), Strong).clipped(width));
                }
            }
        }
    }
    Log {
        lines,
        calls,
        places,
    }
}

fn proposal_ink(part: &str) -> Ink {
    if part.starts_with("+ ") {
        Literal
    } else if part.starts_with("- ") {
        Error
    } else if part.starts_with("  ") {
        Body
    } else {
        Warning
    }
}

fn attention(item: &Button) -> Line {
    let mut text = line(&format!("● {} ", item.label), Warning);
    text.add(&item.shortcut, Quiet);
    text
}

/// The keys of this page, the cost, and the keys of every page. What has no
/// room is left out from the right.
fn footer(layout: &Layout, cost: &str, ink: Ink, width: usize) -> Line {
    let cost = line(cost, Quiet);
    let mut text = Line::default();
    for (n, hint) in layout.hints.iter().chain(&layout.more).enumerate() {
        let gap = match n {
            0 => "",
            _ if layout.compact => "  ",
            _ => "   ",
        };
        let next = line(&format!("{gap}{hint}"), ink);
        let taken = if n < layout.hints.len() {
            0
        } else {
            cost.width() + 2
        };
        if n > 0 && text.width() + next.width() + taken > width {
            break;
        }
        text.0.extend(next.0);
    }
    text.right(cost, width)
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

fn welcome(area: &mut [Line], layout: &Layout) {
    let width = layout.width;
    let greeting = &layout.greeting;
    if area.len() < 5 {
        if let Some(row) = area.first_mut() {
            *row = line(greeting, Strong).clipped(width);
        }
        return;
    }
    let top = (area.len() - 5) / 2;
    let (left, mark) = if layout.compact {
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
    for (n, entry) in layout.welcome.iter().enumerate().take(mark.len()) {
        let mut row = line(&indent, Body);
        row.add(mark[n], Accent);
        row.add(&entry.command, Muted);
        row.add(
            &" ".repeat(9usize.saturating_sub(entry.command.len())),
            Body,
        );
        row.add(&entry.label, Body);
        area[top + 2 + n] = row.clipped(width);
    }
}

#[derive(Default)]
struct Frame {
    lines: Vec<Line>,
    inset: usize,
    cursor: Option<(usize, usize)>,
    overflow: usize,
    bar: Scrollbar,
    /// The screen rows that open something, and what.
    calls: Vec<(usize, Opens)>,
    theme: Theme,
}

/// The options that a menu shows, from `first` on.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MenuPage {
    first: usize,
    shown: usize,
    more: Option<String>,
}

fn options(view: &View<'_>, layout: &Layout, rows: usize) -> MenuPage {
    let answer = ask(
        "options",
        &[
            ("menu", V2_Int(view.menu.len() as i64)),
            (
                "selected",
                V2_Int(view.theme_picker.unwrap_or(view.selected) as i64),
            ),
            ("rows", V2_Int(rows as i64)),
            ("palette", ValBool(layout.focus == PageFocus::Palette)),
        ],
    );
    answer
        .and_then(|fields| decode_record("live::MenuPage", fields))
        .unwrap_or(MenuPage {
            first: 0,
            shown: rows,
            more: None,
        })
}

fn menu_rows(view: &View<'_>, layout: &Layout) -> Vec<Line> {
    let selected = view.theme_picker.unwrap_or(view.selected);
    let page = options(view, layout, layout.menu_rows);
    let more = page.more.map(|text| line(&format!("  {text}"), Quiet));
    view.menu
        .iter()
        .enumerate()
        .skip(page.first)
        .take(page.shown)
        .map(|(i, item)| {
            let chosen = selected == i;
            let tone = if chosen { Selected } else { Quiet };
            let mut row = line(if chosen { "› " } else { "  " }, tone);
            let [command, help, key] = super::describe(item);
            let text = format!("{command:<11}{help:<19}{key}");
            row.add(text.trim_end(), tone);
            row.clipped(layout.width)
        })
        .chain(more.map(|row| row.clipped(layout.width)))
        .collect()
}

/// The recorder in one row: its state and, while it records, the level.
fn recorder(sound: &Sound) -> Line {
    let page = &sound.page;
    let (mark, ink) = match page.phase {
        Phase::Recording => ("● ", Error),
        Phase::Failed => ("! ", Error),
        _ => ("· ", Accent),
    };
    let mut row = line(mark, ink);
    if page.phase == Phase::Recording {
        let loud = (page.level as usize).div_ceil(10);
        row.add(&"▮".repeat(loud), Accent);
        row.add(&"▯".repeat(10 - loud), Quiet);
        row.add(" ", Body);
    }
    row.add(&page.line, if ink == Error { Strong } else { Quiet });
    row
}

fn anchor(scroll: &mut usize, prior: usize, overflow: usize) -> usize {
    if *scroll != 0 {
        *scroll = scroll
            .saturating_add(overflow)
            .saturating_sub(prior)
            .min(overflow);
    }
    overflow - *scroll
}

/// The mark of the app, or the sign that a program can use this client.
fn brand() -> Line {
    match super::drive::sign() {
        Some(sign) => line(&format!("[{sign}]"), Warning),
        None => line("[•]", Accent),
    }
}

fn compose(
    view: &View<'_>,
    cols: usize,
    rows: usize,
    scroll: &mut usize,
    prior: usize,
) -> io::Result<Frame> {
    let sound = view.audio.filter(|sound| !sound.page.line.is_empty());
    let Some(layout) = layout(
        view,
        cols,
        rows.saturating_sub(usize::from(sound.is_some())),
    )?
    else {
        let mut frame = Frame::default();
        frame.lines.resize(rows, Line::default());
        if let Some(row) = frame.lines.first_mut() {
            *row = match sound {
                Some(sound) => recorder(sound),
                None => line("Enlarge terminal", Warning),
            }
            .clipped(cols.saturating_sub(1));
        }
        return Ok(frame);
    };
    if layout.page != LivePage::Chat {
        let mut frame = if let Some(page) = view.settings {
            settings::board(page, view, &layout, rows)
        } else {
            let sessions = view
                .sessions
                .ok_or_else(|| io::Error::other("missing sessions"))?;
            overview::board(sessions, view, &layout, rows)
        };
        if layout.focus == PageFocus::Palette {
            let top = rows - layout.menu_rows - 2;
            frame.lines[top] = line(&layout.greeting, Strong).clipped(layout.width);
            for (row, item) in frame.lines[top + 1..]
                .iter_mut()
                .zip(menu_rows(view, &layout))
            {
                *row = item;
            }
        }
        if layout.sidebar > 0 {
            overview::sidebar(view, &mut frame.lines, layout.width, layout.sidebar);
        }
        return Ok(frame);
    }
    let width = layout.width;
    let mut header = brand();
    let mut route = line(view.agent, Strong);
    route.add(" · ", Quiet);
    route.add(view.model, Muted);
    let call = layout.attention.as_ref().map(attention);
    // On a small page the call for attention takes the place of the title.
    let taken = call.as_ref().map_or(0, |text| text.width() + 3);
    if width >= route.width() + 14 + taken {
        header.add(&format!(" {}", layout.title), Strong);
    }
    if let Some(text) = call {
        header.add("   ", Body);
        header.0.extend(text.0);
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
            &layout.placeholder,
            if layout.decisions.is_empty() {
                Quiet
            } else {
                Strong
            },
        );
        draft[0] = placeholder.clipped(width);
    } else if !view.ghost.is_empty() && view.cursor == view.draft.chars().count() && x < width {
        let suffix = line(view.ghost, Ghost).clipped(width - x);
        draft[y].0.extend(suffix.0);
    }
    let top = (y + 1).saturating_sub(layout.draft_limit);
    let draft = &draft[top..draft.len().min(top + layout.draft_limit)];
    let height = layout.pane - draft.len();
    let Log {
        lines: log,
        calls,
        places,
    } = transcript(view.transcript(), width, view.opened());
    let places = places.into_iter().map(|(row, kind)| (row, kind, row));
    let marks = chart(places, log.len(), height);
    let overflow = log.len().saturating_sub(height);
    let mut start = anchor(scroll, prior, overflow);
    let opened = view.opened.map(Opens::Output);
    if view.reveal
        && let Some(&(row, _)) = calls.iter().find(|(_, opens)| Some(*opens) == opened)
        // Its row, its size and the first lines.
        && !(start..(start + height).saturating_sub(5)).contains(&row)
    {
        start = row.saturating_sub(1).min(overflow);
        *scroll = overflow - start;
    }
    let offset = lines.len();
    let calls = calls
        .into_iter()
        .filter(|(row, _)| (start..start + height).contains(row))
        .map(|(row, call)| (offset + row - start, call))
        .collect();
    lines.extend(log.into_iter().skip(start).take(height));
    lines.resize(offset + height, Line::default());
    if view.messages.is_empty() && view.menu.is_empty() {
        welcome(&mut lines[offset..], &layout);
    }
    if layout.stats > 0 {
        lines.extend(overview::strip(view, width, layout.stats));
    }
    let mut status = if layout.focus == PageFocus::Palette {
        line(&layout.greeting, Strong)
    } else if *scroll != 0 {
        let mut text = line(&format!("↑ {} rows above latest", *scroll), Muted);
        if text.width() + 2 + scroll::LATEST.len() <= width {
            text.add(&format!("  {}", scroll::LATEST), Quiet);
        }
        text
    } else if view.busy {
        line(
            &format!("{} ", view.activity.map_or('◌', Activity::pulse)),
            Warning,
        )
    } else {
        Line::default()
    };
    if *scroll == 0 && view.theme_picker.is_none() {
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
    lines.extend(sound.map(|sound| recorder(sound).clipped(width)));
    lines.push(status.right(line(&view.access(), Quiet), width));
    lines.extend(menu_rows(view, &layout));
    let rule = line(&"─".repeat(width), Quiet);
    lines.push(rule.clone());
    let cursor =
        (layout.focus != PageFocus::Palette).then_some((x + layout.inset, lines.len() + y - top));
    lines.extend_from_slice(draft);
    lines.push(rule);
    lines.push(footer(&layout, view.usage, Quiet, width));
    if layout.sidebar > 0 {
        overview::sidebar(view, &mut lines, width, layout.sidebar);
    }
    Ok(Frame {
        lines,
        inset: layout.inset,
        cursor,
        overflow,
        bar: Scrollbar::new(
            layout.inset + width + usize::from(layout.sidebar > 0),
            offset,
            height,
            overflow,
            start,
            marks,
        ),
        calls,
        theme: Theme::default(),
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
    grab: Option<usize>,
    /// The row that a click chose.
    pub(super) chosen: Option<Opens>,
}

impl Painter {
    pub(super) fn draw(
        &mut self,
        view: &View<'_>,
        scroll: &mut usize,
        prior: usize,
        theme: Theme,
    ) -> io::Result<usize> {
        let size = super::drive::size()?;
        let mut frame = compose(view, size.0.into(), size.1.into(), scroll, prior)?;
        frame.theme = theme.effective(std::env::var_os("NO_COLOR").is_some());
        let mut out = io::BufWriter::new(io::stdout().lock());
        self.paint(&mut out, size, frame)?;
        Ok(self.frame.overflow)
    }

    fn paint(&mut self, out: &mut impl Write, size: (u16, u16), frame: Frame) -> io::Result<()> {
        let theme = frame.theme;
        let resized = self.size != Some(size) || theme != self.frame.theme;
        if resized || frame.overflow == 0 {
            self.grab = None;
        }
        let mut changed = false;
        for (index, row) in frame.lines.iter().enumerate() {
            let bar = frame.bar.cell(index);
            if !resized
                && self.frame.lines.get(index) == Some(row)
                && self.frame.bar.cell(index) == bar
            {
                continue;
            }
            if !changed {
                queue!(out, Hide)?;
                changed = true;
            }
            theme.apply(out, Body)?;
            queue!(out, MoveTo(0, index as u16), Clear(ClearType::CurrentLine))?;
            queue!(out, MoveTo(frame.inset as u16, index as u16))?;
            let mut ink = Body;
            for &(ch, tone) in &row.0 {
                if ink != tone {
                    theme.apply(out, tone)?;
                    ink = tone;
                }
                write!(out, "{ch}")?;
            }
            if let Some((x, mark, tone)) = bar {
                queue!(out, MoveTo(x as u16, index as u16))?;
                theme.apply(out, tone)?;
                write!(out, "{mark}")?;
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
