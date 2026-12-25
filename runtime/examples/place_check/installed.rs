//! Follows "Install a place" of `runtime/workforce.md` in and out, with each file at its path, in
//! a home folder of its own. The caller is `openssl s_client` with the certificate of a caller.
use super::*;
use std::{process::ChildStdin, sync::mpsc};

const OPEN: &str = "agents-place-open@1.service";

/// The folder of the settings. Before version 254 the process manager looks there for the state too.
pub fn config(base: &Path) -> PathBuf {
    let shown = Command::new("/usr/bin/systemctl")
        .arg("--version")
        .output()
        .unwrap();
    let shown = String::from_utf8(shown.stdout).unwrap();
    let version: u32 = shown.split_whitespace().nth(1).unwrap().parse().unwrap();
    println!("systemd {version}");
    base.join(if version < 254 {
        ".local/state"
    } else {
        ".config"
    })
}

pub struct Caller {
    _client: Ends,
    requests: ChildStdin,
    answers: mpsc::Receiver<String>,
}

impl Caller {
    fn new(tls: &Path, address: &str) -> Self {
        let mut client = bound(Path::new("/usr/bin/openssl"))
            .args(["s_client", "-quiet", "-verify_return_error"])
            .args(["-connect", address, "-CAfile"])
            .arg(tls.join("program-root.pem"))
            .arg("-cert")
            .arg(tls.join("caller.pem"))
            .arg("-key")
            .arg(tls.join("caller-key.pem"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (sender, answers) = mpsc::channel();
        let lines = BufReader::new(client.stdout.take().unwrap()).lines();
        thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        Self {
            requests: client.stdin.take().unwrap(),
            _client: Ends(client),
            answers,
        }
    }

    pub fn ask(&mut self, request: &Value) -> Value {
        writeln!(self.requests, "{request}").unwrap();
        let wait = Duration::from_secs(20);
        let answer = self.answers.recv_timeout(wait);
        serde_json::from_str(&answer.unwrap_or_else(|e| panic!("{request}: {e}"))).unwrap()
    }

    pub fn start(&mut self, key: &str, ceiling: i64) -> Value {
        self.order(key, ceiling, 60)
    }

    pub fn order(&mut self, key: &str, ceiling: i64, duration: i64) -> Value {
        self.ask(
            &json!({"start":{"key":key,"task":{"role":"agent","goal":"Make a file.",
            "workspace":"copy-1","tools":["write_file"],"ceiling":ceiling,"duration":duration,
            "fields":[{"name":"summary","kind":"text","required":true}]}}}),
        )
    }

    /// The cost of a run and how it ended.
    pub fn end(&mut self, key: &str) -> Value {
        until(&format!("the end of {key}"), 60, || {
            let answer = self.ask(&json!({"result":{"key":key}}));
            let status = &answer["status"];
            (!status["end"].is_null())
                .then(|| json!([status["used"], status["measured"], status["end"]]))
        })
    }

    pub fn release(&mut self, key: &str) {
        assert_eq!(self.ask(&json!({"release":{"key":key}})), "done");
    }
}

/// What a person starts by hand: the program with its bindings.
pub struct Work<'a> {
    host: PathBuf,
    program: PathBuf,
    bindings: PathBuf,
    tls: PathBuf,
    address: String,
    site: &'a Site,
}

impl<'a> Work<'a> {
    pub fn new(site: &'a Site, [host, bindings, program]: [&Path; 3]) -> Self {
        let own = folder(&site.base.join("work"));
        folder(&own.join("store"));
        // The host opens both listeners, also the one that this program never uses.
        let free = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
        let [address, other] = free.map(|free| free.local_addr().unwrap().to_string());
        let text = fs::read_to_string(bindings)
            .unwrap()
            .replace("PLACES", site.places().to_str().unwrap())
            .replace("OWNER", own.to_str().unwrap())
            .replace("CALLER", &address)
            .replace("SUPERVISOR", &other);
        fs::write(own.join("bindings.json"), text).unwrap();
        Self {
            host: host.canonicalize().unwrap(),
            program: program.canonicalize().unwrap(),
            bindings: own.join("bindings.json"),
            tls: bindings.parent().unwrap().join("tls"),
            address,
            site,
        }
    }

