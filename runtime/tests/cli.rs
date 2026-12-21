use agents_runtime::{Command as Op, Error, Host, Request};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PROMPT: &str = "Retry a 503 once. Never retry a 404.";

fn root(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if path.exists() {
        std::fs::remove_dir_all(&path).unwrap();
    }
    path
}

fn cli(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_agents"));
    command.arg("--store").arg(root);
    command
}

struct Server(Child);

impl Server {
    fn open(root: &Path) -> Self {
        Self::spawn(cli(root))
    }

    fn spawn(mut command: Command) -> Self {
        let mut child = command.arg("serve").stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line, "ready\n");
        Self(child)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        self.0.wait().unwrap();
    }
}

fn call(root: &Path, args: &[&str]) -> String {
    let out = cli(root).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn refusal(root: &Path, args: &[&str], reason: &str) {
    let out = cli(root).args(args).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(String::from_utf8(out.stderr).unwrap().trim(), reason);
}

#[test]
fn cli_reattaches_at_all_three_boundaries_and_cancels() {
    let dir = root("ctrl");
    let host = Server::open(&dir);
    refusal(&dir, &["serve"], "run store is locked");
    let start = ["start", "r", PROMPT, "--paused"];
    let receipt = call(&dir, &start);
    assert!(receipt.contains("\"cursor\":1"));
    assert_eq!(call(&dir, &start), receipt);
    refusal(&dir, &["start", "r", "different"], "request ID conflict");
    let first = call(&dir, &["inspect", "r"]);
    assert!(first.contains("\"stage\":\"ready\""));
    drop(host);

    let host = Server::open(&dir);
    assert_eq!(call(&dir, &["inspect", "r"]), first);
    let step = [
        "resume",
        "r",
        "--request",
        "one",
        "--expected",
        "1",
        "--single",
    ];
    let once = call(&dir, &step);
    assert_eq!(call(&dir, &step), once);
    let sent = call(&dir, &["inspect", "r"]);
    assert!(sent.contains("\"stage\":\"dispatched\""));
    assert!(sent.contains("\"revision\":3"));
    drop(host);

    let host = Server::open(&dir);
    assert_eq!(call(&dir, &["inspect", "r"]), sent);
    refusal(
        &dir,
        &["cancel", "r", "--request", "old", "--expected", "1"],
        "stale",
    );
    call(
        &dir,
        &[
            "resume",
            "r",
            "--request",
            "two",
            "--expected",
            "3",
            "--single",
        ],
    );
    let received = call(&dir, &["inspect", "r"]);
    assert!(received.contains("\"stage\":\"received\""));
    drop(host);

    let _host = Server::open(&dir);
    assert_eq!(call(&dir, &["inspect", "r"]), received);
    let cancel = ["cancel", "r", "--request", "stop", "--expected", "5"];
    let cancelled = call(&dir, &cancel);
    assert_eq!(call(&dir, &cancel), cancelled);
    let stopped = call(&dir, &["inspect", "r"]);
    assert!(stopped.contains("\"phase\":\"cancelled\""));
    assert!(stopped.contains("\"pending\":null"));
    assert_eq!(call(&dir, &["watch", "r", "--after", "6"]), "[]\n");
    assert_eq!(
        call(&dir, &["watch", "r", "--after", "5"]).trim(),
        format!("[{}]", cancelled.trim())
    );
    refusal(&dir, &["watch", "r", "--after", "7"], "invalid-cursor");
    refusal(
        &dir,
        &["resume", "r", "--request", "late", "--expected", "6"],
        "not-paused",
    );
    assert_eq!(call(&dir, &start), receipt);
}

#[test]
fn strict_wire_never_accepts_host_observations() {
    let dir = root("wire").join("deep".repeat(34));
    assert!(dir.as_os_str().len() > 108);
    let _host = Server::open(&dir);
    let handle = std::fs::File::open(&dir).unwrap();
    let socket = format!("/proc/self/fd/{}/run.sock", handle.as_raw_fd());
    for cmd in [
        r#"["r",{"op":"inspect"}]"#,
        r#"{"run":"r","run":"s","command":{"op":"inspect"}}"#,
        r#"{"run":"r","command":{"op":"advance"}}"#,
        r#"{"run":"r","command":{"op":"reportChecks","result":"pass"}}"#,
        r#"{"run":"r","command":{"op":"inspect","extra":3}}"#,
        r#"{"run":"r","command":{"op":"watch","after":"1"}}"#,
        r#"{"run":"r","command":{"op":"inspect"},"owner":0}"#,
        r#"{"run":"r","command":"inspect"}"#,
        r#"{"run":"r","command":{"op":"inspect","op":"start"}}"#,
    ] {
        let mut socket = UnixStream::connect(&socket).unwrap();
        socket.write_all(cmd.as_bytes()).unwrap();
        socket.shutdown(Shutdown::Write).unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        assert_eq!(reply, r#"{"error":"invalid request"}"#);
    }
    refusal(&dir, &["inspect", "r"], "unknown run");
    refusal(&dir, &["start", "r", "other task"], "unsupported-prompt");
    refusal(
        &dir,
        &["start", "r", PROMPT, "--request", "bad id"],
        "invalid-request",
    );
    refusal(&dir, &["inspect", "r"], "unknown run");
}

fn request(command: Op) -> Request {
    Request {
        run: "r".into(),
        command,
    }
}

#[test]
fn complete_replay_keeps_one_ordered_stream() {
    let dir = root("replay");
    let mut host = Host::open(&dir).unwrap();
    let start = request(Op::Start {
        request: "one".into(),
        expected: 0,
        prompt: PROMPT.into(),
        paused: false,
    });
    let receipt = host.request(start.clone()).unwrap();
    for _ in 0..21 {
        assert!(host.drive().unwrap());
    }
    assert!(!host.drive().unwrap());
    assert_eq!(host.request(start.clone()).unwrap(), receipt);
    let inspect = request(Op::Inspect {});
    let watch = request(Op::Watch { after: 0 });
    let status = host.request(inspect.clone()).unwrap();
    let events = host.request(watch.clone()).unwrap();
    assert!(status.contains("\"phase\":\"completed\""));
    assert!(status.contains("\"verified\":true"));
    assert!(status.contains("\"modelTurns\":4"));
    assert!(status.contains("\"toolReplies\":3"));
    assert_eq!(events.matches("\"cursor\":").count(), 22);
    assert_eq!(events.matches("\"kind\":\"dispatched\"").count(), 7);
    drop(host);
    let mut host = Host::open(&dir).unwrap();
    assert_eq!(host.request(start).unwrap(), receipt);
    assert_eq!(host.request(inspect).unwrap(), status);
    assert_eq!(host.request(watch).unwrap(), events);
    assert!(!host.has_work());
}

#[test]
fn recover_an_active_check_after_process_death() {
    // The test binary hosts the writer in the child. No fault controls are exposed by the product.
    if let Ok(steps) = std::env::var("RECORDED_CHECK_STEPS") {
        let steps: usize = steps.parse().unwrap();
        let mut host = Host::open(&root(&format!("death{steps}"))).unwrap();
        host.request(request(Op::Start {
            request: "one".into(),
            expected: 0,
            prompt: PROMPT.into(),
            paused: false,
        }))
        .unwrap();
        for _ in 0..steps {
            assert!(host.drive().unwrap());
        }
        let status = host.request(request(Op::Inspect {})).unwrap();
        assert!(status.contains("\"action\":\"checkPatch\""));
        let stage = ["ready", "dispatched", "received"][steps - 15];
        assert!(status.contains(&format!("\"stage\":\"{stage}\"")));
        std::process::exit(42);
    }

    let mut earlier = None;
    for steps in 15..=17 {
        let path = root(&format!("death{steps}"));
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "recover_an_active_check_after_process_death"])
            .env_clear()
            .env("RECORDED_CHECK_STEPS", steps.to_string())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(42));
        let mut host = Host::open(&path).unwrap();
        for _ in steps..21 {
            assert!(host.drive().unwrap());
        }
        assert!(!host.has_work());
        let events = host.request(request(Op::Watch { after: 0 })).unwrap();
        let status = host.request(request(Op::Inspect {})).unwrap();
        assert!(status.contains("\"verified\":true"));
        assert_eq!(events.matches("\"action\":\"checkPatch\"").count(), 3);
        let final_state = (status, events);
        if let Some(prior) = &earlier {
            assert_eq!(prior, &final_state);
        }
        earlier = Some(final_state);
    }
}

