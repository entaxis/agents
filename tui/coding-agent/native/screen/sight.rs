//! The page as data, for a program in a person's place.
use super::{
    Landmark, LivePage, Message, Opens, PageFocus, SessionRow, SettingsPage, Theme, View, layout,
    overview, scroll::LATEST,
};
use agents_runtime::native::{
    drive::{Area, ChatEntry, Focus, Page, Part, Sight, Utterance, Voice},
    settings::Row,
};
use std::io;

/// A part that takes a click where it was drawn. It has the name that a
/// person reads on it, or its kind and number.
pub(in crate::native) type Drawn = (String, Area);

impl Opens {
    /// The name of a row that opens something.
    pub(super) fn name(self) -> String {
        match self {
            Self::Output(n) => format!("Output {}", n + 1),
            Self::Subagent(n) => format!("Sub-agent {}", n + 1),
        }
    }
}

/// The cells of a scrollbar that hold a mark, and the names of the marks.
pub(super) fn marks(track: &[Option<(Landmark, usize)>]) -> Vec<(usize, String)> {
    let kind = |mark: &Option<(Landmark, usize)>| mark.map(|(kind, _)| kind);
    let kinds: Vec<_> = track.iter().map(kind).collect();
    let mut names = Vec::new();
    for (at, kind) in kinds.iter().enumerate() {
        if let Some(name) = kind {
            let number = kinds[..=at].iter().filter(|k| *k == kind).count();
            names.push((at, format!("{name:?} mark {number}")));
        }
    }
    names
}

/// The parts that keys can use.
fn parts(view: &View<'_>, page: &super::Layout, below: usize, chats: usize) -> Vec<Part> {
    let part = |name: &str, focus: Option<Vec<String>>, press: Option<&str>| Part {
        name: name.into(),
        area: None,
        focus,
        press: press.map(str::to_owned),
    };
    let moves = |from: usize, to: usize| {
        let key = if to < from { "Up" } else { "Down" };
        Some(vec![key.to_owned(); from.abs_diff(to)])
    };
    let mut parts = Vec::new();
    if !matches!(page.focus, PageFocus::Palette | PageFocus::Sessions) {
        parts.push(part("editor", Some(Vec::new()), None));
    }
    if matches!(page.focus, PageFocus::Choices | PageFocus::Palette) {
        let selected = view.theme_picker.unwrap_or(view.selected);
        for (i, item) in view.menu.iter().enumerate() {
            parts.push(part(item, moves(selected, i), Some("Enter")));
        }
    }
    if page.focus == PageFocus::Sessions {
        for i in 0..chats {
            let name = format!("Chat {}", i + 1);
            parts.push(part(&name, moves(view.selected, i), Some("Enter")));
        }
    }
    if page.focus == PageFocus::Settings {
        for (i, row) in view.settings.iter().flat_map(|p| p.rows()).enumerate() {
            let press = row.setting.map(|_| "Enter");
            parts.push(part(&row.label, moves(view.selected, i), press));
        }
    }
    if below > 0 && page.focus != PageFocus::Palette {
        parts.push(part("Latest", None, Some(LATEST)));
    }
    let buttons = page.toolbar.iter().chain(&page.attention);
    for button in buttons.chain(&page.decisions) {
        parts.push(part(&button.label, None, Some(&button.shortcut)));
    }
    parts.push(part(
        &page.primary.label,
        None,
        Some(&page.primary.shortcut),
    ));
    parts
}

/// What takes a click comes first. A part that is out of view has no area, and
/// the keys still reach it. `pointer` tells that every other part has an area.
fn placed(known: Vec<Part>, drawn: &[Drawn], pointer: bool) -> Vec<Part> {
    let mut parts: Vec<_> = drawn
        .iter()
        .map(|(name, area)| {
            let part = known.iter().find(|p| p.name == *name);
            Part {
                name: name.clone(),
                area: Some(*area),
                focus: part.and_then(|p| p.focus.clone()),
                press: part.and_then(|p| p.press.clone()),
            }
        })
        .collect();
    let keyed = |p: &Part| !pointer || p.focus.is_some();
    let hidden = |p: &Part| keyed(p) && !drawn.iter().any(|(name, _)| *name == p.name);
    parts.extend(known.into_iter().filter(hidden));
    parts
}

