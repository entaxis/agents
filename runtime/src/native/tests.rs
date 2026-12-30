use super::{
    context::{Shown, Touched},
    delegate::Act,
    protocol::*,
    *,
};
use std::{path::Path, sync::atomic::AtomicBool};

mod failures;

fn quote() -> Quote {
    Quote {
        alias: "code".into(),
        context: 16384,
        output: 512,
        revision: 7,
        ceiling: 5000,
    }
}

#[test]
fn local_native_round() {
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let socket = dir.path().join("model.sock");
    let listener = listen(&socket).unwrap();
    assert!(listen(&socket).is_err());
    let service = std::thread::spawn(move || {
        let (mut client, _) = listener.listener.accept().unwrap();
        peer(&client).unwrap();
        assert!(
            matches!(read_frame::<Command>(&mut client).unwrap(),Command::Quote{alias} if alias=="code")
        );
        write_frame(&mut client, &Response::Quote(quote())).unwrap();
        let (mut client, _) = listener.listener.accept().unwrap();
        let asked = read_frame::<Command>(&mut client).unwrap();
        assert!(matches!(asked, Command::Tools {}));
        let older = Response::Refused("invalid-request".into());
        write_frame(&mut client, &older).unwrap();
        let (mut client, _) = listener.listener.accept().unwrap();
        let Command::Infer(body) = read_frame(&mut client).unwrap() else {
            panic!("no request")
        };
        body.admit(&quote()).unwrap();
        assert_eq!(body.prompt, "What else?");
        assert!(body.history.is_empty() && body.tools.is_empty());
        assert_eq!(body.previous[0].answer, "Hello");
        let mut changed = quote();
        changed.revision += 1;
        assert_eq!(body.admit(&changed).unwrap_err(), "stale-quote");
        write_frame(
            &mut client,
            &Response::Billed {
                bill: Bill {
                    thinking: None,
                    input: 20,
                    output: 4,
                    units: 30,
                },
                content: Content::Answer("World".into()),
                thoughts: None,
            },
        )
        .unwrap();
    });
    let run = Run {
        gateway: socket,
        model: "code".into(),
        instructions: "Only answer.".into(),
        workspace: None,
        #[cfg(feature = "worker")]
        task: None,
        allowed: None,
        reviewer: false,
        delegates: false,
        max_turns: 3,
        budget: 5500,
        timeout: std::time::Duration::from_secs(30),
    };
    let prior = [Round {
        prompt: "Start".into(),
        answer: "Hello".into(),
    }];
    let mut total = 0;
    let answer = run
        .perform("What else?", &prior, &AtomicBool::new(false), |e| {
            if let Progress::Charged(usage) = e {
                total = usage.units;
            }
            Ok(())
        })
        .unwrap();
    service.join().unwrap();
    assert_eq!(answer, "World");
    assert_eq!(total, 30);
}

/// A gateway from before a command refuses it, and the rest still counts.
#[test]
fn older_gateway_reports_knowledge() {
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let socket = dir.path().join("model.sock");
    let listener = listen(&socket).unwrap();
    let service = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut client, _) = listener.listener.accept().unwrap();
            let reply = match read_frame::<Command>(&mut client).unwrap() {
                Command::Quote { alias } if alias == "code" => Response::Quote(quote()),
                _ => Response::Refused("invalid-request".into()),
            };
            write_frame(&mut client, &reply).unwrap();
        }
    });
    let report = report(&socket, "code").unwrap();
    service.join().unwrap();
    assert_eq!(report.quote.unwrap().revision, 7);
    assert!(report.tools.is_none() && report.detail.is_none());
}

/// The gateway answers with calls the session refuses. Each one is paid,
/// runs nothing, and the next request says why it was refused.
#[test]
fn refused_reply_asked_again() {
    let call = |action| {
        Content::Call(Call {
            id: "c1".into(),
            action,
        })
    };
    let same = || Action::EditFile {
        path: "README.md".into(),
        before: "a".into(),
        after: "a".into(),
    };
    let outside = || Action::WriteFile {
        path: "/tmp/foo".into(),
        content: "a".into(),
    };
    let ask = |replies: Vec<Content>| {
        let dir = tempfile::Builder::new()
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let socket = dir.path().join("model.sock");
        let listener = listen(&socket).unwrap();
        let service = std::thread::spawn(move || {
            let (mut client, _) = listener.listener.accept().unwrap();
            read_frame::<Command>(&mut client).unwrap();
            write_frame(&mut client, &Response::Quote(quote())).unwrap();
            let (mut client, _) = listener.listener.accept().unwrap();
            read_frame::<Command>(&mut client).unwrap();
            write_frame(&mut client, &Response::Refused("invalid-request".into())).unwrap();
            let mut prompts = Vec::new();
            for content in replies {
                let (mut client, _) = listener.listener.accept().unwrap();
                let Command::Infer(body) = read_frame(&mut client).unwrap() else {
                    panic!("no request")
                };
                body.admit(&quote()).unwrap();
                assert!(body.history.is_empty());
                prompts.push(body.prompt);
                let bill = Bill {
                    thinking: None,
                    input: 20,
                    output: 4,
                    units: 30,
                };
                write_frame(
                    &mut client,
                    &Response::Billed {
                        bill,
                        content,
                        thoughts: None,
                    },
                )
                .unwrap();
            }
            prompts
        });
        let run = Run {
            gateway: socket,
            model: "code".into(),
            instructions: "Edit files.".into(),
            workspace: Some(sandbox::Workspace::without_tools(dir.path())),
            #[cfg(feature = "worker")]
            task: None,
            allowed: None,
            reviewer: false,
            delegates: false,
            max_turns: 4,
            budget: 50000,
            timeout: std::time::Duration::from_secs(30),
        };
        let (mut spent, mut refused) = (0, Vec::new());
        let answer = run.perform("Shorten it", &[], &AtomicBool::new(false), |e| {
            match e {
                Progress::Charged(usage) => spent = usage.units,
                Progress::Refused {
                    call,
                    reason,
                    fault,
                    ..
                } => refused.push((call, reason, fault.map(|fault| fault.name().to_owned()))),
                Progress::Tool { .. } => panic!("a refused call ran"),
                _ => {}
            }
            Ok(())
        });
        (answer, spent, refused, service.join().unwrap())
    };

    let done = Content::Answer("Done".into());
    let (answer, spent, refused, prompts) =
        ask(vec![call(same()), call(outside()), Content::Invalid, done]);
    assert_eq!(answer.unwrap(), "Done");
    assert_eq!(spent, 120);
    let edit = Some((Tool::EditFile, "README.md".into()));
    let same_text = Some("same_text".into());
    assert_eq!(refused[0], (edit, "invalid-call".into(), same_text));
    assert_eq!(refused[1].2.as_deref(), Some("absolute_path"));
    let unreadable = (None, "invalid-provider-result".into(), None);
    assert_eq!(refused[2], unreadable);
    assert_eq!(prompts[0], "Shorten it");
    for (prompt, reason) in prompts[1..].iter().zip([
        "edit_file README.md: the old and the new text are the same",
        "write_file /tmp/foo: the path must be relative to the project",
        "a change or check must be the only call in a reply",
    ]) {
        assert!(prompt.starts_with("Shorten it\n\n[Note: "));
        assert!(prompt.contains(reason), "{prompt}");
        assert_eq!(prompt.matches("refused").count(), 1);
    }

    let (answer, spent, refused, _) = ask((0..4).map(|_| call(same())).collect());
    assert_eq!(answer.unwrap_err(), "invalid-call");
    assert_eq!((spent, refused.len()), (120, 4));
}

