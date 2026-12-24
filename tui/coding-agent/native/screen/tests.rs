use super::*;

pub(super) fn sample() -> View<'static> {
    View {
        activity: None,
        details: false,
        spent: 0,
        budget: 250000,
        held: None,
        sessions: None,
        background: String::new(),
        agent: "Claude Code",
        model: "runpod-code",
        workspace: Some("/project/agents"),
        read_only: true,
        usage: "3.2k tokens",
        status: "",
        messages: &[],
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
        last: "An answer".into(),
        spent: 42,
        active: true,
        unread: true,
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
                assert!(output.contains("Agents"));
                assert!(!output.contains("Ask anything"));
            } else if height >= 12 {
                assert!(output.contains("Activity"));
                assert!(output.contains("First"));
            }
        }
    }
}

#[test]
fn welcome_and_complete_turn_fit_all_sizes() {
    let chat = [
        Message::User("What changed?".into()),
        Message::Tool("Read  retry.spec".into()),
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
        last: String::new(),
        spent: 0,
        active: true,
        unread: false,
    }];
    let board = View {
        sessions: Some(&rows),
        ..view
    };
    let output = plain(&board, 80, 24);
    assert!(output.contains("Agents"));
    assert!(output.contains("› warm"));
    let mut painter = Painter::default();
    let mut bytes = Vec::new();
    for theme in [Theme::Light, Theme::Dark] {
        let mut frame = compose(&board, 80, 24, &mut 0, 0).unwrap();
        frame.theme = theme;
        bytes.clear();
        painter.paint(&mut bytes, (80, 24), frame).unwrap();
        assert!(bytes.windows(6).any(|s| s == b"Agents"));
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
fn input_cannot_move_the_terminal_or_spoof_direction() {
    let chat = [
        Message::User("\x1b[2J".into()),
        Message::Tool("read\x07 🔍".into()),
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
    messages.push(Message::Tool("read".into()));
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
fn tool_detail_is_split_off_so_single_line_rendering_stays_put() {
    let text = "read_file  src\n---\nfn main() {}";
    assert_eq!(tool_parts(text), ("read_file  src", Some("fn main() {}")));
    assert_eq!(tool_head(text), "read_file  src");
    assert_eq!(tool_head("unchanged"), "unchanged");
    assert_eq!(tool_parts("unchanged"), ("unchanged", None));
}
