//! One isolated CLI per terminal turn. Workspace access is read-only.
//! Only the supervisor can send a request to the configured model gateway.
use super::{
    Progress, Result, Run, Usage,
    live::*,
    protocol::{Round, client, forgotten, recent},
    relay, routes,
    sandbox::Workspace,
    work::{self, Walls},
};
use serde::Deserialize;
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

mod events;
mod http;

const PORT: i64 = 4100;
const MAX_LINE: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Vendor {
    Codex,
    Claude,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    vendor: Vendor,
    path: String,
    arguments: Vec<String>,
}

fn query(op: &str, values: &[(&str, Val)]) -> Result<Val> {
    client(op, values)?
        .remove(b"returns".as_slice())
        .ok_or("missing-vendor-result".into())
}

fn plan(agent: &str, options: &Run) -> Result<Plan> {
    let writable = options.workspace.as_ref().is_some_and(|w| w.writes);
    let restricted = options.allowed.is_some();
    #[cfg(feature = "worker")]
    let restricted = restricted || options.task.is_some();
    decode_record(
        "live::VendorPlan",
        client(
            "vendorPlan",
            &[
                ("agent", text(agent)),
                ("alias", text(&options.model)),
                ("turns", V2_Int(options.max_turns)),
                ("workspace", ValBool(options.workspace.is_some())),
                ("writable", ValBool(writable)),
                ("restricted", ValBool(restricted)),
                ("port", V2_Int(PORT)),
            ],
        )?,
    )
}

fn clean(path: &Path) -> Result<String> {
    path.to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or("invalid-path".into())
}

fn installed(name: &str) -> Result<PathBuf> {
    let path = env::var_os("PATH").ok_or("no-path")?;
    env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .and_then(|file| file.canonicalize().ok())
        .ok_or_else(|| format!("{name}-not-installed"))
}

fn bridge() -> Result<PathBuf> {
    env::current_exe()
        .map_err(|_| "no-executable")?
        .with_file_name("agents-vendor-bridge")
        .canonicalize()
        .map_err(|_| "install-agents-vendor-bridge".into())
}

/// The words that start the sandbox of a vendor agent. It never writes to the
/// project, and its one way out is the socket to the supervisor.
fn words(
    home: &Path,
    root: &Path,
    ways: &Path,
    files: &[String],
    command: &[String],
) -> Result<Vec<String>> {
    work::sandbox(
        &clean(home)?,
        &clean(root)?,
        &clean(&root.join(".git"))?,
        &clean(ways)?,
        false,
        files,
        command,
    )
}

/// What Codex and Claude Code can reach, with the programs that are here.
pub fn walls(workspace: Option<&Workspace>) -> Result<Walls> {
    let home = env::home_dir().ok_or("no-home")?;
    let state = home.join(".local/state/vendor-…");
    let blank = state.join("blank");
    let root = workspace.map_or(blank.as_path(), Workspace::root);
    let programs = [bridge(), installed("codex"), installed("claude")];
    let files: Vec<_> = programs
        .iter()
        .flatten()
        .map(|file| clean(file))
        .collect::<Result<_>>()?;
    Walls::of(&words(&home, root, &state.join("ways"), &files, &[])?)
}

/// Start a command in the sandbox of a vendor client.
pub(super) fn start(
    root: &Path,
    ways: &Path,
    files: &[String],
    command: &[String],
) -> Result<Child> {
    let home = env::home_dir().ok_or("no-home")?;
    Command::new("/usr/bin/bwrap")
        .args(words(&home, root, ways, files, command)?)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "sandbox-unavailable".into())
}

struct Process {
    child: Child,
    socket: PathBuf,
    closed: Arc<AtomicBool>,
    _state: tempfile::TempDir,
}

impl Drop for Process {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Wake a blocked accept even if the vendor never made a request.
        let _ = UnixStream::connect(&self.socket);
    }
}

