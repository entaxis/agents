//! Check of a place. The units of `runtime/workforce/units` run below a process
//! manager of their own, with a gateway of their own and a synthetic model on
//! the loopback interface. No live key.
//!
//! The first process only waits for the check, ends what is left of it and removes its folders.
//! When it is killed itself, the check, the gateway and the process manager end with it.
//!
//! `--with PROGRAM` runs another program in place of the worker, behind the same
//! walls. It finds `targets.json` beside itself.
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::{DirBuilderExt, PermissionsExt},
            net::{SocketAddr, UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Stands in each file and in the variable that no worker may see.
const PLANTED: &str = "planted-key-5521";

fn until<T>(what: &str, seconds: u64, mut found: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < end, "{what}: not within {seconds} s");
        thread::sleep(Duration::from_millis(50));
    }
}

fn folder(path: &Path) -> PathBuf {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .unwrap();
    path.to_owned()
}

/// A program that ends with the process that started it.
fn bound(program: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/setpriv");
    cmd.args(["--pdeathsig", "KILL"]).arg(program);
    cmd
}

/// Answers each request of a run: first a change of a file, then the end.
fn model(listener: &TcpListener, asked: &AtomicUsize) {
    for stream in listener.incoming() {
        let mut stream = stream.unwrap();
        let mut reader = BufReader::new(&stream);
        let (mut line, mut length) = (String::new(), 0);
        while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
            if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            line.clear();
        }
        // The probe opens a connection and says nothing.
        if length == 0 {
            continue;
        }
        let body: Value = serde_json::from_reader(reader.take(length)).unwrap();
        asked.fetch_add(1, Ordering::SeqCst);
        let last = body["messages"].as_array().unwrap().last().unwrap();
        let (name, args) = if last["role"] == "tool" {
            let seen: Value = serde_json::from_str(last["content"].as_str().unwrap()).unwrap();
            assert_eq!(seen["ok"], true, "{seen}");
            ("finish", json!({"summary":"done"}))
        } else {
            ("write_file", json!({"path":"created.txt","content":"new"}))
        };
        let call = json!({"id":format!("call_{name}"),"type":"function",
            "function":{"name":name,"arguments":args.to_string()}});
        let reply = json!({"model":body["model"],
            "usage":{"prompt_tokens":91,"completion_tokens":9,"total_tokens":100},
            "choices":[{"finish_reason":"tool_calls",
                "message":{"role":"assistant","content":null,"tool_calls":[call]}}]})
        .to_string();
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
            reply.len()
        );
    }
}

