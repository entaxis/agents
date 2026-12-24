use super::super::crew::tests as crew;
use super::*;
use agents_runtime::native::{
    Report, RouteInfo,
    audio::{Device, Devices},
    delegate::Row,
    protocol::{Quote, RouteDetail},
    repl::Need,
    settings::{Entry, Facts, Setting, Settings},
    work::Walls,
};

pub(super) fn sample() -> View<'static> {
    View {
        activity: None,
        audio: None,
        details: false,
        spent: 0,
        budget: 250000,
        held: None,
        sessions: None,
        settings: None,
        needs: 0,
        background: String::new(),
        agent: "Claude Code",
        model: "runpod-code",
        workspace: Some("/project/agents"),
        read_only: true,
        usage: "3.2k tokens",
        status: "",
        messages: &[],
        subagents: 0,
        visited: None,
        opened: None,
        reveal: false,
        draft: "",
        cursor: 0,
        busy: false,
        approval: false,
        menu: &[],
        selected: 0,
        theme_picker: None,
        ghost: "",
    }
}

/// The settings page of a chat that asks before changes. A gateway from
/// before the page tells neither its tools nor the detail of a route.
pub(super) fn settings(older: bool) -> SettingsPage {
    let paths = |list: &[&str]| list.iter().map(|path| path.to_string()).collect();
    let system = ["/usr", "/etc/ssl", "~/.local/lib/agents/agents-tool"];
    let empty = ["~", "~/work/client/.git", "/tmp"];
    let quote = Quote {
        alias: "code".into(),
        context: 32768,
        output: 2048,
        revision: 7,
        ceiling: 15564,
    };
    let route = |alias: &str, codex, claude| RouteInfo {
        alias: alias.into(),
        codex,
        claude,
    };
    let device = |name: &str, label: &str, preferred| Device {
        name: name.into(),
        label: label.into(),
        preferred,
    };
    let tools = [
        "list_files",
        "read_file",
        "search",
        "edit_file",
        "run_check",
    ];
    let detail = RouteDetail {
        alias: "code".into(),
        model: "openai/gpt-4.1-mini".into(),
        upstreams: vec!["openrouter".into()],
        provider: Some("OpenAI".into()),
        prompt: 400_000,
        completion: 1_600_000,
        limit: 0,
        used: 48_120,
    };
    let facts = Facts {
        project: Some("~/work/client".into()),
        writable: true,
        asks: true,
        reading: Some(Walls {
            read: paths(&[&system[..], &["~/work/client"]].concat()),
            write: paths(&["~/.local/state/ways-…"]),
            empty: paths(&empty),
            network: false,
        }),
        changing: Some(Walls {
            read: paths(&system),
            write: paths(&["~/work/client", "~/.local/state/ways-…"]),
            empty: paths(&empty),
            network: false,
        }),
        vendor: Some(Walls {
            read: paths(&[&system[..], &["~/work/client"]].concat()),
            write: paths(&["/work"]),
            empty: paths(&empty),
            network: false,
        }),
        check: Some("The app runs no checks. Run this yourself: task check".into()),
        agent: "native".into(),
        alias: "code".into(),
        routes: vec![route("code", false, false), route("large", true, true)],
        devices: Devices {
            inputs: vec![
                device("mic", "Desk microphone", false),
                device("pci", "Built-in Audio", true),
            ],
            outputs: vec![device("hdmi", "Screen", true)],
        },
        socket: "~/.local/share/entaxis/gateway/agents.sock".into(),
        gateway: Report {
            quote: Some(quote),
            tools: (!older).then(|| paths(&tools)),
            detail: (!older).then_some(detail),
        },
        version: "0.4.0".into(),
        renderer: "wgpu Vulkan · Sample adapter (DiscreteGpu)".into(),
        remote: Some("client".into()),
        trial: false,
    };
    let stored = [
        Entry::new(Setting::Budget, "50"),
        Entry::new(Setting::Text, "7"),
        Entry::new(Setting::Microphone, "mic"),
    ];
    let given = [Entry::new(Setting::Motion, "off")];
    let mut rules = Settings::default();
    rules.load(&stored, &given, &facts.routes).unwrap();
    rules.page(&facts).unwrap()
}