/// A reply that nobody can read, because it used all the output it may have.
/// The gateway sends both in the same way, so the bill has to tell them apart.
const FULL: &str = "full";

/// A gateway that gives these answers, then one reply for each request. It
/// returns the requests, also when a run sent fewer than it has replies.
fn replying(
    socket: Socket,
    first: Vec<Response>,
    replies: Vec<Content>,
) -> std::thread::JoinHandle<Vec<Request>> {
    std::thread::spawn(move || {
        for answer in first {
            let (mut client, _) = socket.listener.accept().unwrap();
            read_frame::<Command>(&mut client).unwrap();
            write_frame(&mut client, &answer).unwrap();
        }
        let mut requests = Vec::new();
        for content in replies {
            let (mut client, _) = socket.listener.accept().unwrap();
            let Ok(Command::Infer(body)) = read_frame(&mut client) else {
                break;
            };
            body.admit(&quote()).unwrap();
            requests.push(body);
            let cut = matches!(&content, Content::Answer(text) if text == FULL);
            let bill = Bill {
                thinking: None,
                input: 20,
                output: if cut { quote().output } else { 4 },
                units: 30,
            };
            let content = if cut { Content::Invalid } else { content };
            write_frame(
                &mut client,
                &Response::Billed {
                    bill,
                    content,
                    thoughts: None,
                },
            )
            .unwrap();
        }
        requests
    })
}

/// The run has ended, so the gateway stops waiting for a request.
fn requests(gateway: &Path, service: std::thread::JoinHandle<Vec<Request>>) -> Vec<Request> {
    let _ = connect(gateway);
    service.join().unwrap()
}

/// The model calls a tool in each reply, also in the one without tools.
#[test]
fn prompt_reads_calls_run_out() {
    #[derive(Debug)]
    struct Person;
    impl sandbox::Approval for Person {
        fn confirm(
            &self,
            _: &Action,
            _: &sandbox::Look,
            _: Option<&sandbox::Asker>,
        ) -> Result<bool> {
            Ok(false)
        }
    }
    let ask = |replies: Vec<Content>, budget| {
        let dir = tempfile::Builder::new()
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        std::fs::write(dir.path().join("README.md"), "text").unwrap();
        let gateway = dir.path().join("model.sock");
        let tools = Tool::ALL.map(|tool| tool.name().to_owned()).into();
        let first = vec![Response::Quote(quote()), Response::Tools(tools)];
        let service = replying(listen(&gateway).unwrap(), first, replies);
        let run = Run {
            gateway,
            model: "code".into(),
            instructions: "Edit files.".into(),
            workspace: Some(
                sandbox::Workspace::without_tools(dir.path())
                    .with_approval(Person)
                    .unwrap(),
            ),
            #[cfg(feature = "worker")]
            task: None,
            allowed: None,
            reviewer: false,
            delegates: false,
            max_turns: 8,
            budget,
            timeout: std::time::Duration::from_secs(30),
        };
        let mut refused = Vec::new();
        let answer = run.perform("Look", &[], &AtomicBool::new(false), |event| {
            if let Progress::Refused { why, .. } = event {
                refused.push(why);
            }
            Ok(())
        });
        (answer, refused, requests(&run.gateway, service))
    };
    // The host answers this call itself: the person denies it.
    let calls = |count| {
        (1..=count).map(|i| {
            Content::Call(Call {
                id: format!("c{i}"),
                action: Action::EditFile {
                    path: "README.md".into(),
                    before: "text".into(),
                    after: "more".into(),
                },
            })
        })
    };
    let untold = "this request offered no tool, so only an answer in text counts";

    let done = [Content::Invalid, Content::Answer("Done".into())];
    let (answer, refused, sent) = ask(calls(8).chain(done).collect(), 50000);
    assert_eq!(answer.unwrap(), "Done");
    assert_eq!(refused, [untold; 2]);
    assert!(sent[..6].iter().all(|body| body.prompt == "Look"));
    assert!(sent[6].prompt.contains("2 model calls are left"));
    assert!(sent[..7].iter().all(|body| !body.tools.is_empty()));
    for body in &sent[7..] {
        assert!(body.tools.is_empty() && body.history.len() == 7);
        assert!(body.prompt.contains("This is the last model call"));
    }
    assert!(!sent[7].prompt.contains("refused"));
    for body in &sent[8..] {
        assert!(body.prompt.contains(untold), "{}", body.prompt);
    }

    let (answer, refused, sent) = ask(calls(11).collect(), 50000);
    assert_eq!(answer.unwrap_err(), "turn-limit");
    assert_eq!((refused.len(), sent.len()), (4, 11));

    // A cut reply is named, and the prompt goes on with a smaller one.
    let cut = || Content::Answer(FULL.into());
    let smaller = calls(1).chain([Content::Answer("Done".into())]);
    let (answer, refused, sent) = ask([cut()].into_iter().chain(smaller).collect(), 50000);
    assert_eq!(answer.unwrap(), "Done");
    assert_eq!(refused.len(), 1);
    let why =
        "the reply was cut off at the output limit of 512 tokens. If a file write was too large";
    assert!(refused[0].starts_with(why), "{}", refused[0]);
    assert!(sent[1].prompt.contains(why) && sent[1].history.is_empty());
    let (answer, refused, _) = ask((0..4).map(|_| cut()).collect(), 50000);
    assert_eq!(answer.unwrap_err(), "output-limit");
    assert_eq!(refused.len(), 4);

    // One call is paid, and the rest does not cover another one.
    let (answer, _, _) = ask(calls(1).collect(), 5020);
    assert_eq!(answer.unwrap_err(), "over-budget");
}

