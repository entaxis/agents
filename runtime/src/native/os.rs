//! Domain-agnostic Linux process, confinement and file primitives.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{BufRead, Read, Write},
    os::{
        fd::AsFd,
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

/// A `/usr/bin/setpriv --pdeathsig KILL --` command with a cleared
/// environment, the given variables, and a process group of its own.
pub fn setpriv_command(program: &str, args: &[String], env: &[(OsString, OsString)]) -> Command {
    let mut command = Command::new("/usr/bin/setpriv");
    command
        .args(["--pdeathsig", "KILL", "--"])
        .arg(program)
        .args(args)
        .env_clear()
        .envs(env.iter().cloned())
        .process_group(0);
    command
}

/// Mark every descriptor above stderr close-on-exec, so a child inherits only
/// its own three handles.
pub fn close_extra_fds() {
    close_fds::set_fds_cloexec_threadsafe(3, &[]);
}

/// Send a signal to the process group of `child`, when it has a pid.
pub fn signal_group(child: &Child, signal: Signal) {
    if let Some(pgid) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pgid, signal);
    }
}

/// Kill the whole process group of `child`, then reap it.
pub fn terminate_group(child: &mut Child) {
    signal_group(child, Signal::KILL);
    let _ = child.kill();
    let _ = child.wait();
}

/// Wait for `child` to end, or cancel it when `cancel` becomes true: send
/// TERM to its process group, wait up to one second, then KILL and reap. The
/// bool says whether it was cancelled.
pub fn wait_cancellable(
    child: &mut Child,
    cancel: &AtomicBool,
) -> (bool, std::io::Result<ExitStatus>) {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (false, Ok(status)),
            Ok(None) => {}
            Err(err) => return (false, Err(err)),
        }
        if cancel.load(Ordering::Acquire) {
            signal_group(child, Signal::TERM);
            let deadline = Instant::now() + Duration::from_secs(1);
            while Instant::now() < deadline {
                if let Ok(Some(status)) = child.try_wait() {
                    return (true, Ok(status));
                }
                thread::sleep(Duration::from_millis(25));
            }
            signal_group(child, Signal::KILL);
            let _ = child.kill();
            return (true, child.wait());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Wait until `fd` is readable (or hung up or failed) for at most `timeout`.
/// `Ok(true)` means a read should not block; `Ok(false)` means it timed out.
pub fn wait_readable<F: AsFd>(fd: &F, timeout: Duration) -> std::result::Result<bool, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let timespec =
            Timespec::try_from(remaining).map_err(|_| "timeout too large".to_owned())?;
        let mut fds = [PollFd::new(fd, PollFlags::IN)];
        match poll(&mut fds, Some(&timespec)) {
            Ok(0) => return Ok(false),
            Ok(_) => {
                if fds[0].revents().contains(PollFlags::NVAL) {
                    return Err("poll reported an invalid descriptor".into());
                }
                return Ok(true);
            }
            Err(Errno::INTR) => continue,
            Err(error) => return Err(format!("poll failed: {error}")),
        }
    }
}

/// Read one line of at most `max_bytes` bytes, without its line ending.
/// `Ok(None)` is the end of the stream.
pub fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::result::Result<Option<String>, String> {
    let mut bytes = Vec::new();
    let read = reader
        .by_ref()
        .take(max_bytes as u64 + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(|error| format!("read failed: {error}"))?;
    if read == 0 {
        return Ok(None);
    }
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    if bytes.len() > max_bytes {
        return Err("line exceeded limit".into());
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "line was not utf-8".into())
}

/// Keep only the end of a pipe, draining the rest so the child never waits.
pub fn drain_tail(mut pipe: impl Read, keep: usize) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                kept.extend_from_slice(&chunk[..read]);
                if kept.len() > 2 * keep {
                    kept.drain(..kept.len() - keep);
                }
            }
        }
    }
    if kept.len() > keep {
        kept.drain(..kept.len() - keep);
    }
    kept
}

/// Write `bytes` to `path` through a private temp file that is fsynced and
/// renamed into place. A new parent folder is created `0700`, the file `0600`.
pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> std::result::Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let existed = parent.exists();
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        if !existed {
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .map_err(|error| error.to_string())?;
        }
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(
        ".tmp.{}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = PathBuf::from(temp);
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        fs::rename(&temp, path)
    })();
    result.map_err(|error| {
        let _ = fs::remove_file(&temp);
        error.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, os::unix::fs::MetadataExt, process::Stdio};

    #[test]
    fn wait_readable_times_out_on_silent_pipe() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 2"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        assert_eq!(
            wait_readable(child.stdout.as_ref().unwrap(), Duration::from_millis(50)),
            Ok(false)
        );
        assert!(started.elapsed() < Duration::from_millis(200));
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn read_bounded_line_reads_and_reports_eof() {
        let mut empty = Cursor::new(Vec::new());
        assert_eq!(read_bounded_line(&mut empty, 16), Ok(None));
        let mut reader = Cursor::new(b"hello\r\nworld\n".to_vec());
        assert_eq!(read_bounded_line(&mut reader, 16), Ok(Some("hello".into())));
        assert_eq!(read_bounded_line(&mut reader, 16), Ok(Some("world".into())));
        assert_eq!(read_bounded_line(&mut reader, 16), Ok(None));
    }

    #[test]
    fn read_bounded_line_rejects_oversized_lines() {
        let mut fits = Cursor::new(b"abcde\n".to_vec());
        assert_eq!(read_bounded_line(&mut fits, 5), Ok(Some("abcde".into())));
        let mut long = Cursor::new(b"abcdef\n".to_vec());
        assert_eq!(
            read_bounded_line(&mut long, 5),
            Err("line exceeded limit".into())
        );
    }

    #[test]
    fn drain_tail_keeps_the_last_bytes() {
        let mut longer = Cursor::new(b"hello world".to_vec());
        assert_eq!(drain_tail(&mut longer, 5), b"world");
        let mut shorter = Cursor::new(b"abc".to_vec());
        assert_eq!(drain_tail(&mut shorter, 8), b"abc");
        let mut exact = Cursor::new(b"abc".to_vec());
        assert_eq!(drain_tail(&mut exact, 3), b"abc");
    }

    #[test]
    fn write_private_atomic_creates_private_files_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/traces/t.json");
        write_private_atomic(&path, b"first").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let parent = path.parent().unwrap();
        assert_eq!(fs::metadata(parent).unwrap().mode() & 0o777, 0o700);
        write_private_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let entries: Vec<_> = fs::read_dir(parent).unwrap().collect();
        assert_eq!(entries.len(), 1, "a temp file was left behind");
    }
}
