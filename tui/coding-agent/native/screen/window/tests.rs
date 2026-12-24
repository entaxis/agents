use super::super::{Activity, Message, SessionRow, plain, tests::sample};
use super::*;
use egui::{Modifiers, RawInput, Rect, Shape, Vec2};

fn paint(view: &View<'_>, width: f32, height: f32) -> (String, Canvas) {
    let ctx = Context::default();
    let mut canvas = Canvas::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(
            Default::default(),
            Vec2::new(width, height),
        )),
        ..RawInput::default()
    };
    let output = ctx.run(input, |ctx| {
        canvas.draw(ctx, view, &mut 0, 0, Theme::Terminal).unwrap();
    });
    let text = output
        .shapes
        .into_iter()
        .filter_map(|s| {
            if let Shape::Text(t) = s.shape {
                Some(t.galley.job.text.clone())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    (text, canvas)
}

#[test]
fn same_live_page_supplies_window_shapes_and_terminal_labels() {
    let activity = Activity::default();
    let rows = [SessionRow {
        agent: "Native",
        model: "code",
        activity: &activity,
        last: "Draft".into(),
        spent: 0,
        active: true,
        unread: false,
    }];
    for (width, height) in [(1140., 780.), (480., 420.)] {
        let view = sample();
        let (window, _) = paint(&view, width, height);
        let terminal = plain(&view, 80, 24);
        for label in [
            "What should we work on?",
            "/agent",
            "/model",
            "/agents",
            "Ask anything…",
            "runpod-code",
            "agents · read only",
        ] {
            assert!(
                window.contains(label) && terminal.contains(label),
                "{label}\n{window}\n{terminal}"
            );
        }
        let board = View {
            sessions: Some(&rows),
            activity: Some(&activity),
            ..sample()
        };
        let (window, _) = paint(&board, width, height);
        for label in ["Agents", "New chat", "Native", "1 session"] {
            assert!(
                window.contains(label) && plain(&board, 80, 24).contains(label),
                "{window}"
            );
        }
    }
}

#[test]
fn busy_window_keeps_controls_and_wrapped_log_accessible() {
    let messages = [
        Message::Agent("line\n".repeat(90)),
        Message::Tool("read_file a".into()),
        Message::Note("Check changes".into()),
    ];
    let view = View {
        busy: true,
        messages: &messages,
        read_only: false,
        status: "Ctrl+Y once  ·  Ctrl+X deny  ·  Esc cancel",
        ..sample()
    };
    let (window, canvas) = paint(&view, 980., 600.);
    for label in [
        "read_file a",
        "Check changes",
        "Cancel",
        "ask before changes",
        view.status,
    ] {
        assert!(window.contains(label), "{window}");
    }
    let mut scroll = 0;
    assert!(canvas.navigate(
        KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE),
        &mut scroll
    ));
    assert!(scroll > 0);
    assert!(canvas.navigate(
        KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL),
        &mut scroll
    ));
    assert_eq!(scroll, 0);
}

#[test]
fn decisions_only_appear_during_review_and_share_the_terminal_keys() {
    let messages = [Message::Proposal("- old\n+ new".into())];
    let mut view = View {
        messages: &messages,
        busy: true,
        approval: true,
        ..sample()
    };
    let (active, mut canvas) = paint(&view, 1140., 780.);
    let text = plain(&view, 80, 24);
    for hint in ["Ctrl+Y allow once", "Ctrl+X deny", "- old", "+ new"] {
        assert!(
            active.contains(hint) && text.contains(hint),
            "{active}\n{text}"
        );
    }
    for (action, key, label) in [
        (ScreenAction::Approve, 'y', "Allow once"),
        (ScreenAction::Deny, 'x', "Deny"),
    ] {
        assert!(active.lines().any(|line| line == label));
        canvas.action(action);
        assert_eq!(
            canvas.events.pop_front(),
            Some(Event::Key(KeyEvent::new(
                KeyCode::Char(key),
                KeyModifiers::CONTROL
            )))
        );
    }
    view.approval = false;
    let (idle, _) = paint(&view, 1140., 780.);
    assert!(!idle.contains("Allow once"));
    assert!(!idle.contains("Ctrl+Y"));
}

#[test]
fn approval_shortcuts_ignore_repeats_and_paste_stays_inert() {
    let mut canvas = Canvas::default();
    let paste = "\u{19}/quit\n";
    canvas.key(&egui::Event::Paste(paste.into()));
    canvas.key(&egui::Event::Cut);
    for repeat in [false, true] {
        canvas.key(&egui::Event::Key {
            key: Key::Y,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::CTRL,
        });
    }
    assert_eq!(canvas.events.pop_front(), Some(Event::Paste(paste.into())));
    for key in ['x', 'y'] {
        assert_eq!(
            canvas.events.pop_front(),
            Some(Event::Key(KeyEvent::new(
                KeyCode::Char(key),
                KeyModifiers::CONTROL
            )))
        );
    }
    assert!(canvas.events.is_empty());
}