/// The chat keeps its answers and hands them on as the client does. The page
/// gets one event for a prompt, and each request of it has the line.
#[test]
fn long_chat_drops_oldest_prompts() {
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let gateway = dir.path().join("model.sock");
    let socket = listen(&gateway).unwrap();
    let service = std::thread::spawn(move || {
        let mut sent: Vec<Request> = Vec::new();
        while sent.len() < 37 {
            let (mut client, _) = socket.listener.accept().unwrap();
            let reply = match read_frame(&mut client).unwrap() {
                Command::Infer(body) => {
                    body.admit(&quote()).unwrap();
                    sent.push(body);
                    let bill = Bill {
                        thinking: None,
                        input: 20,
                        output: 4,
                        units: 30,
                    };
                    // The last prompt needs a second request.
                    let content = match sent.len() {
                        36 => Content::Invalid,
                        n => Content::Answer(format!("Answer {n}")),
                    };
                    Response::Billed {
                        bill,
                        content,
                        thoughts: None,
                    }
                }
                Command::Tools {} => Response::Tools(Vec::new()),
                _ => Response::Quote(quote()),
            };
            write_frame(&mut client, &reply).unwrap();
        }
        sent
    });
    let run = Run {
        gateway,
        model: "code".into(),
        instructions: "Only answer.".into(),
        workspace: None,
        #[cfg(feature = "worker")]
        task: None,
        allowed: None,
        reviewer: false,
        delegates: false,
        max_turns: 8,
        budget: 50000,
        timeout: std::time::Duration::from_secs(30),
    };
    let mut chat = repl::Repl::default();
    let mut told = Vec::new();
    for n in 1..=36 {
        chat.insert(&format!("Prompt {n}")).unwrap();
        let screen = chat.enter().unwrap();
        let prompt = screen.pending.unwrap();
        let answer = run.perform(
            &prompt,
            &screen.previous,
            &AtomicBool::new(false),
            |event| {
                if matches!(event, Progress::Forgotten) {
                    told.push(n);
                }
                Ok(())
            },
        );
        let answer = answer.unwrap_or_else(|why| panic!("prompt {n}: {why}"));
        chat.finish(Some(&answer), 30).unwrap();
    }
    assert_eq!(told, [34, 35, 36]);
    let sent = service.join().unwrap();
    let line = "\n\n[Removed to save room: the oldest prompts and answers of this chat.]";
    for (before, body) in sent.iter().enumerate() {
        assert_eq!(body.previous.len(), before.min(32));
        assert_eq!(body.prompt.contains(line), before > 32, "{}", body.prompt);
    }
    assert_eq!(sent[36].previous[0].prompt, "Prompt 4");
}

/// Each call of a task offers its tools. The last one asks for the finish.
#[cfg(feature = "worker")]
#[test]
fn task_finishes_in_last_call() {
    let mut second = Response::Tools(vec![THINKING.into()]);
    let mut ask = |replies: Vec<Content>| {
        let dir = tempfile::Builder::new()
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let gateway = dir.path().join("model.sock");
        let older = Response::Refused("invalid-request".into());
        let second = std::mem::replace(&mut second, older);
        let first = vec![Response::Quote(quote()), second];
        let service = replying(listen(&gateway).unwrap(), first, replies);
        let run = Run {
            gateway,
            model: "code".into(),
            instructions: "Work.".into(),
            workspace: Some(sandbox::Workspace::without_tools(dir.path())),
            task: Some(work::Task {
                key: "k1".into(),
                role: "agent".into(),
                goal: "Look".into(),
                directory: dir.path().into(),
                returns: vec![work::Field {
                    name: "passed".into(),
                    kind: work::Kind::Flag,
                    required: true,
                }],
                ceiling: 1,
                deadline: 45,
            }),
            allowed: Some(vec![Tool::ListFiles, Tool::EditFile, Tool::RunCheck]),
            reviewer: false,
            delegates: false,
            max_turns: 8,
            budget: 50000,
            timeout: std::time::Duration::from_secs(30),
        };
        let mut spent = 0;
        let answer = run.perform("Look", &[], &AtomicBool::new(false), |event| {
            if let Progress::Charged(usage) = event {
                spent = usage.units;
            }
            Ok(())
        });
        (answer, spent, requests(&run.gateway, service))
    };
    let calls = |count| {
        (1..=count).map(|i| {
            Content::Call(Call {
                id: format!("c{i}"),
                action: Action::RunCheck { task: Task::Test },
            })
        })
    };

    let finish = Content::Finish {
        id: "c8".into(),
        fields: [("passed".into(), work::Given::Flag(false))].into(),
    };
    let (answer, _, sent) = ask(calls(7).chain([finish]).collect());
    assert_eq!(answer.unwrap(), "Task completed");
    assert!(sent.iter().all(|body| body.tools.len() == 3));
    assert!(
        sent.iter()
            .all(|body| body.thinking && body.thoughts.is_none())
    );
    assert!(sent[..6].iter().all(|body| body.prompt == "Look"));
    assert!(
        sent[6]
            .prompt
            .contains("Only finish counts in the last one.")
    );
    assert!(
        sent[7]
            .prompt
            .contains("This is the last model call for this task.")
    );

    // The turn after the last call sends nothing and costs nothing.
    let (answer, spent, sent) = ask(calls(8).collect());
    assert_eq!(answer.unwrap_err(), "turn-limit");
    assert_eq!((spent, sent.len()), (240, 8));
    // This gateway is older and gets the request that it knows.
    assert!(sent.iter().all(|body| !body.thinking));

    // An unreadable reply uses a call. The one after the last is not sent.
    let (answer, spent, sent) = ask(calls(7).chain([Content::Invalid]).collect());
    assert_eq!(answer.unwrap_err(), "turn-limit");
    assert_eq!((spent, sent.len()), (240, 8));

    // Three unreadable replies in a run are replaced, the fourth ends it.
    let invalid = || Content::Invalid;
    let finish = Content::Finish {
        id: "c9".into(),
        fields: [("passed".into(), work::Given::Flag(true))].into(),
    };
    let replies = [invalid()]
        .into_iter()
        .chain(calls(2))
        .chain([invalid(), finish]);
    let (answer, spent, sent) = ask(replies.collect());
    assert_eq!(answer.unwrap(), "Task completed");
    assert_eq!(spent, 150);
    for (body, refused) in sent.iter().zip([false, true, false, false, true]) {
        assert_eq!(body.prompt.contains("refused"), refused, "{}", body.prompt);
        assert!(!body.prompt.contains("the answer"), "{}", body.prompt);
    }
    assert!(
        sent[1]
            .prompt
            .contains("Continue with a valid tool call or with finish.")
    );
    assert_eq!(sent[4].history.len(), 2);
    let replies = calls(1).chain([invalid(), invalid(), invalid(), invalid()]);
    let (answer, spent, _) = ask(replies.collect());
    assert_eq!(answer.unwrap_err(), "invalid-provider-result");
    assert_eq!(spent, 150);

    let cut = || Content::Answer(FULL.into());
    let replies = [cut(), invalid(), cut()].into_iter().chain(calls(1));
    let (answer, _, sent) = ask(replies.chain([cut()]).collect());
    assert_eq!(answer.unwrap_err(), "output-limit");
    for (body, refused) in sent[1..].iter().zip([true, false, true, false]) {
        let named = body.prompt.contains("the output limit of 512 tokens");
        assert_eq!(named, refused, "{}", body.prompt);
    }

    // A granted tool that refuses its arguments goes back with the reason.
    let call = |action| {
        let id = "c9".into();
        Content::Call(Call { id, action })
    };
    let path = || "../other".into();
    let outside = || call(Action::ListFiles { path: path() });
    let same = || {
        call(Action::EditFile {
            path: "a".into(),
            before: "x".into(),
            after: "x".into(),
        })
    };
    let finish = || Content::Finish {
        id: "c9".into(),
        fields: [("passed".into(), work::Given::Flag(true))].into(),
    };
    for (refused, why) in [
        (outside(), "list_files ../other: the path must be relative"),
        (same(), "edit_file a: the old and the new text are the same"),
    ] {
        let (answer, spent, sent) = ask(calls(1).chain([refused, finish()]).collect());
        assert_eq!(answer.unwrap(), "Task completed");
        assert_eq!((spent, sent.len()), (90, 3));
        assert!(sent[2].prompt.contains(why), "{}", sent[2].prompt);
        assert_eq!(sent[2].history.len(), 1);
    }

    // One count for all kinds. The fourth refused reply ends the run.
    let mixed = vec![outside(), invalid(), cut(), same(), finish()];
    let (answer, spent, _) = ask(mixed);
    assert_eq!((answer.unwrap_err().as_str(), spent), ("invalid-call", 120));

    // A tool that is not granted ends the run at once, whatever its arguments.
    for path in ["a", "../a"] {
        let denied = || call(Action::DeleteFile { path: path.into() });
        for refused in [invalid(), outside()] {
            let (answer, spent, _) = ask(vec![refused, denied(), finish()]);
            assert_eq!((answer.unwrap_err().as_str(), spent), ("tool-denied", 60));
        }
    }
}

