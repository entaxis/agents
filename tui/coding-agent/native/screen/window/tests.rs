use super::super::{
    Activity, Call, Message, SessionRow, plain,
    tests::{sample, settings, subagents},
};
use super::*;
use agents_runtime::native::repl::Need;
use egui::{Modifiers, RawInput, Rect, Shape, Vec2};

fn paint(view: &View<'_>, width: f32, height: f32) -> (String, Canvas) {
    paint_on(Canvas::default(), view, width, height)
}

fn paint_on(mut canvas: Canvas, view: &View<'_>, width: f32, height: f32) -> (String, Canvas) {
    let ctx = Context::default();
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
        state: "Draft".into(),
        log: &[],
        spent: 0,
        active: true,
        need: Need::None,
    }];
    for (width, height) in [(1140., 780.), (480., 420.)] {
        let view = sample();
        let (window, _) = paint(&view, width, height);
        let terminal = plain(&view, 80, 24);
        for label in [
            "What should we work on?",
            "/agent",
            "/model",
            "/chats",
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
        for label in ["Chats", "New chat", "Native", "1 chat"] {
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
        Message::Tool("read_file a".to_owned().into()),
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
        let shortcut = format!("Ctrl+{}", key.to_ascii_uppercase());
        for text in [label, &shortcut] {
            assert!(active.lines().any(|line| line == text), "{active}");
        }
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

/// A person decides about the change, so a long line is never cut.
#[test]
fn a_long_changed_line_goes_on_below_and_the_next_keeps_its_number() {
    let long = "x".repeat(600);
    let messages = [Message::Proposal(format!(
        "- {long}\n- short\n+ new\nedit_file \"a\" · 2 → 1 lines"
    ))];
    let view = View {
        messages: &messages,
        busy: true,
        approval: true,
        ..sample()
    };
    for width in [480., 1140.] {
        let mut canvas = Canvas::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Default::default(),
                Vec2::new(width, 900.),
            )),
            ..RawInput::default()
        };
        let output = Context::default().run(input, |ctx| {
            canvas.draw(ctx, &view, &mut 0, 0, Theme::Terminal).unwrap();
        });
        let texts: Vec<_> = output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                Shape::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let card = texts
            .iter()
            .find(|text| text.galley.job.text.contains(&long))
            .unwrap();
        let rows = &card.galley.rows;
        let drawn: usize = rows.iter().map(|r| r.char_count_excluding_newline()).sum();
        let whole = card.galley.job.text.chars().filter(|c| *c != '\n').count();
        assert_eq!(drawn, whole);
        assert!(card.pos.x + card.galley.size().x <= width);
        let first = rows.iter().position(|row| row.ends_with_newline).unwrap();
        assert!(first > 3, "{first}");
        let next = card.pos.y + rows[first + 1].rect.center().y;
        let beside = texts.iter().any(|text| {
            text.galley.job.text == "2"
                && text.pos.x < card.pos.x
                && (text.pos.y + text.galley.size().y / 2. - next).abs() < 1.
        });
        assert!(beside, "the number of the second line at {width}");
    }
}

#[test]
fn a_narrow_window_leaves_out_whole_hints_from_the_right() {
    let all = [
        "Enter sends",
        "/ menu",
        "Ctrl+O chats",
        "Ctrl+T activity",
        "F4 theme",
        "F5 settings",
    ];
    for (width, shown) in [(1140., 6), (480., 2)] {
        let (window, _) = paint(&sample(), width, 780.);
        let mut rows = window.lines().filter(|line| line.starts_with(all[0]));
        let row = rows.next().unwrap();
        let count = all.iter().filter(|hint| row.contains(*hint)).count();
        assert!(count >= shown, "{row}");
        assert_eq!(row, all[..count].join("   "));
        assert_eq!(count == all.len(), width > 1000., "{row}");
    }
}

