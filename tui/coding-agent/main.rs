//! Linux terminal I/O and binding to the generated client. The Spec model owns editing, commands and dialogue.
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use agents::{V2_Val as Val, *};
use agents_runtime::{Command, Error, Host, Request, Result, send};
use clap::Parser;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use serde::Deserialize;

#[cfg(feature = "native")]
mod native;

#[derive(Parser)]
#[command(about = "Chat with a coding agent or attach to a recorded run")]
#[cfg_attr(
    feature = "native",
    command(
        after_help = "coding-agent drive NAME --help  Use a client that runs with --drive NAME"
    )
)]
struct Options {
    #[cfg(feature = "native")]
    #[command(flatten)]
    native: native::NativeOptions,
    /// Connect to an existing host. Omit for a standalone recorded chat.
    #[arg(long)]
    store: Option<PathBuf>,
    /// Run to open or create.
    #[arg(default_value = "fix")]
    run: String,
    /// Open an attached run in chat mode.
    #[arg(long)]
    chat: bool,
    /// Write one plain-text view, leaving the run unchanged.
    #[arg(long)]
    print: bool,
    /// Summarize one or more exported JSON trace files or directories and exit.
    #[cfg(feature = "native")]
    #[arg(long, num_args = 1..)]
    trace_report: Vec<PathBuf>,
    /// Connect configured MCP servers, print their allowlisted tools and exit
    #[cfg(feature = "native")]
    #[arg(long)]
    mcp_list: bool,
    /// Call one allowlisted MCP tool on a configured server and exit
    #[cfg(feature = "native")]
    #[arg(long, num_args = 2..=3, value_names = ["SERVER", "TOOL", "JSON"])]
    mcp_call: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Intent {
    Idle,
    Start,
    PauseAtStart,
    Resume,
    Step,
    Cancel,
    Interrupt,
    Detach,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Tone {
    Heading,
    Plain,
    Quiet,
    Good,
    Bad,
    Pending,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    text: String,
    tone: Tone,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    title: String,
    banner: Row,
    rows: Vec<Row>,
    keys: String,
    revision: i64,
    asked: i64,
    intent: Intent,
    busy: bool,
    prompt: String,
    chat: bool,
    editing: bool,
    draft: Draft,
    replies: Vec<Row>,
}

fn key(name: &str) -> Str_ {
    name.as_bytes().to_vec().into()
}

fn text_val(s: &str) -> Val {
    Val {
        kind: key("text"),
        s: key(s),
        ..Default::default()
    }
}

struct View {
    model: coding_Terminal,
    world: V2_W,
    handle: V2_H,
}

impl View {
    fn open(run: &str) -> Result<Self> {
        let world = V2_World();
        let handle = V2_None();
        let mut params = Map_::default();
        params.insert(key("run"), text_val(run));
        let model = coding_Terminal_New(&params, &Map_::default(), &world, &handle);
        let valid = coding_Terminal_Let(&model, &key("valid"), &world, &handle);
        if &*valid.kind != b"bool" || !valid.b {
            return Err(Error::Invalid);
        }
        Ok(Self {
            model,
            world,
            handle,
        })
    }

    fn fire(&mut self, op: &str, name: &str, arg: Val) -> Result<()> {
        let mut args = Map_::default();
        args.insert(key(name), arg);
        let facts = Map_::default();
        let call = coding_Terminal_Call(
            &self.model,
            &key(op),
            &facts,
            &args,
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*call.outcome != b"moved" {
            return Err(Error::Incompatible);
        }
        let check = coding_Terminal_Check(
            &call.next,
            &facts,
            true,
            &key(op),
            &args,
            &call.after,
            &self.world,
            &self.handle,
        );
        if !check.violations.is_empty() || !check.unknown.is_empty() || !check.open.is_empty() {
            return Err(Error::Model);
        }
        self.model = call.next;
        Ok(())
    }

    fn frame(&self) -> Result<Frame> {
        let frame = coding_Terminal_Let(&self.model, &key("frame"), &self.world, &self.handle);
        serde_json::from_slice(&V2_ToJson(&frame, &Default::default(), true))
            .map_err(|_| Error::Model)
    }

    fn input(&mut self, op: &str, text: &str) -> Result<Frame> {
        self.fire(op, "text", text_val(text))?;
        self.frame()
    }

    fn press(&mut self, name: &str) -> Result<Frame> {
        let value = Val {
            kind: key("member"),
            s: key(&format!("coding::Key.{name}")),
            ..Default::default()
        };
        self.fire("press", "key", value)?;
        self.frame()
    }
}

enum Connection {
    Attached(PathBuf),
    Standalone(Host),
}

struct Client {
    run: String,
    connection: Connection,
}

impl Client {
    fn request(&mut self, command: Command) -> Result<String> {
        let request = Request {
            run: self.run.clone(),
            command,
        };
        match &mut self.connection {
            Connection::Attached(root) => send(root, &request),
            Connection::Standalone(host) => host.submit(&request),
        }
    }

    fn refresh(&mut self, view: &mut View) -> Result<Frame> {
        match self.request(Command::Snapshot {}) {
            Ok(raw) => view.fire("attach", "snapshot", V2_Of(&raw.into_bytes().into(), 0))?,
            Err(Error::Missing) if view.frame()?.revision == 0 => {}
            Err(Error::Refused(reason))
                if reason == "unknown run" && view.frame()?.revision == 0 => {}
            Err(e) => return Err(e),
        }
        view.frame()
    }

    fn submit(&mut self, frame: &Frame) -> Result<()> {
        let expected = frame.revision;
        // Different clients can submit different actions against the same revision.
        let mut bytes = [0; 16];
        getrandom::getrandom(&mut bytes).map_err(|_| Error::Unavailable)?;
        let request = format!("ui-{:032x}", u128::from_le_bytes(bytes));
        let command = match frame.intent {
            Intent::Start | Intent::PauseAtStart => Command::Start {
                request,
                expected,
                prompt: frame.prompt.clone(),
                paused: matches!(frame.intent, Intent::PauseAtStart),
            },
            Intent::Step | Intent::Resume => Command::Resume {
                request,
                expected,
                single: matches!(frame.intent, Intent::Step),
            },
            Intent::Interrupt => Command::Interrupt {
                request,
                since: frame.asked,
            },
            Intent::Cancel => Command::Cancel { request, expected },
            _ => return Ok(()),
        };
        self.request(command).map(|_| ())
    }
}

struct Terminal;
impl Terminal {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Terminal;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            Hide
        )?;
        Ok(guard)
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            ResetColor,
            Show,
            DisableBracketedPaste,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

fn color(tone: &Tone) -> Color {
    match tone {
        Tone::Heading => Color::Cyan,
        Tone::Plain => Color::Reset,
        Tone::Quiet => Color::Grey,
        Tone::Good => Color::Green,
        Tone::Bad => Color::Red,
        Tone::Pending => Color::Yellow,
    }
}

fn lines(frame: &Frame, width: usize) -> Vec<(String, Color)> {
    let mut lines = Vec::new();
    let mut put = |text: &str, tone: &Tone| {
        let clean: Vec<_> = text.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            lines.push((String::new(), Color::Reset));
        }
        for chunk in clean.chunks(width.max(1)) {
            lines.push((chunk.iter().collect(), color(tone)));
        }
    };
    put(&frame.title, &Tone::Heading);
    put(&frame.banner.text, &frame.banner.tone);
    if !frame.chat {
        put(&frame.prompt, &Tone::Plain);
    }
    put("", &Tone::Quiet);
    for row in frame.rows.iter().chain(&frame.replies) {
        put(&row.text, &row.tone);
    }
    lines
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    text: String,
    cursor: usize,
    invalid: bool,
}

impl Draft {
    fn visible(&self, width: usize) -> (&str, usize) {
        if self.invalid {
            let warning = "Ctrl+U clears. Use one ASCII line, up to 256.";
            return (&warning[..width.min(warning.len())], 0);
        }
        let start = self
            .cursor
            .saturating_sub(width.saturating_sub(1))
            .min(self.text.len());
        (
            &self.text[start..(start + width).min(self.text.len())],
            self.cursor - start,
        )
    }
}

fn draw(frame: &Frame, scroll: &mut usize) -> Result<()> {
    let (cols, rows) = terminal::size()?;
    let width = cols.saturating_sub(3).max(1) as usize;
    let mut footer = vec![String::new()];
    for label in frame.keys.split("  ").filter(|s| !s.is_empty()) {
        let line = footer.last_mut().expect("at least one line");
        if !line.is_empty() && line.len() + 2 + label.len() <= width {
            line.push_str("  ");
            line.push_str(label);
        } else {
            for part in label.as_bytes().chunks(width) {
                let part = String::from_utf8_lossy(part);
                if footer[0].is_empty() {
                    footer[0].push_str(&part);
                } else {
                    footer.push(part.into_owned());
                }
            }
        }
    }
    footer.truncate((rows as usize).saturating_sub(2));
    let height = (rows as usize).saturating_sub(footer.len() + 1);
    let lines = lines(frame, width);
    *scroll = (*scroll).min(lines.len().saturating_sub(height));
    let mut out = io::stdout().lock();
    queue!(out, Hide, MoveTo(0, 0), Clear(ClearType::All))?;
    for (n, (line, shade)) in lines.iter().skip(*scroll).take(height).enumerate() {
        queue!(
            out,
            MoveTo(1, n as u16),
            SetForegroundColor(*shade),
            Print(line)
        )?;
    }
    let bottom = (rows as usize).saturating_sub(footer.len());
    for (n, text) in footer.iter().take(rows as usize).enumerate() {
        queue!(
            out,
            MoveTo(1, (bottom + n) as u16),
            SetForegroundColor(Color::Cyan),
            Print(text)
        )?;
    }
    if frame.editing && rows > 0 && cols >= 5 {
        let (text, cursor) = frame.draft.visible(width.saturating_sub(2));
        let y = bottom.saturating_sub(1) as u16;
        queue!(
            out,
            MoveTo(1, y),
            SetForegroundColor(Color::Cyan),
            Print("> "),
            ResetColor,
            Print(text),
            MoveTo((cursor + 3) as u16, y),
            Show
        )?;
    }
    queue!(out, ResetColor)?;
    out.flush()?;
    Ok(())
}

fn action(key: KeyEvent) -> Option<&'static str> {
    match key.code {
        KeyCode::Enter => Some("enter"),
        KeyCode::Backspace => Some("backspace"),
        KeyCode::Delete => Some("delete"),
        KeyCode::Home => Some("home"),
        KeyCode::End => Some("end"),
        KeyCode::Left => Some("left"),
        KeyCode::Right => Some("right"),
        KeyCode::Char('i') => Some("chat"),
        KeyCode::Char('s') => Some("step"),
        KeyCode::Char('d') | KeyCode::Tab => Some("inspect"),
        KeyCode::Char('c') => Some("cancel"),
        KeyCode::Char('y') => Some("confirm"),
        KeyCode::Char('q') => Some("quit"),
        KeyCode::Char('n') | KeyCode::Esc => Some("escape"),
        _ => None,
    }
}

fn run(options: Options) -> Result<()> {
    let mut view = View::open(&options.run)?;
    if options.chat || options.store.is_none() {
        view.press("chat")?;
    }
    let connection = match options.store {
        Some(path) => Connection::Attached(path),
        None => {
            let home = std::env::home_dir().ok_or(Error::Unavailable)?;
            let root = home.join(".local/share/entaxis/agents-demo/data");
            Connection::Standalone(Host::open(&root)?)
        }
    };
    let mut client = Client {
        run: options.run,
        connection,
    };
    let mut frame = client.refresh(&mut view)?;
    if options.print || !io::stdout().is_terminal() {
        for (line, _) in lines(&frame, 100) {
            println!("{line}");
        }
        return Ok(());
    }

    let _guard = Terminal::enter()?;
    let mut scroll: usize = 0;
    let tick = Duration::from_millis(100);
    let mut next = Instant::now() + tick;
    loop {
        draw(&frame, &mut scroll)?;
        let remaining = next.saturating_duration_since(Instant::now());
        if frame.busy && (remaining.is_zero() || !event::poll(remaining)?) {
            if let Connection::Standalone(host) = &mut client.connection {
                host.drive_run(&client.run)?;
            }
            frame = client.refresh(&mut view)?;
            next = Instant::now() + tick;
            continue;
        }
        let was_busy = frame.busy;
        let key = match event::read()? {
            Event::Paste(text) => {
                frame = view.input("paste", &text)?;
                continue;
            }
            Event::Key(key) if key.kind == KeyEventKind::Press => key,
            _ => continue,
        };
        match key.code {
            KeyCode::Up => {
                scroll = scroll.saturating_sub(1);
                continue;
            }
            KeyCode::Down => {
                scroll = scroll.saturating_add(1);
                continue;
            }
            KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
                frame = view.press("quit")?
            }
            KeyCode::Char('u') if frame.editing && key.modifiers == KeyModifiers::CONTROL => {
                frame = view.press("clear")?;
            }
            KeyCode::Char(c) if frame.editing && key.modifiers == KeyModifiers::SHIFT => {
                frame = view.input("insert", &c.to_string())?;
                continue;
            }
            _ if !key.modifiers.is_empty() => continue,
            KeyCode::Char(c) if frame.editing => {
                frame = view.input("insert", &c.to_string())?;
                continue;
            }
            KeyCode::Tab if frame.editing => frame = view.press("suggest")?,
            KeyCode::Enter if frame.editing => {
                client.refresh(&mut view)?;
                frame = view.press("enter")?;
            }
            KeyCode::Char('r') => {
                frame = client.refresh(&mut view)?;
                continue;
            }
            _ => {
                let Some(name) = action(key) else {
                    continue;
                };
                frame = view.press(name)?;
            }
        }
        match frame.intent {
            Intent::Detach => return Ok(()),
            Intent::Idle => {}
            _ => {
                match client.submit(&frame) {
                    Ok(()) => {}
                    Err(Error::Refused(reason))
                        if matches!(
                            reason.as_str(),
                            "stale" | "already-started" | "not-running"
                        ) => {}
                    Err(e) => return Err(e),
                }
                frame = client.refresh(&mut view)?;
            }
        }
        if !was_busy && frame.busy {
            next = Instant::now() + tick;
        }
        scroll = if frame.chat { usize::MAX } else { 0 };
    }
}