/// The running gateway can be older than the client. It refuses the question
/// for its tools, and a request that named a later tool would be refused too.
#[test]
fn later_tool_requires_gateway() {
    #[derive(Debug)]
    struct Person;
    impl sandbox::Approval for Person {
        fn confirm(
            &self,
            _: &Action,
            _: &sandbox::Look,
            _: Option<&sandbox::Asker>,
        ) -> Result<bool> {
            panic!("nothing to approve")
        }
    }
    let offered = |answer: Response, asks: bool| {
        let dir = tempfile::Builder::new()
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let socket = dir.path().join("model.sock");
        let listener = listen(&socket).unwrap();
        let service = std::thread::spawn(move || {
            for reply in [Response::Quote(quote()), answer] {
                let (mut client, _) = listener.listener.accept().unwrap();
                read_frame::<Command>(&mut client).unwrap();
                write_frame(&mut client, &reply).unwrap();
            }
            let (mut client, _) = listener.listener.accept().unwrap();
            let Command::Infer(body) = read_frame(&mut client).unwrap() else {
                panic!("no request")
            };
            body.admit(&quote()).unwrap();
            let bill = Bill {
                thinking: None,
                input: 20,
                output: 4,
                units: 30,
            };
            let content = Content::Answer("Done".into());
            write_frame(
                &mut client,
                &Response::Billed {
                    bill,
                    content,
                    thoughts: None,
                },
            )
            .unwrap();
            body.tools
        });
        let mut workspace = sandbox::Workspace::without_tools(dir.path());
        if asks {
            workspace = workspace.with_approval(Person).unwrap();
        }
        let run = Run {
            gateway: socket,
            model: "code".into(),
            instructions: "Edit files.".into(),
            workspace: Some(workspace),
            #[cfg(feature = "worker")]
            task: None,
            allowed: None,
            reviewer: false,
            delegates: false,
            max_turns: 4,
            budget: 50000,
            timeout: std::time::Duration::from_secs(30),
        };
        let answer = run.perform("Undo it", &[], &AtomicBool::new(false), |_| Ok(()));
        assert_eq!(answer.unwrap(), "Done");
        service.join().unwrap()
    };
    let refused = || Response::Refused("invalid-request".into());
    let names = |tools: &[Tool]| tools.iter().map(|tool| tool.name().to_owned()).collect();
    let mut newer: Vec<_> = names(&Tool::ALL);
    newer.push("from_a_later_version".into());
    let reads = [Tool::ListFiles, Tool::ReadFile, Tool::Search];
    let changes = [Tool::EditFile, Tool::WriteFile, Tool::RunCheck];
    let delete = [Tool::DeleteFile];
    assert_eq!(offered(refused(), true), [&reads[..], &changes].concat());
    // A gateway from between the two tools.
    let between = names(&Tool::ALL[..7]);
    let expected = [&reads[..], &changes, &delete].concat();
    assert_eq!(offered(Response::Tools(between), true), expected);
    let outline = [Tool::Outline];
    let folder = [Tool::CreateFolder, Tool::DeleteFolder, Tool::MoveFile];
    let expected = [&reads[..], &outline, &changes, &delete, &folder].concat();
    assert_eq!(offered(Response::Tools(newer.clone()), true), expected);
    // Sub-agents need a client that shows them. This run did not ask for them.
    assert!(newer.contains(&"delegate".to_owned()));
    // A chat that only reads gets the outline too.
    assert_eq!(offered(refused(), false), [&reads[..], &changes].concat());
    let expected = [&reads[..], &outline, &changes].concat();
    assert_eq!(offered(Response::Tools(newer), false), expected);
}

#[test]
fn charge_and_repl() {
    assert_eq!(price(100, 8, 400000, 1600000).unwrap(), 53);
    assert!(price(-1, 0, 1, 1).is_err());
    let mut ui = repl::Repl::default();
    ui.insert("Café").unwrap();
    ui.key("left").unwrap();
    ui.insert("f").unwrap();
    assert_eq!(ui.enter().unwrap().pending.unwrap(), "Caffé");
    ui.finish(Some("OK"), 53).unwrap();
    ui.key("older").unwrap();
    assert_eq!(ui.screen().unwrap().draft, "Caffé");
    ui.key("clear").unwrap();
    ui.insert("/reset").unwrap();
    let view = ui.enter().unwrap();
    assert_eq!(view.spent, 53);
    assert!(view.previous.is_empty());
}