#[test]
fn settings_and_facts_are_readable_at_every_terminal_size() {
    let page = settings(false);
    let count = page.rows().count();
    for (width, height) in [(140, 40), (80, 24), (40, 24), (16, 8)] {
        for selected in 0..count {
            let view = View {
                settings: Some(&page),
                selected,
                ..sample()
            };
            let output = plain(&view, width, height);
            assert_eq!(output.split('\n').count(), height);
            let fits = |line: &str| line.chars().map(cells).sum::<usize>() < width;
            assert!(output.lines().all(fits), "{output}");
            if width == 16 {
                continue;
            }
            // The chosen row is on the page, with its value and its note.
            let row = page.rows().nth(selected).unwrap();
            let flat = output.split_whitespace().collect::<Vec<_>>().join(" ");
            for text in [&row.label, &row.note] {
                let words = text.split_whitespace().last().unwrap_or("");
                assert!(flat.contains(words), "{text}\n{output}");
            }
            assert!(flat.contains(&format!("› {}", row.label)), "{output}");
            if row.setting.is_some() {
                assert!(flat.contains(&format!("‹ {} ›", row.value)), "{output}");
            }
        }
    }
    let older = settings(true);
    let silent = "the running gateway does not report this";
    let said = |page: &SettingsPage| page.rows().filter(|row| row.value == silent).count();
    assert_eq!((said(&page), said(&older)), (0, 2));
}

#[test]
fn the_question_of_a_reset_stands_above_the_list() {
    let mut page = settings(false);
    page.asks = true;
    page.notice = "Reset all settings? Ctrl+L again resets them, Esc keeps them".into();
    let view = View {
        settings: Some(&page),
        status: &page.notice,
        ..sample()
    };
    for (width, height) in [(140, 40), (80, 24), (40, 24), (16, 8)] {
        let output = plain(&view, width, height);
        assert_eq!(output.split('\n').count(), height);
        assert_eq!(output.matches("Reset all").count(), 1, "{output}");
        if width == 16 {
            continue;
        }
        let place = |text: &str| output.lines().position(|line| line.contains(text));
        let list = place("Model calls").unwrap_or_else(|| panic!("{output}"));
        assert!(place("Reset all").unwrap() < list, "{output}");
    }
}

#[test]
fn activity_and_agent_list_fit_at_every_supported_size() {
    let mut activity = Activity::default();
    activity.start("Explain the terminal");
    activity.text();
    activity.end(&Ok("ok".into()));
    let rows = [SessionRow {
        agent: "Native",
        model: "deepseek-v4-1-flash-1214",
        activity: &activity,
        state: "An answer".into(),
        log: &[],
        spent: 42,
        active: true,
        need: Need::Reply,
    }];
    for (width, height) in [(40, 12), (80, 24), (120, 40), (16, 8)] {
        for browsing in [false, true] {
            let view = View {
                activity: Some(&activity),
                details: true,
                sessions: browsing.then_some(&rows),
                ..sample()
            };
            let output = plain(&view, width, height);
            assert_eq!(output.split('\n').count(), height);
            assert!(
                output
                    .lines()
                    .all(|l| l.chars().map(cells).sum::<usize>() < width),
                "{output}"
            );
            if browsing {
                assert!(output.contains("Chats"));
                assert!(!output.contains("Ask anything"));
            } else if height >= 12 {
                assert!(output.contains("Activity"));
                assert!(output.contains("First"));
            }
        }
    }
}