#[cfg(feature = "native")]
fn effective_args(raw: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    let Some(first) = raw.first() else {
        return raw;
    };
    let binary = std::path::Path::new(first)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let rest: Vec<String> = raw
        .iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let Ok(args) = agents_runtime::native::policy::default_cli_args(binary, &rest) else {
        return raw;
    };
    std::iter::once(first.clone())
        .chain(args.into_iter().map(std::ffi::OsString::from))
        .collect()
}

fn main() -> ExitCode {
    #[cfg(feature = "native")]
    {
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().is_some_and(|verb| verb == "drive") {
            return native::hand(arguments);
        }
    }
    #[cfg(feature = "native")]
    let options = Options::parse_from(effective_args(std::env::args_os().collect()));
    #[cfg(not(feature = "native"))]
    let options = Options::parse();
    #[cfg(feature = "native")]
    if !options.trace_report.is_empty() {
        return match native::trace_report(&options.trace_report) {
            Ok(report) => {
                print!("{report}");
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if !options.native.status_report.is_empty() {
        return match native::status_report(&options.native.status_report) {
            Ok(report) => {
                print!("{report}");
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if let Some(ref dir) = options.native.watch {
        return match native::run_watch(dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if !options.native.bus_send.is_empty() {
        return match native::run_bus_send(&options.native.bus_send) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if let Some(ref peer) = options.native.bus_listen {
        return match native::run_bus_listen(peer) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if let Some(path) = &options.native.batch {
        return match native::run_batch(
            path,
            options.native.batch_dry_run,
            options.native.retry_failed,
        ) {
            Ok(report) => {
                print!("{report}");
                ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if let Some(path) = &options.native.from_work {
        return match native::run_from_work(
            path,
            options.native.batch_dry_run,
            options.native.retry_failed,
            options.native.summary_json.as_deref(),
        ) {
            Ok(report) => {
                print!("{report}");
                ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if options.mcp_list {
        return match native::mcp_list(None) {
            Ok(listing) => {
                println!("{listing}");
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if !options.mcp_call.is_empty() {
        let raw = options.mcp_call.get(2).map(String::as_str);
        return match native::mcp_call(None, &options.mcp_call[0], &options.mcp_call[1], raw) {
            Ok(output) => {
                println!("{output}");
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if let Some(url) = &options.native.browse_url {
        return match agents_runtime::native::surf::fetch_markdown(url) {
            Ok(output) => {
                println!("{output}");
                ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "native")]
    if options.native.native {
        return match native::run(options.native, options.print) {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                eprintln!("{}", native::reported(&reason, &reason));
                ExitCode::FAILURE
            }
        };
    }
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(all(test, feature = "native"))]
mod entry_tests {
    use super::*;
    use std::ffi::OsString;

    fn strs(args: Vec<OsString>) -> Vec<String> {
        args.into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn entaxis_window_chat_defaults() {
        let win = strs(effective_args(vec!["entaxis-window".into()]));
        assert!(win.contains(&"--native".to_owned()));
        assert!(win.contains(&"--workspace".to_owned()));
        #[cfg(feature = "gpu")]
        assert!(win.contains(&"--gpu".to_owned()));

        let chat = strs(effective_args(vec!["/usr/local/bin/entaxis-chat".into()]));
        assert_eq!(
            chat,
            vec![
                "/usr/local/bin/entaxis-chat",
                "--native",
                "--workspace",
                "."
            ]
        );

        let custom = strs(effective_args(vec![
            "entaxis-window".into(),
            "--workspace".into(),
            "/tmp/p".into(),
        ]));
        assert_eq!(
            custom
                .iter()
                .filter(|a| a.as_str() == "--workspace")
                .count(),
            1
        );

        let positional_chat = strs(effective_args(vec!["entaxis-chat".into(), "/tmp/p".into()]));
        assert_eq!(
            positional_chat,
            vec!["entaxis-chat", "--native", "--workspace", "/tmp/p"]
        );
        #[cfg(feature = "gpu")]
        {
            let positional_window = strs(effective_args(vec![
                "entaxis-window".into(),
                "/tmp/p".into(),
            ]));
            assert_eq!(
                positional_window,
                vec![
                    "entaxis-window",
                    "--native",
                    "--gpu",
                    "--workspace",
                    "/tmp/p"
                ]
            );
        }

        let help = strs(effective_args(vec![
            "entaxis-window".into(),
            "--help".into(),
        ]));
        assert_eq!(help, vec!["entaxis-window", "--help"]);

        let plain = strs(effective_args(vec!["coding-agent".into()]));
        assert_eq!(plain, vec!["coding-agent"]);
    }

    #[test]
    fn trace_report_bypasses_defaults() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--trace-report".into(),
            "a.json".into(),
            "traces".into(),
        ]));
        assert_eq!(
            args,
            vec!["entaxis-window", "--trace-report", "a.json", "traces"]
        );
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--trace-report=a.json".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--trace-report=a.json"]);

        let options = Options::parse_from(args);
        assert_eq!(
            options.trace_report,
            vec![PathBuf::from("a.json"), PathBuf::from("traces")]
        );
    }

    #[test]
    fn status_report_bypasses_defaults() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--status-report".into(),
            "w1.status.json".into(),
            "workers".into(),
        ]));
        assert_eq!(
            args,
            vec![
                "entaxis-window",
                "--status-report",
                "w1.status.json",
                "workers"
            ]
        );
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--status-report=w1.status.json".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--status-report=w1.status.json"]);

        let options = Options::parse_from(args);
        assert_eq!(
            options.native.status_report,
            vec![PathBuf::from("w1.status.json"), PathBuf::from("workers")]
        );
    }

    #[test]
    fn watch_bypasses_default_gpu_and_workspace_flags() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--watch".into(),
            "/tmp/s".into(),
        ]));
        assert_eq!(args, vec!["entaxis-window", "--watch", "/tmp/s"]);
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--watch=/tmp/s".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--watch=/tmp/s"]);
    }

    #[test]
    fn bus_send_bypasses_defaults() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--bus-send".into(),
            "beta".into(),
            "all done".into(),
        ]));
        assert_eq!(
            args,
            vec!["entaxis-window", "--bus-send", "beta", "all done"]
        );
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--bus-send=beta".into(),
            "all done".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--bus-send=beta", "all done"]);
    }

    #[test]
    fn bus_listen_bypasses_defaults() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--bus-listen".into(),
            "beta".into(),
        ]));
        assert_eq!(args, vec!["entaxis-window", "--bus-listen", "beta"]);
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--bus-listen=beta".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--bus-listen=beta"]);
    }

    #[test]
    fn mcp_list_bypasses_defaults() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--mcp-list".into(),
        ]));
        assert_eq!(args, vec!["entaxis-window", "--mcp-list"]);
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--mcp-list".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--mcp-list"]);

        let options = Options::parse_from(args);
        assert!(options.mcp_list);
    }

    #[test]
    fn mcp_call_bypasses_defaults() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--mcp-call".into(),
            "alpha".into(),
            "ping".into(),
            "{}".into(),
        ]));
        assert_eq!(
            args,
            vec!["entaxis-window", "--mcp-call", "alpha", "ping", "{}"]
        );
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--mcp-call".into(),
            "alpha".into(),
            "ping".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--mcp-call", "alpha", "ping"]);

        let options = Options::parse_from(args);
        assert_eq!(options.mcp_call, vec!["alpha", "ping", "{}"]);
    }

    #[test]
    fn browse_url_flag_parses() {
        let options = Options::parse_from([
            "entaxis-tui",
            "--browse-url",
            "https://entaxis.github.io/agents/",
        ]);
        assert_eq!(
            options.native.browse_url.as_deref(),
            Some("https://entaxis.github.io/agents/")
        );
    }

    #[test]
    fn batch_bypasses_default_gpu_and_workspace_flags() {
        let args = strs(effective_args(vec![
            "entaxis-window".into(),
            "--batch".into(),
            "b.json".into(),
        ]));
        assert_eq!(args, vec!["entaxis-window", "--batch", "b.json"]);
        assert!(!args.iter().any(|arg| arg == "--native"));
        assert!(!args.iter().any(|arg| arg == "--workspace"));
        #[cfg(feature = "gpu")]
        assert!(!args.iter().any(|arg| arg == "--gpu"));

        let chat = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--batch=b.json".into(),
        ]));
        assert_eq!(chat, vec!["entaxis-chat", "--batch=b.json"]);

        let options = Options::parse_from(args);
        assert_eq!(options.native.batch, Some(PathBuf::from("b.json")));

        let options = Options::parse_from(["entaxis-chat", "--batch", "b.json", "--batch-dry-run"]);
        assert_eq!(options.native.batch, Some(PathBuf::from("b.json")));
        assert!(options.native.batch_dry_run);
        assert!(!options.native.shell);

        let from_work = strs(effective_args(vec![
            "entaxis-chat".into(),
            "--from-work".into(),
            "w.json".into(),
            "--batch-dry-run".into(),
        ]));
        assert_eq!(
            from_work,
            vec!["entaxis-chat", "--from-work", "w.json", "--batch-dry-run"]
        );
        let parsed = Options::parse_from(from_work);
        assert_eq!(parsed.native.from_work, Some(PathBuf::from("w.json")));
        assert!(parsed.native.batch_dry_run);
    }

    #[test]
    fn batch_retry_failed_flag_parses() {
        let parsed = Options::parse_from(["entaxis-chat", "--batch", "b.json", "--retry-failed"]);
        assert!(parsed.native.retry_failed);
    }

    #[test]
    fn entaxis_and_tui_entry_defaults() {
        let app = strs(effective_args(vec!["entaxis".into()]));
        assert_eq!(
            app,
            vec!["entaxis", "--native", "--gpu", "--workspace", "."]
        );
        let app_tui = strs(effective_args(vec!["entaxis".into(), "--tui".into()]));
        assert_eq!(app_tui, vec!["entaxis", "--native", "--workspace", "."]);
        let tui = strs(effective_args(vec!["entaxis-tui".into(), "/tmp/p".into()]));
        assert_eq!(
            tui,
            vec!["entaxis-tui", "--native", "--workspace", "/tmp/p"]
        );
    }
}
