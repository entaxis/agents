//! A turn that meets a gateway or a provider which does not answer. The time
//! limits of these tests are a hundred times as short.
use super::*;
use std::{
    io::Read,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

/// How one turn ended, with the units after each call that was settled, and
/// what the call without a bill still holds.
struct Talk {
    end: Result<String>,
    charged: Vec<i64>,
    held: Option<i64>,
}

/// Hold one turn with this gateway. The person cancels it at the first step
/// that `cancels` names.
fn turn<T: Send + 'static>(
    run: Run,
    cancels: fn(&Progress) -> bool,
    serve: impl FnOnce(Socket, PathBuf) -> T + Send + 'static,
) -> (Talk, T) {
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let gateway = dir.path().join("model.sock");
    let socket = listen(&gateway).unwrap();
    let service = {
        let gateway = gateway.clone();
        std::thread::spawn(move || serve(socket, gateway))
    };
    let run = Run {
        gateway: gateway.clone(),
        ..run
    };
    let (mut charged, mut held) = (Vec::new(), None);
    let stop = AtomicBool::new(false);
    let end = run.perform_stream("Greet", &[], &stop, |step| {
        if cancels(&step) {
            stop.store(true, Ordering::Release);
        }
        match step {
            Progress::Reserved { ceiling, .. } => held = Some(ceiling),
            Progress::Charged(usage) => {
                held = None;
                charged.push(usage.units);
            }
            _ => {}
        }
        Ok(())
    });
    // The turn has ended, so the gateway stops waiting for a command.
    while !service.is_finished() {
        let _ = connect(&gateway);
        std::thread::sleep(Duration::from_millis(1));
    }
    let talk = Talk { end, charged, held };
    (talk, service.join().unwrap())
}

/// The next command, if one comes.
fn next(socket: &Socket) -> Option<(UnixStream, Command)> {
    let (mut client, _) = socket.listener.accept().unwrap();
    let command = read_frame(&mut client).ok()?;
    Some((client, command))
}

/// The next command after the question what this gateway can do.
fn hear(socket: &Socket) -> Option<(UnixStream, Command)> {
    match next(socket)? {
        (mut client, Command::Tools {}) => {
            write_frame(&mut client, &tools(&[])?).unwrap();
            next(socket)
        }
        heard => Some(heard),
    }
}

fn hello() -> Option<Response> {
    Some(billed(Content::Answer("Hello".into())))
}

/// Hold one turn with a gateway that quotes its price and hands the connection
/// of the call to `reply`. The person cancels at the first text.
fn called(reply: fn(UnixStream)) -> Talk {
    let shown = |step: &Progress| matches!(step, Progress::Delta(_));
    let (talk, ()) = turn(coder(), shown, move |socket, _| {
        let (mut client, _) = hear(&socket).unwrap();
        write_frame(&mut client, &Response::Quote(quote())).unwrap();
        reply(hear(&socket).unwrap().0);
    });
    talk
}

/// The client waits longer than the gateway does.
#[test]
fn a_reply_may_come_after_a_long_silence() {
    let talk = called(|mut client| {
        std::thread::sleep(Duration::from_secs(2));
        write_frame(&mut client, &hello().unwrap()).unwrap();
    });
    assert_eq!(talk.end.as_deref(), Ok("Hello"));
    assert_eq!((talk.charged, talk.held), (vec![30], None));
}

