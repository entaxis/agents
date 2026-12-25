//! A turn that meets a gateway or a provider which does not answer. The time
//! limits of these tests are a hundred times as short.
use super::*;
use std::{os::unix::net::UnixStream, path::PathBuf, sync::atomic::Ordering, time::Duration};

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
fn hear(socket: &Socket) -> Option<(UnixStream, Command)> {
    let (mut client, _) = socket.listener.accept().unwrap();
    let command = read_frame(&mut client).ok()?;
    Some((client, command))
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
