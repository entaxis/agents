use super::*;

fn sample() -> View<'static> {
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
        menu: &[],
        selected: 0,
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
