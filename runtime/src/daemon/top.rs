//! Read-only terminal binding for the same committed rows as list and status.
use agents_runtime::{Action, Backend, Result, RunState, RunSummary, Stage, list};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::time::{Duration, Instant};

fn read_runs(store: &Path) -> Result<Vec<RunSummary>> {
    let mut runs = Vec::new();
    let mut after = None;
    loop {
        let page = list(store, after.as_deref())?;
        runs.extend(page.runs);
        after = page.next;
        if after.is_none() {
            return Ok(runs);
        }
    }
}

fn line(row: &RunSummary, width: usize) -> String {
    let state = match row.state {
        RunState::Running => "running",
        RunState::Paused => "paused",
        RunState::Blocked => "blocked",
        RunState::Completed => "completed",
        RunState::Failed => "failed",
        RunState::Cancelled => "cancelled",
    };
    let action = match row.action {
        Some(Action::Baseline) => "baseline",
        Some(Action::CheckBaseline) => "checkBaseline",
        Some(Action::Propose) => "propose",
        Some(Action::Stage) => "stage",
        Some(Action::Verify) => "verify",
        Some(Action::CheckPatch) => "checkPatch",
        Some(Action::Finish) => "finish",
        None => "-",
    };
    let stage = match row.stage {
        Stage::Ready => "ready",
        Stage::Dispatched => "dispatched",
        Stage::Received => "received",
    };
    let backend = match row.backend {
        Backend::Recorded => "recorded",
    };
    let name = if row.run.len() > width {
        format!("{}~", &row.run[..width - 1])
    } else {
        row.run.clone()
    };
    let flag = if row.unresolved { "!" } else { "" };
    let verified = if row.verified { "yes" } else { "no" };
    format!(
        "{name:<width$} {:>4} {state:<9}{flag:1} {action:<13} {stage:<10} {:>5} {:>5}  {backend:<8} {verified}",
        row.revision, row.model_turns, row.tool_replies,
    )
}

fn heading(width: usize) -> String {
    format!(
        "{:<width$}  REV STATE      ACTION        STAGE      TURNS TOOLS  BACKEND  VERIFIED",
        "RUN"
    )
}

fn column(runs: &[RunSummary]) -> usize {
    runs.iter()
        .map(|row| row.run.len())
        .max()
        .unwrap_or(0)
        .max(4)
}

fn snapshot(runs: &[RunSummary]) -> Result<()> {
    let width = column(runs);
    let mut out = io::stdout().lock();
    writeln!(out, "{}", heading(width))?;
    if runs.is_empty() {
        writeln!(out, "No runs")?;
    }
    for row in runs {
        writeln!(out, "{}", line(row, width))?;
    }
    if runs.iter().any(|row| row.unresolved) {
        writeln!(out, "! awaiting a missing receipt")?;
    }
    Ok(())
}

struct Screen;

impl Screen {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn draw(runs: &[RunSummary], scroll: &mut usize) -> Result<()> {
    let (cols, rows) = terminal::size()?;
    let max = cols.saturating_sub(1) as usize;
    let visible = rows.saturating_sub(3) as usize;
    *scroll = (*scroll).min(runs.len().saturating_sub(visible));
    let width = column(runs).min(max.saturating_sub(42).max(4));
    let mut out = io::stdout().lock();
    queue!(out, Clear(ClearType::All))?;
    let mut write_line = |index: u16, color: Color, mut value: String| -> io::Result<()> {
        if index < rows {
            // Every label and validated run ID is ASCII.
            value.truncate(max);
            queue!(
                out,
                MoveTo(0, index),
                SetForegroundColor(color),
                Print(value)
            )?;
        }
        Ok(())
    };
    let total = runs.len();
    let active = runs
        .iter()
        .filter(|row| row.state == RunState::Running)
        .count();
    let paused = runs
        .iter()
        .filter(|row| row.state == RunState::Paused)
        .count();
    write_line(
        0,
        Color::Cyan,
        format!("Entaxis Agents   {total} runs   {active} running   {paused} paused"),
    )?;
    write_line(1, Color::DarkGrey, heading(width))?;
    if runs.is_empty() {
        write_line(2, Color::White, "No runs".into())?;
    }
    for (index, row) in runs.iter().skip(*scroll).take(visible).enumerate() {
        let color = match row.state {
            _ if row.unresolved => Color::Red,
            RunState::Failed | RunState::Blocked => Color::Red,
            RunState::Running => Color::Cyan,
            RunState::Completed => Color::Green,
            RunState::Paused | RunState::Cancelled => Color::White,
        };
        write_line(index as u16 + 2, color, line(row, width))?;
    }
    write_line(
        rows.saturating_sub(1),
        Color::DarkGrey,
        "Up/Down  [r] Refresh  [q] Detach  ! missing receipt".into(),
    )?;
    out.flush()?;
    Ok(())
}

pub fn show(store: &Path, once: bool) -> Result<()> {
    let mut runs = read_runs(store)?;
    if once || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        return snapshot(&runs);
    }
    let _guard = Screen::enter()?;
    let tick = Duration::from_millis(500);
    let mut next = Instant::now() + tick;
    let mut scroll = 0usize;
    draw(&runs, &mut scroll)?;
    loop {
        let remaining = next.saturating_duration_since(Instant::now());
        if remaining.is_zero() || !event::poll(remaining)? {
            let fresh = read_runs(store)?;
            next = Instant::now() + tick;
            if fresh == runs {
                continue;
            }
            runs = fresh;
        } else {
            match event::read()? {
                Event::Resize(..) => {}
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        return Ok(());
                    }
                    KeyCode::Char('r') => runs = read_runs(store)?,
                    KeyCode::Up => scroll = scroll.saturating_sub(1),
                    KeyCode::Down => scroll = scroll.saturating_add(1),
                    KeyCode::Home => scroll = 0,
                    KeyCode::End => scroll = runs.len(),
                    _ => continue,
                },
                _ => continue,
            }
        }
        draw(&runs, &mut scroll)?;
    }
}
