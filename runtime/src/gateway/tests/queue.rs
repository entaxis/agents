//! What the gateway answers while all its model calls run.
use super::{cut::chat, thoughts::provider, *};
use agents_runtime::native::{Progress, Run, connect};
use rustix::net::sockopt::{Timeout, set_socket_timeout};
use std::{
    net::TcpStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};

/// Ask the gateway and wait so many seconds for its answer.
fn ask(path: &Path, command: Command, seconds: u64) -> Result<Response> {
    let mut client = connect(path)?;
    let limit = Some(Duration::from_secs(seconds));
    client.set_read_timeout(limit).unwrap();
    write_frame(&mut client, &command)?;
    read_frame(&mut client)
}

/// Send a model call and return its client, which does not wait yet.
fn begin(path: &Path, quote: &Quote) -> UnixStream {
    let mut client = connect(path).unwrap();
    write_frame(&mut client, &Command::Infer(plain(quote.clone()))).unwrap();
    client
}

/// Start a gateway, whose provider is `test`. Returns the tokens that the route
/// has used in the end.
fn open(wire: Wire, test: impl FnOnce(&Path, &Quote, &TcpListener)) -> i64 {
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let path = dir.path().join("model.sock");
    let socket = listen(&path).unwrap();
    let (http, cfg) = provider(wire);
    let quote = cfg.quote("a").unwrap();
    let gateway = Gateway::new(cfg);
    std::thread::scope(|scope| {
        // A test that fails lets go of the provider, and so of each call.
        let http = http;
        let _closing = Closing(&socket);
        scope.spawn(|| gateway.attend(&socket.listener));
        test(&path, &quote, &http);
    });
    let window = gateway.tokens.lock().unwrap();
    window["a"]
}

/// Fill a gateway with model calls. The provider holds each of them until `test`
/// answers it. Returns the tokens that the route has used in the end.
fn busy(wire: Wire, test: impl FnOnce(&Path, &Quote, &TcpListener, Vec<TcpStream>)) -> i64 {
    open(wire, |path, quote, http| {
        std::thread::scope(|scope| {
            let call = || ask(path, Command::Infer(plain(quote.clone())), 60);
            let calls: Vec<_> = (0..CALLS).map(|_| scope.spawn(call)).collect();
            let held = (0..CALLS).map(|_| receive(http).0).collect();
            test(path, quote, http, held);
            for call in calls {
                let reply = call.join().unwrap();
                assert!(matches!(reply, Ok(Response::Billed { .. })), "{reply:?}");
            }
        });
    })
}

/// Answer each of these calls.
fn release(held: Vec<TcpStream>, wire: Wire) {
    for upstream in held {
        answer(upstream, "200 OK", &said(wire, "Hello"));
    }
}

/// Whether one more call comes to the provider. It gets no answer.
fn another(http: &TcpListener) -> bool {
    set_socket_timeout(http, Timeout::Recv, Some(Duration::from_secs(1))).unwrap();
    http.accept().is_ok()
}

/// The tokens of the calls that `busy` makes.
const USED: i64 = 15 * CALLS as i64;

#[test]
fn a_question_does_not_stand_behind_the_model_calls() {
    let wire = Wire::ChatCompletions;
    let used = busy(wire, |path, quote, http, held| {
        std::thread::scope(|scope| {
            let held = held;
            let last = scope.spawn(|| ask(path, Command::Infer(plain(quote.clone())), 60));
            // These connections never send a command.
            let silent: Vec<_> = (0..CALLS).map(|_| connect(path).unwrap()).collect();

            // The app waits two seconds for its list of routes.
            let alias = || "a".to_owned();
            let reply = ask(path, Command::Routes {}, 2);
            assert!(matches!(reply, Ok(Response::Routes(_))), "{reply:?}");
            let reply = ask(path, Command::Quote { alias: alias() }, 2);
            assert!(matches!(reply, Ok(Response::Quote(_))), "{reply:?}");
            let reply = ask(path, Command::Tools {}, 2);
            assert!(matches!(reply, Ok(Response::Tools(_))), "{reply:?}");
            let reply = ask(path, Command::Detail { alias: alias() }, 2);
            assert!(matches!(reply, Ok(Response::Detail(_))), "{reply:?}");

            // One call more than can run waits until another one ends.
            assert!(!another(http));
            release(held, wire);
            answer(receive(http).0, "200 OK", &said(wire, "Hello"));
            let reply = last.join().unwrap();
            assert!(matches!(reply, Ok(Response::Billed { .. })), "{reply:?}");
            drop(silent);
        });
    });
    assert_eq!(used, USED + 15);
}

/// The provider can stay silent for ten minutes, and the next client is there.
#[test]
fn eight_calls_whose_client_is_gone_leave_a_place_for_the_ninth_at_once() {
    assert_eq!(CALLS, 8);
    let wire = Wire::ChatCompletions;
    let used = open(wire, |path, quote, http| {
        let clients: Vec<_> = (0..CALLS).map(|_| begin(path, quote)).collect();
        let mut held: Vec<_> = (0..CALLS).map(|_| receive(http).0).collect();
        drop(clients);

        let asked = Instant::now();
        let mut ninth = begin(path, quote);
        held.push(receive(http).0);
        let waited = asked.elapsed();
        assert!(waited < Duration::from_secs(5), "{waited:?}");

        // The others still wait for their bill.
        let alias = "a".to_owned();
        let reply = ask(path, Command::Detail { alias }, 2);
        let reserved = 9 * quote.context;
        assert!(
            matches!(&reply, Ok(Response::Detail(route)) if route.used == reserved),
            "{reply:?}"
        );
        release(held, wire);
        let reply = read_frame(&mut ninth);
        assert!(matches!(reply, Ok(Response::Billed { .. })), "{reply:?}");
    });
    assert_eq!(used, USED + 15);
}

