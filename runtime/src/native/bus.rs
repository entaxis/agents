//! Session bus and completion notification: safe peer sockets, message
//! limits and batch summaries. The rules are in `runtime/native/bus.spec`.
use super::{Result, live::*, protocol::client};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn query<T: serde::de::DeserializeOwned>(op: &str, values: &[(&str, Val)]) -> Result<T> {
    let mut answer = client(op, values)?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// Whether a peer name is safe as one socket file name: non-empty ASCII
/// letters, digits, '-' or '_'. Fails closed.
pub fn peer_name_safe(name: &str) -> bool {
    query("busPeerNameSafe", &[("name", text(name))]).unwrap_or(false)
}

/// Whether a bus message may pass from one peer to another. Fails closed.
pub fn message_allowed(from: &str, to: &str, body: &str) -> bool {
    query(
        "busMessageAllowed",
        &[("from", text(from)), ("to", text(to)), ("body", text(body))],
    )
    .unwrap_or(false)
}

/// The socket path of a peer in a runtime directory, or `None` when the
/// directory or peer name is not safe. Fails closed.
pub fn socket_path(runtime_dir: &str, peer: &str) -> Option<String> {
    query::<Option<String>>(
        "busSocketPath",
        &[("runtimeDir", text(runtime_dir)), ("peer", text(peer))],
    )
    .unwrap_or(None)
}

/// One line that summarizes a finished batch.
pub fn batch_summary(
    total: usize,
    done: usize,
    failed: usize,
    spent_text: &str,
    elapsed_secs: u64,
) -> String {
    let fallback = || {
        format!(
            "Batch complete: {done}/{total} done, {failed} failed, spend {spent_text}, elapsed {elapsed_secs}s"
        )
    };
    query::<String>(
        "busBatchSummary",
        &[
            ("total", V2_Int(total as i64)),
            ("done", V2_Int(done as i64)),
            ("failed", V2_Int(failed as i64)),
            ("spentText", text(spent_text)),
            ("elapsedSecs", V2_Int(elapsed_secs as i64)),
        ],
    )
    .unwrap_or_else(|_| fallback())
}

/// One JSON line written to a peer's bus socket.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BusEnvelope {
    pub from: String,
    pub message: String,
}

/// Write one JSON line of a bus message to a peer's Unix socket.
pub fn send_to_socket(socket: &Path, from: &str, message: &str) -> Result<()> {
    if !peer_name_safe(from) {
        return Err("bus-peer-unsafe".into());
    }
    if message.is_empty() || message.len() > 16384 {
        return Err("bus-message-invalid".into());
    }
    let mut stream =
        UnixStream::connect(socket).map_err(|_| "bus-socket-unreachable".to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "bus-write-timeout-failed".to_string())?;
    let line = serde_json::to_string(&BusEnvelope {
        from: from.to_owned(),
        message: message.to_owned(),
    })
    .map_err(|_| "bus-encode-failed".to_string())?;
    stream
        .write_all(format!("{line}\n").as_bytes())
        .map_err(|_| "bus-write-failed".to_string())?;
    stream.flush().map_err(|_| "bus-flush-failed".to_string())?;
    Ok(())
}

/// Send a bus message from one peer to another through its socket. A
/// governor message falls back to `pi-governor.sock` until its own socket
/// exists.
pub fn send_to_peer(runtime_dir: &Path, from: &str, to: &str, message: &str) -> Result<()> {
    if !message_allowed(from, to, message) {
        return Err("bus-message-not-allowed".into());
    }
    let dir = runtime_dir.to_str().ok_or("bus-runtime-dir-invalid")?;
    let socket = socket_path(dir, to).ok_or("bus-socket-path-invalid")?;
    let mut path = PathBuf::from(socket);
    if to == "governor" && !path.exists() {
        path = runtime_dir.join("pi-governor.sock");
    }
    send_to_socket(&path, from, message)
}

/// A bound peer bus socket that accepts messages one at a time. Dropping it
/// removes the socket file.
pub struct BusListener {
    listener: UnixListener,
    path: PathBuf,
}

impl Drop for BusListener {
    fn drop(&mut self) {
        // Ignore NotFound: the socket may already be gone.
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {}
        }
    }
}

/// Bind a peer's private bus socket (`mode 0o600`) in `runtime_dir`,
/// replacing any stale socket file. Fails closed when the path is not safe.
pub fn bind_peer(runtime_dir: &Path, peer: &str) -> std::result::Result<BusListener, String> {
    let dir = runtime_dir.to_str().ok_or("bus-runtime-dir-invalid")?;
    let socket = socket_path(dir, peer).ok_or("bus-socket-path-invalid")?;
    let path = PathBuf::from(socket);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("bus-socket-remove-failed".into()),
    }
    let listener = UnixListener::bind(&path).map_err(|_| "bus-bind-failed".to_string())?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .map_err(|_| "bus-socket-permissions-failed".to_string())?;
    Ok(BusListener { listener, path })
}

impl BusListener {
    /// Accept one connection, read one bounded JSON line (at most 32 KiB) and
    /// return the envelope. Fails closed on oversized or invalid lines and on
    /// an unsafe sender name.
    pub fn accept_one(
        &self,
        read_timeout: Option<Duration>,
    ) -> std::result::Result<BusEnvelope, String> {
        let (stream, _) = self
            .listener
            .accept()
            .map_err(|_| "bus-accept-failed".to_string())?;
        stream
            .set_read_timeout(read_timeout)
            .map_err(|_| "bus-read-timeout-failed".to_string())?;
        let mut reader = BufReader::new(stream.take(32_769));
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|_| "bus-read-failed".to_string())?;
        if line.len() > 32_768 {
            return Err("bus-line-too-long".into());
        }
        let envelope: BusEnvelope =
            serde_json::from_str(&line).map_err(|_| "bus-envelope-invalid".to_string())?;
        if !peer_name_safe(&envelope.from) {
            return Err("bus-peer-unsafe".into());
        }
        Ok(envelope)
    }
}