#[test]
fn text_input_strips_control_characters_and_keeps_letters_only() {
    let mut canvas = Canvas::default();
    // Terminal escapes, tabs and break keys must never become editor keys.
    canvas.key(&egui::Event::Text("\u{1b}\u{8}\n\r\t\u{7f}".into()));
    assert!(canvas.events.is_empty());
    canvas.key(&egui::Event::Text("sk-\u{1b}key".into()));
    let mut typed = String::new();
    while let Some(event) = canvas.events.pop_front() {
        let Event::Key(key) = event else {
            panic!("unexpected non-key event");
        };
        let KeyCode::Char(c) = key.code else {
            panic!("a control character reached the editor");
        };
        typed.push(c);
    }
    assert_eq!(typed, "sk-key");
}

#[test]
fn keyboard_tab_and_enter_do_not_also_click_a_toolbar_button() {
    let ctx = Context::default();
    let mut canvas = Canvas::default();
    let view = sample();
    for key in [None, Some(Key::Tab), Some(Key::Enter)] {
        let mut input = RawInput::default();
        if let Some(key) = key {
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = ctx.run(input, |ctx| {
            canvas.draw(ctx, &view, &mut 0, 0, Theme::Terminal).unwrap();
        });
        assert!(canvas.events.is_empty());
        assert!(ctx.memory(|m| m.focused().is_none()));
    }
}

#[test]
fn gpu_is_an_interactive_native_mode_only() {
    use crate::Options;
    use clap::Parser;
    assert!(Options::try_parse_from(["chat", "--native", "--gpu", "--agents"]).is_ok());
    for tail in [
        &["--print"][..],
        &["--write", "--workspace", "."],
        &["--prompt", "test"],
    ] {
        assert!(Options::try_parse_from(["chat", "--native", "--gpu"].iter().chain(tail)).is_err());
    }
    assert!(Options::try_parse_from(["chat", "--gpu"]).is_err());
}

/// Frames until the page asks for no further one.
fn frames(ctx: &Context, canvas: &mut Canvas, view: &View<'_>) -> usize {
    let start = canvas.now;
    for frame in 1..200 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Default::default(),
                Vec2::new(900., 500.),
            )),
            time: Some(start + frame as f64 / 60.),
            ..RawInput::default()
        };
        let output = ctx.run(input, |ctx| {
            let prior = canvas.overflow;
            canvas
                .draw(ctx, view, &mut 0, prior, Theme::Terminal)
                .unwrap();
        });
        let next = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        if frame > 1 && next == Duration::MAX {
            return frame;
        }
    }
    panic!("the page never comes to rest");
}

#[test]
fn a_page_at_rest_asks_for_no_frames() {
    let messages: Vec<_> = (0..9)
        .map(|n| Message::Agent(format!("## Part {n}\n\n| A | B |\n|--|--|\n| 1 | 2 |\n")))
        .chain([Message::User("Next".into())])
        .collect();
    let view = |count| View {
        messages: &messages[..count],
        ..sample()
    };
    for still in [false, true] {
        let ctx = Context::default();
        let mut canvas = Canvas {
            still,
            ..Canvas::default()
        };
        frames(&ctx, &mut canvas, &view(9));
        assert_eq!(canvas.sizes.len(), 9);
        let before = canvas.overflow;
        // A new part fades in and the page follows it. Then both stop.
        let taken = frames(&ctx, &mut canvas, &view(10));
        assert!(canvas.overflow > before);
        assert!(if still { taken == 2 } else { taken > 5 }, "{taken}");
        assert_eq!(canvas.offset, Some(canvas.overflow as f32));
    }
}

#[test]
fn repeated_draws_reuse_laid_out_sections() {
    let messages = [
        Message::Agent("## Part\n\n| A | B |\n|--|--|\n| 1 | 2 |\n".into()),
        Message::User("Next".into()),
        Message::Tool("read_file a".into()),
    ];
    let view = View {
        messages: &messages,
        ..sample()
    };
    let ctx = Context::default();
    let mut canvas = Canvas::default();
    let draw = |ctx: &Context, canvas: &mut Canvas| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Default::default(),
                Vec2::new(900., 500.),
            )),
            ..RawInput::default()
        };
        let _ = ctx.run(input, |ctx| {
            canvas.draw(ctx, &view, &mut 0, 0, Theme::Terminal).unwrap();
        });
    };
    draw(&ctx, &mut canvas);
    assert_eq!(canvas.sections.len(), messages.len());
    // Hold the first layout so a recompute cannot reuse its address.
    let first: Vec<_> = canvas.sections.values().map(|(s, _)| s.clone()).collect();
    let mut first: Vec<usize> = first.iter().map(|s| Arc::as_ptr(s) as usize).collect();
    first.sort_unstable();
    draw(&ctx, &mut canvas);
    let mut after: Vec<usize> = canvas
        .sections
        .values()
        .map(|(s, _)| Arc::as_ptr(s) as usize)
        .collect();
    after.sort_unstable();
    assert_eq!(first, after);
}
