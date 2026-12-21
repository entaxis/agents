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
        let mut cmd = client(dir, run);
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
    // All values are invented. The test host starts with no inherited environment.
    let values = [
        "MODEL_TEST_CANARY_7",
        "TOOL_TEST_CANARY_9",
        "synthetic/model/reference",
        "synthetic/tool/reference",
    ];
    let run = |marked: bool| {
        let dir = root(if marked { "marked" } else { "clean" });
        let open = || {
            let mut command = cli(&dir);
            command.env_clear();
            if marked {
                for (i, value) in values.iter().enumerate() {
                    command.env(format!("TEST_ONLY_{i}"), value);
                }
            }
            Server::spawn(command)
        };
        let host = open();
        for value in values {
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
        let host = open();
        assert_eq!(sent, call(&dir, &["inspect", "fix"]));
        assert_eq!(screen, print(&dir, "fix"));
        let events = call(&dir, &["watch", "fix"]);
        drop(host);
        let mut store = agents_runtime::storage::Store::open(&dir.join("data")).unwrap();
        let checkpoint = store.load("fix").unwrap().unwrap().text;
        let surfaces = [start, step, sent, screen, events, checkpoint];
        for value in values {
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