#[test]
fn chats_that_need_the_user_are_counted_on_every_page() {
    let activity = Activity::default();
    let rows = [Need::Approval, Need::Reply].map(|need| SessionRow {
        agent: "Native",
        model: "code",
        activity: &activity,
        state: String::new(),
        log: &[],
        spent: 0,
        active: false,
        need,
    });
    for (width, height) in [(40, 12), (80, 24)] {
        for browsing in [false, true] {
            let view = |needs| View {
                sessions: browsing.then_some(&rows),
                needs,
                ..sample()
            };
            let some = plain(&view(2), width, height);
            assert!(some.contains("● 2 need you Ctrl+G"), "{some}");
            assert!(!plain(&view(0), width, height).contains("need you"));
        }
    }
}

#[test]
fn a_narrow_footer_leaves_out_whole_hints_from_the_right() {
    let output = Call {
        text: "search  a  ✓  1ms".into(),
        output: Some("a".into()),
        ..Call::default()
    };
    let messages = [Message::Tool(output), Message::Agent("word\n\n".repeat(60))];
    let view = View {
        messages: &messages,
        ..sample()
    };
    let all = "Enter sends   / menu   Ctrl+E output   Ctrl+O chats   Ctrl+T activity   F4 theme   F5 settings";
    let last = |width| {
        let page = plain(&view, width, 24);
        page.lines().last().unwrap().trim().to_owned()
    };
    assert_eq!(last(130).split(view.usage).next().unwrap().trim(), all);
    for width in 40..130 {
        let row = last(width);
        assert!(row.starts_with("Enter sends") && row.ends_with(view.usage));
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let hints = words(row.strip_suffix(view.usage).unwrap());
        let rest = words(all);
        let rest = rest.strip_prefix(&hints).unwrap();
        // The next hint starts with a key.
        let key = rest.starts_with(" Ctrl+") || rest.starts_with(" F");
        assert!(rest.is_empty() || key, "{row}");
    }
    let page = |width| {
        let frame = compose(&view, width, 24, &mut 9, 0).unwrap();
        let text = |row: &Line| row.0.iter().map(|&(c, _)| c).collect::<String>();
        frame.lines.iter().map(text).collect::<Vec<_>>().join("\n")
    };
    assert!(page(80).contains("rows above latest  Ctrl+End"));
    assert!(page(30).contains("rows above latest") && !page(30).contains("Ctrl+"));
}

#[test]
fn a_card_follows_a_running_turn_and_shows_the_start_of_a_finished_one() {
    let text = (1..=40).map(|n| format!("line {n}\n")).collect();
    let log = [Message::User("Count".into()), Message::Agent(text)];
    let page = |activity: &Activity, count| {
        let rows: Vec<_> = (0..count)
            .map(|_| SessionRow {
                agent: "Native",
                model: "code",
                activity,
                state: String::new(),
                log: &log,
                spent: 0,
                active: false,
                need: Need::None,
            })
            .collect();
        let view = View {
            sessions: Some(&rows),
            ..sample()
        };
        plain(&view, 80, 40)
    };
    let mut activity = Activity::default();
    activity.start("Count");
    let live = page(&activity, 1);
    assert!(live.contains("line 40"), "{live}");
    assert!(!live.contains("line 1\n"), "{live}");
    activity.end(&Ok("ok".into()));
    let done = page(&activity, 1);
    assert!(done.contains("line 1\n"), "{done}");
    assert!(!done.contains("line 40"), "{done}");
    // Many chats get one row of text each.
    let full = page(&activity, 12);
    assert_eq!(
        full.matches("line 1\n").count(),
        full.matches("Native").count()
    );
    let table = [Message::Agent("| A | B |\n|---|---|\n| 1 | 2 |".into())];
    let card = SessionRow {
        agent: "Native",
        model: "code",
        activity: &activity,
        state: String::new(),
        log: &table,
        spent: 0,
        active: false,
        need: Need::None,
    };
    let rows = card.text(40, 12);
    assert_eq!(rows.len(), 2, "a row of borders alone is left out");
    let mut running = Activity::default();
    running.start("Count");
    let card = SessionRow {
        activity: &running,
        state: "Responding…".into(),
        log: &log,
        ..card
    };
    let shown = |most| -> Vec<String> {
        let rows = card.text(40, most);
        let text = |row: &Line| row.0.iter().map(|(c, _)| *c).collect();
        rows.iter().map(|(row, _)| text(row)).collect()
    };
    assert!(shown(1)[0].contains("line 40"), "{:?}", shown(1));
    assert!(shown(2)[0].contains("Responding…"), "{:?}", shown(2));
    assert!(shown(2)[1].contains("line 40"), "{:?}", shown(2));
}