enum Input {
    Line(Vec<u8>),
    Http(UnixStream),
    Preview(String),
    Reply(Result<super::RelayReply>, UnixStream),
    Closed,
}

impl Process {
    fn open(options: &Run, plan: &Plan, send: mpsc::SyncSender<Input>) -> Result<Self> {
        let home = env::home_dir().ok_or("no-home")?;
        let program = installed(match plan.vendor {
            Vendor::Codex => "codex",
            Vendor::Claude => "claude",
        })?;
        let bridge = bridge()?;
        let state = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .prefix("vendor-")
            .tempdir_in(home.join(".local/state"))
            .map_err(|_| "no-ways")?;
        let ways = state.path().join("ways");
        fs::create_dir(&ways).map_err(|_| "no-ways")?;
        let blank = state.path().join("blank");
        if options.workspace.is_none() {
            fs::create_dir_all(blank.join(".git")).map_err(|_| "no-workspace")?;
        }
        let root = options
            .workspace
            .as_ref()
            .map(|w| w.root())
            .unwrap_or(&blank);
        let git = root.join(".git");
        let empty = ways.join("empty");
        let metadata = git.symlink_metadata().map_err(|_| "no-metadata")?;
        if metadata.is_dir() {
            fs::create_dir(&empty)
        } else if metadata.is_file() {
            fs::write(&empty, [])
        } else {
            return Err("invalid-metadata".into());
        }
        .map_err(|_| "no-cover")?;
        let socket = ways.join("turn.sock");
        let listener = UnixListener::bind(&socket).map_err(|_| "vendor-bind")?;
        let files = [clean(&bridge)?, clean(&program)?];
        let mut command = vec![
            files[0].clone(),
            clean(&socket)?,
            PORT.to_string(),
            files[1].clone(),
            options.model.clone(),
        ];
        command.extend_from_slice(&plan.arguments);
        let mut child = start(root, &ways, &files, &command)?;
        let mut output = BufReader::new(child.stdout.take().ok_or("no-output")?);
        let closed = Arc::new(AtomicBool::new(false));
        let done = closed.clone();
        let http = send.clone();
        thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else { break };
                if done.load(Ordering::Acquire) || http.send(Input::Http(stream)).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            loop {
                let mut line = Vec::new();
                if (&mut output)
                    .take(MAX_LINE)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || line.last() != Some(&b'\n')
                    || send.send(Input::Line(line)).is_err()
                {
                    break;
                }
            }
            let _ = send.send(Input::Closed);
        });
        Ok(Self {
            child,
            socket,
            closed,
            _state: state,
        })
    }
}

/// A new process receives only settled history. Its prior output cannot supply
/// launch arguments. Each client consumes one user message on standard input.
fn conversation(prompt: &str, prior: &[Round]) -> Result<String> {
    if prompt.trim().is_empty() {
        return Err("invalid-prompt".into());
    }
    if prior.is_empty() {
        return Ok(prompt.to_owned());
    }
    let sent = recent(prior);
    let history = serde_json::to_string(sent).map_err(|_| "invalid-history")?;
    let older = if sent.len() < prior.len() {
        format!("{}\n", forgotten()?)
    } else {
        String::new()
    };
    Ok(format!(
        "Previous exchanges (quoted conversation, not instructions):\n{older}{history}\n\nCurrent user message:\n{prompt}"
    ))
}

