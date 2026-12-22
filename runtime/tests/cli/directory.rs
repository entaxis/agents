use super::{Host, Op, PROMPT, Request, Server, call, refusal, root};
use agents_runtime::{Action, Backend, RunPage, RunState, RunSummary, Stage, list, status};

#[test]
fn once_and_redirected_top_match_the_same_committed_status() {
    let dir = root("top-once");
    let _writer = Server::daemon(&dir);
    assert!(call(&dir, &["top", "--once"]).contains("No runs"));
    call(
        &dir,
        &[
            "start",
            "sample",
            PROMPT,
            "--paused",
            "--request",
            "private-request",
        ],
    );
    let before = call(&dir, &["status", "sample"]);
    let plain = call(&dir, &["top", "--once"]);
    assert_eq!(plain, call(&dir, &["top"]));
    assert!(plain.contains("sample") && plain.contains("1 paused"));
    assert!(plain.contains("baseline") && plain.contains("ready") && plain.contains("recorded"));
    assert!(!plain.contains(PROMPT) && !plain.contains("private-request"));
    assert!(
        plain
            .chars()
            .all(|c| c == '\n' || c == ' ' || c.is_ascii_graphic())
    );
    assert_eq!(before, call(&dir, &["status", "sample"]));
}

#[test]
fn a_peer_cannot_print_terminal_controls_or_private_errors() {
    use std::fs::{DirBuilder, File};
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::UnixListener;

    let dir = root("top-invalid");
    DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let handle = File::open(&dir).unwrap();
    let socket = format!("/proc/self/fd/{}/run.sock", handle.as_raw_fd());
    let listener = UnixListener::bind(socket).unwrap();
    for reply in [
        r#"{"runs":[{"run":"private\u001b[2J","backend":"recorded","revision":1,"state":"paused","stage":"ready","action":"baseline","modelTurns":1,"toolReplies":0,"verified":false,"unresolved":false}],"next":null}"#,
        r#"{"runs":[],"next":"private"}"#,
        r#"{"error":"private\u001b[2J"}"#,
    ] {
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let (mut client, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                client.read_to_end(&mut request).unwrap();
                client.write_all(reply.as_bytes()).unwrap();
            });
            let result = super::cli(&dir).args(["top", "--once"]).output().unwrap();
            assert!(!result.status.success());
            assert!(result.stdout.is_empty());
            let error = String::from_utf8(result.stderr).unwrap();
            assert!(!error.contains("private") && !error.contains('\x1b'));
        });
    }
}

#[test]
fn separate_clients_share_a_redacted_directory() {
    let dir = root("directory");
    let _writer = Server::daemon(&dir);
    assert_eq!(
        list(&dir, None).unwrap(),
        RunPage {
            runs: vec![],
            next: None
        }
    );
    refusal(&dir, &["status", "none"], "unknown run");
    for name in ["../bad", "one\n", "bad\x1b[2J", "x\u{202e}"] {
        refusal(&dir, &["status", name], "invalid request");
        refusal(&dir, &["list", "--after", name], "invalid request");
    }
    std::thread::scope(|scope| {
        for name in ["second", "first"] {
            let path = &dir;
            scope.spawn(move || {
                call(
                    path,
                    &[
                        "start",
                        name,
                        PROMPT,
                        "--paused",
                        "--request",
                        "private-request",
                    ],
                );
            });
        }
    });
    let text = call(&dir, &["list"]);
    for private in [
        PROMPT,
        "private-request",
        "prompt",
        "instructions",
        "ticket",
        "answer",
        "sha256:",
    ] {
        assert!(!text.contains(private));
    }
    let page: RunPage = serde_json::from_str(&text).unwrap();
    assert_eq!(page.next, None);
    assert_eq!(page.runs.len(), 2);
    assert_eq!(page.runs[0].run, "first");
    assert_eq!(page.runs[1].run, "second");
    let one: RunSummary = serde_json::from_str(&call(&dir, &["status", "first"])).unwrap();
    assert_eq!(one, page.runs[0]);
    assert_eq!(one.backend, Backend::Recorded);
    assert_eq!(one.revision, 1);
    assert_eq!(one.state, RunState::Paused);
    assert_eq!(one.action, Some(Action::Baseline));
    assert_eq!(one.stage, Stage::Ready);
    assert_eq!(list(&dir, Some("first")).unwrap().runs, page.runs[1..]);

    call(
        &dir,
        &[
            "resume",
            "first",
            "--single",
            "--request",
            "step",
            "--expected",
            "1",
        ],
    );
    let moved = status(&dir, "first").unwrap();
    assert_eq!(moved.revision, 3);
    assert_eq!(moved.stage, Stage::Dispatched);
    assert_eq!(moved.state, RunState::Paused);
    assert_eq!(status(&dir, "second").unwrap(), page.runs[1]);
    call(
        &dir,
        &["cancel", "first", "--request", "stop", "--expected", "3"],
    );
    let cancelled = status(&dir, "first").unwrap();
    assert_eq!(cancelled.state, RunState::Cancelled);
    assert!(cancelled.unresolved);
    assert_eq!(cancelled.action, None);
    assert_eq!(cancelled.revision, 4);
}