#[test]
fn welcome_and_complete_turn_fit_all_sizes() {
    let chat = [
        Message::User("What changed?".into()),
        Message::Tool("Read  retry.spec".to_owned().into()),
        Message::Agent("**Retry** only on `503`.\n```rust\nlet retry = code == 503;\n```".into()),
    ];
    for (width, height) in [(40, 12), (80, 24), (120, 40)] {
        let mut view = sample();
        let welcome = plain(&view, width, height);
        assert!(welcome.contains("What should we work on?"));
        assert!(welcome.contains("Claude Code · runpod-code"));
        assert!(welcome.contains("agents · read only"));
        view.messages = &chat;
        let display = plain(&view, width, height);
        assert!(display.contains("Retry only on 503."));
        assert!(display.contains("let retry = code == 503;"));
        assert_eq!(display.lines().count(), height);
        assert!(
            display
                .lines()
                .all(|l| l.chars().map(cells).sum::<usize>() < width)
        );
        assert!(display.lines().last().unwrap().contains("Enter sends"));
    }
}

#[test]
fn an_open_microphone_is_on_the_page_at_every_size() {
    use super::super::audio::tests::{recorded, recording};
    let (open, kept) = (recording(), recorded());
    let messages = [Message::Agent("line\n".repeat(90))];
    for (width, height) in [(16, 8), (12, 6), (40, 12), (80, 24), (120, 40)] {
        for (busy, scroll) in [(false, 0), (true, 5)] {
            let view = View {
                audio: Some(&open),
                messages: &messages,
                busy,
                status: "Reading",
                ..sample()
            };
            let mut scroll = scroll;
            let frame = compose(&view, width, height, &mut scroll, 0).unwrap();
            assert_eq!(frame.lines.len(), height);
            let mark = frame
                .lines
                .iter()
                .find(|row| row.0.first() == Some(&('●', Error)));
            let row: String = mark.expect("a mark").0.iter().map(|&(c, _)| c).collect();
            assert!(row.contains("▮▮▮▮▮▮"), "{row}");
            if width >= 40 {
                assert!(row.contains("Recording 0:07 of 2:00"), "{row}");
            }
        }
    }
    let view = View {
        audio: Some(&kept),
        ..sample()
    };
    let output = plain(&view, 80, 24);
    assert!(output.contains("· Recorded 0:07 · /audio to play or delete"));
    assert!(!output.contains('▮'));
    let frame = compose(&view, 80, 24, &mut 0, 0).unwrap();
    let marked = |row: &Line| row.0.first() == Some(&('●', Error));
    assert!(!frame.lines.iter().any(marked));
}

#[test]
fn menu_follows_selection_and_never_covers_the_draft() {
    let menu = (0..12).map(|i| format!("route-{i}")).collect::<Vec<_>>();
    let view = View {
        menu: &menu,
        selected: 11,
        draft: "/model",
        cursor: 6,
        ..sample()
    };
    let frame = plain(&view, 40, 12);
    assert!(frame.contains("› route-11"));
    assert!(frame.contains("› /model"));
    assert!(!frame.contains("route-7"));
    assert!(frame.contains("Enter select"));
    assert!(!frame.contains(" more"), "{frame}");
    let top = View {
        selected: 0,
        ..view
    };
    let frame = plain(&top, 40, 12);
    for text in ["› route-0", "route-2", "  9 more, keep typing or press ↓"] {
        assert!(frame.contains(text), "{frame}");
    }
    assert!(!frame.contains("route-3"));
}