/// The second part of a name is `Copy 2`, so a name always means one part.
fn unique(parts: &mut [Part]) {
    for at in (0..parts.len()).rev() {
        let (before, rest) = parts.split_at_mut(at);
        let same = before.iter().filter(|p| p.name == rest[0].name).count();
        if same > 0 {
            rest[0].name.push_str(&format!(" {}", same + 1));
        }
    }
}

/// The rows of the settings page as text, each with its value and its note.
fn rows(page: &SettingsPage) -> Vec<Utterance> {
    let row = |row: &Row| {
        let mut text = format!("{}  {}", row.label, row.value);
        if !row.note.is_empty() {
            text.push_str(&format!("  {}", row.note));
        }
        Utterance {
            voice: Voice::Note,
            text,
            part: Some(row.label.clone()),
        }
    };
    page.rows().map(row).collect()
}

/// What stands around the messages on a page with room for all of it.
fn labels(view: &View<'_>, page: &super::Layout, below: usize) -> Vec<String> {
    let mut labels = vec![page.title.clone()];
    let buttons = page.toolbar.iter().chain(&page.attention);
    let buttons = buttons.chain(&page.decisions).chain([&page.primary]);
    labels.extend(buttons.map(|button| button.label.clone()));
    labels.push([&page.hints[..], &page.more].concat().join("   "));
    if below > 0 {
        labels.push(format!("Latest  {LATEST}"));
    }
    labels.extend(super::options(view, page, page.menu_rows).more);
    if view.settings.is_some() {
        return labels;
    }
    labels.push(view.access());
    if let Some(sessions) = view.sessions {
        labels.extend([
            overview::counts(sessions),
            overview::spent(sessions, page.compact),
        ]);
    } else {
        labels.extend([view.background.clone(), view.usage.into()]);
        if view.draft.is_empty() {
            labels.push(page.placeholder.clone());
        }
        if view.messages.is_empty() && view.menu.is_empty() && view.draft.is_empty() {
            let welcome = page.welcome.iter();
            labels.extend(welcome.map(|item| format!("{}  {}", item.command, item.label)));
        }
    }
    if page.sidebar > 0
        && let Some(activity) = view.activity
    {
        labels.extend([overview::heading(view), overview::BUDGET.into()]);
        let values = overview::metrics(activity).into_iter();
        labels.extend(values.map(|(name, value)| format!("{name}  {value}")));
    }
    labels
}

/// The messages with what the page shows below their rows.
fn utterances(view: &View<'_>) -> Vec<Utterance> {
    let opened = view.opened();
    let mut outputs = 0;
    let utterance = |(n, message): (usize, &Message)| {
        let mut part = None;
        let (voice, text) = match message {
            Message::User(text) => (Voice::User, text.clone()),
            Message::Agent(text) => (Voice::Agent, text.clone()),
            Message::Proposal(text) => (Voice::Proposal, text.clone()),
            Message::Note(text) => (Voice::Note, text.clone()),
            Message::Error(text) => (Voice::Error, text.clone()),
            Message::Summary(text) => (Voice::Summary, text.clone()),
            Message::Tool(call) => {
                part = call.opens(outputs).map(Opens::name);
                outputs += usize::from(call.output.is_some());
                let open = call.output.as_ref().filter(|_| opened == Some(n));
                let below = call.reason.iter().chain(&call.command).chain(open);
                let rows: Vec<_> = std::iter::once(&call.text).chain(below).cloned().collect();
                (Voice::Tool, rows.join("\n"))
            }
        };
        Utterance { voice, text, part }
    };
    view.messages.iter().enumerate().map(utterance).collect()
}

