use super::{protocol::*, *};
use std::sync::atomic::AtomicBool;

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
                Progress::Refused { call, reason, .. } => refused.push((call, reason)),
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
    assert_eq!(refused[0], (edit, "invalid-call".into()));
    assert_eq!(refused[2], (None, "invalid-provider-result".into()));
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

/// A gateway that gives these answers, then one reply for each request. It
/// returns the requests.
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
            let Command::Infer(body) = read_frame(&mut client).unwrap() else {
                panic!("no request")
            };
            body.admit(&quote()).unwrap();
            requests.push(body);
            let bill = Bill {
                input: 20,
                output: 4,
                units: 30,
            };
            write_frame(&mut client, &Response::Billed { bill, content }).unwrap();
        }
        requests
    })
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
        (answer, refused, service.join().unwrap())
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
            allowed: Some(vec![Tool::RunCheck]),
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
        (answer, spent, service.join().unwrap())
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
    assert!(sent.iter().all(|body| body.tools == [Tool::RunCheck]));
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

    let (answer, _, sent) = ask(calls(7).chain([Content::Invalid]).collect());
    assert_eq!(answer.unwrap_err(), "invalid-provider-result");
    assert_eq!(sent.len(), 8);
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

/// One frame to the gateway holds 2 MiB. A long chat outgrows it before the
/// gateway can make room on the route.
#[test]
fn a_chat_larger_than_one_frame_gives_up_its_oldest_results() {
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
        history: (0..9).map(read).collect(),
    };
    let size = |request: &Request| serde_json::to_vec(request).unwrap().len();
    let outputs = |request: &Request| {
        let entries = request.history.iter().flat_map(ToolRound::entries);
        entries
            .map(|entry| entry.result.output.clone())
            .collect::<Vec<_>>()
    };

    let same = request.clone().framed(20_000).unwrap();
    assert_eq!(size(&same), size(&request));
    let less = request.clone().framed(6000).unwrap();
    assert!(size(&less) <= 6000);
    let (before, after) = (outputs(&request), outputs(&less));
    assert_eq!(before[8], after[8]);
    let line = "[Removed to save room: read_file 0.txt, lines 1 to 9 of 9. Call it again if you still need it.]";
    assert_eq!(after[0], line);

    // The gateway removes more by the same rule. A line stays as it is.
    let again = less.framed(4500).unwrap();
    assert!(size(&again) <= 4500);
    assert_eq!(outputs(&again)[0], line);
    // Without room for the calls the frame is refused as it is.
    let full = request.clone().framed(500).unwrap();
    assert_eq!(size(&full), size(&request));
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
        max_turns: 4,
        budget: 50000,
        timeout: std::time::Duration::from_secs(30),
    }
}

/// Hold one conversation with a gateway that gives these replies in order and
/// then closes. Return its end, the units it reported and what it asked.
fn converse(run: Run, replies: Vec<Response>) -> (Result<String>, Vec<i64>, Vec<Request>) {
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
    // A run that can ask a person first asks for the tools of the gateway.
    let mut first = vec![Response::Quote(quote())];
    if run.workspace.as_ref().is_some_and(|w| w.asks()) {
        let names = Tool::ALL.map(|tool| tool.name().to_owned());
        first.push(Response::Tools(names.into()));
    }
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
    let end = run.perform("Greet", &[], &AtomicBool::new(false), |e| {
        if let Progress::Charged(usage) = e {
            charged.push(usage.units);
        }
        Ok(())
    });
    (end, charged, service.join().unwrap())
}

fn billed(content: Content) -> Response {
    let bill = Bill {
        input: 20,
        output: 4,
        units: 30,
    };
    Response::Billed { bill, content }
}

#[test]
fn a_budget_below_the_ceiling_sends_no_request() {
    let limited = |budget| Run { budget, ..coder() };
    let (end, charged, asked) = converse(limited(4999), vec![]);
    assert_eq!(end.unwrap_err(), "over-budget");
    assert!(charged.is_empty() && asked.is_empty());
    let hello = billed(Content::Answer("Hello".into()));
    let (end, charged, asked) = converse(limited(5000), vec![hello]);
    assert_eq!(end.unwrap(), "Hello");
    assert_eq!((charged, asked.len()), (vec![30], 1));
}

/// The provider may have worked and billed. Asking again could pay twice.
#[test]
fn an_uncertain_charge_ends_the_run_without_another_request() {
    let lost = Response::Uncertain("provider-transport".into());
    let (end, charged, asked) = converse(coder(), vec![lost]);
    assert_eq!(end.unwrap_err(), "provider-transport");
    assert!(charged.is_empty());
    assert_eq!(asked.len(), 1);
}

#[derive(Debug)]
struct Decision(Result<bool>);

impl sandbox::Approval for Decision {
    fn confirm(&self, _: &Action) -> Result<bool> {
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
fn a_write_without_a_result_ends_the_run() {
    let run = deciding(Err("lost".into()));
    let (end, charged, asked) = converse(run, vec![call("c1", write())]);
    assert_eq!(end.unwrap_err(), "lost");
    assert_eq!((charged, asked.len()), (vec![30], 1));
}

#[test]
fn a_tool_result_has_exactly_two_fields() {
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
fn results_return_under_the_id_of_their_call() {
    let delete = Action::DeleteFile {
        path: "other".into(),
    };
    let replies = vec![
        call("c7", delete),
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
    let foreign = "Not deleted: you can delete only a file that you created in this chat and that nobody else changed. Ask the user to delete it.";
    let denied = "User denied this action. Do not retry it.";
    let first = ("c7".into(), Tool::DeleteFile, false, foreign.into());
    let second = ("c3".into(), Tool::WriteFile, false, denied.into());
    let expected = [vec![], vec![first.clone()], vec![first, second]];
    assert_eq!(asked.iter().map(returned).collect::<Vec<_>>(), expected);
}

/// A task asks for one call at a time, so a group gets no part of it done.
#[cfg(feature = "worker")]
#[test]
fn a_task_refuses_a_group_of_reads() {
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