#[test]
fn ghost_is_only_visible_at_the_end_and_keeps_the_cursor_before_the_suffix() {
    let menu = ["/theme dark".into()];
    let mut view = View {
        menu: &menu,
        draft: "/th",
        cursor: 3,
        ghost: "eme",
        ..sample()
    };
    let frame = compose(&view, 40, 12, &mut 0, 0).unwrap();
    assert_eq!(frame.cursor, Some((6, 9)));
    assert!(matches!(frame.lines[9].0.last(), Some(('e', Ghost))));
    assert!(plain(&view, 40, 12).contains("› /theme\n"));
    view.cursor = 1;
    assert!(plain(&view, 40, 12).contains("› /th\n"));
}

#[test]
fn preview_covers_all_chats_without_consuming_the_draft() {
    let names = Theme::ALL.map(|theme| theme.name().to_owned());
    let view = View {
        menu: &names,
        theme_picker: Some(3),
        draft: "unfinished",
        ..sample()
    };
    let output = plain(&view, 40, 12);
    for label in ["Choose a theme", "› warm", "unfinished", "Esc cancel"] {
        assert!(output.contains(label), "{output}");
    }
    let activity = Activity::default();
    let rows = [SessionRow {
        agent: "Native",
        model: "code",
        activity: &activity,
        state: String::new(),
        log: &[],
        spent: 0,
        active: true,
        need: Need::None,
    }];
    let board = View {
        sessions: Some(&rows),
        ..view
    };
    let output = plain(&board, 80, 24);
    assert!(output.contains("Chats"));
    assert!(output.contains("› warm"));
    let mut painter = Painter::default();
    let mut bytes = Vec::new();
    for theme in [Theme::Light, Theme::Dark] {
        let mut frame = compose(&board, 80, 24, &mut 0, 0).unwrap();
        frame.theme = theme;
        bytes.clear();
        painter.paint(&mut bytes, (80, 24), frame).unwrap();
        assert!(bytes.windows(5).any(|s| s == b"Chats"));
    }
}

#[test]
fn page_keys_wheel_and_drag_use_the_transcript_viewport() {
    use MouseEventKind::*;
    use crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    let messages = [Message::Agent(
        (1..=90).map(|i| format!("sentence {i}\n")).collect(),
    )];
    for (width, height, details, page) in
        [(40, 12, false, 6), (80, 24, false, 17), (80, 24, true, 12)]
    {
        let view = View {
            messages: &messages,
            details,
            ..sample()
        };
        let frame = compose(&view, width, height, &mut 0, 0).unwrap();
        let max = frame.overflow;
        let mut painter = Painter {
            frame,
            ..Painter::default()
        };
        let mut scroll = 0;
        let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let ctrl = |code| KeyEvent::new(code, KeyModifiers::CONTROL);
        assert!(!painter.navigate(plain(KeyCode::Home), &mut scroll));
        assert!(painter.navigate(plain(KeyCode::PageUp), &mut scroll));
        assert_eq!(scroll, page);
        painter.navigate(plain(KeyCode::PageDown), &mut scroll);
        assert_eq!(scroll, 0);
        painter.navigate(ctrl(KeyCode::Home), &mut scroll);
        assert_eq!(scroll, max);
        painter.navigate(ctrl(KeyCode::End), &mut scroll);
        assert_eq!(scroll, 0);
        let column = if width == 80 { 77 } else { 39 };
        let top = if width == 80 { 2 } else { 1 };
        let bottom = top + page - 1;
        let mouse = |kind, row| MouseEvent {
            kind,
            column,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        };
        assert!(painter.mouse(mouse(ScrollUp, bottom), &mut scroll));
        assert_eq!(scroll, 3);
        assert!(painter.mouse(mouse(ScrollDown, bottom), &mut scroll));
        assert_eq!(scroll, 0);
        assert!(matches!(
            painter.frame.bar.cell(bottom),
            Some((_, '█', Accent))
        ));
        assert!(matches!(painter.frame.bar.cell(top), Some((_, '│', Quiet))));
        painter.mouse(mouse(Down(MouseButton::Left), bottom), &mut scroll);
        painter.mouse(mouse(Drag(MouseButton::Left), 0), &mut scroll);
        assert_eq!(scroll, max);
        painter.frame = compose(&view, width, height, &mut scroll, max).unwrap();
        painter.mouse(mouse(Drag(MouseButton::Left), height), &mut scroll);
        assert_eq!(scroll, 0);
        painter.mouse(mouse(Up(MouseButton::Left), bottom), &mut scroll);
        assert!(!painter.mouse(mouse(Drag(MouseButton::Left), 0), &mut scroll));
    }
}

