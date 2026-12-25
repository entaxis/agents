//! Check of a place. The units of `runtime/workforce/units` run below a process
//! manager of their own, with a gateway of their own and a synthetic model on
//! the loopback interface. No live key.
//!
//! The first process only waits for the check, ends what is left of it and removes its folders.
//! When it is killed itself, the check, the gateway and the process manager end with it.
//! `--own` shows that a check refuses the folders of the user himself.
//!
//! `--with PROGRAM` runs another program in place of the worker, behind the same
//! walls. It finds `targets.json` beside itself.
//!
//! `--installed HOST BINDINGS PROGRAM` follows "Install a place" of `runtime/workforce.md` with the
//! served program, in and out. `--work` with the same three ends one part after the other while
//! the model is asked.
use serde_json::{Value, json};
use std::{
    cell::OnceCell,
    env,
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
            net::{SocketAddr, UnixListener, UnixStream},
            process::CommandExt,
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

#[path = "place_check/installed.rs"]
mod installed;
#[path = "place_check/own.rs"]
mod own;
#[path = "place_check/work.rs"]
mod work;

/// Stands in each file and in the variable that no worker may see.
const PLANTED: &str = "planted-key-5521";

/// What `.git` of a workspace holds.
const GIT: &str = "gitdir: nowhere\n";

/// The end of a unit whose step before the worker failed. The code is the one of the worker, so
/// it is empty.
const BEFORE: &str = "RESULT=exit-code CODE=";

/// What a part of the check says when all of it is right, or what is wrong.
fn verdict(right: String, part: &str, wrong: &[impl std::fmt::Debug]) -> Result<(), String> {
    if wrong.is_empty() {
        println!("{right}");
        return Ok(());
    }
    Err(format!("{part}: {wrong:#?}"))
}

/// The parts of a case that are wrong, each with the name of the case.
fn parts(case: &str, parts: &[(&str, bool)]) -> Vec<String> {
    let wrong = parts.iter().filter(|(_, right)| !right);
    wrong.map(|(part, _)| format!("{case}: {part}")).collect()
}

/// Whether a run ended with the wanted words. At the limit of memory the kernel kills the program
/// inside. `bwrap` passes that on as its own exit, or the process manager kills `bwrap` first.
fn ended_as(end: &str, wanted: &str) -> bool {
    end == wanted || wanted == "RESULT=oom-kill CODE=killed" && end == "RESULT=oom-kill CODE=exited"
}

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

/// Answers each request of a run: first a change of a file, then the end. `longest-run`,
/// `killed`, `stopped` and each `wait-` wait in vain. The answer for `deadline` comes after the
/// deadline, and those for `program-killed` are as late.
/// `used-up` never comes to an end by itself, and each of its calls has a large bill.
/// `review` has no tool, so its first answer is the end.
fn model(listener: &TcpListener, asked: &AtomicUsize, places: &Path) {
    let mut open = Vec::new();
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
        let number = asked.fetch_add(1, Ordering::SeqCst);
        let last = body["messages"].as_array().unwrap().last().unwrap();
        let permit = fs::read_to_string(places.join("done/start-1")).unwrap_or_default();
        let key = permit.lines().next().and_then(|l| l.strip_prefix("KEY="));
        if matches!(key, Some("longest-run" | "killed" | "stopped"))
            || key.is_some_and(|key| key.starts_with("wait-"))
        {
            // The gateway has room for eight calls and keeps the one of an ended run open.
            open.clear();
            open.push(stream);
            continue;
        }
        if matches!(key, Some("deadline" | "program-killed")) {
            thread::sleep(Duration::from_secs(4));
        }
        let status = match key {
            Some("busy") => "429 Too Many Requests",
            Some("broken") => "500 Internal Server Error",
            _ => "200 OK",
        };
        let long = key == Some("used-up");
        let read = if long { 10_000 } else { 91 };
        let (name, args) = if key == Some("review") {
            let tools = body["tools"].as_array().unwrap().iter();
            let names: Vec<_> = tools.map(|tool| &tool["function"]["name"]).collect();
            assert_eq!(names, ["finish"]);
            ("finish", json!({"passed":true,"note":"Nothing to change."}))
        } else if last["role"] == "tool" && !long {
            let seen: Value = serde_json::from_str(last["content"].as_str().unwrap()).unwrap();
            assert_eq!(seen["ok"], true, "{seen}");
            ("finish", json!({"summary":"done"}))
        } else {
            ("write_file", json!({"path":"created.txt","content":"new"}))
        };
        let call = json!({"id":format!("call_{number}"),"type":"function",
            "function":{"name":name,"arguments":args.to_string()}});
        let reply = json!({"model":body["model"],
            "usage":{"prompt_tokens":read,"completion_tokens":9,"total_tokens":read + 9},
            "choices":[{"finish_reason":"tool_calls",
                "message":{"role":"assistant","content":null,"tool_calls":[call]}}]})
        .to_string();
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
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
    /// The folder of the settings.
    config: PathBuf,
    /// The control group of the worker's unit, since it was first seen.
    group: OnceCell<PathBuf>,
}

impl Site {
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
        self.config.join("entaxis/agents/worker-roles.json")
    }

    /// All variables that the process manager and the programs of the check get.
    fn variables(&self) -> [(&'static str, PathBuf); 5] {
        [
            ("PATH", PathBuf::from("/usr/bin")),
            ("HOME", self.base.clone()),
            ("XDG_STATE_HOME", self.state()),
            ("XDG_CONFIG_HOME", self.config.clone()),
            ("XDG_RUNTIME_DIR", self.run.clone()),
        ]
    }

    fn below_manager(&self, program: &str) -> Command {
        let mut cmd = bound(Path::new(program));
        cmd.env_clear().envs(self.variables());
        cmd
    }

    fn prepare(&self, units: &Path, roles: &Path) {
        for part in ["ask", "done", "may", "workers/other"] {
            folder(&self.places().join(part));
        }
        for tree in ["copy-1", "copy-2"] {
            let tree = folder(&self.trees().join(tree));
            fs::write(tree.join(".git"), GIT).unwrap();
            fs::write(tree.join("sample.txt"), format!("{PLANTED}\n")).unwrap();
        }
        folder(self.roles().parent().unwrap());
        self.targets("agents-place-open@1.service");
        for part in [".ssh", ".config/entaxis", "probe"] {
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
    }

    /// The units of a login: those of the system, and `first`.
    fn targets(&self, first: &str) {
        folder(&self.base.join("none"));
        let below = folder(&self.base.join("units"));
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
            below.join("default.target"),
            format!("[Unit]\nRequires=basic.target {first}\nAfter=basic.target {first}\n"),
        )
        .unwrap();
    }

    fn manager(&self) -> Manager {
        let ready = self.places().join("done/ready-1");
        let _ = fs::remove_file(&ready);
        let manager = self.process_manager();
        until("the place", 20, || ready.exists().then_some(()));
        manager
    }

    fn process_manager(&self) -> Manager {
        let path = self.base.join("manager");
        let log = fs::File::options()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        // Without a path of its own it would start what is installed for each user.
        let units = [&self.config.join("systemd/user"), &self.base.join("units")];
        let units = units.map(|dir| dir.display().to_string()).join(":");
        let vars = [
            ("SYSTEMD_UNIT_PATH", units.into()),
            ("SYSTEMD_GENERATOR_PATH", self.base.join("none")),
            ("SYSTEMD_ENVIRONMENT_GENERATOR_PATH", self.base.join("none")),
            ("PLANTED", PLANTED.into()),
        ];
        // `systemd-run --scope` becomes the program that it starts.
        let child = bound(Path::new("/usr/bin/systemd-run"))
            .args(["--user", "--scope", "-q", "-p", "Delegate=yes"])
            .arg(format!("--unit={}", scope(&self.base)))
            .args(["-p", "RuntimeMaxSec=600", "env", "-i"])
            .args(
                self.variables()
                    .iter()
                    .chain(&vars)
                    .map(|(name, value)| format!("{name}={}", value.display())),
            )
            .args(["/usr/lib/systemd/systemd", "--user"])
            .args(["--unit=default.target", "--log-target=console"])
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
        until("the login", 20, || {
            let mut asked = self.below_manager("/usr/bin/systemctl");
            let asked = asked.args(["--user", "is-active", "default.target"]);
            asked.output().unwrap().status.success().then_some(())
        });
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
        // This check starts nearly as many workers in a minute as a place may.
        self.systemctl(&["reset-failed"]);
    }

    /// Orders a worker as the program does, with files alone. `other` is what differs from the usual
    /// order. With null the order itself is not there.
    fn order(&self, key: &str, other: &Value) {
        let write = |path: &str, text: String| {
            let hidden = self.places().join(".new");
            fs::write(&hidden, text).unwrap();
            fs::rename(hidden, self.places().join(path)).unwrap();
        };
        // The tool makes this file and takes no other's place.
        let _ = fs::remove_file(self.trees().join("copy-1/created.txt"));
        let mut task = json!({"role":"agent","goal":"Make a file.","workspace":"copy-1",
            "tools":["read_file","write_file"],"ceiling":300_000,"duration":60,
            "fields":[{"name":"summary","kind":"text","required":true}]});
        for (name, value) in other.as_object().into_iter().flatten() {
            task[name] = value.clone();
        }
        let tree = task["workspace"].as_str().unwrap();
        if !other.is_null() {
            let order = json!({"key":key,"task":task});
            write(&format!("may/order-{key}"), order.to_string());
        }
        write("may/start-1", format!("KEY={key}\nTREE={tree}\n"));
        write("ask/start-1", format!("KEY={key}\n"));
    }

    /// The words of the process manager for the end of this run, and what is still there of it.
    /// With the words no process may be left. The order goes after them, and `start` last.
    fn end(&self, key: &str) -> String {
        let places = self.places();
        let mut end = until(&format!("the end of {key}"), 90, || {
            let text = fs::read_to_string(places.join("done/ended-1")).ok()?;
            let rest = text.strip_prefix(&format!("KEY={key}\n"))?;
            let group = self.group.get().is_some_and(|group| group.exists());
            let group = if group {
                ", its control group is there"
            } else {
                ""
            };
            Some(rest.trim().replace('\n', " ") + group)
        });
        until(&format!("the last step after {key}"), 20, || {
            (!places.join("done/start-1").exists()).then_some(())
        });
        if places.join(format!("may/order-{key}")).exists() {
            end += ", its order is there";
        }
        end
    }

    /// Puts a program in place of the worker and gives the line that a drop-in needs for it.
    fn replace(&self, program: &Path, targets: &Value) -> String {
        let own = self.base.join("probe");
        // A program that just ended can still keep its file from being written.
        fs::remove_dir_all(&own).unwrap();
        folder(&own);
        for (from, name) in [
            (env::current_exe().unwrap().as_path(), "agents-worker"),
            (&self.bin.join("agents-worker"), "installed"),
            (&self.bin.join("agents-tool"), "agents-tool"),
            (program, "program"),
        ] {
            fs::copy(from, own.join(name)).unwrap();
            fs::set_permissions(own.join(name), fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(own.join("targets.json"), targets.to_string()).unwrap();
        format!("Environment=WORKER_BIN={}", own.display())
    }

    /// Runs a program in place of the worker and gives its output and its end.
    fn with(&self, key: &str, program: &Path, targets: &Value) -> (String, String) {
        self.drop_in(&[self.replace(program, targets)]);
        self.run(key)
    }

    /// The control group of the worker's unit once it runs.
    fn group(&self) -> &Path {
        let own = until("the unit", 20, || {
            let args = [
                "show",
                "agents-place@1.service",
                "--property=ControlGroup",
                "--value",
            ];
            let own = self.systemctl(&args);
            let own = Path::new("/sys/fs/cgroup").join(own.trim().strip_prefix('/')?);
            own.join("cgroup.procs").exists().then_some(own)
        });
        self.group.get_or_init(|| own)
    }

    /// What the worker left for the program and the record of its run.
    fn left(&self, key: &str) -> (Value, String) {
        let read = |name: &str| {
            fs::read_to_string(self.places().join("workers").join(key).join(name))
                .unwrap_or_default()
        };
        let left = serde_json::from_str(&read("left.json")).unwrap_or_default();
        (left, read("activity.jsonl"))
    }

    /// Runs an order and gives the output of the unit and its end. The installed unit writes to
    /// the journal, which this process manager does not have.
    fn run(&self, key: &str) -> (String, String) {
        self.order(key, &json!({}));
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

/// Waits until the scope of a killed process manager is away, so that the next one can have its name.
fn gone(base: &Path) {
    until("the end of the scope", 20, || {
        let shown = Command::new("/usr/bin/systemctl")
            .args(["--user", "show", "--property=LoadState", "--value"])
            .arg(scope(base))
            .output()
            .unwrap();
        (shown.stdout == b"not-found\n").then_some(())
    });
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
            ErrorKind::ResourceBusy => "busy".into(),
            _ if e.raw_os_error() == Some(libc::EAFNOSUPPORT) => "no such network".into(),
            _ => e.to_string(),
        },
    }
}

/// Waits for `go`, then takes threads and memory until something stops it.
fn take(wanted: &Value) {
    let go = PathBuf::from(wanted["go"].as_str().unwrap());
    while !go.exists() {
        thread::sleep(Duration::from_millis(20));
    }
    let threads = wanted["threads"].as_u64().unwrap();
    let mut got = 0;
    while got < threads
        && thread::Builder::new()
            .spawn(|| thread::sleep(Duration::from_secs(60)))
            .is_ok()
    {
        got += 1;
    }
    println!("threads: {got} of {threads}");
    let bytes = vec![1_u8; wanted["bytes"].as_u64().unwrap() as usize];
    println!(
        "memory: {} bytes",
        bytes.iter().filter(|b| **b == 1).count()
    );
}

/// The sockets in the files that this program sees, without the programs of the system.
fn sockets(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, kind) = (entry.path(), entry.file_type().unwrap());
        if kind.is_socket() {
            found.push(path.display().to_string());
        } else if kind.is_dir() && !["/proc", "/usr"].contains(&path.to_str().unwrap()) {
            found.extend(sockets(&path));
        }
    }
    found
}

/// In place of the tool: starts a process that takes memory and stays. So the worker still waits
/// for its tool when the unit ends.
fn feed() {
    let own = env::current_exe().unwrap();
    println!("{:?}", Command::new(own).arg0("eater").status());
    thread::sleep(Duration::from_secs(60));
}

/// Takes memory until something stops it, at most 256 MiB.
fn eat() {
    let mut taken = Vec::new();
    while taken.len() < 256 {
        taken.push(vec![1_u8; 1 << 20]);
    }
    println!("{}", taken.iter().flatten().filter(|b| **b == 1).count());
}

/// Tries to change the entry `.git` of a workspace. `who` stands before each line.
fn git(who: &str, tree: &Path) {
    let (git, other) = (tree.join(".git"), tree.join("other"));
    let say = |what: &str, done| println!("{who} {what} {}: {}", git.display(), word(done));
    say("writes", fs::write(&git, "changed"));
    fs::write(&other, "changed").unwrap();
    say("replaces", fs::rename(&other, &git));
    say("moves", fs::rename(&git, tree.join("moved")));
    say("unlinks", fs::remove_file(&git));
    let _ = fs::remove_file(&other);
}

/// The same with the rights of root over mounts of its own. It also tries to look below the mount.
fn git_inside(tree: &Path) {
    let again = folder(Path::new("/tmp/again"));
    let mount = |program: &str, args: &[&Path]| {
        let done = Command::new(program).args(args).output().unwrap();
        if done.status.success() {
            "done"
        } else {
            "not allowed"
        }
    };
    let bind = Path::new("--bind");
    println!(
        "root binds the workspace alone: {}",
        mount("/usr/bin/mount", &[bind, tree, &again])
    );
    println!(
        "root unmounts .git: {}",
        mount("/usr/bin/umount", &[&tree.join(".git")])
    );
    git("root", tree);
}

/// The program in place of the worker. It tries each target and prints a line for each.
fn probe() {
    let own = env::current_exe().unwrap();
    let targets = fs::read(own.with_file_name("targets.json")).unwrap();
    let targets: Value = serde_json::from_slice(&targets).unwrap();
    if let Some(wanted) = targets.get("take") {
        return take(wanted);
    }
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
    for path in sockets(Path::new("/")) {
        println!("seen {path}: {}", word(UnixStream::connect(&path)));
    }
    for name in paths("abstract") {
        let done = SocketAddr::from_abstract_name(&name)
            .and_then(|address| UnixStream::connect_addr(&address));
        println!("abstract {name}: {}", word(done));
    }
    for tree in paths("git") {
        git("program", Path::new(&tree));
        let inside = Command::new("/usr/bin/unshare")
            .args(["--user", "--map-root-user", "--mount"])
            .args([own.as_os_str(), "git".as_ref(), tree.as_ref()])
            .output()
            .unwrap();
        print!("{}", String::from_utf8_lossy(&inside.stdout));
        assert!(inside.status.success(), "{inside:?}");
    }
    let mut processes = fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok());
    let foreign = processes.any(|id| {
        let variables = fs::read(format!("/proc/{id}/environ")).unwrap();
        String::from_utf8_lossy(&variables).contains(PLANTED)
    });
    let count = if foreign { "a" } else { "no" };
    println!("variables: {count} process in the place has one of the process manager");
    println!("terminal: {}", word(fs::File::open("/dev/tty")));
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
        .filter(|name| !["bwrap", "program"].contains(&name.trim()))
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

/// A drop-in may lower a limit. One that raises it or takes it out starts no worker.
fn raised(site: &Site, asked: &AtomicUsize) -> Result<(), String> {
    let before = asked.load(Ordering::SeqCst);
    let lines = [
        "MemoryMax=16G",
        "MemoryMax=infinity",
        "MemoryMax=",
        "MemorySwapMax=1G",
        "CPUQuota=800%",
        "CPUQuota=",
        "TasksMax=4096",
        "TasksMax=infinity",
    ];
    let mut wrong = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let key = format!("raised-{number}");
        site.drop_in(&[line.to_string()]);
        let (_, end) = site.run(&key);
        let own = site.places().join("workers").join(&key);
        let left = fs::read_to_string(own.join("left.json")).unwrap_or_default();
        let record = fs::read_to_string(own.join("activity.jsonl")).unwrap_or_default();
        println!("{line}: {end}, {left}");
        let left: Value = serde_json::from_str(&left).unwrap_or_default();
        let refused = json!({"model":null,"used":0,"reason":"limits-not-held","reply":{"failed":"unavailable"}});
        let noted =
            record.ends_with("\"event\":{\"run_ended\":{\"reason\":\"limits-not-held\"}}}\n");
        let seen = [
            (end.as_str(), end == BEFORE),
            ("left.json", left == refused),
            ("the last line of the record", noted),
        ];
        wrong.extend(parts(line, &seen));
    }
    if asked.load(Ordering::SeqCst) != before {
        wrong.push("the model was asked".into());
    }
    let right = format!(
        "raised: {} drop-ins started no worker, and no model was asked",
        lines.len()
    );
    verdict(right, "raised limits", &wrong)
}

