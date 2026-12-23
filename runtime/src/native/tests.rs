use super::{protocol::*, *};
use std::{path::Path, sync::atomic::AtomicBool};

fn quote() -> Quote {
    Quote {
        alias: "code".into(),
        context: 8192,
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
                    input: 20,
                    output: 4,
                    units: 30,
                },
                content: Content::Answer("World".into()),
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

/// The gateway answers with calls the session refuses. Each one is paid,
/// runs nothing, and the next request says why it was refused.
#[test]
fn a_refused_reply_is_asked_again_with_the_reason() {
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
                    input: 20,
                    output: 4,
                    units: 30,
                };
                write_frame(&mut client, &Response::Billed { bill, content }).unwrap();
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
const CUT: &str = "cut";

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
            let cut = matches!(&content, Content::Answer(text) if text == CUT);
            let bill = Bill {
                input: 20,
                output: if cut { quote().output } else { 4 },
                units: 30,
            };
            let content = if cut { Content::Invalid } else { content };
            write_frame(&mut client, &Response::Billed { bill, content }).unwrap();
        }
        requests
    })
}

/// The run has ended, so the gateway stops waiting for a request.
fn requests(gateway: &Path, service: std::thread::JoinHandle<Vec<Request>>) -> Vec<Request> {
    let _ = std::os::unix::net::UnixStream::connect(gateway);
    service.join().unwrap()
}

/// The model calls a tool in each reply, also in the one without tools.
#[test]
fn a_prompt_reads_that_its_calls_run_out() {
    #[derive(Debug)]
    struct Person;
    impl sandbox::Approval for Person {
        fn confirm(&self, _: &Action) -> Result<bool> {
            panic!("nothing to approve")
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
    // The host answers this call itself: the chat did not create the file.
    let calls = |count| {
        (1..=count).map(|i| {
            Content::Call(Call {
                id: format!("c{i}"),
                action: Action::DeleteFile {
                    path: "README.md".into(),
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
    let cut = || Content::Answer(CUT.into());
    let smaller = calls(1).chain([Content::Answer("Done".into())]);
    let (answer, refused, sent) = ask([cut()].into_iter().chain(smaller).collect(), 50000);
    assert_eq!(answer.unwrap(), "Done");
    assert_eq!(refused.len(), 1);
    let why = "the reply was cut off at the output limit of 512 tokens. Send a smaller edit";
    assert!(refused[0].starts_with(why), "{}", refused[0]);
    assert!(sent[1].prompt.contains(why) && sent[1].history.is_empty());
    let (answer, refused, _) = ask((0..4).map(|_| cut()).collect(), 50000);
    assert_eq!(answer.unwrap_err(), "output-limit");
    assert_eq!(refused.len(), 4);

    // One call is paid, and the rest does not cover another one.
    let (answer, _, _) = ask(calls(1).collect(), 5020);
    assert_eq!(answer.unwrap_err(), "over-budget");
}

/// Each call of a task offers its tools. The last one asks for the finish.
#[cfg(feature = "worker")]
#[test]
fn a_task_can_finish_in_its_last_call() {
    let ask = |replies: Vec<Content>| {
        let dir = tempfile::Builder::new()
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let gateway = dir.path().join("model.sock");
        let first = vec![Response::Quote(quote())];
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

    let cut = || Content::Answer(CUT.into());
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
/// for its tools, and a request that named delete_file would be refused too.
/// No chat offers run_check, because the app runs no checks.
#[test]
fn delete_is_offered_only_through_a_gateway_that_knows_it() {
    #[derive(Debug)]
    struct Person;
    impl sandbox::Approval for Person {
        fn confirm(&self, _: &Action) -> Result<bool> {
            panic!("nothing to approve")
        }
    }
    let offered = |answer: Response| {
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
                input: 20,
                output: 4,
                units: 30,
            };
            let content = Content::Answer("Done".into());
            write_frame(&mut client, &Response::Billed { bill, content }).unwrap();
            body.tools
        });
        let workspace = sandbox::Workspace::without_tools(dir.path())
            .with_approval(Person)
            .unwrap();
        let run = Run {
            gateway: socket,
            model: "code".into(),
            instructions: "Edit files.".into(),
            workspace: Some(workspace),
            #[cfg(feature = "worker")]
            task: None,
            allowed: None,
            reviewer: false,
            max_turns: 4,
            budget: 50000,
            timeout: std::time::Duration::from_secs(30),
        };
        let answer = run.perform("Undo it", &[], &AtomicBool::new(false), |_| Ok(()));
        assert_eq!(answer.unwrap(), "Done");
        service.join().unwrap()
    };
    let mut newer: Vec<_> = Tool::ALL.map(|tool| tool.name().to_owned()).into();
    newer.push("from_a_later_version".into());
    let mut tools = vec![
        Tool::ListFiles,
        Tool::ReadFile,
        Tool::Search,
        Tool::EditFile,
        Tool::WriteFile,
    ];
    let older = offered(Response::Refused("invalid-request".into()));
    assert_eq!(older, tools);
    tools.push(Tool::DeleteFile);
    assert_eq!(offered(Response::Tools(newer)), tools);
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
