//! A local request is one bounded JSON document followed by write EOF.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::storage::private_directory;
use crate::{Error, Host, Request, Result};

const ENDPOINT: &str = "run.sock";
const MAX_REQUEST: u64 = 4096;
const MAX_REPLY: u64 = 131072;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rejection {
    error: String,
}

fn current_uid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

fn local(stream: &UnixStream) -> Result<()> {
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
        return Err(Error::Unavailable);
    }
    // SAFETY: getsockopt returned a complete ucred.
    if unsafe { peer.assume_init() }.uid != current_uid() {
        return Err(Error::Invalid);
    }
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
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
    let root = private_directory(root, false)?;
    let bytes = serde_json::to_vec(request).map_err(|_| Error::Invalid)?;
    if bytes.len() as u64 > MAX_REQUEST {
        return Err(Error::Invalid);
    }
    let (_directory, socket) = endpoint(&root)?;
    let mut stream = UnixStream::connect(socket)?;
    local(&stream)?;
    stream.write_all(&bytes)?;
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

fn receive(stream: &UnixStream) -> Result<Request> {
    let mut bytes = Vec::new();
    stream.take(MAX_REQUEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_REQUEST {
        return Err(Error::Invalid);
    }
    serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)
}

fn handle(host: &mut Host, mut stream: UnixStream) -> Result<()> {
    if local(&stream).is_err() {
        return Ok(());
    }
    let result = receive(&stream).and_then(|input| host.request(input));
    let reply = match &result {
        Ok(reply) => reply.clone(),
        Err(e) => serde_json::to_string(&Rejection {
            error: e.to_string(),
        })
        .map_err(|_| Error::Invalid)?,
    };
    // A disconnected reader cannot undo a commit. Its request ID retrieves the saved receipt.
    let _ = stream.write_all(reply.as_bytes());
    match result {
        Err(e @ (Error::Model | Error::Store(crate::storage::Error::Unknown))) => Err(e),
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
    let listener = UnixListener::bind(socket)?;
    writeln!(io::stdout().lock(), "ready")?;
    loop {
        listener.set_nonblocking(host.has_work())?;
        match listener.accept() {
            Ok((stream, _)) => handle(&mut host, stream)?,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
        host.drive()?;
    }
}
