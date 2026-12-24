//! One credential-free, bounded request per authenticated Unix connection.
use super::{Result, private_dir};
use rustix::{net::sockopt::socket_peercred, process::geteuid};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const MAX: usize = 2 * 1024 * 1024;

pub fn default_socket() -> Result<PathBuf> {
    if let Some(value) = env::var_os("AGENTS_GATEWAY") {
        return Ok(value.into());
    }
    let base = env::var_os("XDG_RUNTIME_DIR").ok_or("set AGENTS_GATEWAY or XDG_RUNTIME_DIR")?;
    Ok(PathBuf::from(base).join("entaxis-model/gateway.sock"))
}

pub fn peer(socket: &UnixStream) -> Result<()> {
    if socket_peercred(socket).map_err(|_| "peer-unavailable")?.uid != geteuid() {
        return Err("wrong-peer".into());
    }
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .map_err(|_| "gateway-timeout")?;
    socket
        .set_write_timeout(Some(Duration::from_secs(8)))
        .map_err(|_| "gateway-timeout")?;
    Ok(())
}

pub fn write_frame<T: Serialize>(s: &mut UnixStream, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| "invalid-gateway-frame")?;
    if bytes.len() > MAX {
        return Err("gateway-frame-too-large".into());
    }
    s.write_all(&(bytes.len() as u32).to_be_bytes())
        .and_then(|_| s.write_all(&bytes))
        .map_err(|_| "gateway-write".into())
}

pub fn read_frame<T: DeserializeOwned>(s: &mut UnixStream) -> Result<T> {
    let mut prefix = [0; 4];
    s.read_exact(&mut prefix).map_err(|_| "gateway-read")?;
    let n = u32::from_be_bytes(prefix) as usize;
    if n == 0 || n > MAX {
        return Err("bad-frame-length".into());
    }
    let mut bytes = vec![0; n];
    s.read_exact(&mut bytes).map_err(|_| "gateway-read")?;
    if bytes.first() != Some(&b'{') {
        return Err("bad-frame".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "bad-frame".into())
}

// A directory fd also keeps long workspace paths out of sockaddr_un.sun_path.
fn endpoint(path: &Path, create: bool) -> Result<(File, PathBuf)> {
    if !path.is_absolute() {
        return Err("absolute-gateway-path-required".into());
    }
    let root = private_dir(path.parent().ok_or("bad-gateway-path")?, create)?;
    let dir = File::open(root).map_err(|_| "bad-gateway-directory")?;
    let name = path.file_name().ok_or("bad-gateway-path")?;
    let short = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd())).join(name);
    Ok((dir, short))
}

pub fn connect(path: &Path) -> Result<UnixStream> {
    let (_dir, address) = endpoint(path, false)?;
    let meta = fs::symlink_metadata(&address).map_err(|_| "gateway-not-running")?;
    if !meta.file_type().is_socket() || meta.uid() != geteuid().as_raw() || meta.mode() & 0o077 != 0
    {
        return Err("unsafe-gateway-socket".into());
    }
    let stream = UnixStream::connect(address).map_err(|_| "gateway-not-running")?;
    peer(&stream)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(140)))
        .map_err(|_| "gateway-timeout")?;
    Ok(stream)
}

pub struct Socket {
    pub listener: UnixListener,
    _owner: File,
    _dir: File,
    address: PathBuf,
}

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.address);
    }
}

pub fn listen(path: &Path) -> Result<Socket> {
    let (dir, address) = endpoint(path, true)?;
    let owner = OpenOptions::new()
        .create(true)
        .append(true)
        .custom_flags(libc::O_NOFOLLOW)
        .mode(0o600)
        .open(address.with_extension("owner"))
        .map_err(|_| "gateway-lock")?;
    owner.try_lock().map_err(|_| "gateway-already-running")?;
    if let Ok(meta) = fs::symlink_metadata(&address) {
        if !meta.file_type().is_socket()
            || meta.uid() != geteuid().as_raw()
            || UnixStream::connect(&address).is_ok()
        {
            return Err("gateway-path-in-use".into());
        }
        fs::remove_file(&address).map_err(|_| "stale-gateway-socket")?;
    }
    let listener = UnixListener::bind(&address).map_err(|_| "gateway-bind")?;
    fs::set_permissions(&address, fs::Permissions::from_mode(0o600))
        .map_err(|_| "gateway-permissions")?;
    Ok(Socket {
        listener,
        _owner: owner,
        _dir: dir,
        address,
    })
}