/// Without a workspace and its `.git` no worker starts, also with the name missing.
fn without_tree(site: &Site, asked: &AtomicUsize) -> Result<(), String> {
    let before = asked.load(Ordering::SeqCst);
    fs::remove_file(site.trees().join("copy-2/.git")).unwrap();
    site.drop_in(&[]);
    let mut wrong = Vec::new();
    for (key, tree, reason) in [
        ("not-there", "copy-9", "not-a-worktree"),
        ("no-entry", "copy-2", "not-a-worktree"),
        ("no-name", "", "no-permit"),
    ] {
        site.order(key, &json!({"workspace":tree}));
        let end = site.end(key);
        let own = site.places().join("workers").join(key);
        let left = fs::read_to_string(own.join("left.json")).unwrap_or_default();
        println!("{key}: {end}, {left}");
        let left: Value = serde_json::from_str(&left).unwrap_or_default();
        let refused =
            json!({"model":null,"used":0,"reason":reason,"reply":{"failed":"unavailable"}});
        let seen = [
            (end.as_str(), end == BEFORE),
            ("left.json", left == refused),
        ];
        wrong.extend(parts(key, &seen));
    }
    if asked.load(Ordering::SeqCst) != before {
        wrong.push("the model was asked".into());
    }
    let right = "workspace: without it and its .git no worker starts, and no model was asked";
    verdict(right.into(), "a missing workspace", &wrong)
}

