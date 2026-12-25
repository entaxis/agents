//! Tests of the saved chats. Whatever ends a client, a person finds the chats
//! again. Each test has a folder and a gateway of its own.
use super::*;
use agents_runtime::native::{
    listen,
    protocol::{Bill, Content},
};
use std::{fs, os::unix::fs::PermissionsExt};

/// The private folder of one test, which also takes its saved chats.
fn place() -> tempfile::TempDir {
    let folder = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    history::STATE.set(Some(folder.path().into()));
    folder
}

/// A client whose gateway serves two routes and answers each prompt.
fn client() -> (tempfile::TempDir, Run) {
    let folder = place();
    let gateway = folder.path().join("model.sock");
    let socket = listen(&gateway).unwrap();
    std::thread::spawn(move || {
        while let Ok((mut client, _)) = socket.listener.accept() {
            let route = |alias: &str| RouteInfo {
                alias: alias.into(),
                codex: true,
                claude: true,
            };
            let reply = match read_frame(&mut client) {
                Ok(Command::Routes {}) => Response::Routes(["code", "large"].map(route).into()),
                Ok(Command::Quote { alias }) => Response::Quote(Quote {
                    alias,
                    context: 16384,
                    output: 512,
                    ceiling: 5000,
                    revision: 7,
                }),
                Ok(Command::Infer(_) | Command::Stream(_)) => Response::Billed {
                    bill: Bill {
                        input: 20,
                        output: 4,
                        units: 30,
                        thinking: None,
                    },
                    content: Content::Answer("Answer".into()),
                    thoughts: None,
                },
                _ => Response::Refused("unknown-command".into()),
            };
            let _ = write_frame(&mut client, &reply);
        }
    });
    let run = Run {
        gateway,
        ..sample()
    };
    (folder, run)
}

/// A client that starts with `--resume`.
fn open(run: &Run) -> Controller {
    Controller::new(run.clone(), &[], false, true).unwrap()
}

/// One turn with an answer, saved.
fn exchange(chat: &mut Chat, prompt: &str) {
    asked(&mut chat.ui, prompt, "Answer");
    chat.log.push(Message::User(prompt.into()));
    chat.log.push(Message::Agent("Answer".into()));
    chat.save();
}

/// The files of the saved chats, the oldest first.
fn files(folder: &tempfile::TempDir) -> Vec<history::Session> {
    let Ok(entries) = fs::read_dir(folder.path().join("entaxis/agents/sessions")) else {
        return Vec::new();
    };
    let mut files: Vec<history::Session> = entries
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "json"))
        .map(|path| serde_json::from_slice(&fs::read(path).unwrap()).unwrap())
        .collect();
    files.sort_by_key(|session| session.timestamp);
    files
}

/// The route and the prompts of each saved chat, in the order of the routes.
fn kept(folder: &tempfile::TempDir) -> Vec<String> {
    let mut chats: Vec<_> = files(folder)
        .iter()
        .map(|session| {
            let prompts: Vec<_> = session.rounds.iter().map(|r| r.prompt.as_str()).collect();
            format!(
                "{} {}: {}",
                session.agent,
                session.model,
                prompts.join(", ")
            )
        })
        .collect();
    chats.sort();
    chats
}

/// Type into the window, without a display. `\r` is Enter and `\u{4}` is
/// Ctrl+D. Returns false when the client has ended.
#[cfg(feature = "gpu")]
fn write(controller: &mut Controller, text: &str) -> Result<bool> {
    use eframe::egui::{Context, Pos2, RawInput, Rect, Vec2};
    let (mut canvas, ctx) = (screen::window::Canvas::default(), Context::default());
    for c in text.chars() {
        let (code, modifiers) = match c {
            '\r' => (KeyCode::Enter, KeyModifiers::NONE),
            '\u{4}' => (KeyCode::Char('d'), KeyModifiers::CONTROL),
            c => (KeyCode::Char(c), KeyModifiers::NONE),
        };
        let key = Event::Key(KeyEvent::new(code, modifiers));
        canvas.events.push_back(key);
    }
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1140., 780.))),
        ..RawInput::default()
    };
    let mut open = Ok(true);
    let _ = ctx.run(input, |ctx| {
        if open == Ok(true) {
            open = controller.pump(Surface::Window(&mut canvas, ctx), false);
        }
    });
    open
}

#[cfg(feature = "gpu")]
#[test]
fn another_route_or_agent_leaves_the_saved_chat() {
    for (command, other) in [
        ("/model large\r", "native large"),
        ("/agent codex\r\r", "codex code"),
    ] {
        for asks in [false, true] {
            let (folder, run) = client();
            let mut controller = open(&run);
            exchange(&mut controller.chats[0], "First");
            assert_eq!(write(&mut controller, command), Ok(true));
            let mut wanted = vec!["native code: First".to_owned()];
            if asks {
                exchange(controller.chats.last_mut().unwrap(), "Second");
                wanted.push(format!("{other}: Second"));
                wanted.sort();
            }
            assert_eq!(write(&mut controller, "\u{4}"), Ok(false));
            assert_eq!(kept(&folder), wanted, "{command}");
        }
    }
}

#[test]
fn another_route_in_piped_lines_leaves_the_saved_chat() {
    let (folder, run) = client();
    let typed = ["First", "/model large", "Second"].map(|line| Ok(line.to_owned()));
    lines(run, "native".into(), false, typed.into_iter()).unwrap();
    assert_eq!(
        kept(&folder),
        ["native code: First", "native large: Second"]
    );
}

/// Closing the first client is the same as killing it: nothing of it runs.
#[test]
fn a_chat_that_another_client_has_open_stays_with_it() {
    let (folder, run) = client();
    let mut first = open(&run);
    exchange(&mut first.chats[0], "First");
    let mut second = open(&run);
    exchange(&mut first.chats[0], "Newer");
    // A client that ends saves all its chats.
    for chat in &mut second.chats {
        chat.save();
    }
    assert_eq!(kept(&folder), ["native code: First, Newer"]);
    let said = &second.chats[0].status;
    assert!(said.contains("open in another window"), "{said}");
    let piped = || lines(run.clone(), "native".into(), true, std::iter::empty());
    assert!(piped().is_err());

    exchange(&mut second.chats[0], "Other");
    drop(first);
    let third = open(&run);
    let prompts = third.chats[0].ui.screen().unwrap().previous;
    assert_eq!((third.chats.len(), prompts.len()), (1, 2));
}

#[test]
fn a_piped_prompt_keeps_the_page_of_a_saved_chat() {
    let (folder, run) = client();
    exchange(&mut open(&run).chats[0], "First");
    let typed = std::iter::once(Ok("Second".to_owned()));
    lines(run, "native".into(), true, typed).unwrap();
    let page = [
        Message::User("First".into()),
        Message::Agent("Answer".into()),
        Message::User("Second".into()),
        Message::Agent("Answer".into()),
    ];
    assert_eq!(files(&folder)[0].messages, page);
}