#[path = "cli/terminal.rs"]
mod terminal;

#[test]
fn continuous_interrupt_accepts_only_private_progress_since_the_cursor() {
    let dir = root("interrupt");
    let mut host = Host::open(&dir.join("data")).unwrap();
    let interrupt = |id: &str, since| {
        request(Op::Interrupt {
            request: id.into(),
            since,
        })
    };
    host.request(request(Op::Start {
        request: "start".into(),
        expected: 0,
        prompt: PROMPT.into(),
        paused: true,
    }))
    .unwrap();
    let receipt = host
        .request(request(Op::Resume {
            request: "run".into(),
            expected: 1,
            single: false,
        }))
        .unwrap();
    assert!(receipt.contains("\"cursor\":2"));
    assert!(host.drive().unwrap());
    let stale = host.request(interrupt("stale", 1));
    assert!(matches!(stale, Err(Error::Refused(reason)) if reason == "stale"));
    assert!(host.drive().unwrap());
    let receipt = host.request(interrupt("stop", 2)).unwrap();
    assert!(
        receipt.contains("\"cursor\":5") && receipt.contains("\"kind\":\"cancelled\""),
        "{receipt:?}"
    );
    drop(host);
    let _host = Server::open(&dir);
    assert_eq!(
        call(
            &dir,
            &["interrupt", "r", "--request", "stop", "--since", "2"]
        )
        .trim(),
        receipt
    );
    assert_eq!(
        call(&dir, &["watch", "r"]).matches("\"cursor\":").count(),
        5
    );
    assert!(call(&dir, &["inspect", "r"]).contains("\"phase\":\"cancelled\""));
}