#[test]
fn the_scrollbar_marks_prompts_actions_and_failures_and_leads_to_them() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let filler = || Message::Agent("word\n\n".repeat(45));
    let messages = [
        Message::User("first".into()),
        filler(),
        Message::Tool("read_file  gone.rs  failed  1ms".to_owned().into()),
        filler(),
        Message::Proposal("+ \"new\"\nwrite_file \"b.rs\"".into()),
        filler(),
    ];
    let view = View {
        messages: &messages,
        ..sample()
    };
    let frame = compose(&view, 80, 24, &mut 0, 0).unwrap();
    let marks: Vec<_> = (0..24)
        .filter_map(|row| Some((row, frame.bar.cell(row)?)))
        .filter(|(_, (_, mark, _))| *mark == '━')
        .collect();
    let inks: Vec<_> = marks.iter().map(|(_, (_, _, ink))| *ink).collect();
    assert_eq!(inks, [Muted, Error, Warning]);

    let mut painter = Painter {
        frame,
        ..Painter::default()
    };
    let (row, (column, _, _)) = marks[1];
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column as u16,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    };
    let (mut scroll, overflow) = (0, painter.frame.overflow);
    assert!(painter.mouse(click, &mut scroll));
    let frame = compose(&view, 80, 24, &mut scroll, overflow).unwrap();
    let text: String = frame.lines[3].0.iter().map(|&(c, _)| c).collect();
    assert!(text.contains("gone.rs"), "{text}");
}

#[test]
fn wide_characters_combining_marks_and_newlines_keep_the_cursor_in_view() {
    let draft = "a\nb\nc\nd\n界e\u{301}";
    let view = View {
        draft,
        cursor: draft.chars().count(),
        ..sample()
    };
    let frame = compose(&view, 40, 12, &mut 0, 0).unwrap();
    assert_eq!(frame.cursor, Some((6, 9)));
    assert!(plain(&view, 40, 12).contains("界e\u{301}"));
    assert_eq!(editor("界ab", 3, 6).1, (2, 1));
    assert_eq!(editor("界a界", 2, 6).1, (2, 1));
    assert_eq!(editor("a\nb", 1, 10).1, (3, 0));
    assert_eq!(plain(&view, 10, 5).lines().next().unwrap(), "Enlarge …");
}

#[test]
fn the_menu_has_the_same_columns_in_every_row() {
    let menu = ["/new", "/chats", "/activity"].map(str::to_owned);
    let view = View {
        draft: "/",
        cursor: 1,
        menu: &menu,
        ..sample()
    };
    let text = plain(&view, 80, 24);
    let row = |command: &str| text.lines().find(|row| row.contains(command));
    let at = |command: &str, word: &str| {
        let (before, _) = row(command)?.split_once(word)?;
        Some(before.chars().count())
    };
    for (command, help) in [
        ("/new ", "New"),
        ("/chats ", "Switch"),
        ("/activity ", "Show"),
    ] {
        assert_eq!(at(command, help), at("/new ", "New"), "{text}");
        assert_eq!(at(command, "Ctrl+"), at("/new ", "Ctrl+"), "{text}");
    }
    assert!(at("/new ", "Ctrl+").is_some());
}

#[test]
fn the_cursor_stays_in_the_draft_during_an_answer_and_an_approval() {
    for approval in [false, true] {
        let view = View {
            draft: "next",
            cursor: 4,
            busy: true,
            approval,
            ..sample()
        };
        let frame = compose(&view, 80, 24, &mut 0, 0).unwrap();
        assert_eq!(frame.cursor, Some((9, 21)));
    }
}

