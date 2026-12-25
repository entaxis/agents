//! A local request is one bounded JSON document followed by write EOF.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::directory::Browse;
use crate::storage::private_directory;
use crate::{Error, Host, Request, Result};

const ENDPOINT: &str = "run.sock";
const MAX_REQUEST: u64 = 4096;
const MAX_REPLY: u64 = 131072;
const LIMIT: Duration = Duration::from_secs(3);
// Clients read at the same time. A slow one occupies a reader, never the writer.
const READERS: usize = 8;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rejection {
    error: String,
}

fn current_uid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

/// The user of the other end. A peer in another process namespace has the process number 0.
pub(crate) fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let mut peer = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the live descriptor and output buffer are valid for the duration of this call.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            peer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != 0 || size as usize != size_of::<libc::ucred>() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    // SAFETY: getsockopt returned a complete ucred.
    Ok(unsafe { peer.assume_init() }.uid)
}

fn local(stream: &UnixStream) -> Result<()> {
    if peer_uid(stream).map_err(|_| Error::Unavailable)? != current_uid() {
        return Err(Error::Invalid);
    }
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(LIMIT))?;
    stream.set_write_timeout(Some(LIMIT))?;
    Ok(())
}

// Linux limits sockaddr_un.sun_path even for valid, private store directories.
// Keep the directory open until bind/connect completes and use the same socket inode.
fn endpoint(root: &Path) -> Result<(File, PathBuf)> {
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)?;
    let meta = dir.metadata()?;
    if meta.uid() != current_uid() || meta.mode() & 0o7777 != 0o700 {
        return Err(Error::Invalid);
    }
    let short = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd())).join(ENDPOINT);
    Ok((dir, short))
}

pub fn send(root: &Path, request: &Request) -> Result<String> {
    exchange(root, &request.command.encode(&request.run)?)
}

pub(crate) fn exchange(root: &Path, bytes: &[u8]) -> Result<String> {
    let root = private_directory(root, false)?;
    if bytes.len() as u64 > MAX_REQUEST {
        return Err(Error::Invalid);
    }
    let (_directory, socket) = endpoint(&root)?;
    let mut stream = UnixStream::connect(socket)?;
    local(&stream)?;
    stream.write_all(bytes)?;
    stream.shutdown(Shutdown::Write)?;
    let mut reply = String::new();
    stream.take(MAX_REPLY + 1).read_to_string(&mut reply)?;
    if reply.is_empty() || reply.len() as u64 > MAX_REPLY {
        return Err(Error::Unavailable);
    }
    if let Ok(rejection) = serde_json::from_str::<Rejection>(&reply) {
        return Err(Error::Refused(rejection.error));
    }
    Ok(reply)
}

enum ClientRequest {
    Run(Request),
    Directory(Browse),
}

/// The limit covers the whole request. A client cannot extend it one byte at a time.
fn receive(mut stream: &UnixStream) -> Result<ClientRequest> {
    let deadline = Instant::now() + LIMIT;
    let mut bytes = Vec::new();
    let mut chunk = [0; MAX_REQUEST as usize + 1];
    while bytes.len() as u64 <= MAX_REQUEST {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::Unavailable);
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    crate::object(&bytes)
        .map(ClientRequest::Run)
        .or_else(|_| crate::object(&bytes).map(ClientRequest::Directory))
}

struct Job {
    input: ClientRequest,
    reply: mpsc::Sender<String>,
    /// Disconnects once the reader has written the reply.
    written: mpsc::Receiver<()>,
}

fn rejection(e: &Error) -> String {
    let reply = Rejection {
        error: e.to_string(),
    };
    serde_json::to_string(&reply).expect("a record with one string encodes")
}

fn answer(mut stream: UnixStream, jobs: &mpsc::Sender<Result<Job>>) {
    if local(&stream).is_err() {
        return;
    }
    let (_writing, written) = mpsc::channel();
    let reply = match receive(&stream) {
        Ok(input) => {
            let (reply, answer) = mpsc::channel();
            let job = Job {
                input,
                reply,
                written,
            };
            if jobs.send(Ok(job)).is_err() {
                return;
            }
            let Ok(text) = answer.recv() else { return };
            text
        }
        Err(e) => rejection(&e),
    };
    // A disconnected reader cannot undo a commit. Its request ID retrieves the saved receipt.
    let _ = stream.write_all(reply.as_bytes());
}

fn read_clients(listener: &UnixListener, jobs: &mpsc::Sender<Result<Job>>) {
    loop {
        match listener.accept() {
            Ok((stream, _)) => answer(stream, jobs),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                let _ = jobs.send(Err(e.into()));
                return;
            }
        }
    }
}

fn handle(host: &mut Host, job: Job) -> Result<()> {
    let result = match job.input {
        ClientRequest::Run(request) => host.request(request),
        ClientRequest::Directory(query) => host.browse(query),
    };
    let reply = match &result {
        Ok(reply) => reply.clone(),
        Err(e) => rejection(e),
    };
    let _ = job.reply.send(reply);
    match result {
        Err(e @ (Error::Model | Error::Store(crate::storage::Error::Unknown))) => {
            // The process ends after this error, so let the client receive it first.
            let _ = job.written.recv_timeout(LIMIT);
            Err(e)
        }
        _ => Ok(()),
    }
}

pub fn serve(root: &Path) -> Result<()> {
    let root = private_directory(root, true)?;
    let mut host = Host::open(&root.join("data"))?;
    let (_directory, socket) = endpoint(&root)?;
    if let Ok(meta) = fs::symlink_metadata(&socket) {
        // Only the writer holding the store lock can retire its stale socket.
        if !meta.file_type().is_socket() || meta.uid() != current_uid() {
            return Err(Error::Invalid);
        }
        fs::remove_file(&socket)?;
    }
    let listener = Arc::new(UnixListener::bind(socket)?);
    let (jobs, inbox) = mpsc::channel();
    for _ in 0..READERS {
        let (listener, jobs) = (Arc::clone(&listener), jobs.clone());
        std::thread::Builder::new().spawn(move || read_clients(&listener, &jobs))?;
    }
    writeln!(io::stdout().lock(), "ready")?;
    loop {
        let next = if host.has_work() {
            inbox.try_recv().ok()
        } else {
            Some(inbox.recv().map_err(|_| Error::Unavailable)?)
        };
        if let Some(job) = next {
            handle(&mut host, job?)?;
        }
        host.drive()?;
    }
}