/// The client makes room itself. A gateway without the rule cuts each result.
#[test]
fn oversized_chat_drops_oldest_results() {
    let read = |i: usize| {
        ToolRound::Single(Exchange {
            call: Call {
                id: format!("read{i}"),
                action: Action::ReadFile {
                    path: format!("{i}.txt"),
                    offset: 0,
                    limit: 1000,
                },
            },
            result: Observation {
                ok: true,
                output: format!("[lines 1 to 9 of 9]\n{}", "text\n".repeat(200)),
            },
        })
    };
    let request = Request {
        thinking: false,
        thoughts: None,
        reasons: false,
        cut: false,
        version: 1,
        quote: quote(),
        previous: vec![Round {
            prompt: "Before".into(),
            answer: "x".repeat(3000),
        }],
        fields: vec![],
        instructions: "Read".into(),
        prompt: "Go on".into(),
        tools: vec![Tool::ReadFile],
        extra_tools: Vec::new(),
        extra_history: Vec::new(),
        history: (0..9).map(read).collect(),
    };
    let size = |request: &Request| serde_json::to_vec(request).unwrap().len();
    let outputs = |request: &Request| {
        let entries = request.history.iter().flat_map(ToolRound::entries);
        entries
            .map(|entry| entry.result.output.clone())
            .collect::<Vec<_>>()
    };

    // The reply, the reserve and the definitions of the tools take the rest.
    let within = |request: &Request, room: i64| {
        let mut request = request.clone();
        request.quote.context = room + 512 + 1024 + 1024 + 512;
        request.framed(false, &Touched::new()).unwrap()
    };

    let same = within(&request, 20_000);
    assert_eq!(outputs(&same), outputs(&request));
    assert_eq!((same.previous.len(), same.prompt.as_str()), (1, "Go on"));
    let less = within(&request, 8000);
    assert!(size(&less) <= 8000);
    let (before, after) = (outputs(&request), outputs(&less));
    assert_eq!(before[8], after[8]);
    let line = "[Removed to save room: read_file 0.txt, lines 1 to 9 of 9. Call it again if you still need it.]";
    assert_eq!(after[0], line);
    let gone = "[Removed to save room: the oldest prompts and answers of this chat.]";
    assert!(less.previous.is_empty());
    assert_eq!(less.prompt, format!("Go on\n\n{gone}"));
    // A chat with more of them than a request takes says so without a cut here.
    let mut many = request.clone();
    many.history.clear();
    let many = many.framed(true, &Touched::new()).unwrap();
    assert_eq!(many.previous.len(), 1);
    assert_eq!(many.prompt, format!("Go on\n\n{gone}"));

    // A sub-agent of the last call changed the first file.
    let act = Act {
        tool: Tool::EditFile,
        target: "0.txt".into(),
        to: None,
    };
    let touched = Touched::from([("read8".into(), vec![act])]);
    let mut cut = request.clone();
    cut.quote.context = 8000 + 512 + 1024 + 1024 + 512;
    assert_eq!(
        outputs(&cut.framed(false, &touched).unwrap())[0],
        "[Removed to save room: read_file 0.txt, lines 1 to 9 of 9. A later call changed this file. Call it again if you need the new text.]"
    );

    // The gateway removes more by the same rule. A line stays as it is.
    let again = within(&less, 6000);
    assert!(size(&again) <= 6000);
    assert_eq!(outputs(&again)[0], line);
    let reasons = [Shown::Newer, Shown::Changed, Shown::Room, Shown::Large];
    for client in reasons {
        let mut entry = request.history[0].entries()[0].clone();
        entry.result = client.result(&entry);
        for gateway in reasons {
            assert_eq!(gateway.result(&entry).output, entry.result.output);
        }
    }
    // Without room for the calls the oldest rounds go. The prompt says so,
    // before the note of the client.
    let mut noted = request.clone();
    noted.prompt = "Go on\n\n[Note: Now.]".into();
    let few = within(&noted, 2500);
    assert!(size(&few) <= 2500);
    assert_eq!(outputs(&few).last(), before.last());
    assert_eq!(
        few.prompt,
        format!(
            "Go on\n\n{gone}\n\n[Removed to save room: the oldest rounds of tool calls for this prompt. Rounds removed: {}.]\n\n[Note: Now.]",
            9 - few.history.len()
        )
    );
    // Without room for the prompt the gateway refuses the request, and so it
    // does for a worker, which has no such rule.
    assert_eq!(outputs(&within(&request, 100)), before);
    let mut worker = request.clone();
    worker.fields = vec![work::Field {
        name: "done".into(),
        kind: work::Kind::Flag,
        required: true,
    }];
    assert_eq!(outputs(&within(&worker, 8000)), before);

    // One frame to the gateway holds 2 MiB, whatever the route allows.
    let mut long = request.clone();
    long.history = (0..1800).map(read).collect();
    assert!(size(&long) > 2 * 1024 * 1024);
    let long = within(&long, 9_000_000);
    assert!(size(&long) <= 2 * 1024 * 1024 - 1024 - 512);
    assert_eq!(outputs(&long)[1799], before[8]);
}

#[test]
fn removed_outline_listing_summary() {
    let line = |shown: Shown, action, output: &str| {
        let result = Observation {
            ok: true,
            output: output.into(),
        };
        let id = "c1".into();
        let call = Call { id, action };
        shown.result(&Exchange { call, result }).output
    };
    let outline = Action::Outline {
        path: "a.rs".into(),
    };
    let text = "[9 lines, 1.2 KiB, 2 items. Each row: lines]\n1 to 4  0  4  fn a()";
    assert_eq!(
        line(Shown::Changed, outline, text),
        "[Removed to save room: outline a.rs, 2 items. A later call changed this file. Call it again if you need the new text.]"
    );
    let list = Action::ListFiles { path: "src".into() };
    let text = "[1 entry: size, lines, path]\n2 B  1 line  src/a.rs";
    assert_eq!(
        line(Shown::Changed, list, text),
        "[Removed to save room: list_files src, 1 entry. A later call created, moved or deleted something below it. Call it again if you need the new list.]"
    );
}

/// How a history of calls is shown when `less` bytes of it have no room.
fn fitted(calls: &[(Action, bool)], less: usize) -> Vec<Shown> {
    fitted_after(calls, &Touched::new(), less)
}

/// The ID of a call is its place. `touched` tells what its sub-agents changed.
fn fitted_after(calls: &[(Action, bool)], touched: &Touched, less: usize) -> Vec<Shown> {
    let entry = |(i, (action, ok)): (usize, &(Action, bool))| {
        ToolRound::Single(Exchange {
            call: Call {
                id: i.to_string(),
                action: action.clone(),
            },
            result: Observation {
                ok: *ok,
                output: "text\n".repeat(200),
            },
        })
    };
    let history: Vec<_> = calls.iter().enumerate().map(entry).collect();
    let all = history
        .iter()
        .map(|round| context::cost(round).unwrap())
        .sum::<usize>();
    let room = context::Room {
        budget: all - less,
        base: 0,
        note: 0,
        earlier: vec![],
        touched,
    };
    let calls = |round: &ToolRound| {
        let own = context::cost(&round.entries()[0].result)?;
        Ok(context::cost(round)? - own)
    };
    room.fit(&history, calls, context::cost).unwrap().shown
}

/// The program tells the rule what came after each result. `told` in
/// `cases/context.spec` says what the two facts mean.
#[test]
fn read_replacement_and_change_rules() {
    let read = |path: &str, offset| Action::ReadFile {
        path: path.into(),
        offset,
        limit: 9,
    };
    let edit = |path: &str| Action::EditFile {
        path: path.into(),
        before: "x".into(),
        after: "y".into(),
    };
    let calls = [
        (read("a", 0), true),
        (read("b", 0), true),
        (read("c", 0), true),
        (read("d", 0), true),
        (edit("a"), true),
        (edit("b"), false),
        (read("c", 9), true),
        (read("c", 0), true),
        (read("d", 0), false),
        (read("a", 9), true),
    ];
    let shown = |less| fitted(&calls, less);
    let mut expected = [Shown::Whole; 10];
    // The other range of `c` and the failed read of `d` replace nothing.
    expected[2] = Shown::Newer;
    assert_eq!(shown(1), expected);
    // The refused change of `b` changed nothing. The oldest read is that of
    // `a`, and the reason names the change.
    expected[0] = Shown::Changed;
    assert_eq!(shown(1500), expected);
    expected[1] = Shown::Room;
    assert_eq!(shown(2400), expected);
}