    /// Starts the program and waits until it has found the place.
    pub fn begin(&self) -> (Ends, Caller) {
        let errors = self.site.base.join("work/errors");
        let program = self
            .site
            .below_manager(self.host.to_str().unwrap())
            .arg("--bindings")
            .args([&self.bindings, &self.program])
            .stdout(Stdio::null())
            .stderr(fs::File::create(&errors).unwrap())
            .spawn()
            .unwrap();
        let mut program = Ends(program);
        until("the program", 60, || {
            let said = fs::read_to_string(&errors).unwrap();
            let ended = program.0.try_wait().unwrap();
            assert!(ended.is_none(), "{ended:?}: {said}");
            said.contains("streamIn caller: listening").then_some(())
        });
        let mut caller = Caller::new(&self.tls, &self.address);
        until("the place in the program", 20, || {
            (caller.ask(&json!({"broken":{}})) == json!({"broken":[]})).then_some(())
        });
        (program, caller)
    }
}

/// A workspace as a person makes it.
fn workspace(site: &Site) {
    let project = folder(&site.base.join("project"));
    folder(&site.trees());
    let tree = site.trees().join("copy-1");
    let tree = tree.to_str().unwrap();
    for args in [
        &["init", "--quiet"][..],
        &["config", "user.name", "check"],
        &["config", "user.email", "check@localhost"],
        &["commit", "--quiet", "--allow-empty", "--message=start"],
        &["worktree", "add", "--quiet", "--detach", tree],
    ] {
        let mut git = site.below_manager("/usr/bin/git");
        let done = git.arg("-C").arg(&project).args(args).output().unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }
}

/// `other` counts the requests at the gateway with the default socket. The workers never use it.
pub fn run(site: &Site, [units, roles]: [&Path; 2], program: [&Path; 3], other: &AtomicUsize) {
    let places = site.places();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = || asked.load(Ordering::SeqCst);
    let ready = || fs::read_to_string(places.join("done/ready-1")).unwrap_or_default();
    let running = || places.join("done/start-1").exists();

    // The user is logged in, and nothing is installed.
    site.targets("");
    let manager = site.process_manager();
    for part in ["ask", "done", "may", "workers"] {
        folder(&places.join(part));
    }
    workspace(site);

    // The default socket is taken, so the gateway of the workers gets a folder of its own.
    let second = site
        .below_manager(site.bin.join("agents-gateway").to_str().unwrap())
        .arg("--config")
        .arg(site.base.join("fixture.json"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&second.stderr);
    assert_eq!(said, "gateway-already-running\n");
    let socket = site.run.join("entaxis-workers/gateway.sock");
    let (_gateway, _) = gateway(site, Some(&socket), &asked);

    let programs = folder(&site.base.join(".local/lib/entaxis/agents"));
    for name in ["agents-worker", "agents-tool"] {
        fs::copy(site.bin.join(name), programs.join(name)).unwrap();
    }
    folder(site.roles().parent().unwrap());
    fs::copy(roles, site.roles()).unwrap();
    let installed = folder(&site.config.join("systemd/user"));
    let mut names = Vec::new();
    for unit in fs::read_dir(units).unwrap() {
        let unit = unit.unwrap();
        fs::copy(unit.path(), installed.join(unit.file_name())).unwrap();
        names.push(unit.file_name());
    }
    assert_eq!(names.len(), 7, "{names:?}");
    let drop_in = folder(&installed.join("agents-place@.service.d"));
    let lines = "[Service]\nEnvironment=WORKER_GATEWAY=%t/entaxis-workers\n";
    fs::write(drop_in.join("gateway.conf"), lines).unwrap();
    let probe = site
        .below_manager(programs.join("agents-worker").to_str().unwrap())
        .env("WORKER_ROLES", site.roles())
        .env("AGENTS_GATEWAY", &socket)
        .arg("probe")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&probe.stdout),
        "ready\n",
        "{probe:?}"
    );