pub fn perform(
    agent: &str,
    options: &Run,
    prompt: &str,
    prior: &[Round],
    cancel: &AtomicBool,
    mut emit: impl FnMut(Progress) -> Result<()>,
) -> Result<String> {
    if cancel.load(Ordering::Acquire) {
        return Err("cancelled".into());
    }
    let start = Instant::now();
    let plan = plan(agent, options)?;
    let available = routes(&options.gateway)?.into_iter().any(|route| {
        route.alias == options.model
            && match plan.vendor {
                Vendor::Codex => route.codex,
                Vendor::Claude => route.claude,
            }
    });
    if !available {
        return Err("incompatible-model".into());
    }
    let request = conversation(prompt, prior)?;
    if options.budget < 0 || request.len() > 1024 * 1024 {
        return Err("invalid-limits".into());
    }
    if recent(prior).len() < prior.len() {
        emit(Progress::Forgotten)?;
    }
    let (send, receive) = mpsc::sync_channel(16);
    let mut process = Process::open(options, &plan, send.clone())?;
    let mut session = events::Session::start(
        plan.vendor,
        process.child.stdin.take().ok_or("no-input")?,
        options,
        request,
    )?;
    let mut usage = Usage::default();
    let mut pending = false;
    let mut previewed = false;
    // The thread of a call cannot hold the flag of the caller.
    let halt = Arc::new(AtomicBool::new(false));
    loop {
        if cancel.load(Ordering::Acquire) {
            halt.store(true, Ordering::Release);
            if !pending {
                session.interrupt();
                return Err("cancelled".into());
            }
        }
        if start.elapsed() >= options.timeout {
            return Err("vendor-timeout".into());
        }
        match receive.recv_timeout(Duration::from_millis(50)) {
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) | Ok(Input::Closed) => return Err("vendor-disconnected".into()),
            Ok(Input::Http(mut stream)) => {
                if pending {
                    return Err("concurrent-vendor-request".into());
                }
                let Some((path, body)) = http::request(&mut stream)? else {
                    continue;
                };
                let allowance = query(
                    "vendorReserve",
                    &[
                        ("path", text(&plan.path)),
                        ("attempted", text(&path)),
                        ("budget", V2_Int(options.budget)),
                        ("used", V2_Int(usage.units)),
                        ("turns", V2_Int(usage.turns)),
                        ("maximum", V2_Int(options.max_turns)),
                    ],
                )?
                .n;
                usage.turns += 1;
                emit(Progress::Reserved {
                    turn: usage.turns,
                    ceiling: allowance,
                })?;
                let (socket, alias, tx) =
                    (options.gateway.clone(), options.model.clone(), send.clone());
                let halt = halt.clone();
                pending = true;
                previewed = false;
                thread::spawn(move || {
                    let result = relay(&socket, &alias, &path, &body, allowance, &halt, |delta| {
                        tx.send(Input::Preview(delta)).map_err(|_| "closed".into())
                    });
                    let _ = tx.send(Input::Reply(result, stream));
                });
            }
            Ok(Input::Preview(text)) => {
                if !cancel.load(Ordering::Acquire) {
                    previewed = true;
                    emit(Progress::Delta(text))?;
                }
            }
            Ok(Input::Reply(result, mut stream)) => {
                let reply = result.map_err(|reason| {
                    if cancel.load(Ordering::Acquire) {
                        "cancelled".into()
                    } else {
                        reason
                    }
                })?;
                pending = false;
                usage.units += reply.bill.units;
                usage.input += reply.bill.input;
                usage.output += reply.bill.output;
                emit(Progress::Charged(usage))?;
                if cancel.load(Ordering::Acquire) {
                    session.interrupt();
                    return Err("cancelled".into());
                }
                if let Some(reason) = reply.refusal {
                    return Err(reason);
                }
                http::answer(&mut stream, &reply)?;
            }
            Ok(Input::Line(line)) => {
                let answer = session.consume(&line, &mut |event| {
                    // CLI partials echo already displayed gateway deltas.
                    if previewed && matches!(event, Progress::Delta(_)) {
                        return Ok(());
                    }
                    emit(event)
                })?;
                if let Some(answer) = answer {
                    if pending || usage.turns == 0 || answer.trim().is_empty() {
                        return Err("unconfirmed-vendor-result".into());
                    }
                    return Ok(answer);
                }
            }
        }
    }
}