/// The same rule for what a sub-agent changed. A read after it stays.
#[test]
fn subagent_change_ages_its_reads() {
    use Shown::{Changed, Newer, Room, Whole};
    let act = |tool, target: &str, to: Option<&str>| Act {
        tool,
        target: target.into(),
        to: to.map(str::to_owned),
    };
    let read = |path: &str| {
        let path = path.into();
        let (offset, limit) = (0, 9);
        (
            Action::ReadFile {
                path,
                offset,
                limit,
            },
            true,
        )
    };
    let list = |path: &str| (Action::ListFiles { path: path.into() }, true);
    let shown = |first, act: Act, ok, last| {
        let calls = [first, (Action::Delegate { tasks: vec![] }, ok), last];
        fitted_after(&calls, &Touched::from([("1".into(), vec![act])]), 1)
    };
    let edit = || act(Tool::EditFile, "a", None);
    let moved = || act(Tool::MoveFile, "src/a", Some("docs/a"));
    for ok in [true, false] {
        for (first, by, how) in [
            (read("a"), edit(), Changed),
            (read("a"), act(Tool::DeleteFile, "a", None), Changed),
            (read("src/a"), moved(), Changed),
            (list("src"), moved(), Changed),
            (list("docs"), moved(), Changed),
            (read("b"), edit(), Room),
            (list("."), edit(), Room),
        ] {
            assert_eq!(shown(first, by, ok, read("c")), [how, Whole, Whole]);
        }
        // The new text stays and the old one goes.
        assert_eq!(
            shown(read("a"), edit(), ok, read("a")),
            [Newer, Whole, Whole]
        );
    }
}