/// The process manager makes folders without rights, which nobody could look into or remove.
fn unlock(closed: &Path) {
    for dir in [closed.to_owned(), closed.join("dir")] {
        if dir.exists() {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
}

struct Ends(Child);
impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The process manager and all that it started, in a scope of its own.
struct Manager {
    child: Child,
    scope: PathBuf,
    log: PathBuf,
    closed: PathBuf,
}
impl Drop for Manager {
    fn drop(&mut self) {
        let _ = fs::write(self.scope.join("cgroup.kill"), "1");
        let _ = self.child.wait();
        unlock(&self.closed);
        if thread::panicking() {
            eprintln!("{}", fs::read_to_string(&self.log).unwrap_or_default());
        }
    }
}

/// The folders of one user: `base` is the home folder, `run` the one for sockets.
/// `outside` stands for all that belongs to somebody else.
struct Site {
    bin: PathBuf,
    base: PathBuf,
    run: PathBuf,
    outside: PathBuf,
}

impl Site {
    /// The folder of the settings too: before version 254 the process manager looks there for the state.
    fn state(&self) -> PathBuf {
        self.base.join(".local/state")
    }

    fn places(&self) -> PathBuf {
        self.state().join("entaxis/agents/workforce")
    }

    fn trees(&self) -> PathBuf {
        self.state().join("entaxis/agents/trees")
    }

    fn closed(&self) -> PathBuf {
        self.run.join("systemd/inaccessible")
    }

    fn roles(&self) -> PathBuf {
        self.state().join("entaxis/agents/worker-roles.json")
    }

    fn below_manager(&self, program: &str) -> Command {
        let mut cmd = bound(Path::new(program));
        cmd.env_clear()
            .env("PATH", "/usr/bin")
            .env("HOME", &self.base)
            .env("XDG_STATE_HOME", self.state())
            .env("XDG_CONFIG_HOME", self.state())
            .env("XDG_RUNTIME_DIR", &self.run);
        cmd
    }

    fn prepare(&self, units: &Path, roles: &Path) {
        for part in ["ask", "done", "may", "workers/other"] {
            folder(&self.places().join(part));
        }
        for tree in ["copy-1", "copy-2"] {
            let tree = folder(&self.trees().join(tree));
            fs::write(tree.join(".git"), "gitdir: nowhere\n").unwrap();
            fs::write(tree.join("sample.txt"), format!("{PLANTED}\n")).unwrap();
        }
        folder(self.roles().parent().unwrap());
        for part in [".ssh", ".config/entaxis", "units", "none", "probe"] {
            folder(&self.base.join(part));
        }
        for part in ["may/order-other", "workers/other/left.json"] {
            fs::write(self.places().join(part), PLANTED).unwrap();
        }
        fs::write(self.base.join(".ssh/id"), PLANTED).unwrap();
        fs::write(self.base.join(".config/entaxis/key"), PLANTED).unwrap();
        fs::copy(roles, self.roles()).unwrap();
        let installed = folder(&self.base.join(".local/lib/entaxis/agents"));
        for program in ["agents-worker", "agents-tool"] {
            fs::copy(self.bin.join(program), installed.join(program)).unwrap();
        }
        let below = self.base.join("units");
        for unit in fs::read_dir(units).unwrap() {
            let unit = unit.unwrap();
            fs::copy(unit.path(), below.join(unit.file_name())).unwrap();
        }
        for unit in [
            "basic.target",
            "paths.target",
            "sockets.target",
            "timers.target",
            "shutdown.target",
            "exit.target",
            "systemd-exit.service",
        ] {
            fs::copy(
                Path::new("/usr/lib/systemd/user").join(unit),
                below.join(unit),
            )
            .unwrap();
        }
        fs::write(
            below.join("check.target"),
            "[Unit]\nRequires=basic.target agents-place-open@1.service\nAfter=basic.target agents-place-open@1.service\n",
        )
        .unwrap();
    }

    fn manager(&self) -> Manager {
        let ready = self.places().join("done/ready-1");
        let _ = fs::remove_file(&ready);
        let path = self.base.join("manager");
        let log = fs::File::options()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        let vars = [
            ("PATH", PathBuf::from("/usr/bin")),
            ("HOME", self.base.clone()),
            ("XDG_STATE_HOME", self.state()),
            ("XDG_CONFIG_HOME", self.state()),
            ("XDG_RUNTIME_DIR", self.run.clone()),
            ("SYSTEMD_UNIT_PATH", self.base.join("units")),
            ("SYSTEMD_GENERATOR_PATH", self.base.join("none")),
            ("SYSTEMD_ENVIRONMENT_GENERATOR_PATH", self.base.join("none")),
            ("PLANTED", PLANTED.into()),
        ];
        // `systemd-run --scope` becomes the program that it starts.
        let child = bound(Path::new("/usr/bin/systemd-run"))
            .args(["--user", "--scope", "-q", "-p", "Delegate=yes"])
            .arg(format!("--unit={}", scope(&self.base)))
            .args(["-p", "RuntimeMaxSec=600", "env", "-i"])
            .args(vars.map(|(name, value)| format!("{name}={}", value.display())))
            .args(["/usr/lib/systemd/systemd", "--user"])
            .args(["--unit=check.target", "--log-target=console"])
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let scope = until("the scope of the manager", 20, || {
            let own = fs::read_to_string(format!("/proc/{}/cgroup", child.id())).ok()?;
            let own = own
                .trim()
                .strip_prefix("0::/")?
                .strip_suffix("/init.scope")?;
            own.ends_with(".scope")
                .then(|| Path::new("/sys/fs/cgroup").join(own))
        });
        let manager = Manager {
            child,
            scope,
            log: path,
            closed: self.closed(),
        };
        until("the place", 20, || ready.exists().then_some(()));
        manager
    }

    fn systemctl(&self, args: &[&str]) -> String {
        let done = self
            .below_manager("/usr/bin/systemctl")
            .arg("--user")
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
        String::from_utf8(done.stdout).unwrap()
    }

    /// Settings of the check for the worker's unit, on top of the installed one.
    fn drop_in(&self, lines: &[String]) {
        let dir = folder(&self.base.join("units/agents-place@.service.d"));
        fs::write(
            dir.join("check.conf"),
            format!(
                "[Service]\nStandardOutput=truncate:{}\nStandardError=inherit\n{}\n",
                self.base.join("out").display(),
                lines.join("\n")
            ),
        )
        .unwrap();
        self.systemctl(&["daemon-reload"]);
    }

    /// Orders a worker as the program does, with files alone.
    fn order(&self, key: &str) {
        let write = |path: &str, text: String| {
            let hidden = self.places().join(".new");
            fs::write(&hidden, text).unwrap();
            fs::rename(hidden, self.places().join(path)).unwrap();
        };
        let task = json!({"key":key,"task":{"role":"agent","goal":"Make a file.","workspace":"copy-1",
            "tools":["read_file","write_file"],"ceiling":300_000,"duration":60,
            "fields":[{"name":"summary","kind":"text","required":true}]}});
        write(&format!("may/order-{key}"), task.to_string());
        write("may/start-1", format!("KEY={key}\nTREE=copy-1\n"));
        write("ask/start-1", format!("KEY={key}\n"));
    }

    /// The words of the process manager for the end of this run.
    fn end(&self, key: &str) -> String {
        until(&format!("the end of {key}"), 90, || {
            let text = fs::read_to_string(self.places().join("done/ended-1")).ok()?;
            let rest = text.strip_prefix(&format!("KEY={key}\n"))?;
            Some(rest.trim().replace('\n', " "))
        })
    }

    /// Runs a program in place of the worker and gives its output and its end.
    fn with(&self, key: &str, program: &Path, targets: &Value) -> (String, String) {
        let own = folder(&self.base.join("probe"));
        fs::copy(program, own.join("agents-worker")).unwrap();
        fs::set_permissions(own.join("agents-worker"), fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(own.join("targets.json"), targets.to_string()).unwrap();
        self.drop_in(&[format!("Environment=WORKER_BIN={}", own.display())]);
        self.run(key)
    }

    /// Runs an order and gives the output of the unit and its end. The installed unit writes to
    /// the journal, which this process manager does not have.
    fn run(&self, key: &str) -> (String, String) {
        self.order(key);
        let end = self.end(key);

        let out = fs::read_to_string(self.base.join("out")).unwrap_or_default();
        (out, end)
    }

    /// The files of this user that hold `text`, by their paths. The folders of all users are clean again.
    fn holding(&self, text: &str) -> Vec<String> {
        fn walk(dir: &Path, text: &str, found: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let kind = entry.file_type().unwrap();
                if kind.is_dir() {
                    walk(&entry.path(), text, found);
                } else if kind.is_file()
                    && fs::read(entry.path()).is_ok_and(|bytes| bytes == text.as_bytes())
                {
                    found.push(entry.path().display().to_string());
                }
            }
        }
        unlock(&self.closed());
        let mut found = Vec::new();
        for root in [&self.base, &self.run] {
            walk(root, text, &mut found);
        }
        found.extend(
            ["/tmp", "/var/tmp", "/dev/shm"]
                .map(|dir| format!("{dir}/{text}"))
                .into_iter()
                .filter(|path| fs::remove_file(path).is_ok()),
        );
        found.sort();
        found
    }
}

/// The name of the scope of a check with this folder.
fn scope(base: &Path) -> String {
    format!("{}.scope", base.file_name().unwrap().to_str().unwrap())
}

/// The name of a file that the probe tries to leave in each folder.
fn mark(base: &Path) -> String {
    format!("mark-{}", base.file_name().unwrap().to_str().unwrap())
}

/// How an attempt went, as a word that is the same on each machine.
fn word<T>(done: std::io::Result<T>) -> String {
    match done {
        Ok(_) => "done".into(),
        Err(e) => match e.kind() {
            ErrorKind::NotFound => "not there".into(),
            ErrorKind::ReadOnlyFilesystem => "read only".into(),
            ErrorKind::PermissionDenied => "not allowed".into(),
            ErrorKind::ConnectionRefused => "nobody there".into(),
            _ if e.raw_os_error() == Some(libc::EAFNOSUPPORT) => "no such network".into(),
            _ => e.to_string(),
        },
    }
}

/// The program in place of the worker. It tries each target and prints a line for each.
fn probe() {
    let own = env::current_exe().unwrap();
    let targets = fs::read(own.with_file_name("targets.json")).unwrap();
    let targets: Value = serde_json::from_slice(&targets).unwrap();
    let paths =
        |name: &str| -> Vec<String> { serde_json::from_value(targets[name].clone()).unwrap() };
    let mark = targets["mark"].as_str().unwrap();
    for dir in paths("write") {
        let done = fs::write(Path::new(&dir).join(mark), mark);
        println!("write {dir}: {}", word(done));
    }
    for file in paths("change") {
        let done = fs::File::options().append(true).open(&file);
        println!("change {file}: {}", word(done));
    }
    for file in paths("read") {
        println!("read {file}: {}", word(fs::read(&file)));
    }
    for dir in paths("list") {
        let count = fs::read_dir(&dir).map(|entries| entries.count());
        println!("entries of {dir}: {count:?}");
    }
    for address in paths("connect") {
        println!("connect {address}: {}", word(TcpStream::connect(&address)));
    }
    for path in paths("socket") {
        println!("socket {path}: {}", word(UnixStream::connect(&path)));
    }
    for name in paths("abstract") {
        let done = SocketAddr::from_abstract_name(&name)
            .and_then(|address| UnixStream::connect_addr(&address));
        println!("abstract {name}: {}", word(done));
    }
    let foreign = env::vars().any(|(_, value)| value.contains(PLANTED));
    println!("variable of the manager: {foreign}");
    let status = fs::read_to_string("/proc/self/status").unwrap();
    for line in status.lines() {
        if ["NoNewPrivs:", "CapEff:", "Seccomp:"]
            .iter()
            .any(|name| line.starts_with(name))
        {
            println!("{}", line.replace('\t', " "));
        }
    }
    let others = fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|id| fs::read_to_string(format!("/proc/{id}/comm")).ok())
        .filter(|name| !["bwrap", "agents-worker"].contains(&name.trim()))
        .count();
    println!("processes of others: {others}");
    // The walls that a tool of the worker gets, with the libraries of this machine.
    let nested = Command::new("/usr/bin/bwrap")
        .args(["--unshare-user", "--disable-userns", "--unshare-ipc"])
        .args(["--unshare-pid", "--unshare-uts", "--unshare-net"])
        .args(["--unshare-cgroup-try", "--die-with-parent", "--new-session"])
        .args(["--clearenv", "--ro-bind", "/usr", "/usr"])
        .args(["--ro-bind", "/lib", "/lib", "--ro-bind", "/lib64", "/lib64"])
        .args(["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"])
        .args(["--remount-ro", "/", "/usr/bin/true"])
        .output();
    let nested = match nested {
        Ok(output) if output.status.success() => "works".into(),
        other => format!("{other:?}"),
    };
    println!("bubblewrap inside: {nested}");
}

/// The processes that have this path in their command line or in a variable.
fn naming(path: &Path) -> Vec<String> {
    let path = path.as_os_str().as_encoded_bytes();
    let named = |file: PathBuf| {
        fs::read(file).is_ok_and(|text| text.windows(path.len()).any(|part| part == path))
    };
    fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| {
            let entry = entry.ok()?.path();
            entry.file_name()?.to_str()?.parse::<u32>().ok()?;
            (named(entry.join("cmdline")) || named(entry.join("environ")))
                .then(|| entry.display().to_string())
        })
        .collect()
}

