use super::Service;
use std::{
    fs,
    io::Read,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

// Drive the full-screen client on a private pseudo-terminal. Each write
// follows an observed frame so fast input cannot race the previous reply.
// `frame` returns all that was drawn since the last one, up to its text.
pub fn drive(command: &mut Command, run: impl FnOnce(&mut fs::File, &dyn Fn(&str) -> String)) {
    use rustix::{
        pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
        termios::{Winsize, tcsetwinsize},
    };
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let path = ptsname(&master, Vec::new()).unwrap().into_string().unwrap();
    let slave = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    tcsetwinsize(
        &slave,
        Winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    let mut client = Service(
        command
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave)
            .spawn()
            .unwrap(),
    );
    let mut writer = fs::File::from(master);
    let mut reader = writer.try_clone().unwrap();
    let (send, recv) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = [0; 4096];
        while let Ok(n) = reader.read(&mut bytes) {
            if n == 0 || send.send(bytes[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let frame = |expected: &str| {
        let start = Instant::now();
        let mut output = Vec::new();
        // A running clock draws for ever, so silence alone is no end.
        while start.elapsed() < Duration::from_secs(20) {
            let part = recv
                .recv_timeout(Duration::from_secs(8))
                .unwrap_or_else(|_| panic!("missing terminal text {expected:?}"));
            output.extend(part);
            if output
                .windows(expected.len())
                .any(|p| p == expected.as_bytes())
            {
                return String::from_utf8_lossy(&output).into_owned();
            }
        }
        let page = String::from_utf8_lossy(&output);
        panic!("missing terminal text {expected:?} in {page:?}");
    };
    run(&mut writer, &frame);

    assert!(client.0.wait().unwrap().success());
}
