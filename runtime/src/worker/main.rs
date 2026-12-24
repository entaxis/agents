//! WORK_FORCE for the native loop. The caller owns the task, role,
//! initialized directory and continuation. Only finish can supply fields.
mod activity;
mod order;

use activity::Activity;
use agents_runtime::native::{
    Progress, Result, Run, connect, default_socket, private_dir,
    protocol::{Command as Request, Response},
    read_frame,
    sandbox::Workspace,
    work::{self, Fields, Role, Task},
    write_frame,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::atomic::AtomicBool,
    time::Duration,
};

/// The model calls one task may make.
const TURNS: i64 = 64;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    task: Task,
    role: Role,
    socket: PathBuf,
    then: Vec<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Meter {
    cents: Option<i64>,
    turns: i64,
    denied: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
enum Outcome {
    Completed {
        fields: Fields,
        #[serde(flatten)]
        meter: Meter,
    },
    Failed {
        reason: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        memory: Option<String>,
        #[serde(flatten)]
        meter: Meter,
    },
    Running {
        #[serde(flatten)]
        meter: Meter,
    },
    Unknown,
}

impl Outcome {
    fn reason(&self) -> &str {
        match self {
            Self::Failed { reason, .. } => reason,
            _ => "completed",
        }
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let file = File::open(path).map_err(|_| "missing-input")?;
    let meta = file.metadata().map_err(|_| "invalid-input")?;
    if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
        return Err("invalid-input".into());
    }
    serde_json::from_reader(file.take(2 * 1024 * 1024)).map_err(|_| "invalid-input".into())
}

fn save(path: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    let dir = path.parent().ok_or("state-path")?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| "state-create")?;
    serde_json::to_writer(&mut file, value).map_err(|_| "state-write")?;
    file.flush()
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "state-sync")?;
    if replace {
        file.persist(path)
    } else {
        file.persist_noclobber(path)
    }
    .map_err(|_| "state-publish")?;
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|_| "state-sync".into())
}

fn print(value: &impl Serialize) -> Result<()> {
    println!(
        "{}",
        serde_json::to_string(value).map_err(|_| "output-error")?
    );
    Ok(())
}

struct Place {
    directory: PathBuf,
    unit: String,
}
impl Place {
    fn new(root: &Path, key: &str) -> Result<Self> {
        if !work::accepts_key(key)? {
            return Err("bad-key".into());
        }
        let scope = format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()));
        Ok(Self {
            directory: root.join(key),
            unit: format!("agents-worker-{}-{key}.service", &scope[..16]),
        })
    }

    fn known(root: &Path, key: &str) -> Result<Self> {
        let place = Self::new(root, key)?;
        if !place.directory.try_exists().map_err(|_| "state-read")? {
            return Err("unknown-worker".into());
        }
        private_dir(&place.directory, false)?;
        Ok(place)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.directory.join(format!("{name}.json"))
    }

    fn record(&self) -> PathBuf {
        self.directory.join("activity.jsonl")
    }

    fn active(&self) -> Result<bool> {
        let reply = Command::new("/usr/bin/systemctl")
            .args([
                "--user",
                "show",
                "--property=ActiveState",
                "--value",
                &self.unit,
            ])
            .output()
            .map_err(|_| "unit-state-unavailable")?;
        match reply.stdout.trim_ascii() {
            b"active" | b"activating" | b"deactivating" | b"reloading" => Ok(true),
            b"inactive" | b"failed" => Ok(false),
            _ => Err("unit-state-unavailable".into()),
        }
    }

    fn meter(&self) -> Result<Meter> {
        if self.file("spent").try_exists().map_err(|_| "state-read")? {
            read(&self.file("spent"))
        } else {
            Ok(Meter {
                cents: Some(0),
                turns: 0,
                denied: 0,
            })
        }
    }

    fn outcome(&self) -> Result<Outcome> {
        if self.file("result").exists() {
            return read(&self.file("result"));
        }
        let active = self.active()?;
        if self.file("result").exists() {
            return read(&self.file("result"));
        }
        if active {
            Ok(Outcome::Running {
                meter: self.meter()?,
            })
        } else {
            Ok(Outcome::Unknown)
        }
    }

    fn stop(&self) -> Result<()> {
        if self.active()? {
            let status = Command::new("/usr/bin/systemctl")
                .args(["--user", "stop", &self.unit])
                .status()
                .map_err(|_| "stop-unconfirmed")?;
            if !status.success() || self.active()? {
                return Err("stop-unconfirmed".into());
            }
        }
        Ok(())
    }

    fn load(&self) -> Result<Binding> {
        let binding: Binding = read(&self.file("binding"))?;
        if self.directory.file_name() != Some(std::ffi::OsStr::new(&binding.task.key)) {
            return Err("wrong-task".into());
        }
        binding.task.admit(&binding.role)?;
        Ok(binding)
    }
}

fn roles() -> Result<BTreeMap<String, Role>> {
    let file = PathBuf::from(env::var_os("WORKER_ROLES").ok_or("no-roles")?);
    if !file.is_absolute() {
        return Err("no-roles".into());
    }
    let mut roles: BTreeMap<String, Role> = read(&file)?;
    if let Ok(model) = env::var("AGENTS_MODEL") {
        for role in roles.values_mut() {
            role.model.clone_from(&model);
        }
    }
    Ok(roles)
}