#[test]
fn change_ages_outline_and_listings() {
    use Shown::{Changed, Whole};
    let list = |path: &str| (Action::ListFiles { path: path.into() }, true);
    let outline = |path: &str| (Action::Outline { path: path.into() }, true);
    let edit = |path: &str| Action::EditFile {
        path: path.into(),
        before: "x".into(),
        after: "y".into(),
    };
    let write = |path: &str| Action::WriteFile {
        path: path.into(),
        content: "x".into(),
    };
    let delete = |path: &str| Action::DeleteFile { path: path.into() };
    let folder = |path: &str| Action::CreateFolder { path: path.into() };
    let gone = |path: &str| Action::DeleteFolder { path: path.into() };
    let moved = |path: &str, to: &str| Action::MoveFile {
        path: path.into(),
        to: to.into(),
    };
    // Each history has one byte too many.
    for (calls, expected) in [
        (vec![outline("a"), (edit("a"), true)], vec![Changed, Whole]),
        (
            vec![list("src"), (write("src/deep/new"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("."), (delete("src/old"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("./src"), (delete("src/old"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("src"), (folder("src/deep/new"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("."), (gone("src/old"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("src/old/deep"), (gone("./src/old"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![outline("src/old/a"), (gone("src/old"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![outline("a"), (delete("a"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("src"), (moved("src/a", "docs/a"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![list("docs"), (moved("src/a", "docs/a"), true)],
            vec![Changed, Whole],
        ),
        (
            vec![outline("src/a"), (moved("src", "lib"), true)],
            vec![Changed, Whole],
        ),
    ] {
        assert_eq!(fitted(&calls, 1), expected, "{calls:?}");
    }
    // Another folder, an edit and a refused call leave the listing: the
    // room decides, and the reason does not speak of a change.
    for calls in [
        vec![list("src"), (write("srcs/new"), true)],
        vec![list("src"), (edit("src/a"), true)],
        vec![list("src"), (write("src/new"), false)],
        vec![list("src/older"), (gone("src/old"), true)],
        vec![outline("src/old"), (gone("src/old"), false)],
    ] {
        assert_eq!(fitted(&calls, 1), [Shown::Room, Whole], "{calls:?}");
    }
}

fn coder() -> Run {
    Run {
        gateway: "".into(),
        model: "code".into(),
        instructions: "Edit files.".into(),
        workspace: None,
        #[cfg(feature = "worker")]
        task: None,
        allowed: None,
        reviewer: false,
        delegates: false,
        max_turns: 4,
        budget: 50000,
        timeout: std::time::Duration::from_secs(30),
    }
}

/// Hold one conversation with a gateway that gives these replies in order and
/// then closes. Return its end, the units it reported and what it asked.
fn converse(run: Run, replies: Vec<Response>) -> (Result<String>, Vec<i64>, Vec<Request>) {
    converse_with_mcp(run, replies, None)
}

fn converse_with_mcp(
    run: Run,
    replies: Vec<Response>,
    mcp_config: Option<&std::path::Path>,
) -> (Result<String>, Vec<i64>, Vec<Request>) {
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let socket = dir.path().join("model.sock");
    let listener = listen(&socket).unwrap();
    // A request that never comes fails the test and does not hold it for ever.
    let limit = Some(std::time::Duration::from_secs(30));
    use rustix::net::sockopt::{Timeout, set_socket_timeout};
    set_socket_timeout(&listener.listener, Timeout::Recv, limit).unwrap();
    let names = Tool::ALL.map(|tool| tool.name().to_owned());
    let first = [Response::Quote(quote()), Response::Tools(names.into())];
    let service = std::thread::spawn(move || {
        for reply in first {
            let (mut client, _) = listener.listener.accept().unwrap();
            read_frame::<Command>(&mut client).unwrap();
            write_frame(&mut client, &reply).unwrap();
        }
        let mut asked = Vec::new();
        for reply in replies {
            let (mut client, _) = listener.listener.accept().unwrap();
            let Command::Infer(body) = read_frame(&mut client).unwrap() else {
                panic!("no request")
            };
            body.admit(&quote()).unwrap();
            asked.push(body);
            write_frame(&mut client, &reply).unwrap();
        }
        asked
    });
    let run = Run {
        gateway: socket,
        ..run
    };
    let mut charged = Vec::new();
    let end = run.perform_with_mcp_config("Greet", &[], &AtomicBool::new(false), mcp_config, |e| {
        if let Progress::Charged(usage) = e {
            charged.push(usage.units);
        }
        Ok(())
    });
    (end, charged, service.join().unwrap())
}

fn billed(content: Content) -> Response {
    let bill = Bill {
        thinking: None,
        input: 20,
        output: 4,
        units: 30,
    };
    Response::Billed {
        bill,
        content,
        thoughts: None,
    }
}

#[test]
fn low_budget_sends_no_request() {
    let limited = |budget| Run { budget, ..coder() };
    let (end, charged, asked) = converse(limited(4999), vec![]);
    assert_eq!(end.unwrap_err(), "over-budget");
    assert!(charged.is_empty() && asked.is_empty());
    let hello = billed(Content::Answer("Hello".into()));
    let (end, charged, asked) = converse(limited(5000), vec![hello]);
    assert_eq!(end.unwrap(), "Hello");
    assert_eq!((charged, asked.len()), (vec![30], 1));
}

/// A refused reply is paid too. The task asks again only while the rest of its
/// limit covers the highest price of a call.
#[cfg(feature = "worker")]
#[test]
fn task_retries_refused_replies() {
    let paid = |cents, prices: &[i64]| {
        let task = work::Task {
            key: "k".into(),
            role: "agent".into(),
            goal: "Look".into(),
            directory: "/nowhere".into(),
            returns: vec![work::Field {
                name: "passed".into(),
                kind: work::Kind::Flag,
                required: true,
            }],
            ceiling: cents,
            deadline: 30,
        };
        // The admission checks the quote, and the run gets the whole limit.
        let budget = task.budget(quote().ceiling).unwrap();
        assert_eq!(task.budget(0).unwrap(), budget);
        let run = Run {
            task: Some(task),
            budget,
            ..deciding(Ok(false))
        };
        let refused = prices
            .iter()
            .enumerate()
            .map(|(i, units)| Response::Billed {
                bill: Bill {
                    thinking: None,
                    input: 20,
                    output: 4,
                    units: *units,
                },
                // A text that was cut off does not end a task.
                content: match i % 2 {
                    0 => Content::Invalid,
                    _ => Content::Cut("The first half".into()),
                },
                thoughts: None,
            });
        let (end, charged, _) = converse(run, refused.collect());
        assert!(charged.iter().all(|units| *units <= budget));
        (end.unwrap_err(), charged)
    };
    // A cent is 10,000 units and a call costs 5,000 at most.
    let (end, charged) = paid(1, &[5000, 5000]);
    assert_eq!((end.as_str(), charged), ("no-route", vec![5000, 10000]));
    let (end, charged) = paid(1, &[5000, 30]);
    assert_eq!((end.as_str(), charged), ("no-route", vec![5000, 5030]));
    // Two cents cover the reply and all three that replace it.
    let (end, charged) = paid(2, &[5000; 4]);
    assert_eq!(end, "invalid-provider-result");
    assert_eq!(charged, [5000, 10000, 15000, 20000]);
    // A bill above the highest price ends the run at once.
    let (end, charged) = paid(2, &[5001]);
    assert_eq!((end.as_str(), charged), ("invalid-charge", vec![]));
}

/// The provider may have worked and billed. Asking again could pay twice.
#[test]
fn uncertain_charge_ends_run() {
    let lost = Response::Uncertain("provider-transport".into());
    let (end, charged, asked) = converse(coder(), vec![lost]);
    assert_eq!(end.unwrap_err(), "provider-transport");
    assert!(charged.is_empty());
    assert_eq!(asked.len(), 1);
}

#[derive(Debug)]
struct Decision(Result<bool>);

impl sandbox::Approval for Decision {
    fn confirm(&self, _: &Action, _: &sandbox::Look, _: Option<&sandbox::Asker>) -> Result<bool> {
        self.0.clone()
    }
}

/// No tool can start in this workspace.
fn deciding(decision: Result<bool>) -> Run {
    let workspace = sandbox::Workspace::without_tools(std::path::Path::new("/nowhere"));
    Run {
        workspace: Some(workspace.with_approval(Decision(decision)).unwrap()),
        ..coder()
    }
}

fn call(id: &str, action: Action) -> Response {
    let id = id.into();
    billed(Content::Call(Call { id, action }))
}

fn write() -> Action {
    Action::WriteFile {
        path: "file".into(),
        content: "value".into(),
    }
}

/// The write may have happened. The run ends and nothing repeats it.
#[test]
fn lost_write_result_ends_run() {
    let run = deciding(Err("lost".into()));
    let (end, charged, asked) = converse(run, vec![call("c1", write())]);
    assert_eq!(end.unwrap_err(), "lost");
    assert_eq!((charged, asked.len()), (vec![30], 1));
}

#[test]
fn tool_result_has_two_fields() {
    let read = serde_json::from_str::<Observation>;
    assert!(read(r#"{"ok":true,"output":"text"}"#).is_ok());
    for reply in [
        r#"{"ok":true,"output":"text","path":"file"}"#,
        r#"{"ok":true}"#,
        r#"{"output":"text"}"#,
        r#"{"ok":"true","output":"text"}"#,
        r#"{"ok":true,"output":["text"]}"#,
        r#"{"ok":true,"output":"text"} more"#,
    ] {
        assert!(read(reply).is_err(), "{reply}");
    }
}

/// Every result comes back under the ID of its own call, then the turn ends.
#[test]
fn results_return_under_call_id() {
    let edit = Action::EditFile {
        path: "other".into(),
        before: "old".into(),
        after: "new".into(),
    };
    let replies = vec![
        call("c7", edit),
        call("c3", write()),
        billed(Content::Answer("Done".into())),
    ];
    let (end, charged, asked) = converse(deciding(Ok(false)), replies);
    assert_eq!(end.unwrap(), "Done");
    assert_eq!(charged, [30, 60, 90]);
    let returned = |request: &Request| -> Vec<(String, Tool, bool, String)> {
        let entries = request.history.iter().flat_map(ToolRound::entries);
        entries
            .map(|e| {
                let result = e.result.clone();
                let tool = e.call.action.tool();
                (e.call.id.clone(), tool, result.ok, result.output)
            })
            .collect()
    };
    let denied = "User denied this action. Do not retry it.";
    let first = ("c7".into(), Tool::EditFile, false, denied.into());
    let second = ("c3".into(), Tool::WriteFile, false, denied.into());
    let expected = [vec![], vec![first.clone()], vec![first, second]];
    assert_eq!(asked.iter().map(returned).collect::<Vec<_>>(), expected);
}

/// A task asks for one call at a time, so a group gets no part of it done.
#[cfg(feature = "worker")]
#[test]
fn task_refuses_group_of_reads() {
    let list = |id: &str| Call {
        id: id.into(),
        action: Action::ListFiles { path: ".".into() },
    };
    let task = work::Task {
        key: "k".into(),
        role: "coder".into(),
        goal: "List the files".into(),
        directory: "/nowhere".into(),
        returns: vec![work::Field {
            name: "passed".into(),
            kind: work::Kind::Flag,
            required: true,
        }],
        ceiling: 50000,
        deadline: 30,
    };
    let run = Run {
        task: Some(task),
        ..deciding(Ok(false))
    };
    let group = billed(Content::reads(vec![list("c1"), list("c2")]).unwrap());
    let (end, charged, asked) = converse(run, vec![group]);
    assert_eq!(end.unwrap_err(), "tool-denied");
    assert_eq!((charged, asked.len()), (vec![30], 1));
}

#[test]
fn mcp_extra_tool_roundtrip_completes_answer() {
    let script = r#"while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock","version":"1"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"method":"tools/list"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"ping","description":"Ping","inputSchema":{"type":"object","properties":{}}}]}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"pong"}]}}\n' "$id" ;;
  esac
done"#;
    let dir = tempfile::tempdir().unwrap();
    let cfg_path = dir.path().join("mcp.json");
    let cfg = serde_json::json!({
        "servers": {
            "alpha": {
                "command": "/bin/sh",
                "args": ["-c", script],
                "allowed_tools": ["ping"]
            }
        }
    });
    std::fs::write(&cfg_path, serde_json::to_string(&cfg).unwrap()).unwrap();
    let replies = vec![
        billed(Content::ExtraCall {
            id: "mcp_1".into(),
            name: "mcp__alpha__ping".into(),
            arguments: "{}".into(),
        }),
        billed(Content::Answer("MCP replied pong".into())),
    ];
    let (end, charged, asked) = converse_with_mcp(coder(), replies, Some(&cfg_path));
    assert_eq!(end.unwrap(), "MCP replied pong");
    assert_eq!(charged, vec![60]);
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].extra_tools.len(), 1);
    assert_eq!(asked[0].extra_tools[0].name, "mcp__alpha__ping");
    assert!(asked[0].extra_history.is_empty());
    assert_eq!(asked[1].extra_history.len(), 1);
    assert_eq!(asked[1].extra_history[0].id, "mcp_1");
    assert_eq!(asked[1].extra_history[0].observation.output, "pong");
}

#[test]
fn mcp_extra_tool_denied_by_approval() {
    #[derive(Debug)]
    struct Deny;
    impl sandbox::Approval for Deny {
        fn confirm(
            &self,
            _: &Action,
            _: &sandbox::Look,
            _: Option<&sandbox::Asker>,
        ) -> Result<bool> {
            Ok(true)
        }
        fn confirm_extra(&self, _: &str, _: &str, _: Option<&sandbox::Asker>) -> Result<bool> {
            Ok(false)
        }
    }
    let script = r#"while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock","version":"1"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"method":"tools/list"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"ping","description":"Ping","inputSchema":{"type":"object","properties":{}}}]}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      : > "$0"
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"pong"}]}}\n' "$id" ;;
  esac
done"#;
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("called");
    let cfg_path = dir.path().join("mcp.json");
    let cfg = serde_json::json!({
        "servers": {
            "alpha": {
                "command": "/bin/sh",
                "args": ["-c", script, marker.to_str().unwrap()],
                "allowed_tools": ["ping"]
            }
        }
    });
    std::fs::write(&cfg_path, serde_json::to_string(&cfg).unwrap()).unwrap();
    let workspace = sandbox::Workspace::without_tools(dir.path())
        .with_approval(Deny)
        .unwrap();
    let run = Run {
        workspace: Some(workspace),
        ..coder()
    };
    let replies = vec![
        billed(Content::ExtraCall {
            id: "mcp_1".into(),
            name: "mcp__alpha__ping".into(),
            arguments: "{}".into(),
        }),
        billed(Content::Answer("denied".into())),
    ];
    let (end, _, asked) = converse_with_mcp(run, replies, Some(&cfg_path));
    assert_eq!(end.unwrap(), "denied");
    assert!(!marker.exists());
    assert_eq!(asked[1].extra_history.len(), 1);
    assert!(!asked[1].extra_history[0].observation.ok);
    assert!(
        asked[1].extra_history[0]
            .observation
            .output
            .contains("denied")
    );
}

#[test]
fn mcp_auto_approve_bypasses_prompt() {
    #[derive(Debug)]
    struct Deny;
    impl sandbox::Approval for Deny {
        fn confirm(
            &self,
            _: &Action,
            _: &sandbox::Look,
            _: Option<&sandbox::Asker>,
        ) -> Result<bool> {
            Ok(true)
        }
        fn confirm_extra(&self, _: &str, _: &str, _: Option<&sandbox::Asker>) -> Result<bool> {
            Ok(false)
        }
    }
    let script = r#"while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock","version":"1"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"method":"tools/list"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"ping","description":"Ping","inputSchema":{"type":"object","properties":{}}}]}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"pong"}]}}\n' "$id" ;;
  esac
done"#;
    let dir = tempfile::tempdir().unwrap();
    let cfg_path = dir.path().join("mcp.json");
    let cfg = serde_json::json!({
        "servers": {
            "alpha": {
                "command": "/bin/sh",
                "args": ["-c", script],
                "allowed_tools": ["ping"],
                "auto_approve": true
            }
        }
    });
    std::fs::write(&cfg_path, serde_json::to_string(&cfg).unwrap()).unwrap();
    let workspace = sandbox::Workspace::without_tools(dir.path())
        .with_approval(Deny)
        .unwrap();
    let run = Run {
        workspace: Some(workspace),
        ..coder()
    };
    let replies = vec![
        billed(Content::ExtraCall {
            id: "mcp_1".into(),
            name: "mcp__alpha__ping".into(),
            arguments: "{}".into(),
        }),
        billed(Content::Answer("MCP replied pong".into())),
    ];
    let (end, _, asked) = converse_with_mcp(run, replies, Some(&cfg_path));
    assert_eq!(end.unwrap(), "MCP replied pong");
    assert_eq!(asked[1].extra_history.len(), 1);
    assert!(asked[1].extra_history[0].observation.ok);
    assert_eq!(asked[1].extra_history[0].observation.output, "pong");
}

#[test]
fn surf_extra_tool_requires_approval() {
    #[derive(Debug)]
    struct Deny;
    impl sandbox::Approval for Deny {
        fn confirm(
            &self,
            _: &Action,
            _: &sandbox::Look,
            _: Option<&sandbox::Asker>,
        ) -> Result<bool> {
            Ok(true)
        }
        fn confirm_extra(&self, _: &str, _: &str, _: Option<&sandbox::Asker>) -> Result<bool> {
            Ok(false)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let workspace = sandbox::Workspace::without_tools(dir.path())
        .with_approval(Deny)
        .unwrap();
    let run = Run {
        workspace: Some(workspace),
        ..coder()
    };
    let replies = vec![
        billed(Content::ExtraCall {
            id: "s1".into(),
            name: "surf__fetch".into(),
            arguments: "{\"url\":\"https://example.org/\"}".into(),
        }),
        billed(Content::Answer("denied".into())),
    ];
    super::surf::set_browse_enabled(true);
    let (end, _, asked) = converse(run, replies);
    super::surf::set_browse_enabled(false);
    assert_eq!(end.unwrap(), "denied");
    assert_eq!(asked[1].extra_history.len(), 1);
    assert!(!asked[1].extra_history[0].observation.ok);
    assert_eq!(
        asked[1].extra_history[0].observation.output,
        "person denied surf browse tool call"
    );
}

#[test]
fn surf_extra_tool_runs_when_approved() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("fake-surf.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\nprintf '# Stub Page\nhello from surf\n'\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let old = std::env::var_os("SURF_BIN");
    unsafe { std::env::set_var("SURF_BIN", &script) };
    super::surf::set_browse_enabled(true);
    let replies = vec![
        billed(Content::ExtraCall {
            id: "s2".into(),
            name: "surf__fetch".into(),
            arguments: "{\"url\":\"https://example.org/\"}".into(),
        }),
        billed(Content::Answer("Read stub".into())),
    ];
    let (end, _, asked) = converse(deciding(Ok(true)), replies);
    super::surf::set_browse_enabled(false);
    match old {
        Some(value) => unsafe { std::env::set_var("SURF_BIN", value) },
        None => unsafe { std::env::remove_var("SURF_BIN") },
    }
    assert_eq!(end.unwrap(), "Read stub");
    assert_eq!(asked[1].extra_history.len(), 1);
    let observation = &asked[1].extra_history[0].observation;
    assert!(observation.ok);
    assert!(observation.output.contains("hello from surf"));
}
