//! Runs the scenarios of `live::Person` in `tui/native/drive.spec` against the
//! final terminal and window programs. Each run has a synthetic model service,
//! a real gateway and a new project, and the client gets the steps as the
//! input of a person. The window opens on a display of its own. No live key.
use agents_runtime::native::{
    Result, delegate,
    drive::{self, Ask, Reply, Sign},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::VecDeque,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

/// The limit in seconds for a sign, for a start and for a held answer.
const LIMIT: u64 = 30;
const NAME: &str = "scenario";
const PERSON: &str = "live::Person";
const TRIAL: &str = "--test-project";

#[derive(Deserialize)]
struct Scenario {
    name: String,
    given: Given,
    steps: Vec<Step>,
}

/// A form that this program does not carry out must end it, or a scenario
/// could pass without its expectation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Given {
    #[serde(default)]
    params: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    field: String,
    value: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    #[serde(rename = "do")]
    operation: String,
    input: Map<String, Value>,
    #[serde(default)]
    refused: bool,
    #[serde(default)]
    reason: String,
}

/// The operations of `live::Person`.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Deed {
    Answers { script: Script },
    Prompts { count: usize },
    Resumes {},
    Types { text: String },
    Presses { key: String },
    Clicks { part: String },
    Focuses { part: String },
    Raises { part: String },
    Lowers { part: String },
    Scrolls { notches: i64 },
    Sees { sign: Sign },
    Finds { file: String, text: String },
    Misses { file: String },
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Script {
    Text(String),
    Cut(String),
    Lines(usize),
    Held { start: String, rest: String },
    Call(Map<String, Value>),
    Always(Map<String, Value>),
    Costly(String),
    Titled(Titled),
}

/// A script that only the sub-agent with this title gets.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Titled {
    title: String,
    reply: Box<Script>,
}

/// A constant of the model, as the wire of the client writes it.
fn plain(node: &Value) -> Result<Value> {
    let value = &node["value"];
    let name = || node["name"].as_str().unwrap_or_default().to_owned();
    match node["kind"].as_str().unwrap_or_default() {
        "lit" => plain(value),
        "string" | "int" | "bool" => Ok(value.clone()),
        "member" | "ctor" => match node.get("payload") {
            Some(payload) => Ok(json!({name(): plain(payload)?})),
            None => Ok(json!(name())),
        },
        "record" => {
            let fields = Vec::<Field>::deserialize(&node["fields"]).map_err(|e| e.to_string())?;
            let fields = fields
                .into_iter()
                .map(|f| Ok((f.field, plain(&f.value)?)))
                .collect::<Result<Map<_, _>>>()?;
            Ok(Value::Object(fields))
        }
        "list" => {
            let items = node["items"].as_array().into_iter().flatten();
            items.map(plain).collect::<Result<_>>().map(Value::Array)
        }
        kind => Err(format!("a step cannot hold a value of the form {kind:?}")),
    }
}

impl Step {
    /// The step in one line, and the same as typed work.
    fn read(&self) -> Result<(String, Deed)> {
        let input = self
            .input
            .iter()
            .map(|(name, value)| Ok((name.clone(), plain(value)?)))
            .collect::<Result<Map<_, _>>>()?;
        let shown: Vec<_> = input.values().map(Value::to_string).collect();
        let line = format!("{} {}", self.operation, shown.join(" "));
        let deed = serde_json::from_value(json!({self.operation.as_str(): input}))
            .map_err(|e| format!("{line}: {e}"))?;
        Ok((line, deed))
    }
}

impl Scenario {
    /// What the client starts with.
    fn options(&self) -> Result<Vec<String>> {
        let mut options = vec![TRIAL.to_owned()];
        for param in &self.given.params {
            match (param.field.as_str(), plain(&param.value)?) {
                ("trial", Value::Bool(trial)) => options.retain(|o| trial || o != TRIAL),
                ("turns", Value::Number(turns)) => {
                    options.extend(["--max-turns".into(), turns.to_string()]);
                }
                ("cents", Value::Number(cents)) => {
                    options.extend(["--budget-cents".into(), cents.to_string()]);
                }
                _ => return Err("unknown parameter".into()),
            }
        }
        Ok(options)
    }
}