fn quote(socket: &Path, alias: &str) -> Result<i64> {
    let mut connection = connect(socket).map_err(|_| "no-gateway")?;
    write_frame(
        &mut connection,
        &Request::Quote {
            alias: alias.into(),
        },
    )?;
    match read_frame::<Response>(&mut connection)? {
        Response::Quote(q) if q.alias == alias => Ok(q.ceiling),
        Response::Refused(r) => Err(r),
        _ => Err("no-gateway".into()),
    }
}

fn probe() -> Result<()> {
    let profiles = roles()?;
    work::profile(&profiles)?;
    let socket = default_socket()?;
    let alias = env::var("AGENTS_MODEL").map_err(|_| "no-model")?;
    quote(&socket, &alias)?;
    println!("ready");
    Ok(())
}

fn start(root: &Path, file: &Path, wait: bool) -> Result<()> {
    let mut task: Task = read(file)?;
    let place = Place::new(root, &task.key)?;
    if place.directory.try_exists().map_err(|_| "state-read")? {
        return Err("already-started".into());
    }
    let role = roles()?.remove(&task.role).ok_or("unknown-role")?;
    task.admit(&role)?;
    role.workspace_tools()?;
    let workspace = Workspace::open(&task.directory, role.writes)?;
    task.directory = workspace.root().to_owned();
    let socket = default_socket()?;
    if root.starts_with(&task.directory) || socket.starts_with(&task.directory) {
        return Err("private-path-inside-workspace".into());
    }
    task.budget(quote(&socket, &role.model)?)?;
    let then =
        shlex::split(&env::var("WORKER_THEN").unwrap_or_default()).ok_or("bad-continuation")?;
    let exe = env::current_exe()
        .map_err(|_| "no-executable")?
        .into_os_string()
        .into_string()
        .map_err(|_| "bad-path")?;
    let mut environment = BTreeMap::new();
    for name in ["HOME", "PATH", "XDG_RUNTIME_DIR"] {
        if let Ok(value) = env::var(name) {
            environment.insert(name.to_owned(), value);
        }
    }
    environment.insert(
        "WORKER_STATE".into(),
        root.to_str().ok_or("bad-path")?.into(),
    );
    let words = task.unit(&role, &place.unit, &environment, &exe, wait)?;
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&place.directory)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "already-started"
            } else {
                "state-create"
            }
        })?;
    let binding = Binding {
        task,
        role,
        socket,
        then,
    };
    let saved = save(&place.file("binding"), &binding, false);
    if saved.is_ok() {
        let status = Command::new("/usr/bin/systemd-run")
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status();
        if status.is_ok_and(|s| s.success())
            || place.file("result").exists()
            || place.active()?
            || place.file("attempt").exists()
        {
            if wait {
                print(&place.outcome()?)?;
            }
            return Ok(());
        }
    }
    // A definite failure to start leaves the key free. Never dispose of
    // an admitted attempt or remove anything we did not create.
    if place.file("binding").exists() {
        fs::remove_file(place.file("binding")).map_err(|_| "state-cleanup")?;
    }
    fs::remove_dir(&place.directory).map_err(|_| "state-cleanup")?;
    saved?;
    Err("unavailable".into())
}

/// What a run has cost so far. `units` is none while a request is open.
struct Spent {
    turns: i64,
    units: Option<i64>,
}

/// The model loop of one task. `note` hears of the cost before a request can
/// cost anything and after its charge is known.
fn perform(
    task: &Task,
    role: &Role,
    socket: PathBuf,
    budget: i64,
    activity: &mut Activity,
    mut note: impl FnMut(Spent) -> Result<()>,
) -> Result<Fields> {
    let run = Run {
        gateway: socket,
        model: role.model.clone(),
        instructions: work::instructions()?,
        workspace: Some(Workspace::open(&task.directory, role.writes)?),
        allowed: Some(role.workspace_tools()?),
        task: Some(task.clone()),
        reviewer: task.reviewer()?,
        delegates: false,
        max_turns: TURNS,
        budget,
        timeout: Duration::from_secs(task.deadline.try_into().map_err(|_| "over-deadline")?),
    };
    let (mut turns, mut fields) = (0, None);
    run.perform_stream(&task.goal, &[], &AtomicBool::new(false), |event| {
        let noted = activity.note(&event);
        match event {
            Progress::Reserved { turn, .. } => {
                turns = turn;
                note(Spent { turns, units: None })?;
            }
            Progress::Charged(usage) => note(Spent {
                turns,
                units: Some(usage.units),
            })?,
            Progress::Completed(answer) => fields = Some(answer),
            _ => {}
        }
        noted
    })?;
    fields.ok_or("missing-finish".into())
}

/// The name that an outcome has for the reason of the model loop.
fn ended(reason: String) -> String {
    if reason == "expired" {
        "deadline".into()
    } else {
        reason
    }
}

