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