/// A client that cancelled waits for its bill, and nobody waits for its place.
#[test]
fn only_a_call_whose_client_is_there_counts() {
    let wire = Wire::ChatCompletions;
    let used = open(wire, |path, quote, http| {
        let cancelled: Vec<_> = (0..CALLS).map(|_| begin(path, quote)).collect();
        let mut held: Vec<_> = (0..CALLS).map(|_| receive(http).0).collect();
        for client in &cancelled {
            client.shutdown(std::net::Shutdown::Write).unwrap();
        }
        std::thread::scope(|scope| {
            let call = || ask(path, Command::Infer(plain(quote.clone())), 60);
            let mut calls: Vec<_> = (0..CALLS).map(|_| scope.spawn(call)).collect();
            held.extend((0..CALLS).map(|_| receive(http).0));

            // The clients of these are there, so one more has to wait.
            calls.push(scope.spawn(call));
            assert!(!another(http));
            release(held, wire);
            answer(receive(http).0, "200 OK", &said(wire, "Hello"));
            for call in calls {
                let reply = call.join().unwrap();
                assert!(matches!(reply, Ok(Response::Billed { .. })), "{reply:?}");
            }
        });
    });
    assert_eq!(used, 2 * USED + 15);
}

/// They keep their connections, so they must not become too many.
#[test]
fn calls_without_a_client_leave_room_for_the_others() {
    let wire = Wire::ChatCompletions;
    let used = open(wire, |path, quote, http| {
        let mut held = Vec::new();
        for _ in 0..RUNNING {
            let client = begin(path, quote);
            held.push(receive(http).0);
            drop(client);
        }
        std::thread::scope(|scope| {
            let mut held = held;
            let last = scope.spawn(|| ask(path, Command::Infer(plain(quote.clone())), 60));
            assert!(!another(http));
            let reply = ask(path, Command::Routes {}, 2);
            assert!(matches!(reply, Ok(Response::Routes(_))), "{reply:?}");

            release(held.split_off(RUNNING - 1), wire);
            answer(receive(http).0, "200 OK", &said(wire, "Hello"));
            let reply = last.join().unwrap();
            assert!(matches!(reply, Ok(Response::Billed { .. })), "{reply:?}");
            release(held, wire);
        });
    });
    assert_eq!(used, 15 * (RUNNING as i64 + 1));
}

/// Nobody would read the reply, so nobody pays for it.
#[test]
fn a_call_whose_client_left_is_not_sent() {
    let wire = Wire::Responses;
    for kind in ["infer", "stream", "relay"] {
        let used = busy(wire, |path, quote, http, held| {
            let request = plain(quote.clone());
            let command = match kind {
                "infer" => Command::Infer(request),
                "stream" => Command::Stream(request),
                _ => Command::Relay(RelayRequest {
                    alias: "a".into(),
                    path: "/v1/responses".into(),
                    body: serde_json::from_str(r#"{"model":"a","input":"Greet"}"#).unwrap(),
                    budget: quote.ceiling,
                }),
            };
            let mut client = connect(path).unwrap();
            write_frame(&mut client, &command).unwrap();
            drop(client);
            release(held, wire);
            assert!(!another(http), "{kind}");
        });
        assert_eq!(used, USED, "{kind}");
    }
}

/// The gateway knows that nothing was sent, so the turn does not wait for a bill.
#[test]
fn a_cancel_ends_the_wait_for_a_place() {
    let wire = Wire::ChatCompletions;
    let used = busy(wire, |path, _, http, held| {
        let run = Run {
            gateway: path.into(),
            ..chat()
        };
        let stop = AtomicBool::new(false);
        let (reserved, begun) = mpsc::channel();
        std::thread::scope(|scope| {
            let turn = scope.spawn(|| {
                let mut paid = Vec::new();
                let end = run.perform_stream("Greet", &[], &stop, |step| {
                    match step {
                        Progress::Reserved { .. } => reserved.send(()).unwrap(),
                        Progress::Charged(usage) => paid.push(usage.units),
                        _ => {}
                    }
                    Ok(())
                });
                (end, paid)
            });
            begun.recv().unwrap();
            // The call waits for its place by now. An earlier cancel ends it too.
            std::thread::sleep(Duration::from_millis(500));
            stop.store(true, Ordering::Release);
            let limit = Instant::now() + Duration::from_secs(10);
            while !turn.is_finished() && Instant::now() < limit {
                std::thread::sleep(Duration::from_millis(5));
            }
            let ended = turn.is_finished();
            release(held, wire);
            let sent = another(http);
            let (end, paid) = turn.join().unwrap();
            assert!(ended && !sent, "ended: {ended}, sent: {sent}, {end:?}");
            assert_eq!(end.unwrap_err(), "cancelled");
            assert_eq!(paid, [0]);
        });
    });
    assert_eq!(used, USED);
}