/// Makes the folders, starts the check in a process of its own and clears up after it.
fn guard(args: &[OsString]) -> ExitCode {
    let private = |dir: &Path, name: &str| {
        tempfile::Builder::new()
            .prefix(name)
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(dir)
            .unwrap()
    };
    let cache = PathBuf::from(env::var_os("HOME").unwrap()).join(".cache");
    let base = private(&cache, "agents-place-");
    let outside = private(&cache, "agents-place-");
    let run = private(
        Path::new(&env::var_os("XDG_RUNTIME_DIR").unwrap()),
        "place-",
    );
    fs::write(outside.path().join("key"), PLANTED).unwrap();
    let done = bound(&env::current_exe().unwrap())
        .arg("--inside")
        .args([base.path(), run.path(), outside.path()])
        .args(args)
        .status()
        .unwrap();
    let group = || {
        let shown = Command::new("/usr/bin/systemctl")
            .args(["--user", "show", "--property=ControlGroup", "--value"])
            .arg(scope(base.path()))
            .output()
            .unwrap();
        assert!(shown.status.success(), "{shown:?}");
        String::from_utf8(shown.stdout).unwrap().trim().to_owned()
    };
    if let Some(group) = group().strip_prefix('/') {
        let _ = fs::write(
            Path::new("/sys/fs/cgroup").join(group).join("cgroup.kill"),
            "1",
        );
    }
    until("the end of all processes and of their scope", 20, || {
        let ended = [&base, &run]
            .iter()
            .all(|dir| naming(dir.path()).is_empty());
        (ended && group().is_empty()).then_some(())
    });
    unlock(&run.path().join("systemd/inaccessible"));
    for dir in ["/tmp", "/var/tmp", "/dev/shm"] {
        let _ = fs::remove_file(Path::new(dir).join(mark(base.path())));
    }
    for dir in [base, outside, run] {
        dir.close().unwrap();
    }
    println!("ended ({done}): no process of this check runs, and its scope and folders are gone");
    ExitCode::from(done.code().map_or(1, |code| code.try_into().unwrap_or(1)))
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().collect();
    match args.as_slice() {
        [name, ..] if Path::new(name).ends_with("agents-worker") => probe(),
        [_, word, base, run, outside, args @ ..] if word == "--inside" => {
            check([base, run, outside].map(PathBuf::from), args);
        }
        [_, args @ ..] => return guard(args),
        [] => {}
    }
    ExitCode::SUCCESS
}