/// The runtime directory of the session, from `XDG_RUNTIME_DIR`.
pub fn default_runtime_dir() -> Result<PathBuf> {
    let value =
        std::env::var("XDG_RUNTIME_DIR").map_err(|_| "bus-runtime-dir-missing".to_string())?;
    if value.is_empty() {
        return Err("bus-runtime-dir-missing".into());
    }
    Ok(PathBuf::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;
    use std::thread;

    fn accept_one(listener: UnixListener) -> thread::JoinHandle<BusEnvelope> {
        thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let mut line = String::new();
            let mut reader = BufReader::new(stream);
            reader.read_line(&mut line).expect("read");
            serde_json::from_str(&line).expect("envelope")
        })
    }

    #[test]
    fn peer_names_messages_and_paths_fail_closed() {
        assert!(peer_name_safe("alpha"));
        assert!(peer_name_safe("alpha-2_ok"));
        assert!(!peer_name_safe(""));
        assert!(!peer_name_safe("../escape"));
        assert!(!peer_name_safe("a/b"));
        assert!(!peer_name_safe("a b"));
        assert!(!peer_name_safe("a\\b"));
        assert!(!peer_name_safe("a.b"));

        assert!(message_allowed("alpha", "beta", "hello"));
        assert!(!message_allowed("alpha", "beta", ""));
        assert!(!message_allowed("alpha", "a/b", "hello"));
        assert!(!message_allowed("../x", "beta", "hello"));

        assert_eq!(
            socket_path("/run/user/1", "alpha").as_deref(),
            Some("/run/user/1/entaxis-bus-alpha.sock")
        );
        assert_eq!(socket_path("", "alpha"), None);
        assert_eq!(socket_path("/run/user/1", "../x"), None);
        assert_eq!(socket_path("/run/user/1", "a b"), None);
        assert_eq!(socket_path("/run/user/1", ""), None);
    }

    #[test]
    fn batch_summary_formats_counts_and_spend() {
        assert_eq!(
            batch_summary(3, 2, 1, "USD 0.012000", 42),
            "Batch complete: 2/3 done, 1 failed, spend USD 0.012000, elapsed 42s"
        );
        assert_eq!(
            batch_summary(0, 0, 0, "USD 0.000000", 0),
            "Batch complete: 0/0 done, 0 failed, spend USD 0.000000, elapsed 0s"
        );
    }

    #[test]
    fn send_to_socket_delivers_one_json_line() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("entaxis-bus-alpha.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let received = accept_one(listener);
        send_to_socket(&socket, "alpha", "hello bus").unwrap();
        let envelope = received.join().unwrap();
        assert_eq!(
            envelope,
            BusEnvelope {
                from: "alpha".into(),
                message: "hello bus".into(),
            }
        );
    }

    #[test]
    fn send_to_peer_resolves_the_bus_socket() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("entaxis-bus-beta.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let received = accept_one(listener);
        send_to_peer(dir.path(), "alpha", "beta", "ping").unwrap();
        let envelope = received.join().unwrap();
        assert_eq!(
            envelope,
            BusEnvelope {
                from: "alpha".into(),
                message: "ping".into(),
            }
        );
        assert_eq!(
            send_to_peer(dir.path(), "alpha", "../bad", "ping").unwrap_err(),
            "bus-message-not-allowed"
        );
        assert_eq!(
            send_to_socket(&socket, "a/b", "ping").unwrap_err(),
            "bus-peer-unsafe"
        );
        assert_eq!(
            send_to_socket(&socket, "alpha", "").unwrap_err(),
            "bus-message-invalid"
        );
    }

    #[test]
    fn peer_send_falls_back_governor() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("pi-governor.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let received = accept_one(listener);
        send_to_peer(dir.path(), "alpha", "governor", "done").unwrap();
        let envelope = received.join().unwrap();
        assert_eq!(
            envelope,
            BusEnvelope {
                from: "alpha".into(),
                message: "done".into(),
            }
        );
    }

    #[test]
    fn peer_bind_send_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let listener = bind_peer(dir.path(), "beta").unwrap();
        let socket = dir.path().join("entaxis-bus-beta.sock");
        let mode = std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let sender = {
            let runtime_dir = dir.path().to_path_buf();
            thread::spawn(move || send_to_peer(&runtime_dir, "alpha", "beta", "ping"))
        };
        let envelope = listener.accept_one(Some(Duration::from_secs(2))).unwrap();
        sender.join().unwrap().unwrap();
        assert_eq!(
            envelope,
            BusEnvelope {
                from: "alpha".into(),
                message: "ping".into(),
            }
        );

        drop(listener);
        assert!(!socket.exists());
    }

    #[test]
    fn accept_one_rejects_oversized_line() {
        let dir = tempfile::tempdir().unwrap();
        let listener = bind_peer(dir.path(), "beta").unwrap();
        let socket = dir.path().join("entaxis-bus-beta.sock");
        let writer = thread::spawn(move || {
            let mut stream = UnixStream::connect(&socket).unwrap();
            let big = "x".repeat(40_000);
            let _ = stream.write_all(big.as_bytes());
            let _ = stream.write_all(b"\n");
            let _ = stream.flush();
        });
        let error = listener
            .accept_one(Some(Duration::from_secs(2)))
            .unwrap_err();
        assert_eq!(error, "bus-line-too-long");
        writer.join().unwrap();
    }
}