#[test]
fn slow_clients_do_not_hold_up_another_client() {
    let dir = root("slow");
    let _host = Server::open(&dir);
    let handle = std::fs::File::open(&dir).unwrap();
    let socket = format!("/proc/self/fd/{}/run.sock", handle.as_raw_fd());
    // Both connect first. One stays silent and one has sent part of a request.
    let silent = UnixStream::connect(&socket).unwrap();
    let mut partial = UnixStream::connect(&socket).unwrap();
    partial.write_all(b"{").unwrap();
    let begin = Instant::now();
    call(&dir, &["start", "r", PROMPT, "--paused"]);
    call(&dir, &["inspect", "r"]);
    let waited = begin.elapsed();
    // Neither slow client has been answered or dropped yet.
    for mut slow in [&silent, &partial] {
        slow.set_nonblocking(true).unwrap();
        let open = slow.read(&mut [0]).unwrap_err();
        assert_eq!(open.kind(), std::io::ErrorKind::WouldBlock, "{waited:?}");
    }
}

#[test]
fn a_dripping_client_cannot_extend_its_limit() {
    let dir = root("drip");
    let _host = Server::open(&dir);
    let handle = std::fs::File::open(&dir).unwrap();
    let socket = format!("/proc/self/fd/{}/run.sock", handle.as_raw_fd());
    let mut slow = UnixStream::connect(socket).unwrap();
    slow.set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let begin = Instant::now();
    let mut reply = [0; 128];
    let length = loop {
        // Each byte arrives well inside the limit. Only the total is over it.
        let _ = slow.write_all(b" ");
        if let Ok(n) = slow.read(&mut reply) {
            break n;
        }
        assert!(begin.elapsed() < Duration::from_secs(6), "limit extended");
    };
    assert_eq!(&reply[..length], br#"{"error":"local host unavailable"}"#);
}
