//! Linux terminal I/O and binding to the generated client. The view and key policy live in view.spec.
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use agents::*;
use agents_runtime::{Command, Error, Request, Result, send};
use clap::Parser;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use serde::Deserialize;

#[derive(Parser)]
#[command(about = "Attach to a local recorded coding task")]
struct Client {
    #[arg(long)]
    store: PathBuf,
    /// Run to open or create.
    run: String,
    /// Write one plain-text view, leaving the run unchanged.
    #[arg(long)]
    print: bool,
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
    intent: Intent,
    busy: bool,
    prompt: String,
}

fn key(name: &str) -> Str_ {
    name.as_bytes().to_vec().into()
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
        params.insert(key("run"), ValText(&key(run)));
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
        serde_json::from_slice(&V2_ToJson(&frame, &Vec::new(), true)).map_err(|_| Error::Model)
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

impl Client {
    fn request(&self, command: Command) -> Result<String> {
        send(
            &self.store,
            &Request {
                run: self.run.clone(),
                command,
            },
        )
    }

    fn refresh(&self, view: &mut View) -> Result<Frame> {
        match self.request(Command::Snapshot {}) {
            Ok(raw) => view.fire("attach", "snapshot", V2_Of(&raw.into_bytes().into(), 0))?,
            Err(Error::Refused(reason))
                if reason == "unknown run" && view.frame()?.revision == 0 => {}
            Err(e) => return Err(e),
        }
        view.frame()
    }

    fn submit(&self, frame: &Frame) -> Result<()> {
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
                since: expected,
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
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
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
    put(&frame.prompt, &Tone::Plain);
    put("", &Tone::Quiet);
    for row in &frame.rows {
        put(&row.text, &row.tone);
    }
    lines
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
    let height = (rows as usize).saturating_sub(footer.len() + 1);
    let lines = lines(frame, width);
    *scroll = (*scroll).min(lines.len().saturating_sub(height));
    let mut out = io::stdout().lock();
    queue!(out, MoveTo(0, 0), Clear(ClearType::All))?;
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
    queue!(out, ResetColor)?;
    out.flush()?;
    Ok(())
}

fn action(key: KeyEvent) -> Option<&'static str> {
    match key.code {
        KeyCode::Enter => Some("enter"),
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Some("quit"),
        KeyCode::Char('s') => Some("step"),
        KeyCode::Char('d') | KeyCode::Tab => Some("inspect"),
        KeyCode::Char('c') => Some("cancel"),
        KeyCode::Char('y') => Some("confirm"),
        KeyCode::Char('q') => Some("quit"),
        KeyCode::Char('n') | KeyCode::Esc => Some("escape"),
        _ => None,
    }
}

fn run(client: Client) -> Result<()> {
    let mut view = View::open(&client.run)?;
    let mut frame = client.refresh(&mut view)?;
    if client.print || !io::stdout().is_terminal() {
        for (line, _) in lines(&frame, 100) {
            println!("{line}");
        }
        return Ok(());
    }
    let _guard = Terminal::enter()?;
    let mut scroll: usize = 0;
    loop {
        draw(&frame, &mut scroll)?;
        if frame.busy && !event::poll(Duration::from_millis(100))? {
            frame = client.refresh(&mut view)?;
            continue;
        }
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                KeyCode::Up => scroll = scroll.saturating_sub(1),
                KeyCode::Down => scroll = scroll.saturating_add(1),
                KeyCode::Char('r') => frame = client.refresh(&mut view)?,
                _ => {
                    if let Some(name) = action(key) {
                        frame = view.press(name)?;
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
                        scroll = 0;
                    }
                }
            }
        }
    }
}

fn main() -> ExitCode {
    match run(Client::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