#[test]
fn an_open_tool_output_comes_into_view_and_a_click_names_its_row() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let call = |name: &str, state: &str, lines: usize| {
        Message::Tool(Call {
            text: format!("search  {name}  {state}  10ms"),
            output: Some((1..=lines).map(|n| format!("{name} {n}\n")).collect()),
            ..Call::default()
        })
    };
    let messages = [
        call("early", "✓", 3),
        Message::Tool("read_file  a.rs".to_owned().into()),
        call("late", "failed", 90),
        Message::Agent("word\n\n".repeat(60)),
    ];
    let view = |opened| View {
        messages: &messages,
        opened,
        reveal: opened.is_some(),
        ..sample()
    };
    let show = |opened, scroll: &mut usize, prior| {
        let frame = compose(&view(opened), 80, 24, scroll, prior).unwrap();
        let text = |row: &Line| row.0.iter().map(|&(c, _)| c).collect::<String>();
        let rows: Vec<_> = frame.lines.iter().map(text).collect();
        (rows, frame)
    };
    let mut scroll = 0;
    let (rows, closed) = show(None, &mut scroll, 0);
    assert!(closed.calls.is_empty());
    assert!(!rows.concat().contains("search"));
    assert!(rows.last().unwrap().contains("Ctrl+E output"));

    let (rows, late) = show(Some(1), &mut scroll, closed.overflow);
    let text = rows.join("\n");
    assert!(text.contains("  ▾ search  late  failed  10ms"), "{text}");
    assert!(text.contains("first 40 of 90 lines"), "{text}");
    assert!(text.contains("│ late 1"), "{text}");
    assert!(scroll > 0);

    let (rows, early) = show(Some(0), &mut scroll, late.overflow);
    let text = rows.join("\n");
    assert!(text.contains("3 lines") && text.contains("│ early 3"));
    assert!(text.contains("  ↳ read_file"));
    assert_eq!(early.calls.len(), 2);
    let row = early.calls[1].0;
    assert!(rows[row].contains("▸ search  late"));
    let mut painter = Painter {
        frame: early,
        ..Painter::default()
    };
    let mut click = |row: usize| {
        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 9,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        };
        (painter.mouse(event, &mut scroll), painter.chosen.take())
    };
    assert_eq!(click(row), (true, Some(Opens::Output(1))));
    assert_eq!(click(row + 1), (false, None));
}

/// Two sub-agents of one call: one that asks, one that failed.
pub(super) fn subagents() -> [Message; 4] {
    let row = |text: &str, reason: Option<&str>, n| {
        Message::Tool(Call {
            text: text.into(),
            reason: reason.map(str::to_owned),
            subagent: Some(n),
            ..Call::default()
        })
    };
    [
        Message::User("Write the documentation".into()),
        Message::Tool("delegate  2 sub-agents".to_owned().into()),
        row(
            "Guide  asks you  3 calls  USD 0.0021  write_file guide.md",
            Some("changed start.md"),
            0,
        ),
        row(
            "Limits  failed  1 call  USD 0.000020",
            Some("Gateway unavailable"),
            1,
        ),
    ]
}

/// The same two in the activity panel.
pub(super) fn members() -> Vec<Row> {
    vec![
        crew::row("Guide", "asks you", 3),
        crew::row("Limits and the numbers behind them", "failed", 1),
    ]
}