#[test]
fn chats_that_need_the_user_have_one_way_there_at_every_size() {
    for (width, height) in [(1140., 780.), (480., 420.)] {
        let view = |needs| View { needs, ..sample() };
        let (window, mut canvas) = paint(&view(2), width, height);
        assert!(window.lines().any(|line| line == "2 need you"), "{window}");
        assert!(!paint(&view(0), width, height).0.contains("need you"));
        canvas.action(ScreenAction::Attend);
        assert_eq!(
            canvas.events.pop_front(),
            Some(Event::Key(KeyEvent::new(
                KeyCode::Char('g'),
                KeyModifiers::CONTROL
            )))
        );
    }
}

#[test]
fn a_sub_agent_has_a_row_and_a_way_back_at_every_size() {
    let chat = subagents();
    for (width, height) in [(1140., 780.), (480., 420.)] {
        let view = View {
            messages: &chat,
            subagents: 2,
            busy: true,
            ..sample()
        };
        // Only a canvas for a program keeps the places of its parts.
        let canvas = Canvas {
            hand: remote::Hand::new(true),
            ..Canvas::default()
        };
        let (window, canvas) = paint_on(canvas, &view, width, height);
        for part in [
            "Guide",
            "asks you  ·  3 calls  ·  USD 0.0021",
            "changed start.md",
        ] {
            assert!(window.contains(part), "{part}\n{window}");
        }
        assert!(
            window.contains("failed  ·  1 call  ·  USD 0.000020"),
            "{window}"
        );
        let drawn = canvas.drawn();
        assert!(
            drawn.iter().any(|(part, _)| part == "Sub-agent 2"),
            "{drawn:?}"
        );
        let view = View {
            visited: Some(1),
            ..view
        };
        let (window, mut canvas) = paint(&view, width, height);
        assert!(window.contains("Back to the chat"), "{window}");
        canvas.action(ScreenAction::Back);
        let esc = Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(canvas.events.pop_front(), Some(esc));
    }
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

/// The boxes of the glyphs that a person sees, row by row.
fn inked(galley: &egui::Galley, at: egui::Pos2) -> Vec<Vec<Rect>> {
    let glyphs = |row: &egui::epaint::text::Row| {
        let seen = row.glyphs.iter().filter(|g| !g.chr.is_whitespace());
        seen.map(|g| paint::cell(g).translate(at.to_vec2()))
            .collect()
    };
    galley.rows.iter().map(glyphs).collect()
}

/// `Copy` of an answer, of a card in it and of an error have a place of their
/// own at every width. A text gives up no more than the rows beside it.
#[test]
fn no_text_lies_under_a_copy_button() {
    let long = "I have no shell and no task runner, only reads, writes and search. ".repeat(12);
    let word = "unbroken/".repeat(60);
    let chips = "Run `task check --all` or `task test` here. ".repeat(12);
    let table = "| Name | What it does |\n|--|--|\n| check | Look at every file |\n";
    let wide = format!("| Name | {long} |\n|--|--|\n| check | Read |\n");
    let answers = [
        ("paragraph", long.clone()),
        ("word", word.clone()),
        ("chips", chips),
        ("short", "Done.".into()),
        ("heading 1", format!("# {long}")),
        ("heading 4", format!("#### {long}")),
        ("heading 6", format!("###### {long}")),
        ("list", format!("- {long}\n- {long}\n")),
        ("tasks", format!("1. [x] {long}\n2. [ ] {long}\n")),
        ("code", format!("```rust\nfn main() {{}} // {long}\n```\n")),
        ("listed code", format!("- ```\n  {long}\n  ```\n")),
        ("table", table.into()),
        ("wide table", wide),
        ("rule", format!("---\n\n{long}")),
        ("quote", format!("> {long}")),
        ("notice", format!("> [!WARNING]\n> {long}")),
    ];
    let answers = answers.map(|(kind, text)| (kind, Message::Agent(text)));
    let errors = [("error", long.clone()), ("error of one word", word)];
    let errors = errors.map(|(kind, text)| (kind, Message::Error(text)));
    let ctx = Context::default();
    let mut wrong = Vec::new();
    for (kind, message) in answers.into_iter().chain(errors) {
        let messages = [message];
        let view = View {
            messages: &messages,
            activity: None,
            ..sample()
        };
        for width in (460..1300).step_by(35) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Default::default(),
                    Vec2::new(width as f32, 1600.),
                )),
                ..RawInput::default()
            };
            let mut canvas = Canvas::default();
            let output = ctx.run(input, |ctx| {
                canvas.draw(ctx, &view, &mut 0, 0, Theme::Terminal).unwrap();
            });
            let mut texts = Vec::new();
            for shape in output.shapes {
                if let Shape::Text(text) = shape.shape {
                    texts.push((text.pos, text.galley.clone()));
                }
            }
            let mut buttons = Vec::new();
            for (n, (at, galley)) in texts.iter().enumerate() {
                if galley.text() == "Copy" {
                    let center = galley.rect.translate(at.to_vec2()).center();
                    buttons.push((n, Rect::from_center_size(center, Vec2::new(58., 22.))));
                }
            }
            assert!(!buttons.is_empty(), "{kind} at {width}");
            for (n, (at, galley)) in texts.iter().enumerate() {
                let rows = inked(galley, *at);
                let under = |glyph: &Rect| {
                    let mut others = buttons.iter().filter(|(button, _)| *button != n);
                    others.any(|(_, button)| button.shrink(0.5).intersects(*glyph))
                };
                if rows.iter().flatten().any(under) {
                    let start: String = galley.text().chars().take(20).collect();
                    wrong.push(format!("{kind} at {width}: {start}"));
                }
                if galley.text().trim() != long.trim() || kind.contains("table") {
                    continue;
                }
                // Search counts the characters of the rows.
                let glyphs = galley.rows.iter().flat_map(|row| &row.glyphs);
                let shown: String = glyphs.map(|glyph| glyph.chr).collect();
                assert_eq!(shown, galley.text(), "{kind} at {width}");
                let ends = rows.iter().skip(1).flatten().map(Rect::right);
                assert!(
                    ends.fold(0., f32::max) > buttons[0].1.left(),
                    "{kind} at {width} leaves the column empty"
                );
            }
        }
    }
    assert!(wrong.is_empty(), "{} places: {wrong:#?}", wrong.len());
}