fn supervise(place: &Place) -> Result<()> {
    let Binding {
        task, role, socket, ..
    } = place.load()?;
    save(&place.file("attempt"), &task.key, false)?;
    let mut activity = Activity::create(&place.record(), &role.model, TURNS, &task)?;
    let mut meter = place.meter()?;
    let result = task.budget(0).and_then(|budget| {
        perform(&task, &role, socket, budget, &mut activity, |spent| {
            meter.turns = spent.turns;
            meter.cents = spent.units.map(work::cents).transpose()?;
            save(&place.file("spent"), &meter, true)
        })
    });
    let end = match result {
        Ok(fields) => Outcome::Completed { fields, meter },
        Err(reason) => {
            if reason == "tool-denied" {
                meter.denied += 1;
            }
            Outcome::Failed {
                reason: ended(reason),
                memory: None,
                meter,
            }
        }
    };
    let left = activity.leave();
    save(&place.file("end"), &end, false)?;
    left
}

fn finalize(place: &Place) -> Result<()> {
    let Binding { role, then, .. } = place.load()?;
    let service = env::var("SERVICE_RESULT").map_err(|_| "no-service-result")?;
    let end: Option<Outcome> = if place.file("end").exists() {
        Some(read(&place.file("end"))?)
    } else {
        None
    };
    let result = match (end, service.as_str()) {
        (Some(answer @ Outcome::Completed { .. }), _) => answer,
        (_, "oom-kill") => Outcome::Failed {
            reason: "out-of-memory".into(),
            memory: Some(role.memory),
            meter: place.meter()?,
        },
        (Some(failure), _) => failure,
        (None, status) => Outcome::Failed {
            reason: match status {
                "timeout" => "deadline",
                "success" | "signal" => "stopped",
                _ => "worker-failed",
            }
            .into(),
            memory: None,
            meter: place.meter()?,
        },
    };
    // Who reads the outcome finds the end of the record too.
    let noted = activity::finish(&place.record(), result.reason());
    save(&place.file("result"), &result, false)?;
    // The continuation comes only from work's launch environment.
    // Hand its argv directly to a new unit, never to the model.
    if !then.is_empty() {
        let status = Command::new("/usr/bin/systemd-run")
            .args(["--user", "--quiet", "--collect", "--expand-environment=no"])
            .arg(format!(
                "--setenv=PATH={}",
                env::var("PATH").map_err(|_| "no-path")?
            ))
            .arg("--")
            .args(then)
            .status()
            .map_err(|_| "continuation-unavailable")?;
        if !status.success() {
            return Err("continuation-failed".into());
        }
    }
    noted
}

fn execute(args: &[String]) -> Result<()> {
    if args == ["probe"] {
        return probe();
    }
    if args == ["place"] {
        return order::run();
    }
    let state = PathBuf::from(env::var_os("WORKER_STATE").ok_or("no-state-directory")?);
    let root = private_dir(&state, true)?;
    match args {
        [cmd] if cmd == "running" => {
            let mut keys = Vec::new();
            for entry in fs::read_dir(&root).map_err(|_| "state-read")? {
                let entry = entry.map_err(|_| "state-read")?;
                let Ok(key) = entry.file_name().into_string() else {
                    continue;
                };
                if !work::accepts_key(&key)?
                    || !entry.file_type().map_err(|_| "state-read")?.is_dir()
                {
                    continue;
                }
                let place = Place::known(&root, &key)?;
                if !place.file("result").exists() && place.active()? {
                    keys.push(key);
                }
            }
            keys.sort();
            print(&keys)
        }
        [cmd, file] if cmd == "start" || cmd == "run" => {
            start(&root, Path::new(file), cmd == "run")
        }
        [cmd, key] => {
            let place = Place::known(&root, key)?;
            match cmd.as_str() {
                "outcome" => print(&place.outcome()?),
                "activity" => std::io::stdout()
                    .write_all(&activity::read(&place.record())?)
                    .map_err(|_| "output-error".into()),
                "stop" => place.stop(),
                "supervise" if env::var_os("INVOCATION_ID").is_some() => supervise(&place),
                "finalize" if env::var_os("INVOCATION_ID").is_some() => finalize(&place),
                _ => Err("unknown-command".into()),
            }
        }
        _ => Err("start, run, running, stop, outcome or activity".into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args == ["--help"] {
        println!(
            "agents-worker probe | start|run <task.json> | running | stop|outcome|activity <key> | place\nSet WORKER_STATE, WORKER_ROLES and AGENTS_GATEWAY. AGENTS_MODEL overrides the role's alias.\nplace runs the order of KEY in the workspace TREE. Set WORKER_PLACES, WORKER_TREES, WORKER_ROLES and AGENTS_GATEWAY."
        );
        return ExitCode::SUCCESS;
    }
    match execute(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            let uncertain = matches!(
                reason.as_str(),
                "unit-state-unavailable"
                    | "state-read"
                    | "state-sync"
                    | "stop-unconfirmed"
                    | "state-cleanup"
            ) || args
                .first()
                .is_some_and(|s| s == "stop" && reason != "unknown-worker" && reason != "bad-key");
            println!("{reason}");
            if uncertain {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
