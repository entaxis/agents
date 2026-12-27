//! Start a sibling `agents-gateway` automatically when the default local socket
//! is offline and a routes configuration is installed.
use std::{
    env,
    fs,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const START_TIMEOUT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Ensure a local gateway is listening at `socket` when the caller did not
/// point to an explicit socket via `--gateway` or `AGENTS_GATEWAY`.
///
/// Returns `true` if this call spawned a new `agents-gateway` and observed it
/// accepting connections. Errors are non-fatal: the client still opens and
/// shows its normal offline state.
pub(super) fn ensure_local(socket: &Path) -> bool {
    if env::var_os("AGENTS_GATEWAY").is_some() || env::var_os("AGENTS_NO_AUTO_GATEWAY").is_some() {
        return false;
    }
    if UnixStream::connect(socket).is_ok() {
        return false;
    }
    let Some(binary) = env::current_exe()
        .ok()
        .as_deref()
        .and_then(sibling_gateway)
    else {
        return false;
    };
    let Some(config) = find_routes_config(
        env::var_os("AGENTS_ROUTES").map(PathBuf::from).as_deref(),
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .as_deref(),
        env::var_os("XDG_DATA_HOME").map(PathBuf::from).as_deref(),
        env::var_os("HOME").map(PathBuf::from).as_deref(),
    ) else {
        return false;
    };
    let Ok(mut child) = Command::new(binary)
        .arg("--socket")
        .arg(socket)
        .arg("--config")
        .arg(config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if UnixStream::connect(socket).is_ok() {
            return true;
        }
        if matches!(child.try_wait(), Ok(Some(_))) {
            return false;
        }
        thread::sleep(POLL_INTERVAL);
    }
    UnixStream::connect(socket).is_ok()
}

fn sibling_gateway(exe: &Path) -> Option<PathBuf> {
    let direct = exe.parent().map(|dir| dir.join("agents-gateway"));
    if let Some(path) = direct
        && path.is_file()
    {
        return Some(path);
    }
    let real = fs::canonicalize(exe).ok()?;
    let candidate = real.parent()?.join("agents-gateway");
    candidate.is_file().then_some(candidate)
}

fn find_routes_config(
    explicit: Option<&Path>,
    xdg_config: Option<&Path>,
    xdg_data: Option<&Path>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let mut candidates = Vec::with_capacity(4);
    if let Some(path) = explicit {
        candidates.push(path.to_path_buf());
    }
    if let Some(dir) = xdg_config {
        candidates.push(dir.join("entaxis/agents/routes.json"));
    } else if let Some(dir) = home {
        candidates.push(dir.join(".config/entaxis/agents/routes.json"));
    }
    if let Some(dir) = xdg_data {
        candidates.push(dir.join("entaxis/agents/openrouter.json"));
    } else if let Some(dir) = home {
        candidates.push(dir.join(".local/share/entaxis/agents/openrouter.json"));
    }
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use tempfile::tempdir;

    #[test]
    fn routes_config_prefers_env_then_xdg_config_then_xdg_data() {
        let dir = tempdir().unwrap();
        let data = dir.path().join("data");
        let cfg = dir.path().join("cfg");
        let explicit = dir.path().join("custom.json");
        let data_file = data.join("entaxis/agents/openrouter.json");
        let cfg_file = cfg.join("entaxis/agents/routes.json");
        fs::create_dir_all(data_file.parent().unwrap()).unwrap();
        fs::create_dir_all(cfg_file.parent().unwrap()).unwrap();
        fs::write(&data_file, "{}").unwrap();

        assert_eq!(
            find_routes_config(None, Some(&cfg), Some(&data), None),
            Some(data_file.clone())
        );

        fs::write(&cfg_file, "{}").unwrap();
        assert_eq!(
            find_routes_config(None, Some(&cfg), Some(&data), None),
            Some(cfg_file.clone())
        );

        fs::write(&explicit, "{}").unwrap();
        assert_eq!(
            find_routes_config(Some(&explicit), Some(&cfg), Some(&data), None),
            Some(explicit)
        );
    }

    #[test]
    fn sibling_gateway_finds_binary_beside_executable() {
        let dir = tempdir().unwrap();
        let exe = dir.path().join("entaxis-window");
        let gw = dir.path().join("agents-gateway");
        fs::write(&exe, "").unwrap();
        assert_eq!(sibling_gateway(&exe), None);
        fs::write(&gw, "").unwrap();
        assert_eq!(sibling_gateway(&exe), Some(gw));
    }

    #[test]
    fn ensure_local_returns_false_when_socket_already_accepts() {
        let dir = tempdir().unwrap();
        let socket = dir.path().join("gateway.sock");
        let _listener = UnixListener::bind(&socket).unwrap();
        assert!(!ensure_local(&socket));
    }
}