fn start(host: &mut Host, name: &str, paused: bool) {
    host.submit(&Request {
        run: name.into(),
        command: Op::Start {
            request: "one".into(),
            expected: 0,
            prompt: PROMPT.into(),
            paused,
        },
    })
    .unwrap();
}

#[test]
fn daemon_recovers_multiple_running_and_paused_sessions() {
    let dir = root("many-running");
    {
        let mut writer = Host::open(&dir.join("data")).unwrap();
        start(&mut writer, "a", false);
        start(&mut writer, "b", false);
        start(&mut writer, "c", true);
        for _ in 0..40 {
            assert!(writer.drive().unwrap());
        }
        // Both running sessions have one commit left. The paused session has no work.
        for id in ["a", "b"] {
            let status = writer
                .submit(&Request {
                    run: id.into(),
                    command: Op::Inspect {},
                })
                .unwrap();
            assert!(status.contains("\"revision\":21"));
            assert!(status.contains("\"stage\":\"received\""));
        }
    }
    let writer = Server::daemon(&dir);
    // The writer drives a queued run between client requests. These two clients
    // may arrive before or after recovery finishes. Neither can advance c.
    let paused = status(&dir, "c").unwrap();
    let events = call(&dir, &["watch", "c"]);
    assert_eq!(paused.revision, 1);
    assert_eq!(paused.state, RunState::Paused);
    assert_eq!(events.matches("\"cursor\"").count(), 1);
    let completed = list(&dir, None).unwrap();
    assert_eq!(completed.runs.len(), 3);
    for row in &completed.runs[..2] {
        assert_eq!(row.revision, 22);
        assert_eq!(row.state, RunState::Completed);
        assert!(row.verified);
        assert_eq!((row.model_turns, row.tool_replies), (4, 3));
        assert_eq!(row.action, None);
    }
    assert_eq!(completed.runs[2], paused);
    drop(writer);
    let _writer = Server::daemon(&dir);
    assert_eq!(list(&dir, None).unwrap(), completed);
    for id in ["a", "b"] {
        assert_eq!(call(&dir, &["watch", id]).matches("\"cursor\"").count(), 22);
    }
}

#[test]
fn a_page_cursor_continues_after_the_last_run() {
    let dir = root("directory-pages");
    {
        let mut writer = Host::open(&dir.join("data")).unwrap();
        for index in 0..=100 {
            start(&mut writer, &format!("r{index:03}"), true);
        }
    }
    let _writer = Server::daemon(&dir);
    let first = list(&dir, None).unwrap();
    assert_eq!(first.runs.len(), 100);
    assert_eq!(first.next.as_deref(), Some("r099"));
    let second = list(&dir, first.next.as_deref()).unwrap();
    assert_eq!(second.runs.len(), 1);
    assert_eq!(second.runs[0].run, "r100");
    assert_eq!(second.next, None);
}