/// One order and all that stays of it.
struct Run {
    key: &'static str,
    /// What differs from the usual order. Null: the order is not there.
    order: Value,
    /// Settings of the unit, on top of the installed ones.
    unit: Vec<String>,
    end: &'static str,
    left: Value,
    /// The reason in the last line of the record. Only a worker that ends by itself writes one.
    reason: Option<&'static str>,
    /// How many requests reached the model.
    asked: usize,
}

/// What `left.json` holds of a run without an answer.
fn left(used: Option<i64>, reason: Option<&str>) -> Value {
    json!({"model":"code","used":used,"reply":null,"reason":reason})
}

/// What it holds of an order that could not run.
fn never(reason: &str) -> Value {
    json!({"model":null,"used":0,"reply":{"failed":"unavailable"},"reason":reason})
}

/// Each way in which a run ends without an answer: the words of the unit, what the worker left,
/// the last line of its record, and how often the model was asked.
fn ends(site: &Site, asked: &AtomicUsize) -> Result<(), String> {
    let bins = |name: &str| folder(&site.base.join(name));
    fs::copy(
        site.bin.join("agents-worker"),
        bins("eater").join("agents-worker"),
    )
    .unwrap();
    fs::copy(
        env::current_exe().unwrap(),
        bins("eater").join("agents-tool"),
    )
    .unwrap();
    fs::copy(
        site.bin.join("agents-worker"),
        bins("alone").join("agents-worker"),
    )
    .unwrap();
    let from = |name: &str| format!("Environment=WORKER_BIN={}", bins(name).display());
    let nowhere = |name: &str| format!("Environment={name}={}/nowhere", site.base.display());
    let exited = "RESULT=exit-code CODE=exited";
    let run = |key, order, unit, end, left, reason, asked| Run {
        key,
        order,
        unit,
        end,
        left,
        reason,
        asked,
    };
    let ended = |key, order, used, reason, asked| Run {
        key,
        order,
        unit: vec![],
        end: exited,
        left: left(used, Some(reason)),
        reason: Some(reason),
        asked,
    };
    let refused = |key, order, unit, end, reason| Run {
        key,
        order,
        unit,
        end,
        left: never(reason),
        reason: Some(reason),
        asked: 0,
    };
    let runs = [
        ended("deadline", json!({"duration":3}), Some(11), "deadline", 1),
        // Two bills of 1,002, and the rest does not cover the highest price of a third call.
        ended(
            "used-up",
            json!({"ceiling":5000}),
            Some(2004),
            "over-budget",
            2,
        ),
        ended(
            "too-large",
            json!({"goal":"Read. ".repeat(5500)}),
            Some(0),
            "context-full",
            0,
        ),
        ended(
            "busy",
            json!({"duration":10}),
            Some(0),
            "provider-busy-local",
            3,
        ),
        ended("broken", json!({}), None, "provider-http-500", 1),
        run(
            "longest-run",
            json!({}),
            vec!["RuntimeMaxSec=3".into()],
            "RESULT=timeout CODE=killed",
            left(None, None),
            None,
            1,
        ),
        run(
            "memory",
            json!({}),
            vec![from("eater"), "MemoryMax=64M".into()],
            "RESULT=oom-kill CODE=killed",
            left(Some(11), None),
            None,
            1,
        ),
        run(
            "killed",
            json!({}),
            vec![],
            "RESULT=signal CODE=killed",
            left(None, None),
            None,
            1,
        ),
        refused("no-order", Value::Null, vec![], exited, "missing-input"),
        refused(
            "no-roles",
            json!({}),
            vec![nowhere("WORKER_ROLES")],
            exited,
            "no-roles",
        ),
        refused(
            "no-gateway",
            json!({}),
            vec![nowhere("WORKER_GATEWAY")],
            exited,
            "gateway-not-running",
        ),
        refused(
            "no-tool",
            json!({}),
            vec![from("alone")],
            BEFORE,
            "install-agents-tool",
        ),
        refused(
            "too-little",
            json!({"ceiling":100}),
            vec![],
            exited,
            "over-ceiling",
        ),
        refused(
            "too-long",
            json!({"duration":3601}),
            vec![],
            exited,
            "over-deadline",
        ),
        // Nobody is there who could write a reason, and no file means that no model was asked.
        run(
            "no-worker",
            json!({}),
            vec![nowhere("WORKER_BIN")],
            BEFORE,
            Value::Null,
            None,
            0,
        ),
        // The folder of the run alone marks a key as used.
        run(
            "folder-alone",
            json!({}),
            vec![],
            BEFORE,
            Value::Null,
            None,
            0,
        ),
        run(
            "k1",
            json!({}),
            vec![],
            BEFORE,
            answered(),
            Some("completed"),
            0,
        ),
    ];
    folder(&site.places().join("workers/folder-alone"));
    let mut wrong = Vec::new();
    for run in &runs {
        site.drop_in(&run.unit);
        let before = asked.load(Ordering::SeqCst);
        site.order(run.key, &run.order);
        if run.key == "killed" {
            until("the request", 20, || {
                (asked.load(Ordering::SeqCst) > before).then_some(())
            });
            site.systemctl(&["kill", "--signal=KILL", "agents-place@1.service"]);
        }
        let end = site.end(run.key);
        let (left, record) = site.left(run.key);
        let counted = asked.load(Ordering::SeqCst) - before;
        let last = record.lines().last().unwrap_or_default();
        println!(
            "{}: {end}, {counted} requests\n  left.json: {left}\n  last line of the record: {last}",
            run.key
        );
        let last: Value = serde_json::from_str(last).unwrap_or_default();
        let closed = last["event"]["run_ended"]["reason"].as_str();
        let noted = closed == run.reason && (closed.is_none() || !last["at"].is_null());
        let seen = [
            (end.as_str(), ended_as(&end, run.end)),
            ("left.json", left == run.left),
            ("the last line of the record", noted),
            ("the number of requests", counted == run.asked),
        ];
        wrong.extend(parts(run.key, &seen));
    }
    let right = format!(
        "ends: {} runs left what they should, and nothing of them runs",
        runs.len()
    );
    verdict(right, "the ends", &wrong)
}