fn entry(chat: &SessionRow<'_>) -> ChatEntry {
    let row = |line: super::Line| line.0.iter().map(|(c, _)| c).collect::<String>();
    let card: Vec<_> = chat.text(120, 8).into_iter().map(|(l, _)| row(l)).collect();
    ChatEntry {
        title: chat.title().into(),
        agent: chat.agent.into(),
        model: chat.model.into(),
        state: chat.activity.label().into(),
        card: card.join("\n"),
        running: chat.activity.running(),
        need: chat.need,
        active: chat.active,
    }
}

pub(in crate::native) fn sight(
    view: &View<'_>,
    theme: Theme,
    below: usize,
    chats: &[SessionRow<'_>],
    drawn: &[Drawn],
    pointer: bool,
) -> io::Result<Sight> {
    // Actions and focus do not depend on the size of the page.
    let page = layout(view, 120, 40)?.ok_or_else(|| io::Error::other("no page"))?;
    // Neither the overview nor the settings are a page of one chat.
    let board = page.page != LivePage::Chat;
    let below = if board { 0 } else { below };
    // The terminal takes no click while a palette is open.
    let drawn = if pointer || page.focus != PageFocus::Palette {
        drawn
    } else {
        &[]
    };
    let mut parts = placed(parts(view, &page, below, chats.len()), drawn, pointer);
    unique(&mut parts);
    // The terminal draws no button.
    let filled = pointer && !board && page.focus != PageFocus::Palette;
    Ok(Sight {
        labels: labels(view, &page, below),
        lead: page.lead.filter(|_| filled),
        page: match page.page {
            LivePage::Chat => Page::Chat,
            LivePage::Agents => Page::Agents,
            LivePage::Settings => Page::Settings,
        },
        focus: match page.focus {
            PageFocus::Editor => Focus::Editor,
            PageFocus::Choices => Focus::Choices,
            PageFocus::Sessions => Focus::Sessions,
            PageFocus::Palette => Focus::Palette,
            PageFocus::Waiting => Focus::Waiting,
            PageFocus::Review => Focus::Review,
            PageFocus::Settings => Focus::Settings,
        },
        theme: theme.name().into(),
        draft: if board { "" } else { view.draft }.into(),
        cursor: if board { 0 } else { view.cursor as i64 },
        status: if page.page == LivePage::Agents {
            view.background.as_str()
        } else {
            view.status
        }
        .into(),
        busy: view.busy && !board,
        review: view.approval && !board,
        messages: match (view.settings, board) {
            (Some(page), _) => rows(page),
            (None, true) => Vec::new(),
            (None, false) => utterances(view),
        },
        below: below as i64,
        menu: view.menu.to_vec(),
        selected: view.theme_picker.unwrap_or(view.selected) as i64,
        chats: chats.iter().map(entry).collect(),
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Activity, Call, Painter, compose, tests::sample};
    use super::*;
    use agents_runtime::native::repl::Need;
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    fn named<'a>(sight: &'a Sight, name: &str) -> Option<&'a Part> {
        sight.parts.iter().find(|p| p.name == name)
    }

    #[test]
    fn a_page_names_every_part_with_its_keys() {
        let menu = ["/theme".to_owned(), "/quit".to_owned()];
        let view = View {
            menu: &menu,
            selected: 1,
            draft: "/",
            cursor: 1,
            ..sample()
        };
        let page = sight(&view, Theme::Terminal, 3, &[], &[], false).unwrap();
        assert_eq!((page.focus, page.below), (Focus::Choices, 3));
        let theme = named(&page, "/theme").unwrap();
        assert_eq!(theme.focus.as_deref(), Some(&["Up".to_owned()][..]));
        assert_eq!(theme.press.as_deref(), Some("Enter"));
        for (name, key) in [("Chats", "Ctrl+O"), ("Latest", "Ctrl+End")] {
            let part = named(&page, name).unwrap();
            assert_eq!((&part.focus, part.press.as_deref()), (&None, Some(key)));
        }

        let area = Area {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        };
        let drawn = ["Copy", "/theme", "Copy"].map(|name| (name.to_owned(), area));
        let page = sight(&view, Theme::Terminal, 0, &[], &drawn, true).unwrap();
        let names: Vec<_> = page.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Copy", "/theme", "Copy 2", "editor", "/quit"]);
        assert_eq!(named(&page, "/theme").unwrap().area, Some(area));
    }

    #[test]
    fn the_overview_shows_the_chats_and_no_message() {
        let activity = Activity::default();
        let log = [
            Message::User("Go".into()),
            Message::Agent("An answer".into()),
        ];
        let row = |active| SessionRow {
            agent: "Native",
            model: "code",
            activity: &activity,
            state: String::new(),
            log: &log,
            spent: 0,
            active,
            need: if active { Need::None } else { Need::Reply },
        };
        let rows = [row(true), row(false)];
        let view = View {
            sessions: Some(&rows),
            messages: &log,
            needs: 1,
            ..sample()
        };
        let page = sight(&view, Theme::Terminal, 5, &rows, &[], false).unwrap();
        assert_eq!((page.page, page.below), (Page::Agents, 0));
        assert!(page.messages.is_empty());
        assert!(page.chats[1].card.contains("An answer"));
        assert_eq!(page.chats[1].need, Need::Reply);
        let call = named(&page, "1 needs you").unwrap();
        assert_eq!(call.press.as_deref(), Some("Ctrl+G"));
        let second = named(&page, "Chat 2").unwrap();
        assert_eq!(second.focus.as_deref(), Some(&["Down".to_owned()][..]));
        assert!(named(&page, "New chat").is_some());

        let chat = View {
            messages: &log,
            ..sample()
        };
        let page = sight(&chat, Theme::Terminal, 0, &rows, &[], false).unwrap();
        assert_eq!(page.messages.len(), 2);
        assert!(named(&page, "Chat 2").is_none());
    }

    #[test]
    fn a_terminal_names_the_rows_and_marks_that_take_a_click() {
        let call = |text: &str, output: Option<&str>, command: Option<&str>| {
            Message::Tool(Call {
                text: text.into(),
                output: output.map(str::to_owned),
                command: command.map(str::to_owned),
                ..Call::default()
            })
        };
        let log = [
            Message::User("Go".into()),
            Message::Agent(["A line"; 60].join("\n\n")),
            call("run_check  test  run it yourself", None, Some("task test")),
            call("read_file  a.txt  ✓  1ms", Some("one"), None),
            call("read_file  b.txt  ✓  1ms", Some("two"), None),
        ];
        let view = View {
            messages: &log,
            opened: Some(1),
            ..sample()
        };
        let mut painter = Painter {
            frame: compose(&view, 80, 24, &mut 0, 0).unwrap(),
            ..Painter::default()
        };
        let page = sight(&view, Theme::Terminal, 0, &[], &painter.drawn(), false).unwrap();
        let texts: Vec<_> = page.messages[2..].iter().map(|m| m.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "run_check  test  run it yourself\ntask test",
                "read_file  a.txt  ✓  1ms",
                "read_file  b.txt  ✓  1ms\ntwo",
            ]
        );
        assert_eq!(page.messages[2].part, None);
        assert_eq!(page.messages[4].part.as_deref(), Some("Output 2"));
        assert!(named(&page, "Chats").is_some());

        let mut press = |name: &str, scroll: &mut usize| {
            let area = named(&page, name).unwrap().area.unwrap();
            let click = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: (area.x + area.width / 2) as u16,
                row: (area.y + area.height / 2) as u16,
                modifiers: KeyModifiers::NONE,
            };
            assert!(painter.mouse(click, scroll), "{name}");
            painter.chosen.take()
        };
        assert_eq!(press("Output 1", &mut 0), Some(Opens::Output(0)));
        assert_eq!(press("Output 2", &mut 0), Some(Opens::Output(1)));
        let mut scroll = 0;
        assert_eq!(press("Prompt mark 1", &mut scroll), None);
        assert!(scroll > 0);
    }
}