#[test]
fn the_page_of_a_sub_agent_covers_its_chat() {
    let chat = subagents();
    let mut activity = Activity::default();
    activity.members = members();
    let view = View {
        messages: &chat,
        activity: Some(&activity),
        details: true,
        subagents: 2,
        busy: true,
        ..sample()
    };
    let page = plain(&view, 120, 40);
    for part in [
        "▸ Guide  asks you  3 calls  USD 0.0021  write_file guide.md",
        "changed start.md",
        "▸ Limits  failed  1 call",
        "Esc cancels",
        "F6 sub-agents",
        // The panel cuts a long title and never the state.
        "Limits and the",
        "…  failed",
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    let log = [Message::User("Do this part: Guide".into())];
    let view = View {
        messages: &log,
        visited: Some(0),
        needs: 1,
        ..view
    };
    let page = plain(&view, 120, 40);
    for part in ["Do this part: Guide", "1 needs you", "Esc back to the chat"] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    assert!(!page.contains("Write the documentation"));
    assert!(!page.contains("Ctrl+Y"));
}

#[test]
fn a_check_shows_its_command_on_a_row_of_its_own() {
    let messages = [Message::Tool(Call {
        text: "run_check  test  run it yourself".into(),
        command: Some("task test".into()),
        ..Call::default()
    })];
    let view = View {
        messages: &messages,
        ..sample()
    };
    let text = plain(&view, 80, 24);
    let mut rows = text.lines().skip_while(|row| !row.contains("run_check"));
    assert!(rows.next().unwrap().contains("↳ run_check  test  run it"));
    assert_eq!(rows.next().unwrap().trim(), "task test");
}

#[test]
fn input_cannot_move_the_terminal_or_spoof_direction() {
    let chat = [
        Message::User("\x1b[2J".into()),
        Message::Tool("read\x07 🔍".to_owned().into()),
        Message::Agent("```\n\u{202e}code\x1b]52".into()),
        Message::Note("\u{9b}".into()),
        Message::Error("\r".into()),
    ];
    let view = View {
        messages: &chat,
        model: "\x1b",
        status: "\n",
        ..sample()
    };
    let display = plain(&view, 80, 24);
    assert!(
        !display
            .chars()
            .any(|c| (c.is_control() && c != '\n') || c == '\u{202e}')
    );
    assert!(display.contains("�[2J"));
}

#[test]
fn streaming_keeps_scrollback_and_repaints_only_changed_rows() {
    let mut messages = vec![Message::Agent(
        (1..=28).map(|n| format!("word {n}\n")).collect(),
    )];
    let mut scroll = 4;
    let a = compose(
        &View {
            messages: &messages,
            ..sample()
        },
        40,
        12,
        &mut 0,
        0,
    )
    .unwrap();
    let b = compose(
        &View {
            messages: &messages,
            ..sample()
        },
        40,
        12,
        &mut scroll,
        a.overflow,
    )
    .unwrap();
    messages.push(Message::Tool("read".to_owned().into()));
    let c = compose(
        &View {
            messages: &messages,
            ..sample()
        },
        40,
        12,
        &mut scroll,
        b.overflow,
    )
    .unwrap();
    assert!(b.lines[1..7] == c.lines[1..7]);
    assert_eq!(scroll, 5);
    let mut painter = Painter::default();
    let mut bytes = Vec::new();
    painter.paint(&mut bytes, (40, 12), b).unwrap();
    bytes.clear();
    painter.paint(&mut bytes, (40, 12), c).unwrap();
    assert!(!bytes.is_empty());
    assert!(!bytes.windows(2).any(|s| s == b"2J"));
    assert!(!bytes.windows(4).any(|s| s == b"word"));
    bytes.clear();
    let frame = compose(
        &View {
            messages: &messages,
            ..sample()
        },
        40,
        12,
        &mut scroll,
        painter.frame.overflow,
    )
    .unwrap();
    painter.paint(&mut bytes, (40, 12), frame).unwrap();
    assert!(bytes.is_empty());
}

#[test]
fn a_chat_saved_before_calls_kept_their_output_still_opens() {
    let old = r#"[{"User":"Read it"},{"Tool":"read_file  src/main.rs  \u2713  0.1s"}]"#;
    let messages: Vec<Message> = serde_json::from_str(old).unwrap();
    let Message::Tool(call) = &messages[1] else {
        panic!("no call")
    };
    assert_eq!(call.text, "read_file  src/main.rs  \u{2713}  0.1s");
    assert_eq!(call.output, None);
    let again = serde_json::to_string(&messages).unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<Message>>(&again).unwrap(),
        messages
    );
}
