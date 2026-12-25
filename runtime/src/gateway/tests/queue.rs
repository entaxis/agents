//! What the gateway answers while all its model calls run.
use super::{thoughts::provider, *};
use agents_runtime::native::connect;

#[test]
fn a_question_does_not_stand_behind_the_model_calls() {
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let path = dir.path().join("model.sock");
    let socket = listen(&path).unwrap();
    let (http, cfg) = provider(Wire::ChatCompletions);
    let quote = cfg.quote("a").unwrap();
    let gateway = Gateway::new(cfg);
    let ask = |command: Command, seconds: u64| {
        let mut client = connect(&path)?;
        let limit = Some(Duration::from_secs(seconds));
        client.set_read_timeout(limit).unwrap();
        write_frame(&mut client, &command)?;
        read_frame::<Response>(&mut client)
    };
    std::thread::scope(|scope| {
        // A test that fails lets go of the provider, and so of each call.
        let http = http;
        let _closing = Closing(&socket);
        scope.spawn(|| gateway.attend(&socket.listener));
        let call = || ask(Command::Infer(plain(quote.clone())), 60);
        let calls: Vec<_> = (0..=CALLS).map(|_| scope.spawn(call)).collect();
        let held: Vec<_> = (0..CALLS).map(|_| receive(&http).0).collect();
        // These connections never send a command.
        let silent: Vec<_> = (0..CALLS).map(|_| connect(&path).unwrap()).collect();

        // The app waits two seconds for its list of routes.
        let alias = || "a".to_owned();
        let reply = ask(Command::Routes {}, 2);
        assert!(matches!(reply, Ok(Response::Routes(_))), "{reply:?}");
        let reply = ask(Command::Quote { alias: alias() }, 2);
        assert!(matches!(reply, Ok(Response::Quote(_))), "{reply:?}");
        let reply = ask(Command::Tools {}, 2);
        assert!(matches!(reply, Ok(Response::Tools(_))), "{reply:?}");
        let reply = ask(Command::Detail { alias: alias() }, 2);
        assert!(matches!(reply, Ok(Response::Detail(_))), "{reply:?}");

        // One call more than can run waits until another one ends.
        http.set_nonblocking(true).unwrap();
        assert!(http.accept().is_err());
        http.set_nonblocking(false).unwrap();
        let hello = said(Wire::ChatCompletions, "Hello");
        for upstream in held {
            answer(upstream, "200 OK", &hello);
        }
        answer(receive(&http).0, "200 OK", &hello);
        for call in calls {
            let reply = call.join().unwrap();
            assert!(matches!(reply, Ok(Response::Billed { .. })), "{reply:?}");
        }
        drop(silent);
    });
}