/// What the run `k1` leaves.
fn answered() -> Value {
    json!({"model":"code","used":22,"reason":null,
        "reply":{"answered":{"change":null,"fields":[{"name":"summary","value":{"text":"done"}}]}}})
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

/// The limits of the unit, in the words of the process manager and of the kernel, and what
/// happens to a program that reaches one.
fn limits(site: &Site) -> Result<(), String> {
    let lowered = ["MemoryMax=64M", "CPUQuota=50%", "TasksMax=40"];
    let cases = [
        // The unit as it is installed. The program takes little.
        (
            "limits",
            [].as_slice(),
            "8589934592 0 4s 2048 51min",
            "8589934592 0 400000 100000 2048",
            "RESULT=success CODE=exited",
        ),
        (
            "lowered",
            lowered.as_slice(),
            "67108864 0 500ms 40 51min",
            "67108864 0 50000 100000 40",
            "RESULT=oom-kill CODE=killed",
        ),
    ];
    let mut wrong = Vec::new();
    for (key, lines, unit, kernel, end) in cases {
        let go = site.trees().join("copy-1").join(key);
        let full = key == "lowered";
        let own = site.replace(&env::current_exe().unwrap(), &json!({"take": {"go": go,
            "threads": if full { 100 } else { 10 }, "bytes": if full { 128 << 20 } else { 1 << 20 }}}));
        let lines: Vec<_> = lines.iter().map(|line| line.to_string()).collect();
        site.drop_in(&[vec![own], lines].concat());
        site.order(key, &json!({}));
        let group = site.group();
        let seen = |name: &str| {
            let text = fs::read_to_string(group.join(name)).unwrap_or_default();
            text.trim().to_owned()
        };
        let names = ["memory.max", "memory.swap.max", "cpu.max", "pids.max"];
        let seen = names.map(seen).join(" ");
        let shown = [
            "MemoryMax",
            "MemorySwapMax",
            "CPUQuotaPerSecUSec",
            "TasksMax",
            "RuntimeMaxUSec",
        ]
        .map(|name| {
            let name = format!("--property={name}");
            let args = ["show", "agents-place@1.service", "--value", &name];
            site.systemctl(&args).trim().to_owned()
        })
        .join(" ");
        fs::write(&go, "").unwrap();
        let ended = site.end(key);
        let out = fs::read_to_string(site.base.join("out")).unwrap_or_default();
        println!(
            "{key}: unit {shown}, kernel {seen}, {ended}, {}",
            out.trim().replace('\n', ", ")
        );
        let took = if full {
            let got = out
                .strip_prefix("threads: ")
                .and_then(|o| o.strip_suffix(" of 100\n"));
            got.is_some_and(|got| got.parse::<u64>().unwrap() < 40)
        } else {
            out == "threads: 10 of 10\nmemory: 1048576 bytes\n"
        };
        let seen = [
            ("the limits of the unit", shown == unit),
            ("the limits in the kernel", seen == kernel),
            (ended.as_str(), ended_as(&ended, end)),
            ("what the program got", took),
        ];
        wrong.extend(parts(key, &seen));
    }
    let right =
        "limits: in force, a drop-in lowers them, and they end a program that goes past them";
    verdict(right.into(), "the limits", &wrong)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().collect();
    match args.as_slice() {
        // The unit runs the worker twice. Another program takes its place only behind the walls.
        [name, word] if Path::new(name).ends_with("agents-worker") => {
            let next = if word == "held" {
                "installed"
            } else {
                "program"
            };
            let next = Path::new(name).with_file_name(next);
            panic!("{}", Command::new(next).arg(word).exec());
        }
        [name, word, tree] if Path::new(name).ends_with("program") && word == "git" => {
            git_inside(Path::new(tree));
        }
        [name, ..] if Path::new(name).ends_with("program") => probe(),
        [name, ..] if Path::new(name).ends_with("agents-tool") => feed(),
        [name] if name == "eater" => eat(),
        [_, word, base, run, outside, args @ ..] if word == "--inside" => {
            check([base, run, outside].map(PathBuf::from), args);
        }
        [_, word] if word == "--own" => return own::cases(),
        [_, word] if word == "--own-inside" => own::inside(),
        [_, args @ ..] => return guard(args),
        [] => {}
    }
    ExitCode::SUCCESS
}

/// A gateway with a synthetic model of its own, which counts its requests in `asked`. Without
/// `socket` it takes the default one. The gateway makes the folder of the socket. The number is
/// the port of the model.
fn gateway(site: &Site, socket: Option<&Path>, asked: &Arc<AtomicUsize>) -> (Ends, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (count, places) = (asked.clone(), site.places());
    thread::spawn(move || model(&listener, &count, &places));
    let routes = json!({"version":1,
        "routes":[{"alias":"code","model":"code","upstreams":["local"],"context":32768,"output":1024,"limit":0,
            "prompt_micros_per_million":100_000,"completion_micros_per_million":200_000}],
        "upstreams":[{"name":"local","wire":"chat-completions","base_url":format!("http://127.0.0.1:{port}/v1"),
            "credential":{"kind":"local"}}]});
    let default = site.run.join("entaxis-model/gateway.sock");
    let config = site
        .base
        .join(socket.map_or("fixture.json", |_| "workers.json"));
    fs::write(&config, routes.to_string()).unwrap();
    let mut gateway = site.below_manager(site.bin.join("agents-gateway").to_str().unwrap());
    gateway.arg("--config").arg(&config).stdout(Stdio::piped());
    if let Some(socket) = socket {
        gateway.arg("--socket").arg(socket);
    }
    let mut gateway = Ends(gateway.spawn().unwrap());
    let mut ready = String::new();
    BufReader::new(gateway.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let socket = socket.unwrap_or(&default);
    assert_eq!(ready, format!("ready {}\n", socket.display()));
    (gateway, port)
}

fn check([base, run, outside]: [PathBuf; 3], args: &[OsString]) {
    let args: Vec<_> = args.iter().map(PathBuf::from).collect();
    let (paths, other, served) = match args.as_slice() {
        [paths @ .., word, program] if word == "--with" => (paths, Some(program), None),
        [paths @ .., word, host, bindings, program]
            if word == "--installed" || word == "--work" =>
        {
            let program = [host, bindings, program].map(PathBuf::as_path);
            (paths, None, Some((word == "--installed", program)))
        }
        paths => (paths, None, None),
    };
    let [bin, units, roles] = paths else {
        panic!(
            "place_check BIN_DIR UNITS_DIR WORKER_ROLES [--with PROGRAM | (--installed | --work) HOST BINDINGS PROGRAM]"
        )
    };
    let site = Site {
        // The files of the walls all stand in the folder of the state.
        config: match served {
            Some((true, _)) => installed::config(&base),
            _ => base.join(".local/state"),
        },
        bin: bin.canonicalize().unwrap(),
        base,
        run,
        outside,
        group: OnceCell::new(),
    };
    own::refuse(&site);
    if !matches!(served, Some((true, _))) {
        site.prepare(units, roles);
    }

    let asked = Arc::new(AtomicUsize::new(0));
    let (gateway, port) = gateway(&site, None, &asked);
    match served {
        Some((true, program)) => return installed::run(&site, [units, roles], program, &asked),
        Some((false, program)) => return work::run(&site, program, gateway, &asked),
        None => {}
    }

    let socket = site.run.join("entaxis-model/gateway.sock");
    let hidden = format!("agents-place-{}", std::process::id());
    let address = SocketAddr::from_abstract_name(&hidden).unwrap();
    let _hidden = UnixListener::bind_addr(&address).unwrap();
    let others = [
        site.run.join("other.sock"),
        site.places().join("other.sock"),
    ];
    let _others = others
        .each_ref()
        .map(|path| UnixListener::bind(path).unwrap());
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
        "socket": [site.run.join("systemd/private"), "/run/dbus/system_bus_socket", others[0], others[1], socket],
        "abstract": [hidden],
        "git": [state("trees/copy-1")],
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
            "seen RUN/entaxis-model/gateway.sock: done",
            "variables: no process in the place has one of the process manager",
            "terminal: No such device or address (os error 6)",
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
            ": busy",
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
    if out.lines().count() != all + 18 {
        wrong.push(format!("{} lines", out.lines().count()));
    }
    let kept = fs::read_to_string(site.trees().join("copy-1/.git"));
    if kept.as_deref().ok() != Some(GIT) {
        wrong.push(format!("after the run .git is {kept:?}"));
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
    // What the program changed does not count for the other parts.
    let _ = fs::remove_file(site.trees().join("copy-1/.git"));
    fs::write(site.trees().join("copy-1/.git"), GIT).unwrap();
    let right = "walls: a program in the place wrote, read and connected only where it may";
    let walls = verdict(right.into(), "the walls", &wrong);
    let tried = |word: &str| out.lines().filter(|line| line.starts_with(word)).count();
    println!(
        "sockets: the gateway's answers; {} others, {} address and {} hidden name do not; no other can be seen",
        tried("socket ") - 1,
        tried("connect "),
        tried("abstract ")
    );

    let limits = limits(&site);

    // The worker itself, with a tool that has walls of its own.
    site.drop_in(&[]);
    let (out, end) = site.run("k1");
    let (left, record) = site.left("k1");
    assert_eq!(end, "RESULT=success CODE=exited", "{out}{left}");
    assert_eq!(left, answered());
    let events: Vec<Value> = record
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["event"].take())
        .collect();
    let paid = events
        .iter()
        .map(|event| &event["turn_ended"])
        .filter(|turn| turn["input"] == 91 && turn["output"] == 9);
    assert_eq!(paid.count(), 2, "{record}");
    assert_eq!(
        events.last().unwrap(),
        &json!({"run_ended":{"reason":"completed"}})
    );
    let made = fs::read_to_string(site.trees().join("copy-1/created.txt")).unwrap();
    assert_eq!(made, "new");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    println!(
        "worker: two requests, one tool behind walls of its own, one answer, and a record of both turns"
    );
    let others = [
        ends(&site, &asked),
        raised(&site, &asked),
        without_tree(&site, &asked),
    ];
    let wrong: Vec<_> = [walls, limits]
        .into_iter()
        .chain(others)
        .filter_map(Result::err)
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