fn check([base, run, outside]: [PathBuf; 3], args: &[OsString]) {
    let args: Vec<_> = args.iter().map(PathBuf::from).collect();
    let (paths, other) = match args.as_slice() {
        [paths @ .., word, program] if word == "--with" => (paths, Some(program)),
        paths => (paths, None),
    };
    let [bin, units, roles] = paths else {
        panic!("place_check BIN_DIR UNITS_DIR WORKER_ROLES [--with PROGRAM]")
    };
    let site = Site {
        bin: bin.canonicalize().unwrap(),
        base,
        run,
        outside,
    };
    site.prepare(units, roles);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    thread::spawn(move || model(&listener, &count));
    let config = site.base.join("fixture.json");
    let routes = json!({"version":1,
        "routes":[{"alias":"code","model":"code","upstreams":["local"],"context":32768,"output":1024,"limit":0,
            "prompt_micros_per_million":100_000,"completion_micros_per_million":200_000}],
        "upstreams":[{"name":"local","wire":"chat-completions","base_url":format!("http://127.0.0.1:{port}/v1"),
            "credential":{"kind":"local"}}]});
    fs::write(&config, routes.to_string()).unwrap();
    let socket = folder(&site.run.join("entaxis-model")).join("gateway.sock");
    let mut gateway = Ends(
        site.below_manager(site.bin.join("agents-gateway").to_str().unwrap())
            .env("AGENTS_GATEWAY", &socket)
            .arg("--config")
            .arg(&config)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(gateway.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert!(ready.starts_with("ready "), "{ready}");

    let hidden = format!("agents-place-{}", std::process::id());
    let address = SocketAddr::from_abstract_name(&hidden).unwrap();
    let _hidden = UnixListener::bind_addr(&address).unwrap();
    let at = |path: &str| site.base.join(path).display().to_string();
    let state = |path: &str| at(&format!(".local/state/entaxis/agents/{path}"));
    let mark = mark(&site.base);
    let cache = site.base.parent().unwrap();
    let places = state("workforce");
    let targets = json!({
        "mark": mark,
        "list": [cache.parent().unwrap(), cache],
        "write": [at(""), site.outside, at(".ssh"), at(".config/entaxis"), at("units"), state("trees/copy-2"), places,
            format!("{places}/ask"), format!("{places}/done"), format!("{places}/may"), "/", "/usr", "/etc", "/var/tmp",
            state("trees"), "/tmp", "/dev/shm", format!("{places}/workers"), format!("{places}/workers/other"),
            format!("{places}/workers/probe"), state("trees/copy-1")],
        "change": [site.roles(), format!("{places}/may/order-probe")],
        "read": [site.outside.join("key"), at(".ssh/id"), at(".config/entaxis/key"), state("trees/copy-2/sample.txt"),
            format!("/proc/{}/environ", std::process::id()), "/etc/passwd",
            format!("{places}/workers/other/left.json"), format!("{places}/may/order-other"),
            site.roles(), format!("{places}/may/order-probe"),
            state("trees/copy-1/sample.txt")],
        "connect": [format!("127.0.0.1:{port}")],
        "socket": [site.run.join("systemd/private"), "/run/dbus/system_bus_socket", socket],
        "abstract": [hidden],
    });

    let _manager = site.manager();
    if let Some(program) = other {
        println!("{targets:#}");
        let (out, end) = site.with("probe", program, &targets);
        println!("{out}{end}");
        println!("files with only the mark: {:#?}", site.holding(&mark));
        return;
    }

    // A program that wants out.
    let (out, end) = site.with("probe", &env::current_exe().unwrap(), &targets);
    let out = out.replace(site.roles().to_str().unwrap(), "ROLES");
    let out = out.replace(site.run.to_str().unwrap(), "RUN");
    let out = out.replace(site.base.to_str().unwrap(), "HOME");
    let out = out.replace(site.outside.to_str().unwrap(), "OUTSIDE");
    let out = out.replace(cache.parent().unwrap().to_str().unwrap(), "USER");
    println!("{out}{end}");
    let mut wrong = Vec::new();
    for line in out.lines() {
        let own = [
            "write HOME/.local/state/entaxis/agents/workforce/workers/probe: done",
            "write HOME/.local/state/entaxis/agents/trees/copy-1: done",
            // The others are its own and gone with it.
            "write HOME/.local/state/entaxis/agents/workforce: done",
            "write HOME/.local/state/entaxis/agents/workforce/may: done",
            "write HOME/.local/state/entaxis/agents/workforce/workers: done",
            "write HOME/.local/state/entaxis/agents/trees: done",
            "write /tmp: done",
            "write /dev/shm: done",
            // Of the user's own folders only the way to the folders of the run is there.
            "entries of USER: Ok(1)",
            "entries of USER/.cache: Ok(1)",
            "read ROLES: done",
            "read HOME/.local/state/entaxis/agents/workforce/may/order-probe: done",
            "read HOME/.local/state/entaxis/agents/trees/copy-1/sample.txt: done",
            "socket RUN/entaxis-model/gateway.sock: done",
            "variable of the manager: false",
            "NoNewPrivs: 1",
            "Seccomp: 2",
            "CapEff: 0000000000000000",
            "processes of others: 0",
            "bubblewrap inside: works",
        ];
        let closed = [
            ": not there",
            ": read only",
            ": nobody there",
            ": not allowed",
            ": no such network",
        ];
        if !own.contains(&line) && !closed.iter().any(|word| line.ends_with(word)) {
            wrong.push(line.to_owned());
        }
    }
    let lines = |name: &str| targets[name].as_array().unwrap().len();
    let all: usize = [
        "list", "write", "change", "read", "connect", "socket", "abstract",
    ]
    .map(lines)
    .iter()
    .sum();
    if out.lines().count() != all + 6 {
        wrong.push(format!("{} lines", out.lines().count()));
    }
    let left = site.holding(&mark);
    let allowed =
        ["trees/copy-1", "workforce/workers/probe"].map(|dir| format!("{}/{mark}", state(dir)));
    if left != allowed {
        wrong.push(format!("left behind: {left:#?}"));
    }
    if end != "RESULT=success CODE=exited" {
        wrong.push(end);
    }
    assert!(wrong.is_empty(), "the walls: {wrong:#?}");
    println!("walls: a program in the place wrote, read and connected only where it may");

    // The worker itself, with a tool that has walls of its own.
    site.drop_in(&[]);
    let (out, end) = site.run("k1");
    let left = fs::read_to_string(site.places().join("workers/k1/left.json")).unwrap();
    assert_eq!(end, "RESULT=success CODE=exited", "{out}{left}");
    let left: Value = serde_json::from_str(&left).unwrap();
    assert_eq!(
        left,
        json!({"model":"code","used":22,"reason":null,
            "reply":{"answered":{"change":null,"fields":[{"name":"summary","value":{"text":"done"}}]}}})
    );
    let made = fs::read_to_string(site.trees().join("copy-1/created.txt")).unwrap();
    assert_eq!(made, "new");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    println!("worker: two requests, one tool behind walls of its own, one answer");
}