/// Every text of one frame and its place.
fn texts(
    ctx: &Context,
    canvas: &mut Canvas,
    view: &View<'_>,
    scroll: &mut usize,
    event: Option<egui::Event>,
) -> Vec<(String, egui::Pos2)> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(
            Default::default(),
            Vec2::new(900., 500.),
        )),
        time: Some(canvas.now + 1. / 60.),
        events: event.into_iter().collect(),
        ..RawInput::default()
    };
    let output = ctx.run(input, |ctx| {
        let prior = canvas.overflow;
        canvas
            .draw(ctx, view, scroll, prior, Theme::Terminal)
            .unwrap();
    });
    output
        .shapes
        .into_iter()
        .filter_map(|shape| match shape.shape {
            Shape::Text(text) => Some((text.galley.job.text.clone(), text.pos)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_click_on_a_tool_row_opens_its_output_and_the_row_stays_in_place() {
    let source: String = (1..=40).map(|n| format!("let n{n} = {n};\n")).collect();
    let call = |text: &str, output: &str| {
        Message::Tool(Call {
            text: text.into(),
            output: Some(output.into()),
            ..Call::default()
        })
    };
    let messages = [
        Message::Agent("Text\n\n".repeat(30)),
        call("search  first  ✓  9ms", "a.rs:1: first"),
        call("read_file  second.rs  ✓  9ms", &source),
        call("search  third  ✓  9ms", "a.rs:1: third"),
    ];
    let view = |opened| View {
        messages: &messages,
        opened,
        reveal: opened.is_some(),
        ..sample()
    };
    let ctx = Context::default();
    let mut canvas = Canvas {
        still: true,
        ..Canvas::default()
    };
    let mut scroll = 0;
    let place = |texts: &[(String, egui::Pos2)], name: &str| {
        let found = texts.iter().find(|(text, _)| text == name);
        found.unwrap_or_else(|| panic!("{name}")).1
    };
    // Open the second one, change to the first and close it again.
    let mut opened = None;
    for (call, name, part) in [
        (1, "second.rs", Some("let n40 = 40;")),
        (0, "first", Some("a.rs:1: first")),
        (0, "first", None),
    ] {
        texts(&ctx, &mut canvas, &view(opened), &mut scroll, None);
        let page = texts(&ctx, &mut canvas, &view(opened), &mut scroll, None);
        let at = place(&page, name) + Vec2::new(4., 4.);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for event in [egui::Event::PointerMoved(at), button(true), button(false)] {
            assert_eq!(canvas.chosen, None);
            texts(&ctx, &mut canvas, &view(opened), &mut scroll, Some(event));
        }
        assert_eq!(canvas.chosen.take(), Some(Opens::Output(call)));
        opened = part.map(|_| call);
        let page = texts(&ctx, &mut canvas, &view(opened), &mut scroll, None);
        let moved = place(&page, name) + Vec2::new(4., 4.) - at;
        // A page that got shorter ends at its last row.
        assert!(moved.length() < 1.5 || scroll == 0, "{name} {moved:?}");
        let text = page.into_iter().map(|(text, _)| text).collect::<String>();
        assert_eq!(text.contains(part.unwrap_or("a.rs:1")), part.is_some());
    }
    assert!(canvas.events.is_empty());
    assert_eq!(scroll, 0);
}

#[test]
fn a_click_on_the_settings_page_becomes_the_keys_of_a_person() {
    let page = settings(false);
    let ctx = Context::default();
    let mut canvas = Canvas {
        still: true,
        ..Canvas::default()
    };
    let view = View {
        settings: Some(&page),
        ..sample()
    };
    let mut click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for event in [egui::Event::PointerMoved(at), button(true), button(false)] {
            texts(&ctx, &mut canvas, &view, &mut 0, Some(event));
        }
        let code = |event| match event {
            Event::Key(key) => key.code,
            other => panic!("{other:?}"),
        };
        canvas.events.drain(..).map(code).collect::<Vec<_>>()
    };
    click(egui::Pos2::ZERO);
    let other = Context::default();
    let mut fresh = Canvas {
        still: true,
        ..Canvas::default()
    };
    texts(&other, &mut fresh, &view, &mut 0, None);
    let shown = texts(&other, &mut fresh, &view, &mut 0, None);
    let nth = |text: &str, n: usize| {
        let mut found = shown.iter().filter(|(shown, _)| shown == text);
        found.nth(n).unwrap().1 + Vec2::new(3., 6.)
    };
    assert_eq!(click(nth("›", 0)), [KeyCode::Right]);
    assert_eq!(click(nth("‹", 1)), [KeyCode::Down, KeyCode::Left]);
    let row = nth("Budget of a chat", 0);
    assert_eq!(click(row), [KeyCode::Down, KeyCode::Enter]);
}

#[test]
fn the_settings_page_shows_its_end_and_comes_back_to_the_chosen_row() {
    let mut page = settings(false);
    let ctx = Context::default();
    let mut canvas = Canvas {
        hand: remote::Hand::new(true),
        still: true,
        ..Canvas::default()
    };
    let view = View {
        settings: Some(&page),
        ..sample()
    };
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0., -200.),
        modifiers: Modifiers::NONE,
    };
    texts(&ctx, &mut canvas, &view, &mut 0, None);
    assert!(canvas.drawn().iter().any(|(name, _)| name == "scrollbar"));
    texts(&ctx, &mut canvas, &view, &mut 0, Some(wheel));
    assert!(canvas.settings.unwrap().1 > 0.);
    let key = egui::Event::Key {
        key: egui::Key::ArrowRight,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    texts(&ctx, &mut canvas, &view, &mut 0, Some(key));
    assert_eq!(canvas.settings.unwrap().1, 0.);

    page.asks = true;
    page.notice = "Reset all settings?".into();
    let view = View {
        settings: Some(&page),
        status: &page.notice,
        ..sample()
    };
    let shown = texts(&ctx, &mut canvas, &view, &mut 0, None);
    let places = |text: &str| -> Vec<_> {
        let found = shown.iter().filter(|(shown, _)| shown == text);
        found.map(|(_, at)| at.y).collect()
    };
    let asked = places("Reset all settings?");
    assert_eq!(asked.len(), 1);
    assert!(asked[0] < places("You can change")[0]);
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
fn an_open_microphone_shows_its_row_and_stop_beside_the_primary_button() {
    use super::super::super::audio::tests::{recorded, recording};
    let (open, kept) = (recording(), recorded());
    for (width, height) in [(1140., 780.), (480., 420.)] {
        for (busy, approval) in [(false, false), (true, false), (true, true)] {
            let view = View {
                audio: Some(&open),
                busy,
                approval,
                ..sample()
            };
            let (text, mut canvas) = paint(&view, width, height);
            assert!(text.lines().any(|line| line == "Stop"), "{text}");
            assert!(text.contains("Recording 0:07"), "{text}");
            canvas.action(ScreenAction::Record);
            canvas.key(&egui::Event::Key {
                key: Key::R,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: Modifiers::CTRL,
            });
            assert_eq!(
                canvas.events,
                [Event::Key(KeyEvent::new(
                    KeyCode::Char('r'),
                    KeyModifiers::CONTROL
                ))]
            );
        }
    }
    let view = View {
        audio: Some(&kept),
        ..sample()
    };
    let (text, _) = paint(&view, 1140., 780.);
    assert!(text.lines().any(|line| line == "Record"), "{text}");
    assert!(text.contains("Recorded 0:07"), "{text}");
    let mut canvas = Canvas::default();
    frames(&Context::default(), &mut canvas, &view);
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
        assert_eq!(canvas.sections.len(), 9);
        let before = canvas.overflow;
        // A new part fades in and the page follows it. Then both stop.
        let taken = frames(&ctx, &mut canvas, &view(10));
        assert!(canvas.overflow > before);
        assert!(if still { taken == 2 } else { taken > 5 }, "{taken}");
        assert_eq!(canvas.offset, Some(canvas.overflow as f32));

        // The settings page scrolls to its last row and stops too.
        let page = settings(false);
        for selected in [0, page.rows().count() - 1] {
            let view = View {
                settings: Some(&page),
                selected,
                ..sample()
            };
            frames(&ctx, &mut canvas, &view);
            let (row, goal, _) = canvas.settings.unwrap();
            assert_eq!((row, goal > 0.), (selected, selected > 0));
        }
    }
}

#[test]
fn repeated_draws_reuse_laid_out_sections() {
    let messages = [
        Message::Agent("## Part\n\n| A | B |\n|--|--|\n| 1 | 2 |\n".into()),
        Message::User("Next".into()),
        Message::Tool("read_file a".to_owned().into()),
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

/// A picture in a reply shows its alt text and path in the window.
#[test]
fn a_picture_shows_its_alt_text_and_path_in_the_window() {
    let messages = [Message::Agent(
        "Text before the picture.\n\n![Retry chart](docs/chart.png)\n\nThe chart comes from the workspace.".into(),
    )];
    let view = View {
        messages: &messages,
        activity: None,
        ..sample()
    };
    let (window, _) = paint(&view, 900., 700.);
    for part in [
        "Text before the picture.",
        "Retry chart",
        "docs/chart.png",
        "The chart comes from the workspace.",
    ] {
        assert!(window.contains(part), "{part} is missing from:\n{window}");
    }
}
