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

/// A client whose gateway serves two routes and answers each prompt. The answer
/// to "Silence" has no text and costs the same.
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
                Ok(Command::Infer(ask) | Command::Stream(ask)) => Response::Billed {
                    bill: Bill {
                        input: 20,
                        output: 4,
                        units: 30,
                        thinking: None,
                    },
                    content: Content::Answer(match ask.prompt.as_str() {
                        "Silence" => String::new(),
                        _ => "Answer".into(),
                    }),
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

/// Type into the window, without a display. `\r` is Enter, and `\u{4}`,
/// `\u{e}` and `\u{f}` are Ctrl with D, N and O. Returns false when the client
/// has ended.
#[cfg(feature = "gpu")]
fn write(controller: &mut Controller, text: &str) -> Result<bool> {
    use eframe::egui::{Context, Pos2, RawInput, Rect, Vec2};
    let (mut canvas, ctx) = (screen::window::Canvas::default(), Context::default());
    for c in text.chars() {
        let (code, modifiers) = match c {
            '\r' => (KeyCode::Enter, KeyModifiers::NONE),
            '\u{4}' => (KeyCode::Char('d'), KeyModifiers::CONTROL),
            '\u{e}' => (KeyCode::Char('n'), KeyModifiers::CONTROL),
            '\u{f}' => (KeyCode::Char('o'), KeyModifiers::CONTROL),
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

/// The first prompt of the chat that is in front after a start.
#[cfg(feature = "gpu")]
fn ahead(run: &Run, agents: bool) -> String {
    let mut controller = Controller::new(run.clone(), &[], agents, true).unwrap();
    if agents {
        assert_eq!(write(&mut controller, "\r"), Ok(true));
    }
    let focus = controller.sessions.focus().unwrap();
    assert!(!focus.browsing);
    let rounds = controller.chats[focus.active].ui.screen().unwrap().previous;
    rounds.first().map_or(String::new(), |r| r.prompt.clone())
}

/// Open a chat from the overview, `up` rows above the one in front.
#[cfg(feature = "gpu")]
fn turn_to(controller: &mut Controller, up: usize) {
    let keys = format!("\u{f}{}\r", "k".repeat(up));
    assert_eq!(write(controller, &keys), Ok(true));
}

/// Another client has the newest chat open all the time.
#[cfg(feature = "gpu")]
#[test]
fn the_chat_in_front_at_the_end_is_in_front_again() {
    let prompts = ["First", "Second", "Third"];
    let mut wrong = Vec::new();
    for (front, wanted) in prompts.into_iter().enumerate() {
        for (n, end) in ["key", "button", "kill"]
            .into_iter()
            .cycle()
            .take(6)
            .enumerate()
        {
            let agents = n > 2;
            let (_folder, run) = client();
            let mut other = open(&run);
            exchange(&mut other.chats[0], "Other");
            let mut controller = open(&run);
            for (n, prompt) in prompts.into_iter().enumerate() {
                if n > 0 {
                    assert_eq!(write(&mut controller, "\u{e}"), Ok(true));
                }
                exchange(&mut controller.chats[n], prompt);
            }
            turn_to(&mut controller, 2 - front);
            assert_eq!(controller.sessions.focus().unwrap().active, front);
            exchange(&mut other.chats[0], "Newer");
            match end {
                "key" => {
                    assert_eq!(write(&mut controller, "\u{4}"), Ok(false));
                    drop(controller);
                }
                "button" => screen::window::close(controller),
                _ => drop(controller),
            }
            let found = ahead(&run, agents);
            if found != wanted {
                wrong.push(format!("{end}, agents {agents}: {found} for {wanted}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[cfg(feature = "gpu")]
#[test]
fn an_answer_in_another_chat_does_not_bring_it_to_the_front() {
    let (_folder, run) = client();
    let mut controller = open(&run);
    exchange(&mut controller.chats[0], "First");
    assert_eq!(write(&mut controller, "\u{e}"), Ok(true));
    exchange(&mut controller.chats[1], "Second");
    turn_to(&mut controller, 1);
    assert_eq!(write(&mut controller, "Again\r"), Ok(true));
    turn_to(&mut controller, 1);
    while controller.chats[0].activity.running() {
        assert_eq!(write(&mut controller, ""), Ok(true));
    }
    assert!(controller.chats[0].log.len() > 2);
    drop(controller);
    assert_eq!(ahead(&run, false), "Second");
}

/// An empty chat is not saved.
#[cfg(feature = "gpu")]
#[test]
fn the_chat_used_last_is_in_front_after_an_empty_one() {
    for killed in [true, false] {
        let (_folder, run) = client();
        let mut controller = open(&run);
        exchange(&mut controller.chats[0], "First");
        assert_eq!(write(&mut controller, "\u{e}"), Ok(true));
        exchange(&mut controller.chats[1], "Second");
        assert_eq!(write(&mut controller, "\u{e}"), Ok(true));
        exchange(&mut controller.chats[0], "Last");
        if !killed {
            assert_eq!(write(&mut controller, "\u{4}"), Ok(false));
        }
        drop(controller);
        assert_eq!(ahead(&run, false), "First", "killed: {killed}");
    }
}

#[test]
fn another_route_in_piped_lines_leaves_the_saved_chat() {
    let (folder, run) = client();
    let typed = ["First", "/model large", "Second"].map(|line| Ok(line.to_owned()));
    lines(run, "native".into(), false, typed.into_iter(), None, None).unwrap();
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
    let piped = || lines(run.clone(), "native".into(), true, std::iter::empty(), None, None);
    assert!(piped().is_err());

    exchange(&mut second.chats[0], "Other");
    drop(first);
    let third = open(&run);
    let prompts = third.chats[0].ui.screen().unwrap().previous;
    assert_eq!((third.chats.len(), prompts.len()), (1, 2));
}

#[test]
fn a_turn_that_was_killed_opens_again_with_what_it_did() {
    let (_folder, run) = client();
    let mut first = open(&run);
    let chat = &mut first.chats[0];
    exchange(chat, "First");
    chat.ui.insert("Second").unwrap();
    chat.enter(false, &[], &[]).unwrap();
    // The prompt alone is there before the first step.
    drop(first);
    let mut second = open(&run);
    let chat = second.chats.last_mut().unwrap();
    let says = |chat: &Chat, wanted: &str| {
        let found = chat.log.iter().any(|m| format!("{m:?}").contains(wanted));
        assert!(found, "no {wanted}: {:?}", chat.log);
    };
    says(chat, "User(\"Second\")");
    says(chat, "did not end");

    chat.ui.insert("Third").unwrap();
    chat.enter(false, &[], &[]).unwrap();
    for step in [
        Progress::Reserved {
            turn: 1,
            ceiling: 5000,
        },
        charged(1),
        Progress::Tool {
            tool: Tool::ReadFile,
            target: "src/main.rs".into(),
            to: None,
        },
        Progress::Observed {
            ok: true,
            output: "fn main() {}".into(),
        },
        Progress::Reserved {
            turn: 2,
            ceiling: 5000,
        },
    ] {
        chat.update(Instant::now(), Update::Step(step));
    }
    let rows = chat.log.clone();
    drop(second);

    let third = open(&run);
    let chat = third.chats.last().unwrap();
    assert_eq!(chat.log[..rows.len()], rows[..]);
    says(chat, "User(\"Third\")");
    says(chat, "read_file  src/main.rs  ✓");
    let screen = chat.ui.screen().unwrap();
    // The bills of both turns, and what the open call can still cost.
    assert_eq!(screen.spent, 5 + 9 + 5000);
    let last = screen.previous.last().unwrap();
    assert_eq!(last.prompt, "Third");
    for part in ["did not end", "read_file src/main.rs (done):\nfn main() {}"] {
        assert!(last.answer.contains(part), "{}", last.answer);
    }
}

#[test]
fn a_chat_that_cannot_be_saved_says_so() {
    let (folder, run) = client();
    let mut chat = Chat::new(run, "native".into());
    fs::write(folder.path().join("entaxis"), "no folder").unwrap();
    chat.ui.insert("First").unwrap();
    chat.enter(false, &[], &[]).unwrap();
    chat.update(Instant::now(), Update::Done(Ok("Answer".into())));
    let said = chat.status(&chat.ui.screen().unwrap());
    assert!(said.contains("not saved"), "{said}");
}

#[cfg(feature = "gpu")]
#[test]
fn a_client_that_loses_a_chat_at_its_end_says_so() {
    let (folder, run) = client();
    let mut controller = open(&run);
    exchange(&mut controller.chats[0], "First");
    fs::remove_dir_all(folder.path().join("entaxis")).unwrap();
    fs::write(folder.path().join("entaxis"), "no folder").unwrap();
    let end = write(&mut controller, "\u{4}");
    assert!(
        end.as_ref().is_err_and(|e| e.contains("not saved")),
        "{end:?}"
    );
}

#[test]
fn a_saved_chat_that_cannot_be_read_is_named() {
    let (folder, run) = client();
    exchange(&mut open(&run).chats[0], "First");
    let bad = folder.path().join("entaxis/agents/sessions/bad.json");
    fs::write(&bad, "{not json").unwrap();
    let controller = open(&run);
    let said = &controller.chats[0].status;
    assert!(said.contains("bad.json"), "{said}");
    assert_eq!(controller.chats[0].log.len(), 2);
    assert!(bad.exists());
}

#[test]
fn a_saved_chat_that_cannot_be_opened_says_the_reason() {
    let (folder, run) = client();
    let mut first = open(&run);
    exchange(&mut first.chats[0], "First");
    let id = first.chats[0].snapshot().unwrap().id;
    drop(first);
    let saved = folder.path().join("entaxis/agents/sessions");
    let lock = saved.join(format!("{id}.open"));
    let _ = fs::remove_file(&lock);
    fs::create_dir(&lock).unwrap();
    let says = |wanted: &str| {
        let said = open(&run).chats[0].status.clone();
        assert!(said.contains(wanted), "{said}");
        let piped = lines(run.clone(), "native".into(), true, std::iter::empty(), None, None);
        assert_eq!(piped, Err(said));
    };
    says("do not open · Is a directory");
    fs::remove_dir_all(folder.path().join("entaxis")).unwrap();
    fs::write(folder.path().join("entaxis"), "no folder").unwrap();
    says("do not open · ");
}

/// Every question of a start is on the thread that draws and takes the keys.
#[test]
fn a_gateway_that_does_not_answer_lets_the_client_open() {
    let (told, answer) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let folder = place();
        let gateway = folder.path().join("model.sock");
        let _socket = listen(&gateway).unwrap();
        let saved = folder.path().join("entaxis/agents/sessions");
        for name in ["one", "two", "three"] {
            let session = history::Session {
                id: name.into(),
                agent: "native".into(),
                model: "code".into(),
                workspace: None,
                spent: 5,
                rounds: Vec::new(),
                messages: vec![Message::User(name.into())],
                timestamp: 0,
            };
            history::save_at(&saved, &session).unwrap();
        }
        let run = Run {
            gateway,
            ..sample()
        };
        told.send(open(&run).chats.len()).unwrap();
    });
    assert_eq!(answer.recv_timeout(Duration::from_secs(10)), Ok(3));
    client.join().unwrap();
}

#[test]
fn a_saved_chat_without_its_route_opens_and_goes_on_with_another() {
    let (_folder, run) = client();
    let mut gone = open(&run);
    gone.chats[0].run.model = "gone".into();
    exchange(&mut gone.chats[0], "First");
    let same = |chat: &Chat, before: &history::Session| {
        let now = chat.snapshot().unwrap();
        assert_eq!((&now.id, &now.messages), (&before.id, &before.messages));
    };
    let before = gone.chats[0].snapshot().unwrap();
    drop(gone);
    let mut again = open(&run);
    let chat = &mut again.chats[0];
    same(chat, &before);
    chat.ui.insert("Second").unwrap();
    let why = problem(&chat.enter(false, &[], &[]).unwrap_err());
    assert!(why.contains("/model"), "{why}");
    chat.ui.key("clear").unwrap();
    chat.ui.insert("/model large").unwrap();
    assert_eq!(chat.enter(false, &[], &[]), Ok(Intent::Idle));
    let screen = chat.ui.screen().unwrap();
    assert_eq!((chat.run.model.as_str(), screen.spent), ("large", 5));
    assert_eq!(screen.previous[0].prompt, "First");
    same(chat, &before);
}

#[test]
fn a_piped_prompt_keeps_the_page_of_a_saved_chat() {
    let (folder, run) = client();
    exchange(&mut open(&run).chats[0], "First");
    let typed = std::iter::once(Ok("Second".to_owned()));
    lines(run, "native".into(), true, typed, None, None).unwrap();
    let page = [
        Message::User("First".into()),
        Message::Agent("Answer".into()),
        Message::User("Second".into()),
        Message::Agent("Answer".into()),
    ];
    assert_eq!(files(&folder)[0].messages, page);
}

#[test]
fn a_piped_turn_that_failed_is_saved_with_its_cost() {
    let (folder, run) = client();
    let typed = ["First", "Silence"].map(|line| Ok(line.to_owned()));
    assert!(lines(run, "native".into(), false, typed.into_iter(), None, None).is_err());
    let saved = &files(&folder)[0];
    assert_eq!(saved.spent, 60);
    let [.., Message::User(prompt), Message::Error(_)] = &saved.messages[..] else {
        panic!("{:?}", saved.messages);
    };
    assert_eq!(prompt, "Silence");
}

/// 31 exchanges are the most that a chat condenses at once.
#[test]
fn a_summary_that_is_full_leaves_out_the_oldest_exchanges() {
    let rounds: Vec<Round> = (1..=31)
        .map(|n| Round {
            prompt: format!("{n}: {}", "я".repeat(190)),
            answer: "Answer".into(),
        })
        .collect();
    let text = summarize(&rounds);
    let starts: Vec<_> = text.lines().filter_map(|l| l.split(':').next()).collect();
    assert_eq!(starts.last(), Some(&"31"), "{starts:?}");
    assert!(starts.is_sorted_by_key(|n| n.parse::<usize>().unwrap()));
    assert!(text.len() <= 8 * 1024 && starts.len() < 31);
}

#[test]
fn a_second_compact_keeps_the_first_summary() {
    let mut repl = Repl::default();
    for n in 1..=4 {
        asked(&mut repl, &format!("Question {n}"), "Answer");
    }
    compact(&mut repl).unwrap();
    asked(&mut repl, "Question 5", "Answer");
    compact(&mut repl).unwrap();
    let summary = &repl.screen().unwrap().previous[0].answer;
    let lines: Vec<_> = summary.lines().collect();
    let wanted = [
        "Question 1 → Answer",
        "Question 2 → Answer",
        "Question 3 → Answer",
    ];
    assert_eq!(lines, wanted);
}