/// The bill may still come, so the call waits for it, but not without an end.
#[test]
fn a_cancelled_call_gives_its_bill_up_in_the_end() {
    let talk = called(|mut client| {
        let word = Response::Delta("word ".into());
        while write_frame(&mut client, &word).is_ok() {
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    assert_eq!(talk.end.unwrap_err(), "cancelled");
    assert_eq!((talk.charged, talk.held), (vec![], Some(5000)));
}

/// The provider refused the call and sent no bill.
#[test]
fn a_refused_call_costs_nothing_and_keeps_its_bare_reason() {
    let talk = called(|mut client| {
        let refusal = Response::Refused("provider-http-404-no-host".into());
        write_frame(&mut client, &refusal).unwrap();
    });
    assert_eq!(talk.end.unwrap_err(), "provider-http-404-no-host");
    assert_eq!((talk.charged, talk.held), (vec![0], None));
}

/// Hold one turn with a gateway that gives these replies in order. None closes
/// the connection after the command. The gateway is gone before its last reply
/// is, so whatever the client asks after that finds nobody.
fn talk(run: Run, replies: Vec<Option<Response>>) -> (Talk, Vec<Request>) {
    turn(
        run,
        |_| false,
        move |socket, _| {
            let mut socket = Some(socket);
            let mut asked = Vec::new();
            let last = replies.len() - 1;
            for (i, reply) in replies.into_iter().enumerate() {
                let hear = match reply {
                    Some(Response::Tools(_)) => next,
                    _ => hear,
                };
                let Some((mut client, command)) = hear(socket.as_ref().unwrap()) else {
                    break;
                };
                if let Command::Stream(body) = command {
                    asked.push(body);
                }
                if i == last {
                    socket = None;
                }
                if let Some(reply) = reply {
                    write_frame(&mut client, &reply).unwrap();
                }
            }
            asked
        },
    )
}

fn refused(reason: &str) -> Option<Response> {
    Some(Response::Refused(reason.into()))
}

fn quoted(quote: Quote) -> Option<Response> {
    Some(Response::Quote(quote))
}

/// The gateway stops before the call. Nothing left the app.
#[test]
fn a_call_that_finds_no_gateway_costs_nothing_and_says_so() {
    let (talk, _) = talk(coder(), vec![quoted(quote()), tools(&[])]);
    assert_eq!(talk.end.unwrap_err(), "gateway-not-running");
    assert_eq!((talk.charged, talk.held), (vec![0], None));
}

/// The gateway has read the call, so the provider may have worked.
#[test]
fn a_call_without_an_answer_keeps_its_reservation() {
    let (talk, asked) = talk(coder(), vec![quoted(quote()), None]);
    assert_eq!(talk.end.unwrap_err(), "charge-unknown");
    assert_eq!((talk.charged, talk.held), (vec![], Some(5000)));
    assert_eq!(asked.len(), 1);
}

/// A restarted gateway counts its quotes anew. The price is no higher, so the
/// same call goes out again under the reservation that it has.
#[test]
fn a_restarted_gateway_gets_the_call_with_its_new_quote() {
    for ceiling in [5000, 4000] {
        let new = Quote {
            revision: 8,
            ceiling,
            ..quote()
        };
        let stale = refused("stale-quote");
        let replies = vec![quoted(quote()), stale, quoted(new.clone()), hello()];
        let (talk, asked) = talk(coder(), replies);
        assert_eq!(talk.end.as_deref(), Ok("Hello"));
        assert_eq!((talk.charged, talk.held), (vec![30], None));
        let quotes: Vec<_> = asked.iter().map(|body| &body.quote).collect();
        assert_eq!(quotes, [&quote(), &new]);
        assert_eq!(asked[0].prompt, asked[1].prompt);
    }
}

/// The person agreed to the old price only.
#[test]
fn a_dearer_route_ends_the_turn_in_words() {
    let new = Quote {
        revision: 8,
        ceiling: 6000,
        ..quote()
    };
    let stale = refused("stale-quote");
    let (talk, _) = talk(coder(), vec![quoted(quote()), stale, quoted(new)]);
    let why = talk.end.unwrap_err();
    assert!(why.contains("USD 0.006000"), "{why}");
    assert!(why.contains("USD 0.005000"), "{why}");
    assert_eq!((talk.charged, talk.held), (vec![0], None));
}

/// No provider has worked, so the next try cannot pay twice.
#[test]
fn a_refusal_without_a_bill_is_tried_again() {
    for reason in ["provider-busy-x", "provider-offline-x"] {
        let replies = vec![quoted(quote()), refused(reason), refused(reason), hello()];
        let (talk, asked) = talk(coder(), replies);
        assert_eq!(talk.end.as_deref(), Ok("Hello"), "{reason}");
        assert_eq!((talk.charged, talk.held), (vec![30], None));
        assert_eq!(asked.len(), 3);
    }
}

#[test]
fn a_provider_that_stays_busy_ends_the_turn() {
    let busy = std::iter::repeat_with(|| refused("provider-busy-x"));
    let replies = std::iter::once(quoted(quote())).chain(busy.take(5));
    let (talk, asked) = talk(coder(), replies.collect());
    assert_eq!(talk.end.unwrap_err(), "provider-busy-x");
    assert_eq!((talk.charged, talk.held), (vec![0], None));
    assert_eq!(asked.len(), 5);
}

/// The provider may have worked before it answered with this status.
#[test]
fn a_call_with_an_uncertain_charge_is_not_sent_again() {
    let failed = Some(Response::Uncertain("provider-http-500".into()));
    let (talk, asked) = talk(coder(), vec![quoted(quote()), failed, hello()]);
    assert_eq!(talk.end.unwrap_err(), "provider-http-500");
    assert_eq!((talk.charged, talk.held), (vec![], Some(5000)));
    assert_eq!(asked.len(), 1);
}

#[test]
fn a_cancel_ends_the_pause_before_a_new_try() {
    let waits = |step: &Progress| matches!(step, Progress::Waiting { .. });
    let (talk, asked) = turn(coder(), waits, |socket, _| {
        let mut asked = 0;
        while let Some((mut client, command)) = hear(&socket) {
            let reply = match command {
                Command::Quote { .. } => quoted(quote()),
                _ => refused("provider-busy-x"),
            };
            asked += i32::from(matches!(command, Command::Stream(_)));
            write_frame(&mut client, &reply.unwrap()).unwrap();
        }
        asked
    });
    assert_eq!(talk.end.unwrap_err(), "cancelled");
    assert_eq!((talk.charged, talk.held, asked), (vec![0], None, 1));
}

/// Nothing is reserved yet, so nobody has to wait for a bill.
#[test]
fn a_cancel_ends_the_wait_for_a_gateway_that_does_not_answer() {
    for silent in ["quote", "tools"] {
        let dir = tempfile::Builder::new()
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(std::env::current_dir().unwrap())
            .unwrap();
        let gateway = dir.path().join("model.sock");
        let socket = listen(&gateway).unwrap();
        let (stop, mut steps) = (AtomicBool::new(false), 0);
        let (end, waited) = std::thread::scope(|scope| {
            let service = scope.spawn(|| {
                let (mut client, _) = next(&socket).unwrap();
                if silent == "tools" {
                    write_frame(&mut client, &Response::Quote(quote())).unwrap();
                    client = next(&socket).unwrap().0;
                }
                stop.store(true, Ordering::Release);
                let cancelled = Instant::now();
                // The client hangs up. One that does not is let go in the end.
                let limit = Some(Duration::from_secs(10));
                client.set_read_timeout(limit).unwrap();
                let _ = client.read_exact(&mut [0]);
                cancelled.elapsed()
            });
            let run = Run {
                gateway: gateway.clone(),
                ..coder()
            };
            let end = run.perform_stream("Greet", &[], &stop, |_| {
                steps += 1;
                Ok(())
            });
            (end, service.join().unwrap())
        });
        assert_eq!(end.unwrap_err(), "cancelled", "{silent}");
        assert!(waited < Duration::from_secs(5), "{silent}: {waited:?}");
        assert_eq!(steps, 0, "{silent}");
    }
}

/// The gateway stops before the call and starts again in the pause.
#[test]
fn a_gateway_that_comes_back_gets_the_call() {
    let new = Quote {
        revision: 8,
        ..quote()
    };
    let offered = new.clone();
    let (talk, asked) = turn(
        coder(),
        |_| false,
        move |socket, path| {
            let (mut client, _) = next(&socket).unwrap();
            write_frame(&mut client, &quoted(quote()).unwrap()).unwrap();
            let (mut client, _) = next(&socket).unwrap();
            drop(socket);
            write_frame(&mut client, &tools(&[]).unwrap()).unwrap();
            drop(client);
            let socket = listen(&path).unwrap();
            let mut asked = Vec::new();
            for reply in [refused("stale-quote"), quoted(offered), hello()] {
                let (mut client, command) = hear(&socket).unwrap();
                if let Command::Stream(body) = command {
                    asked.push(body);
                }
                write_frame(&mut client, &reply.unwrap()).unwrap();
            }
            asked
        },
    );
    assert_eq!(talk.end.as_deref(), Ok("Hello"));
    assert_eq!((talk.charged, talk.held), (vec![30], None));
    assert_eq!(asked.last().unwrap().quote, new);
}

/// All tools, and these names beside them.
fn tools(more: &[&str]) -> Option<Response> {
    let names = Tool::ALL.iter().map(|tool| tool.name());
    let names = names.chain(more.iter().copied()).map(str::to_owned);
    Some(Response::Tools(names.collect()))
}

/// The tool broke, not the turn. The model reads that and goes on, and nobody
/// decides about a change that cannot happen.
#[test]
fn a_broken_tool_is_a_result_for_the_model() {
    // It gives no result, with a sandbox and without one.
    let program = std::path::Path::new("/usr/bin/false");
    let workspace = sandbox::Workspace::with_tool(std::path::Path::new("/nowhere"), program);
    let asked = Decision(Err("the person was asked".into()));
    let run = Run {
        workspace: Some(workspace.with_approval(asked).unwrap()),
        ..coder()
    };
    let read = Action::ReadFile {
        path: "file".into(),
        offset: 1,
        limit: 1,
    };
    let calls = [call("c1", write()), call("c2", read)].map(Some);
    let replies = [quoted(quote()), tools(&[])].into_iter().chain(calls);
    let (talk, asked) = talk(run, replies.chain([hello()]).collect());
    assert_eq!(talk.end.as_deref(), Ok("Hello"));
    for (round, told) in [
        "could not run, so nothing changed",
        "ended without a result",
    ]
    .iter()
    .enumerate()
    {
        let result = &asked[2].history[round].entries()[0].result;
        assert!(!result.ok && result.output.contains(told), "{result:?}");
    }
}

/// Hold a turn whose model never stops to call tools. Each read breaks, because
/// this workspace has no tool. Return its end and how often the model was asked.
fn restless(run: Run, calls: Vec<Response>) -> (Result<String>, usize) {
    let run = Run {
        max_turns: 16,
        ..run
    };
    let replies = [quoted(quote()), tools(&[])].into_iter();
    let replies = replies.chain(calls.into_iter().map(Some)).chain([hello()]);
    let (talk, asked) = talk(run, replies.collect());
    assert_eq!(talk.held, None);
    (talk.end, asked.len())
}

fn look(id: impl std::fmt::Display) -> Call {
    let action = Action::ListFiles { path: "src".into() };
    Call {
        id: format!("c{id}"),
        action,
    }
}

/// Nobody watches a worker, and each of its calls is charged.
#[cfg(feature = "worker")]
#[test]
fn a_task_whose_tools_always_break_asks_three_times() {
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
    let workspace = sandbox::Workspace::without_tools(std::path::Path::new("/nowhere"));
    let run = Run {
        task: Some(task),
        workspace: Some(workspace),
        ..coder()
    };
    let calls = (0..8).map(|i| billed(Content::Call(look(i))));
    let (end, asked) = restless(run, calls.collect());
    assert_eq!((end.unwrap_err().as_str(), asked), ("sandbox-failed", 3));
}

#[test]
fn a_group_of_reads_that_all_break_counts_once() {
    let group = |i| Content::reads(vec![look(2 * i), look(2 * i + 1)]).unwrap();
    let calls = (0..8).map(|i| billed(group(i)));
    let (end, asked) = restless(deciding(Ok(false)), calls.collect());
    assert_eq!((end.unwrap_err().as_str(), asked), ("sandbox-failed", 3));
}

/// The person says no to the change. The question shows that a tool worked, so
/// the count starts anew. A chat has no checks, so that reply is refused. It runs
/// no tool and changes nothing about the count.
#[test]
fn a_chat_goes_on_when_its_tools_work_again() {
    let read = |i| billed(Content::Call(look(i)));
    let check = || call("check", Action::RunCheck { task: Task::Check });
    let calls = vec![read(0), read(1), call("change", write()), read(2), read(3)];
    let (end, asked) = restless(deciding(Ok(false)), calls);
    assert_eq!((end.as_deref(), asked), (Ok("Hello"), 6));
    let calls = vec![read(0), read(1), check(), read(2), read(3)];
    let (end, asked) = restless(deciding(Ok(false)), calls);
    assert_eq!((end.unwrap_err().as_str(), asked), ("sandbox-failed", 4));
}

/// The attempt that replaces a refused reply carries its rule, no other does.
#[test]
fn the_model_reads_the_rule_that_its_reply_breaks() {
    let unfit = |why: &str| Some(billed(Content::Unfit(why.into())));
    let rules = ["no tool has the name Bash", "a group takes 8 reads at most"];
    let done = Some(billed(Content::Answer("Done".into())));
    let [first, second] = rules.map(unfit);
    let replies = vec![quoted(quote()), tools(&[REASONS]), first, second, done];
    let (talk, asked) = talk(deciding(Ok(false)), replies);
    assert_eq!(talk.end.as_deref(), Ok("Done"));
    assert!(asked.iter().all(|body| body.reasons));
    for (body, told) in asked.iter().zip([None, Some(rules[0]), Some(rules[1])]) {
        for rule in rules {
            let times = usize::from(told == Some(rule));
            assert_eq!(body.prompt.matches(rule).count(), times, "{}", body.prompt);
        }
        assert!(!body.prompt.contains("must be the only call"));
    }
}

/// A gateway from before the rules cannot read a request that asks for them.
#[test]
fn an_older_gateway_is_not_asked_for_the_rule() {
    let invalid = Some(billed(Content::Invalid));
    let replies = vec![quoted(quote()), tools(&[THINKING]), invalid, hello()];
    let (talk, asked) = talk(deciding(Ok(false)), replies);
    assert_eq!(talk.end.as_deref(), Ok("Hello"));
    assert!(asked.iter().all(|body| !body.reasons));
    let told = "the reply is neither an answer nor a call that a tool can take";
    assert!(asked[1].prompt.contains(told), "{}", asked[1].prompt);
}

/// The text is paid, so it stays, and the person can ask for the rest.
#[test]
fn a_text_that_was_cut_off_ends_the_turn() {
    let half = Some(billed(Content::Cut("The first half".into())));
    let replies = vec![quoted(quote()), tools(&[CUT]), half, hello()];
    let (talk, asked) = talk(coder(), replies);
    assert_eq!(talk.end.as_deref(), Ok("The first half"));
    assert_eq!((talk.charged, talk.held), (vec![30], None));
    assert!(asked.len() == 1 && asked[0].cut);
}

/// A gateway from before this cannot read a request that asks for the text.
#[test]
fn an_older_gateway_is_not_asked_for_a_text_that_was_cut_off() {
    let invalid = Some(billed(Content::Invalid));
    let replies = vec![quoted(quote()), tools(&[REASONS]), invalid, hello()];
    let (talk, asked) = talk(coder(), replies);
    assert_eq!(talk.end.as_deref(), Ok("Hello"));
    assert_eq!(talk.charged, [30, 60]);
    assert!(asked.len() == 2 && asked.iter().all(|body| !body.cut));
}

/// Only a task ends with that call. A chat has no such tool.
#[test]
fn a_chat_that_calls_finish_is_asked_again() {
    let finish = Content::Finish {
        id: "c1".into(),
        fields: Default::default(),
    };
    let finish = Some(billed(finish));
    let replies = vec![quoted(quote()), tools(&[]), finish, hello()];
    let (talk, asked) = talk(deciding(Ok(false)), replies);
    assert_eq!(talk.end.as_deref(), Ok("Hello"));
    let prompt = &asked[1].prompt;
    assert!(prompt.contains("no tool has the name finish"), "{prompt}");
}