fn scenarios(model: &Path) -> Result<Vec<Scenario>> {
    let model = fs::read(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let model: Value = serde_json::from_slice(&model).map_err(|e| e.to_string())?;
    let mut systems = model["systems"].as_array().into_iter().flatten();
    let person = systems.find(|s| s["name"] == PERSON).ok_or(PERSON)?;
    Vec::deserialize(&person["scenarios"]).map_err(|e| e.to_string())
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The body of one request. Its headers hold no credential.
fn request(stream: &TcpStream) -> std::io::Result<Value> {
    stream.set_read_timeout(Some(Duration::from_secs(8)))?;
    let mut reader = BufReader::new(stream);
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? <= 2 {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    Ok(serde_json::from_reader(reader.take(length)).unwrap_or_default())
}

/// The title of the sub-agent that sends this request.
fn title(request: &Value) -> Option<&str> {
    let messages = request["messages"].as_array()?;
    let mut prompts = messages.iter().filter(|m| m["role"] == "user");
    let prompt = prompts.next()?["content"].as_str()?;
    prompt.strip_prefix(delegate::PART)?.lines().next()
}

/// The events up to the point where a held answer stops, and the rest.
fn events(script: &Script, turn: usize) -> (String, String) {
    let id = format!("turn_{turn}");
    let event = |choices: Value| json!({"model":NAME,"id":id,"choices":choices});
    let part = |delta: Value| {
        let part = event(json!([{"index":0,"delta":delta}]));
        format!("data: {part}\n\n")
    };
    let text = |text: &str| part(json!({"content":text}));
    let (first, mut rest) = match script {
        Script::Text(answer) | Script::Cut(answer) | Script::Costly(answer) => {
            (text(answer), String::new())
        }
        Script::Titled(titled) => return events(&titled.reply, turn),
        Script::Lines(count) => {
            let lines: Vec<_> = (1..=*count).map(|n| format!("Line {n}")).collect();
            (text(&lines.join("\n\n")), String::new())
        }
        Script::Held { start, rest } => (text(start), text(rest)),
        Script::Call(action) | Script::Always(action) => {
            let calls: Vec<_> = action
                .iter()
                .enumerate()
                .map(|(index, (name, input))| {
                    json!({"index":index,"id":format!("call_{turn}_{index}"),"type":"function",
                        "function":{"name":name,"arguments":input.to_string()}})
                })
                .collect();
            (part(json!({"tool_calls":calls})), String::new())
        }
    };
    let reason = match script {
        Script::Call(_) | Script::Always(_) => "tool_calls",
        Script::Cut(_) => "length",
        _ => "stop",
    };
    let end = event(json!([{"index":0,"delta":{},"finish_reason":reason}]));
    let mut usage = event(json!([]));
    let (prompt, answer) = match script {
        Script::Costly(_) => (31000, 1000),
        _ => (91, 9),
    };
    usage["usage"] =
        json!({"prompt_tokens":prompt,"completion_tokens":answer,"total_tokens":prompt+answer});
    rest.push_str(&format!("data: {end}\n\ndata: {usage}\n\ndata: [DONE]\n\n"));
    (first, rest)
}

/// The scripts in their order. Those for a sub-agent stand apart.
struct Queue {
    next: mpsc::Receiver<Script>,
    chat: VecDeque<Script>,
    titled: Vec<Titled>,
    standing: Option<Script>,
}

impl Queue {
    fn take(&mut self, title: Option<&str>) -> Option<Script> {
        for script in self.next.try_iter() {
            match script {
                Script::Titled(titled) => self.titled.push(titled),
                script => self.chat.push_back(script),
            }
        }
        if let Some(title) = title {
            let at = self.titled.iter().position(|t| t.title == title)?;
            return Some(*self.titled.remove(at).reply);
        }
        let Some(script) = self.chat.pop_front() else {
            return self.standing.clone();
        };
        self.standing = matches!(script, Script::Always(_)).then(|| script.clone());
        Some(script)
    }
}

/// The model service takes one script for each request. It returns the
/// address, the way in for scripts and the bell that resumes a held answer.
fn service(hold: Duration) -> Result<(u16, mpsc::Sender<Script>, mpsc::Sender<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (scripts, next) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    let queue = Queue {
        next,
        chat: VecDeque::new(),
        titled: Vec::new(),
        standing: None,
    };
    let shared = Arc::new((Mutex::new(queue), Mutex::new(resumed)));
    thread::spawn(move || {
        for (turn, stream) in listener.incoming().enumerate() {
            let shared = shared.clone();
            thread::spawn(move || -> std::io::Result<()> {
                let mut stream = stream?;
                let request = request(&stream)?;
                let script = shared.0.lock().unwrap().take(title(&request));
                let Some(script) = script else {
                    return write!(
                        stream,
                        "HTTP/1.1 500 No script\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                    );
                };
                let (first, rest) = events(&script, turn);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{first}",
                    first.len() + rest.len()
                )?;
                stream.flush()?;
                if matches!(script, Script::Held { .. }) {
                    let _ = shared.1.lock().unwrap().recv_timeout(hold);
                }
                stream.write_all(rest.as_bytes())
            });
        }
    });
    Ok((port, scripts, resume))
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Terminal,
    Window,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Window => "window",
        }
    }
}

/// Where the programs are and where the pictures go.
struct Stage {
    bin: PathBuf,
    pictures: PathBuf,
    display: String,
    _screen: Running,
}

impl Stage {
    fn open(bin: &Path, pictures: &Path) -> Result<Self> {
        fs::create_dir_all(pictures).map_err(|e| e.to_string())?;
        let mut screen = Running(
            Command::new("Xvfb")
                .args(["-displayfd", "1", "-screen", "0", "1280x900x24"])
                .args(["-nolisten", "tcp"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Xvfb: {e}"))?,
        );
        let number = first_line(&mut screen.0)?;
        if number.is_empty() {
            return Err("Xvfb gives no display".into());
        }
        let absolute = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
        Ok(Self {
            bin: absolute(bin)?,
            pictures: absolute(pictures)?,
            display: format!(":{number}"),
            _screen: screen,
        })
    }
}

fn first_line(child: &mut Child) -> Result<String> {
    let mut line = String::new();
    let out = child.stdout.take().ok_or("no output")?;
    BufReader::new(out)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok(line.trim().into())
}

/// One client with its own service, gateway and project. The programs end
/// before their folder goes away.
struct World {
    client: Running,
    _gateway: Running,
    scripts: mpsc::Sender<Script>,
    resume: mpsc::Sender<()>,
    socket: PathBuf,
    project: PathBuf,
    runtime: PathBuf,
    log: Arc<Mutex<String>>,
    _folder: tempfile::TempDir,
}

fn begin(stage: &Stage, side: Side, options: &[String], hold: Duration) -> Result<World> {
    let text = |e: std::io::Error| e.to_string();
    let private = fs::Permissions::from_mode(0o700);
    let folder = tempfile::Builder::new()
        .permissions(private.clone())
        .tempdir_in(&stage.pictures)
        .map_err(text)?;
    let base = folder.path();
    let [project, runtime, state] = ["project", "runtime", "state"].map(|name| base.join(name));
    for path in [&project, &runtime, &state] {
        fs::create_dir(path).map_err(text)?;
        fs::set_permissions(path, private.clone()).map_err(text)?;
    }
    fs::write(project.join(".git"), "unavailable metadata").map_err(text)?;
    fs::write(project.join("notes.txt"), "first\n").map_err(text)?;

    let (port, scripts, resume) = service(hold)?;
    let table = json!({
        "version":1,
        "routes":[{"alias":NAME,"model":NAME,"upstreams":[NAME],"context":32768,"output":1024,"limit":0,
            "prompt_micros_per_million":100000,"completion_micros_per_million":200000}],
        "upstreams":[{"name":NAME,"wire":"chat-completions","base_url":format!("http://127.0.0.1:{port}/v1"),
            "credential":{"kind":"local"}}],
    });
    let config = base.join("gateway.json");
    fs::write(&config, table.to_string()).map_err(text)?;
    let program = |name: &str| {
        let mut program = Command::new(stage.bin.join(name));
        program
            .current_dir(base)
            .env("AGENTS_GATEWAY", base.join("gateway.sock"))
            .env("AGENTS_MODEL", NAME)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("XDG_STATE_HOME", &state)
            .env("DISPLAY", &stage.display)
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("NO_COLOR")
            .stdin(Stdio::null());
        program
    };
    let mut gateway = Running(
        program("agents-gateway")
            .arg("--config")
            .arg(&config)
            .stdout(Stdio::piped())
            .spawn()
            .map_err(text)?,
    );
    let ready = first_line(&mut gateway.0)?;
    if !ready.starts_with("ready ") {
        return Err(format!("the gateway did not start {ready}"));
    }

    let mut client = match side {
        Side::Terminal => program("entaxis-chat"),
        Side::Window => program("entaxis-window"),
    };
    if side == Side::Window {
        client.arg("--gpu");
    }
    client
        .args(["--native", "--drive", NAME, "--workspace"])
        .arg(&project)
        .args(options)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut client = Running(client.spawn().map_err(text)?);
    let errors = client.0.stderr.take().ok_or("no output")?;
    let log = Arc::new(Mutex::new(String::new()));
    let (open, opened) = mpsc::channel();
    let kept = log.clone();
    thread::spawn(move || {
        for line in BufReader::new(errors).lines().map_while(|l| l.ok()) {
            kept.lock().unwrap().push_str(&format!("{line}\n"));
            if line.starts_with("remote control") {
                let _ = open.send(());
            }
        }
    });
    let world = World {
        client,
        _gateway: gateway,
        scripts,
        resume,
        socket: drive::socket(&runtime, NAME)?,
        project,
        runtime,
        log,
        _folder: folder,
    };
    match opened.recv_timeout(Duration::from_secs(LIMIT)) {
        Ok(()) => Ok(world),
        Err(_) => Err(format!("the client did not start\n{}", world.log())),
    }
}

impl World {
    fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }

    fn ask(&self, ask: Ask) -> Result<()> {
        match drive::ask(&self.socket, &ask)?.reply {
            Reply::Refused(why) => Err(why),
            Reply::Late(_) => Err(format!("it did not show within {LIMIT} seconds")),
            Reply::Closed {} => Err("the client closed".into()),
            Reply::Sight(_) | Reply::Image { .. } | Reply::Cells(_) => Ok(()),
        }
    }

    /// Step the value of a setting, as a person does with the arrow keys.
    fn turn(&self, part: String, key: &str) -> Result<()> {
        self.ask(Ask::Focus { part })?;
        self.ask(Ask::Press { key: key.into() })
    }

    /// Send one prompt after the other, each with the input of a person.
    fn prompt(&self, count: usize) -> Result<()> {
        for n in 1..=count {
            let answer = format!("Answer {n}.");
            let steps = [
                Deed::Answers {
                    script: Script::Text(answer.clone()),
                },
                Deed::Types {
                    text: format!("Prompt {n}"),
                },
                Deed::Presses {
                    key: "Enter".into(),
                },
                Deed::Sees {
                    sign: Sign::Text(answer),
                },
                Deed::Sees {
                    sign: Sign::Answered,
                },
            ];
            for step in steps {
                self.carry(step)
                    .map_err(|why| format!("prompt {n}: {why}"))?;
            }
        }
        Ok(())
    }

    fn carry(&self, deed: Deed) -> Result<()> {
        match deed {
            Deed::Answers { script } => self.scripts.send(script).map_err(|e| e.to_string()),
            Deed::Prompts { count } => self.prompt(count),
            Deed::Resumes {} => self.resume.send(()).map_err(|e| e.to_string()),
            Deed::Types { text } => self.ask(Ask::Type { text }),
            Deed::Presses { key } => self.ask(Ask::Press { key }),
            Deed::Clicks { part } => self.ask(Ask::Click { part }),
            Deed::Focuses { part } => self.ask(Ask::Focus { part }),
            Deed::Raises { part } => self.turn(part, "Right"),
            Deed::Lowers { part } => self.turn(part, "Left"),
            Deed::Scrolls { notches } => self.ask(Ask::Scroll { notches }),
            Deed::Sees { sign } => self.ask(Ask::Wait {
                sign,
                seconds: LIMIT,
            }),
            Deed::Finds { file, text } => {
                let found =
                    fs::read_to_string(self.project.join(&file)).map_err(|e| e.to_string())?;
                if found == text {
                    Ok(())
                } else {
                    Err(format!("{file} holds {found:?}"))
                }
            }
            Deed::Misses { file } => match self.project.join(&file).try_exists() {
                Ok(false) => Ok(()),
                Ok(true) => Err(format!("{file} is still there")),
                Err(e) => Err(e.to_string()),
            },
        }
    }

    fn snapshot(&self) -> String {
        match drive::ask(&self.socket, &Ask::Snapshot {}) {
            Ok(answer) => match answer.reply {
                Reply::Sight(sight) => sight.to_string(),
                other => format!("no snapshot: {other:?}"),
            },
            Err(why) => format!("no snapshot: {why}"),
        }
    }

    /// Keep what the client shows now and tell where it is.
    fn picture(&self, path: &Path) -> Result<PathBuf> {
        let answer = drive::ask(&self.socket, &Ask::Picture {})?;
        let (path, bytes) = match answer.reply {
            Reply::Image { .. } => (path.with_extension("png"), answer.image),
            Reply::Cells(cells) => (path.with_extension("txt"), cells.into_bytes()),
            other => return Err(format!("no picture: {other:?}")),
        };
        fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

/// The report of the first step that does not go as the scenario says.
fn play(stage: &Stage, side: Side, scenario: &Scenario) -> Result<()> {
    let hold = Duration::from_secs(4 * LIMIT);
    let world = begin(stage, side, &scenario.options()?, hold)?;
    let path = stage
        .pictures
        .join(format!("{}-{}", scenario.name, side.name()));
    for (at, step) in scenario.steps.iter().enumerate() {
        let (line, deed) = step.read()?;
        let expected = match step.operation.as_str() {
            _ if step.refused => format!("the refusal {}", step.reason),
            "sees" => "the page shows this sign".into(),
            "finds" => "the file holds this text".into(),
            "prompts" => "each prompt gets its answer".into(),
            "misses" => "the project has no such file".into(),
            _ => "the client takes this input".into(),
        };
        let got = match (step.refused, world.carry(deed)) {
            (false, Ok(())) => continue,
            (true, Err(why)) if why.starts_with(&step.reason) => continue,
            (true, Ok(())) => "no refusal".into(),
            (_, Err(why)) => why,
        };
        let picture = match world.picture(&path) {
            Ok(path) => path.display().to_string(),
            Err(why) => why,
        };
        return Err(format!(
            "step {} of {}: {line}\nexpected: {expected}\ngot: {got}\npicture: {picture}\n\n{}\n{}",
            at + 1,
            scenario.steps.len(),
            world.snapshot(),
            world.log(),
        ));
    }
    world.picture(&path).map(|_| ())
}

/// Start one client and leave it to a person with a shell. Its model service
/// gives the scripts of all scenarios in their order.
fn by_hand(stage: &Stage, side: Side, scenarios: &[Scenario]) -> Result<()> {
    let mut world = begin(stage, side, &[TRIAL.into()], Duration::from_secs(10))?;
    for step in scenarios.iter().flat_map(|s| &s.steps) {
        if let (_, Deed::Answers { script }) = step.read()? {
            world.scripts.send(script).map_err(|e| e.to_string())?;
        }
    }
    println!(
        "XDG_RUNTIME_DIR={} {} drive {NAME} snapshot",
        world.runtime.display(),
        stage.bin.join("entaxis-window").display(),
    );
    world.client.0.wait().map_err(|e| e.to_string())?;
    Ok(())
}

fn run(args: &[String]) -> Result<bool> {
    let usage = "drive_check BIN_DIR MODEL PICTURES [SCENARIO | --by-hand terminal|window]";
    let [bin, model, pictures, rest @ ..] = args else {
        return Err(usage.into());
    };
    let mut scenarios = scenarios(Path::new(model))?;
    let stage = Stage::open(Path::new(bin), Path::new(pictures))?;
    match rest {
        [] => {}
        [mode, side] if mode == "--by-hand" => {
            let side = match side.as_str() {
                "terminal" => Side::Terminal,
                "window" => Side::Window,
                _ => return Err(usage.into()),
            };
            return by_hand(&stage, side, &scenarios).map(|_| true);
        }
        [name] => scenarios.retain(|s| s.name == *name),
        _ => return Err(usage.into()),
    }
    if scenarios.is_empty() {
        return Err("there is no such scenario".into());
    }
    let mut passed = true;
    for scenario in &scenarios {
        for side in [Side::Terminal, Side::Window] {
            match play(&stage, side, scenario) {
                Ok(()) => println!("ok    {}  {}", scenario.name, side.name()),
                Err(why) => {
                    passed = false;
                    println!("FAIL  {}  {}\n{why}", scenario.name, side.name());
                }
            }
        }
    }
    Ok(passed)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
