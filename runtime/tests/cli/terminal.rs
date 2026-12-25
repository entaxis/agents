//! Drive the installed client protocol through a real Linux controlling terminal.
use super::{PROMPT, Server, call, cli, refusal, root};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn client(dir: &Path, run: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_coding-agent"));
    cmd.arg("--store").arg(dir).arg(run);
    cmd
}

fn print(dir: &Path, run: &str) -> String {
    let out = client(dir, run).arg("--print").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let frame = String::from_utf8(out.stdout).unwrap();
    assert!(!frame.contains('\x1b'));
    frame
}

struct Terminal {
    master: File,
    child: Child,
    pending: Vec<u8>,
}

impl Terminal {
    fn open(dir: &Path, run: &str) -> Self {
        Self::launch(client(dir, run))
    }

    fn launch(mut cmd: Command) -> Self {
        let (mut master, mut slave) = (-1, -1);
        let size = libc::winsize {
            ws_row: 22,
            ws_col: 55,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: openpty fills both descriptors on success. Each moves into one File.
        let (master, slave) = unsafe {
            assert_eq!(
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &size
                ),
                0
            );
            let files = (File::from_raw_fd(master), File::from_raw_fd(slave));
            for fd in [master, slave] {
                assert_eq!(libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC), 0);
            }
            files
        };
        cmd.stdin(slave.try_clone().unwrap()).stdout(slave);
        // SAFETY: only session and controlling-terminal syscalls run after fork.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Self {
            master,
            child: cmd.spawn().unwrap(),
            pending: Vec::new(),
        }
    }

    fn send(&mut self, keys: &[u8]) {
        self.master.write_all(keys).unwrap();
    }

    fn resize(&self, cols: u16, rows: u16) {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: the live PTY consumes a winsize structure for this ioctl.
        assert_eq!(
            unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &size) },
            0
        );
    }

    fn read_through(&mut self, marker: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(at) = self
                .pending
                .windows(marker.len())
                .position(|w| w == marker.as_bytes())
            {
                return String::from_utf8(self.pending.drain(..at + marker.len()).collect())
                    .unwrap();
            }
            let mut fd = libc::pollfd {
                fd: self.master.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let timeout = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as i32;
            // SAFETY: poll uses one live descriptor and writes its revents field.
            assert!(
                timeout > 0
                    && unsafe { libc::poll(&mut fd, 1, timeout) } == 1
                    && fd.revents & libc::POLLIN != 0,
                "missing {marker:?} in {:?}",
                String::from_utf8_lossy(&self.pending)
            );
            let mut bytes = [0; 4096];
            let n = self.master.read(&mut bytes).unwrap();
            assert!(n > 0);
            self.pending.extend_from_slice(&bytes[..n]);
        }
    }

    fn detach(mut self) {
        self.send(b"q");
        self.finish();
    }

    fn finish(mut self) {
        self.read_through("\x1b[?1049l");
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn private_host_values_do_not_change_either_client_or_the_checkpoint() {
    // All values are invented. The host and both clients hold the path of the
    // store, so the marked store lies under both references. Each value also
    // arrives as a prompt that is refused.
    let references = ["synthetic/model/reference", "synthetic/tool/reference"];
    let values = ["MODEL_TEST_CANARY_7", "TOOL_TEST_CANARY_9"];
    let values = [values, references].concat();
    let run = |marked: bool| {
        let dir = if marked {
            root("marked").join(references.join("/"))
        } else {
            root("clean")
        };
        let open = || {
            let mut command = cli(&dir);
            command.env_clear();
            Server::spawn(command)
        };
        let host = open();
        for value in &values {
            refusal(&dir, &["start", "fix", value], "unsupported-prompt");
        }
        let start = call(&dir, &["start", "fix", PROMPT, "--paused"]);
        let step = call(
            &dir,
            &[
                "resume",
                "fix",
                "--request",
                "one",
                "--expected",
                "1",
                "--single",
            ],
        );
        let sent = call(&dir, &["inspect", "fix"]);
        assert!(sent.contains("\"stage\":\"dispatched\""));
        let screen = print(&dir, "fix");
        drop(host);
        refusal(&dir, &["inspect", "fix"], "local host unavailable");
        let host = open();
        assert_eq!(sent, call(&dir, &["inspect", "fix"]));
        assert_eq!(screen, print(&dir, "fix"));
        let events = call(&dir, &["watch", "fix"]);
        drop(host);
        let mut store = agents_runtime::storage::Store::open(&dir.join("data")).unwrap();
        let checkpoint = store.load("fix").unwrap().unwrap().text;
        let surfaces = [start, step, sent, screen, events, checkpoint];
        for value in &values {
            assert!(surfaces.iter().all(|text| !text.contains(value)));
        }
        surfaces
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn keyboard_restart_proof_and_plain_text_share_one_run() {
    let dir = root("terminal");
    let host = Server::open(&dir);
    assert!(print(&dir, "fix").contains("New task"));
    refusal(&dir, &["inspect", "fix"], "unknown run");
    assert!(
        !client(&dir, "bad\x1bname")
            .arg("--print")
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut console = Terminal::open(&dir, "fix");
    assert!(console.read_through("[q] Detach").contains("New task"));
    console.send(b"s");
    assert!(console.read_through("[q] Detach").contains("Paused"));
    console.send(b"s");
    let step = console.read_through("[q] Detach");
    assert!(
        step.contains("dispatched") && step.contains("fix   #3"),
        "{step:?}"
    );
    console.send(b"d");
    assert!(console.read_through("[q] Detach").contains("DISPATCH"));
    console.resize(72, 10);
    let resized = console.read_through("[q] Detach");
    assert!(!resized.contains("recorded/retry-v1"));
    console.send(b"\x1b[B");
    assert!(!console.read_through("[q] Detach").contains("ENTAXIS"));
    console.detach();
    let before = call(&dir, &["inspect", "fix"]);
    drop(host);

    let _host = Server::open(&dir);
    let mut console = Terminal::open(&dir, "fix");
    assert!(console.read_through("[q] Detach").contains("dispatched"));
    assert_eq!(call(&dir, &["inspect", "fix"]), before);
    console.send(b"\r");
    console.read_through("Ready for review");
    let review = console.read_through("[q] Detach");
    assert!(
        review.contains("First 404") && review.contains("4 model turns    3 tool replies"),
        "{review:?}"
    );
    console.send(b"d");
    let proof = console.read_through("[q] Detach");
    assert!(
        proof.contains("Verified p7") && proof.contains("retried 404"),
        "{proof:?}"
    );
    console.detach();
    let report = print(&dir, "fix");
    assert!(report.contains("Ready for review"));
    assert_eq!(report.matches("pass").count(), 3);
    assert_eq!(
        call(&dir, &["watch", "fix"])
            .matches("\"kind\":\"dispatched\"")
            .count(),
        7
    );
}

#[test]
fn live_overview_follows_an_attached_then_detached_run() {
    let dir = root("top-terminal");
    let _writer = Server::daemon(&dir);
    let mut command = cli(&dir);
    command.arg("top");
    let mut overview = Terminal::launch(command);
    overview.read_through("No runs");
    let mut console = Terminal::open(&dir, "fix");
    console.read_through("[q] Detach");
    console.send(b"s");
    assert!(console.read_through("[q] Detach").contains("Paused"));
    let paused = overview.read_through("baseline");
    assert!(
        paused.contains("fix") && paused.contains("1 paused"),
        "{paused:?}"
    );
    console.send(b"s");
    assert!(console.read_through("[q] Detach").contains("dispatched"));
    let dispatched = overview.read_through("dispatched");
    assert!(dispatched.contains("3 paused"), "{dispatched:?}");
    console.detach();
    let mut reopened = Terminal::open(&dir, "fix");
    assert!(reopened.read_through("[q] Detach").contains("fix   #3"));
    reopened.detach();
    call(
        &dir,
        &["resume", "fix", "--request", "finish", "--expected", "3"],
    );
    overview.read_through("completed");
    overview.detach();
    assert!(print(&dir, "fix").contains("Ready for review"));
    assert!(call(&dir, &["status", "fix"]).contains("\"verified\":true"));
}

#[test]
fn cancellation_requires_current_confirmation() {
    let dir = root("confirm");
    let _host = Server::open(&dir);
    let mut console = Terminal::open(&dir, "hold");
    console.read_through("[q] Detach");
    console.send(b"s");
    console.read_through("[q] Detach");
    console.send(b"c");
    console.read_through("[y] Cancel run");
    call(
        &dir,
        &[
            "resume",
            "hold",
            "--request",
            "other",
            "--expected",
            "1",
            "--single",
        ],
    );
    console.send(b"y");
    assert!(console.read_through("[q] Detach").contains("dispatched"));
    console.send(b"c");
    console.read_through("[y] Cancel run");
    console.send(b"n");
    assert!(console.read_through("[q] Detach").contains("Paused"));
    console.send(b"c");
    console.read_through("[y] Cancel run");
    console.send(b"y");
    assert!(console.read_through("[q] Detach").contains("Cancelled"));
    console.detach();
    assert!(print(&dir, "hold").contains("Cancelled"));
    assert_eq!(
        call(&dir, &["watch", "hold"])
            .matches("\"kind\":\"cancelled\"")
            .count(),
        1
    );
}

#[test]
fn separate_consoles_do_not_share_request_ids() {
    let dir = root("competing");
    let _host = Server::open(&dir);
    let mut a = Terminal::open(&dir, "fix");
    let mut b = Terminal::open(&dir, "fix");
    a.read_through("[q] Detach");
    b.read_through("[q] Detach");
    a.send(b"s");
    assert!(a.read_through("[q] Detach").contains("Paused"));
    b.send(b"\r");
    assert!(b.read_through("[q] Detach").contains("Paused"));
    a.send(b"s");
    assert!(a.read_through("[q] Detach").contains("dispatched"));
    b.send(b"\r");
    assert!(b.read_through("[q] Detach").contains("dispatched"));
    a.detach();
    b.detach();
    assert_eq!(
        call(&dir, &["watch", "fix"]).matches("\"cursor\":").count(),
        3
    );

    for (run, id, action, expect) in [
        ("cancel", "cancel-1", &b"cy"[..], "Cancelled"),
        ("step", "resume-1", &b"s"[..], "dispatched"),
    ] {
        call(
            &dir,
            &["start", run, super::PROMPT, "--paused", "--request", id],
        );
        let mut console = Terminal::open(&dir, run);
        console.read_through("[q] Detach");
        console.send(action);
        assert!(console.read_through("[q] Detach").contains(expect));
        console.detach();
        assert!(print(&dir, run).contains(expect));
    }
}

fn demo(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_coding-agent"));
    cmd.env_clear().env("HOME", home);
    cmd
}

/// A script reads the words of the page and behind them the bare reason, once.
/// The exit status says only whether the prompt has its answer.
#[cfg(feature = "native")]
#[test]
fn a_piped_prompt_says_in_words_why_it_ended() {
    use agents_runtime::native::{RouteInfo, listen, protocol, read_frame, write_frame};
    use protocol::{Bill, Content, Quote, Response};
    use rustix::net::sockopt::{Timeout, set_socket_timeout};
    use std::os::unix::fs::DirBuilderExt;
    use std::process::Stdio;
    type Reply = fn() -> Response;
    let home = root("piped");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&home)
        .unwrap();
    let socket = home.join("model.sock");
    // The prompt comes as an argument or as a line.
    let ask = |piped: bool| {
        let mut client = demo(&home);
        client.args(["--native", "--gateway"]).arg(&socket);
        if !piped {
            client.args(["-p", "Greet"]);
        }
        let client = client.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut client = client.stderr(Stdio::piped()).spawn().unwrap();
        // It can end before it reads the line.
        let _ = client.stdin.take().unwrap().write_all(b"Greet\n");
        // A client that hangs is killed, and then it has no exit status.
        let limit = Instant::now() + Duration::from_secs(30);
        while client.try_wait().unwrap().is_none() {
            if Instant::now() > limit {
                client.kill().unwrap();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let out = client.wait_with_output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    for piped in [false, true] {
        let (status, _, why) = ask(piped);
        let words = "Gateway offline · /model to retry (gateway-not-running)";
        assert_eq!((status, why.trim()), (Some(1), words));
    }
    let gateway = listen(&socket).unwrap();
    let wait = Some(Duration::from_millis(50));
    set_socket_timeout(&gateway.listener, Timeout::Recv, wait).unwrap();
    // Answer the next command, if one comes in this time.
    let serve = |ceiling: i64, reply: Reply| {
        let Ok((mut client, _)) = gateway.listener.accept() else {
            return;
        };
        let reply = match read_frame(&mut client) {
            Ok(protocol::Command::Routes {}) => Response::Routes(vec![RouteInfo {
                alias: "code".into(),
                codex: false,
                claude: false,
            }]),
            Ok(protocol::Command::Quote { alias }) => Response::Quote(Quote {
                alias,
                context: 65_536,
                output: 1_024,
                ceiling,
                revision: 1,
            }),
            Ok(protocol::Command::Tools {}) => Response::Tools(Vec::new()),
            Ok(_) => reply(),
            Err(_) => return,
        };
        // The end of the client tells what a lost reply does.
        let _ = write_frame(&mut client, &reply);
    };
    let refused: Reply = || Response::Refused("provider-http-404-no-host".into());
    let broken: Reply = || Response::Uncertain("interrupted-stream".into());
    let hello: Reply = || Response::Billed {
        bill: Bill {
            input: 20,
            output: 4,
            units: 30,
            thinking: None,
        },
        content: Content::Answer("Hello".into()),
        thoughts: None,
    };
    let cases = [
        // These words name the reason themselves.
        (
            5_000,
            refused,
            1,
            "on the route code: no host may take it. Check",
            "provider-http-404-no-host",
        ),
        (
            5_000,
            broken,
            1,
            "charge unknown, reservation retained",
            "(interrupted-stream)",
        ),
        (
            1 << 40,
            hello,
            1,
            "does not cover another model call",
            "(over-budget)",
        ),
        (5_000, hello, 0, "", ""),
    ];
    for (ceiling, reply, ends, words, reason) in cases {
        for piped in [false, true] {
            let (status, answer, why) = std::thread::scope(|scope| {
                let client = scope.spawn(|| ask(piped));
                while !client.is_finished() {
                    serve(ceiling, reply);
                }
                client.join().unwrap()
            });
            assert_eq!(status, Some(ends), "{why}");
            assert_eq!(answer.trim(), if ends == 0 { "Hello" } else { "" });
            let last = why.lines().last().unwrap_or_default();
            assert!(last.contains(words), "{why}");
            assert!(ends == 0 || last.matches(reason).count() == 1, "{why}");
        }
    }
}

#[test]
fn standalone_conversation_uses_real_receipts_and_reopens() {
    let home = root("chat");
    let store = home.join(".local/share/entaxis/agents-demo");
    let mut chat = Terminal::launch(demo(&home));
    let welcome = chat.read_through("[Ctrl+C] Quit");
    assert!(
        welcome.contains("Recorded coding demo") && welcome.contains(PROMPT),
        "{welcome:?}"
    );
    // In the composer these dashboard hotkeys must be plain text.
    chat.send(b"secret-demo-sdrcyq\r");
    chat.read_through("Unrecognized message");
    chat.read_through("only knows the retry task");
    chat.read_through("\x1b[?25h");
    chat.send(b"\t");
    let draft = chat.read_through("\x1b[?25h");
    assert_eq!(draft.matches(PROMPT).count(), 2);
    chat.send(b"\r");
    chat.read_through("Ready for review");
    let completed = chat.read_through("All three retry checks passed in memory.");
    assert!(completed.contains("Retry the first 503"), "{completed:?}");
    chat.send(b"Why 405\x7f4?\r");
    chat.read_through("original rule retried 404");
    chat.send(b"What about 429?\r");
    chat.read_through("429 preview. Base retries once. Patch stops.");
    chat.send(b"/try 503\r");
    chat.read_through("503 preview. Each rule retries once.");
    chat.send(b"/try 200\r");
    chat.read_through("200 preview. Each rule stops.");
    chat.send(b"/usage\r");
    chat.read_through("4 model turns and 3 tool replies");
    chat.send(b"/diff\r");
    chat.read_through("First 404");
    chat.send(b"/proof\r");
    chat.read_through("Verified p7");
    chat.send(b"/quit\r");
    chat.finish();

    let mut again = Terminal::launch(demo(&home));
    let previous = again.read_through("[Ctrl+C] Quit");
    assert!(previous.contains("Ready for review") && previous.contains(PROMPT));
    assert!(!previous.contains("secret-demo") && !previous.contains("Why 404?   Agent"));
    again.send(b"What changed?\r");
    again.read_through("Replaced");
    again.send(b"\x03");
    again.finish();

    let _host = Server::open(&store);
    let status = call(&store, &["inspect", "fix"]);
    assert!(status.contains("\"revision\":22") && !status.contains("secret-demo"));
    assert!(print(&store, "fix").contains("Ready for review"));
}

#[test]
fn chat_attaches_and_preserves_a_paused_revision() {
    let dir = root("chat-peer");
    let _host = Server::open(&dir);
    let mut chat = Terminal::open(&dir, "attached");
    chat.read_through("[q] Detach");
    chat.send(b"i");
    chat.read_through("[Ctrl+C] Quit");
    chat.send(b"\x1b[200~/run\n/quit\x1b[201~\r");
    chat.read_through("Ctrl+U clears");
    chat.send(b"\x15/step\r");
    chat.read_through("Paused");
    let paused = call(&dir, &["inspect", "attached"]);
    assert!(paused.contains("\"revision\":1"));
    chat.send(b"/checks\r");
    chat.read_through("Waiting for both check receipts");
    chat.send(b"/cancel\r");
    chat.read_through("[Esc] Keep run");
    chat.send(b"n");
    chat.read_through("[Ctrl+C] Quit");
    chat.send(b"\x1b");
    chat.read_through("[q] Detach");
    chat.detach();
    assert_eq!(call(&dir, &["inspect", "attached"]), paused);
}

fn connected_chat(dir: &Path, run: &str) -> Terminal {
    let mut cmd = client(dir, run);
    cmd.arg("--chat");
    let mut term = Terminal::launch(cmd);
    term.read_through("[Ctrl+C] Quit");
    term
}

#[test]
fn a_chat_draft_does_not_authorize_an_unseen_revision() {
    let dir = root("chat-race");
    let _host = Server::open(&dir);
    let mut a = connected_chat(&dir, "same");
    let mut b = connected_chat(&dir, "same");
    b.send(b"/run");
    b.read_through("/run\x1b[");
    a.send(b"/step\r");
    a.read_through("Paused");
    let paused = call(&dir, &["inspect", "same"]);
    b.send(b"\r");
    b.read_through("same   #1");
    assert_eq!(call(&dir, &["inspect", "same"]), paused);
    b.read_through("Run changed");
    b.send(b"/step\r");
    b.read_through("same   #3");
    b.send(b"\x03");
    b.finish();
    a.send(b"\x03");
    a.finish();
}

#[test]
fn a_resume_request_never_creates_work() {
    let dir = root("chat-resume");
    let _host = Server::open(&dir);
    let mut chat = connected_chat(&dir, "missing");
    chat.send(b"/resume\r");
    chat.read_through("/resume\x1b[");
    chat.read_through("[Ctrl+C] Quit");
    refusal(&dir, &["inspect", "missing"], "unknown run");
    chat.send(b"\x03");
    chat.finish();
}

#[test]
fn a_review_paste_cannot_trigger_the_default_action() {
    let dir = root("review-paste");
    let _host = Server::open(&dir);
    let mut term = Terminal::open(&dir, "paste");
    term.read_through("[q] Detach");
    term.send(b"\x1b[200~check this please\x1b[201~\r");
    term.read_through("Coding agent");
    term.send(b"\x03");
    term.finish();
    refusal(&dir, &["inspect", "paste"], "unknown run");
}

#[test]
fn a_modified_key_must_not_confirm_cancellation() {
    let dir = root("chat-modifiers");
    let _host = Server::open(&dir);
    let mut chat = connected_chat(&dir, "guard");
    chat.send(b"/step\r");
    chat.read_through("Paused");
    let paused = call(&dir, &["inspect", "guard"]);
    chat.send(b"/cancel\r");
    chat.read_through("[Esc] Keep run");
    chat.send(b"\x19\x1byn\x03");
    chat.finish();
    assert_eq!(call(&dir, &["inspect", "guard"]), paused);
}

#[test]
fn a_standalone_writer_only_advances_its_selected_run() {
    let home = root("isolated-demo");
    let store = home.join(".local/share/entaxis/agents-demo");
    let mut a = Terminal::launch(demo(&home));
    a.read_through("[Ctrl+C] Quit");
    a.send(b"/run\r\x03");
    a.finish();
    let snapshot = || {
        let mut host = agents_runtime::Host::open(&store.join("data")).unwrap();
        host.request(agents_runtime::Request {
            run: "fix".into(),
            command: agents_runtime::Command::Inspect {},
        })
        .unwrap()
    };
    let suspended = snapshot();
    assert!(suspended.contains("\"revision\":1"));
    let mut other = demo(&home);
    other.arg("another");
    let mut b = Terminal::launch(other);
    b.read_through("[Ctrl+C] Quit");
    b.send(b"/run\r");
    b.read_through("Ready for review");
    b.send(b"\x03");
    b.finish();
    assert_eq!(snapshot(), suspended);
}

/// Start a continuous run in the standalone terminal and return once it advances.
fn continuous(name: &str) -> Terminal {
    let mut term = Terminal::launch(demo(&root(name)));
    term.read_through("[Ctrl+C] Quit");
    term.send(b"/run\r");
    term.read_through("Running");
    term
}

#[test]
fn a_cancel_prompt_survives_automatic_progress() {
    let mut term = continuous("cancel-review");
    term.send(b"\x1b");
    term.read_through("[c] Cancel");
    term.send(b"c");
    term.read_through("[y] Cancel run");
    // Two more automatic steps are drawn before the person answers.
    for _ in 0..2 {
        term.read_through("ENTAXIS");
        term.read_through("[y] Cancel run");
    }
    term.send(b"y");
    term.read_through("Cancelled");
    term.send(b"\x03");
    term.finish();
}

#[test]
fn chat_can_cancel_a_run_that_advanced_during_typing() {
    let mut term = continuous("cancel-chat");
    term.send(b"/cancel");
    term.read_through("/cancel\x1b[");
    term.read_through("ENTAXIS");
    term.read_through("ENTAXIS");
    term.send(b"\r");
    term.read_through("[y] Cancel run");
    term.read_through("ENTAXIS");
    term.send(b"y");
    term.read_through("Cancelled");
    term.send(b"\x03");
    term.finish();
}
