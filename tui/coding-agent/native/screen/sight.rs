//! The page as data, for a program in a person's place.
use super::{LivePage, Message, PageFocus, SessionRow, Theme, View, layout};
use agents_runtime::native::drive::{Area, ChatEntry, Focus, Page, Part, Sight, Utterance, Voice};
use std::io;

/// A part that the window drew, under the name that a person reads on it.
pub(in crate::native) type Drawn = (String, Area);

/// The keys that use each part. A terminal has only these.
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
    if matches!(page.focus, PageFocus::Editor | PageFocus::Choices) {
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
    if below > 0 && page.focus != PageFocus::Palette {
        parts.push(part("Latest", None, Some("Ctrl+End")));
    }
    for button in page.toolbar.iter().chain(&page.decisions) {
        parts.push(part(&button.label, None, Some(&button.shortcut)));
    }
    parts.push(part(
        &page.primary.label,
        None,
        Some(&page.primary.shortcut),
    ));
    parts
}

/// What the window drew comes first. A part that is out of view has no area,
/// and the keys still reach it.
fn placed(known: Vec<Part>, drawn: &[Drawn]) -> Vec<Part> {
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
    let hidden = |p: &Part| p.focus.is_some() && !drawn.iter().any(|(name, _)| *name == p.name);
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

pub(in crate::native) fn sight(
    view: &View<'_>,
    theme: Theme,
    below: usize,
    chats: &[SessionRow<'_>],
    drawn: Option<&[Drawn]>,
) -> io::Result<Sight> {
    // Actions and focus do not depend on the size of the page.
    let page = layout(view, 120, 40)?.ok_or_else(|| io::Error::other("no page"))?;
    let board = page.page == LivePage::Agents;
    let below = if board { 0 } else { below };
    let mut parts = parts(view, &page, below, chats.len());
    if let Some(drawn) = drawn {
        parts = placed(parts, drawn);
    }
    unique(&mut parts);
    let messages = view.messages.iter().map(|m| {
        let (voice, text) = match m {
            Message::User(text) => (Voice::User, text),
            Message::Agent(text) => (Voice::Agent, text),
            Message::Tool(text) => (Voice::Tool, text),
            Message::Proposal(text) => (Voice::Proposal, text),
            Message::Note(text) => (Voice::Note, text),
            Message::Error(text) => (Voice::Error, text),
            Message::Summary(text) => (Voice::Summary, text),
        };
        Utterance {
            voice,
            text: text.clone(),
        }
    });
    Ok(Sight {
        page: if board { Page::Agents } else { Page::Chat },
        focus: match page.focus {
            PageFocus::Editor => Focus::Editor,
            PageFocus::Choices => Focus::Choices,
            PageFocus::Sessions => Focus::Sessions,
            PageFocus::Palette => Focus::Palette,
            PageFocus::Waiting => Focus::Waiting,
            PageFocus::Review => Focus::Review,
        },
        theme: theme.name().into(),
        draft: if board { "" } else { view.draft }.into(),
        cursor: if board { 0 } else { view.cursor as i64 },
        status: if board {
            view.background.as_str()
        } else {
            view.status
        }
        .into(),
        busy: view.busy && !board,
        review: view.approval && !board,
        messages: if board {
            Vec::new()
        } else {
            messages.collect()
        },
        below: below as i64,
        menu: view.menu.to_vec(),
        selected: view.theme_picker.unwrap_or(view.selected) as i64,
        chats: chats
            .iter()
            .map(|c| ChatEntry {
                title: c.title().into(),
                agent: c.agent.into(),
                model: c.model.into(),
                state: c.activity.label().into(),
                last: c.last.clone(),
                running: c.activity.running(),
                unread: c.unread,
                active: c.active,
            })
            .collect(),
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Activity, tests::sample};
    use super::*;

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
        let page = sight(&view, Theme::Terminal, 3, &[], None).unwrap();
        assert_eq!((page.focus, page.below), (Focus::Choices, 3));
        let theme = named(&page, "/theme").unwrap();
        assert_eq!(theme.focus.as_deref(), Some(&["Up".to_owned()][..]));
        assert_eq!(theme.press.as_deref(), Some("Enter"));
        for (name, key) in [("Agents", "Ctrl+O"), ("Latest", "Ctrl+End")] {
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
        let page = sight(&view, Theme::Terminal, 0, &[], Some(&drawn)).unwrap();
        let names: Vec<_> = page.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Copy", "/theme", "Copy 2", "editor", "/quit"]);
        assert_eq!(named(&page, "/theme").unwrap().area, Some(area));
    }

    #[test]
    fn the_overview_shows_the_chats_and_no_message() {
        let activity = Activity::default();
        let row = |active| SessionRow {
            agent: "Native",
            model: "code",
            activity: &activity,
            last: "An answer".into(),
            spent: 0,
            active,
            unread: !active,
        };
        let rows = [row(true), row(false)];
        let log = [Message::User("Go".into())];
        let view = View {
            sessions: Some(&rows),
            messages: &log,
            ..sample()
        };
        let page = sight(&view, Theme::Terminal, 5, &rows, None).unwrap();
        assert_eq!((page.page, page.below), (Page::Agents, 0));
        assert!(page.messages.is_empty());
        assert_eq!(page.chats[1].last, "An answer");
        let second = named(&page, "Chat 2").unwrap();
        assert_eq!(second.focus.as_deref(), Some(&["Down".to_owned()][..]));
        assert!(named(&page, "New chat").is_some());

        let chat = View {
            messages: &log,
            ..sample()
        };
        let page = sight(&chat, Theme::Terminal, 0, &rows, None).unwrap();
        assert_eq!(page.messages.len(), 1);
        assert!(named(&page, "Chat 2").is_none());
    }
}