    site.systemctl(&["daemon-reload"]);
    site.systemctl(&["enable", "--now", OPEN]);
    let first = ready();
    assert!(!first.is_empty() && !running() && count() == 0);
    println!("in: the place is ready, and no model was asked");

    let work = Work::new(site, program);
    let (host, mut caller) = work.begin();
    assert_eq!(caller.ask(&json!({"running":{}})), json!({"running":[]}));
    let refused = caller.start("first", 200_001);
    assert_eq!(refused, json!({"refused":"over-ceiling"}));
    assert_eq!(caller.start("first", 200_000), "done");
    let summary = json!([{"name":"summary","value":{"text":"done"}}]);
    let end = json!({"completed":{"fields":summary,"change":null}});
    assert_eq!(caller.end("first"), json!([22, true, end]));
    caller.release("first");
    let requests = [other.load(Ordering::SeqCst), count()];
    assert_eq!(
        requests,
        [0, 2],
        "at the default socket, and at the workers' own"
    );
    println!("work: one run of the example's role came to its end and cost what the model said");

    // All ends at once, as with the machine. The place comes back with the next login alone.
    drop((host, caller, manager));
    gone(&site.base);
    let _manager = site.process_manager();
    until("the place after the login", 20, || {
        (!ready().is_empty() && ready() != first).then_some(())
    });
    let (mut host, mut caller) = work.begin();
    assert_eq!(caller.start("first", 200_000), "done");
    assert_eq!(caller.start("killed", 200_000), "done");
    until("the request of the second run", 30, || {
        (count() == 3).then_some(())
    });
    println!("again: the place opened by itself, and the used key started nothing");

    // Out while a worker runs.
    site.systemctl(&["disable", "--now", OPEN]);
    until("the end of the worker", 30, || (!running()).then_some(()));
    assert_eq!(caller.end("killed"), json!([0, false, "stopped"]));
    println!("out while a worker ran: it was stopped, and nobody knows its cost");
    caller.release("killed");
    site.systemctl(&["enable", "--now", OPEN]);

    // The documented way out.
    until("the place once more", 20, || {
        (caller.ask(&json!({"broken":{}})) == json!({"broken":[]})).then_some(())
    });
    assert_eq!(caller.start("stopped", 200_000), "done");
    until("the request of the third run", 30, || {
        (count() == 4).then_some(())
    });
    assert_eq!(caller.ask(&json!({"stop":{"key":"stopped"}})), "done");
    until("the end of all runs", 60, || {
        (caller.ask(&json!({"running":{}})) == json!({"running":[]})).then_some(())
    });
    assert_eq!(caller.end("stopped"), json!([0, false, "stopped"]));
    caller.release("stopped");
    let pid = host.0.id().to_string();
    let told = Command::new("/usr/bin/kill").arg(pid).status().unwrap();
    assert!(told.success());
    let end = until("the end of the program", 20, || host.0.try_wait().unwrap());
    site.systemctl(&["disable", "--now", OPEN]);
    until("the last step", 20, || (!running()).then_some(()));
    for name in names {
        fs::remove_file(installed.join(name)).unwrap();
    }
    fs::remove_dir_all(drop_in).unwrap();
    site.systemctl(&["daemon-reload"]);
    site.systemctl(&["reset-failed", "agents-place*"]);
    let shown = ["list-units", "--all", "--no-legend", "--plain"];
    let left = site.systemctl(&[&shown[..], &["agents-place*"]].concat());
    assert_eq!(left, "", "units are left");
    for left in fs::read_dir(installed).unwrap() {
        let left = left.unwrap().path();
        assert_eq!(fs::read_dir(&left).unwrap().count(), 0, "{left:?}");
    }
    fs::remove_dir_all(programs).unwrap();
    fs::remove_file(site.roles()).unwrap();
    assert_eq!([other.load(Ordering::SeqCst), count()], [0, 4]);
    println!("gateway: the one at the default socket had no request, and the workers' own had 4");
    println!("out: the program ended ({end}), and no unit is left or loaded");
}
