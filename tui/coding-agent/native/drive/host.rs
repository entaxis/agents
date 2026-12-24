//! The terminal client on a pseudo terminal of its own. The keys of the
//! person and of the driver enter it as bytes, and a grid keeps the cells that
//! it draws. A person's terminal, if there is one, shows the same bytes.
use super::{Input, Step, Stroke};
use agents_runtime::native::{
    Result,
    drive::{Order, Reply},
};
use rustix::{
    fs::{Mode, OFlags},
    io::fcntl_dupfd_cloexec,
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    stdio::{dup2_stdin, dup2_stdout, stdin, stdout},
    termios::{
        OptionalActions, Termios, Winsize, tcgetattr, tcgetwinsize, tcsetattr, tcsetwinsize,
    },
};
use std::{
    fs::File,
    io::{self, Read, Write},
    mem,
    os::fd::AsFd,
    sync::mpsc,
    thread,
    time::Duration,
};
use unicode_width::UnicodeWidthChar;

/// The client's output names the moment of a picture with this sequence. It
/// goes to nobody, and no text of a chat can hold it.
const MARK: &[u8] = b"\x1b_entaxis-drive\x1b\\";
/// Focus reports are off, so no other source sends these two.
const BEGIN: &str = "\x1b[O";
const END: &str = "\x1b[I";

enum Mark {
    Picture(Order),
    End(mpsc::Sender<()>),
}

pub(in crate::native) struct Host {
    master: File,
    keys: mpsc::Sender<Vec<u8>>,
    marks: mpsc::Sender<Mark>,
    input: File,
    output: File,
    /// The mode of the person's terminal before this client.
    mode: Option<Termios>,
}

/// The size of the terminal that the client draws on. Crossterm asks
/// `/dev/tty`, and that can be another terminal than the standard output.
pub(in crate::native) fn size() -> io::Result<(u16, u16)> {
    let size = tcgetwinsize(stdout())?;
    Ok((size.ws_col, size.ws_row))
}

fn unavailable<E>(_: E) -> String {
    "No pseudo terminal for remote control".into()
}

impl Host {
    /// `person` tells whether the standard streams are a person's terminal.
    pub fn open(person: bool) -> Result<Self> {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC)
            .map_err(unavailable)?;
        grantpt(&master).map_err(unavailable)?;
        unlockpt(&master).map_err(unavailable)?;
        let path = ptsname(&master, Vec::new()).map_err(unavailable)?;
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        let slave = rustix::fs::open(path.as_c_str(), flags, Mode::empty()).map_err(unavailable)?;
        let master = File::from(master);
        let input = File::from(fcntl_dupfd_cloexec(stdin(), 3).map_err(unavailable)?);
        let output = File::from(fcntl_dupfd_cloexec(stdout(), 3).map_err(unavailable)?);
        let raw = |of: &dyn AsFd| -> Result<Termios> {
            let old = tcgetattr(of.as_fd()).map_err(unavailable)?;
            let mut new = old.clone();
            new.make_raw();
            tcsetattr(of.as_fd(), OptionalActions::Now, &new).map_err(unavailable)?;
            Ok(old)
        };
        raw(&slave)?;
        let size = if person {
            tcgetwinsize(&output).map_err(unavailable)?
        } else {
            cells(120, 40)
        };
        tcsetwinsize(&master, size).map_err(unavailable)?;

        let (keys, typed) = mpsc::channel::<Vec<u8>>();
        let mut writer = master.try_clone().map_err(unavailable)?;
        thread::spawn(move || {
            while let Ok(bytes) = typed.recv() {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
        });
        let (marks, named) = mpsc::channel();
        let reader = master.try_clone().map_err(unavailable)?;
        let screen = if person {
            Some(output.try_clone().map_err(unavailable)?)
        } else {
            None
        };
        thread::spawn(move || watch(reader, screen, &named));

        let host = Self {
            master,
            keys,
            marks,
            mode: if person { Some(raw(&input)?) } else { None },
            input,
            output,
        };
        dup2_stdin(&slave).map_err(unavailable)?;
        dup2_stdout(&slave).map_err(unavailable)?;
        if person {
            let mut input = host.input.try_clone().map_err(unavailable)?;
            let keys = host.keys.clone();
            thread::spawn(move || {
                let mut bytes = [0; 1024];
                while let Ok(n @ 1..) = input.read(&mut bytes) {
                    let bytes: &[u8] = match &bytes[..n] {
                        // The client reads a lone Esc and the next key as one.
                        b"\x1b" => b"\x1b[27u",
                        b"\x1b[I" | b"\x1b[O" => continue,
                        other => other,
                    };
                    if keys.send(bytes.to_vec()).is_err() {
                        break;
                    }
                }
            });
        }
        Ok(host)
    }

    /// Ends the sleep of the client.
    pub fn wake(&self) -> impl Fn() + Clone + Send + 'static {
        let keys = self.keys.clone();
        move || {
            let _ = keys.send(END.into());
        }
    }

    /// The person's terminal has a new size.
    pub fn follow(&self) {
        if self.mode.is_some()
            && let Ok(size) = tcgetwinsize(&self.output)
        {
            let _ = tcsetwinsize(&self.master, size);
        }
    }

    pub fn perform(&self, step: Step) -> Result<()> {
        match step {
            Step::Picture(order) => self.mark(Mark::Picture(order)),
            Step::Enter(inputs) => {
                let mut bytes = String::from(BEGIN);
                for input in &inputs {
                    if let Input::Size { width, height } = input {
                        self.resize(*width, *height)?;
                    } else {
                        bytes.push_str(&sequence(input));
                    }
                }
                bytes.push_str(END);
                self.keys.send(bytes.into()).map_err(unavailable)
            }
        }
    }

    fn resize(&self, width: i64, height: i64) -> Result<()> {
        if self.mode.is_some() {
            return Err("The person's terminal keeps its size".into());
        }
        let (Ok(width @ 16..=500), Ok(height @ 8..=200)) =
            (u16::try_from(width), u16::try_from(height))
        else {
            return Err("A terminal has 16 to 500 columns and 8 to 200 rows".into());
        };
        tcsetwinsize(&self.master, cells(width, height)).map_err(unavailable)
    }

    fn mark(&self, mark: Mark) -> Result<()> {
        self.marks.send(mark).map_err(unavailable)?;
        let mut out = io::stdout().lock();
        out.write_all(MARK)
            .and_then(|_| out.flush())
            .map_err(unavailable)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // The last cells and modes reach the person's terminal first.
        let (send, done) = mpsc::channel();
        if self.mark(Mark::End(send)).is_ok() {
            let _ = done.recv_timeout(Duration::from_secs(2));
        }
        let _ = dup2_stdin(&self.input);
        let _ = dup2_stdout(&self.output);
        if let Some(mode) = &self.mode {
            let _ = tcsetattr(&self.input, OptionalActions::Now, mode);
        }
    }
}

fn cells(width: u16, height: u16) -> Winsize {
    Winsize {
        ws_row: height,
        ws_col: width,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

/// What a terminal sends for the input of a person.
fn sequence(input: &Input) -> String {
    match input {
        // Ctrl+J is the new line of the editor, and Enter sends the draft.
        Input::Text(text) => text.clone(),
        Input::Click { x, y } => {
            let (x, y) = (x + 1, y + 1);
            format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m")
        }
        Input::Wheel { up } => format!("\x1b[<{};1;1M", if *up { 64 } else { 65 }),
        Input::Key(stroke) => pressed(stroke),
        Input::Size { .. } => String::new(),
    }
}

fn pressed(stroke: &Stroke) -> String {
    let mods = 1 + i32::from(stroke.shift) + 4 * i32::from(stroke.ctrl);
    let letter = |end: char| match mods {
        1 => format!("\x1b[{end}"),
        _ => format!("\x1b[1;{mods}{end}"),
    };
    let number = |n: i32| match mods {
        1 => format!("\x1b[{n}~"),
        _ => format!("\x1b[{n};{mods}~"),
    };
    match stroke.key.as_str() {
        "Enter" if mods == 1 => "\r".into(),
        "Tab" if mods == 1 => "\t".into(),
        "Backspace" if mods == 1 => "\x7f".into(),
        "Enter" => format!("\x1b[13;{mods}u"),
        "Tab" => format!("\x1b[9;{mods}u"),
        "Backspace" => format!("\x1b[127;{mods}u"),
        "Esc" => format!("\x1b[27;{mods}u"),
        "Up" => letter('A'),
        "Down" => letter('B'),
        "Right" => letter('C'),
        "Left" => letter('D'),
        "End" => letter('F'),
        "Home" => letter('H'),
        "Delete" => number(3),
        "PageUp" => number(5),
        "PageDown" => number(6),
        "F2" => "\x1bOQ".into(),
        "F3" => "\x1bOR".into(),
        "F4" => "\x1bOS".into(),
        "F5" => "\x1b[15~".into(),
        "F6" => "\x1b[17~".into(),
        // A letter comes with Ctrl only.
        key => key
            .bytes()
            .map(|c| char::from(c & 0x1f))
            .collect::<String>(),
    }
}

/// Keep the cells and pass the bytes on to the person until the client ends.
fn watch(mut client: File, mut screen: Option<File>, marks: &mpsc::Receiver<Mark>) {
    let mut grid = Grid::default();
    let mut bytes = [0; 8192];
    while let Ok(n @ 1..) = client.read(&mut bytes) {
        let mut shown = Vec::with_capacity(n);
        for &byte in &bytes[..n] {
            if !grid.feed(byte, &mut shown) {
                continue;
            }
            if let Some(screen) = &mut screen {
                let _ = screen.write_all(&mem::take(&mut shown));
            }
            match marks.recv() {
                Ok(Mark::Picture(order)) => {
                    let size = tcgetwinsize(&client).unwrap_or(cells(120, 40));
                    let cells = grid.text(size.ws_col.into(), size.ws_row.into());
                    order.answer(Reply::Cells(cells));
                }
                Ok(Mark::End(done)) => {
                    let _ = done.send(());
                    return;
                }
                Err(_) => return,
            }
        }
        if let Some(screen) = &mut screen {
            let _ = screen.write_all(&shown);
        }
    }
}

/// The cells of a terminal, for the sequences that this client writes.
#[derive(Default)]
struct Grid {
    rows: Vec<Vec<String>>,
    row: usize,
    col: usize,
    /// A character or an escape sequence that is not complete yet.
    part: Vec<u8>,
}

impl Grid {
    /// Returns true for the mark. Everything else is also added to `shown`.
    fn feed(&mut self, byte: u8, shown: &mut Vec<u8>) -> bool {
        self.part.push(byte);
        let whole = match self.part.as_slice() {
            [0x1b] | [0x1b, b'[' | b']' | b'_' | b'P'] => false,
            [0x1b, b'[', ..] => (0x40..=0x7e).contains(&byte),
            [0x1b, b']' | b'_' | b'P', ..] => byte == 7 || self.part.ends_with(b"\x1b\\"),
            [0x1b, ..] => true,
            part => part.len() == 4 || str::from_utf8(part).is_ok(),
        };
        if !whole {
            return false;
        }
        let part = mem::take(&mut self.part);
        if part == MARK {
            return true;
        }
        match part.as_slice() {
            [0x1b, b'[', values @ .., end] => {
                self.control(str::from_utf8(values).unwrap_or_default(), *end)
            }
            [0x1b, ..] => {}
            b"\r" => self.col = 0,
            b"\n" => self.row += 1,
            text => {
                for c in str::from_utf8(text).unwrap_or("�").chars() {
                    self.put(c);
                }
            }
        }
        shown.extend(part);
        false
    }

    fn control(&mut self, values: &str, end: u8) {
        match (end, values) {
            (b'H', _) => {
                let mut at = values
                    .split(';')
                    .map(|v| v.parse().unwrap_or(1usize).max(1) - 1);
                self.row = at.next().unwrap_or(0);
                self.col = at.next().unwrap_or(0);
            }
            (b'K', "2") => {
                if let Some(row) = self.rows.get_mut(self.row) {
                    row.clear();
                }
            }
            (b'J', "2") | (b'h' | b'l', "?1049") => self.rows.clear(),
            _ => {}
        }
    }

    fn put(&mut self, c: char) {
        let Some(width) = c.width() else {
            return;
        };
        if self.rows.len() <= self.row {
            self.rows.resize(self.row + 1, Vec::new());
        }
        let row = &mut self.rows[self.row];
        if width == 0 {
            if let Some(cell) = self.col.checked_sub(1).and_then(|at| row.get_mut(at)) {
                cell.push(c);
            }
            return;
        }
        if row.len() < self.col + width {
            row.resize(self.col + width, " ".into());
        }
        row[self.col] = c.into();
        for cell in &mut row[self.col + 1..self.col + width] {
            cell.clear();
        }
        self.col += width;
    }

    fn text(&self, cols: usize, rows: usize) -> String {
        let line = |row: &Vec<String>| row.iter().take(cols).cloned().collect::<String>();
        let lines: Vec<_> = self
            .rows
            .iter()
            .take(rows)
            .map(|row| line(row).trim_end().to_owned())
            .collect();
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_keeps_the_cells_and_hides_the_mark() {
        let mut grid = Grid::default();
        let mut shown = Vec::new();
        let mut marks = 0;
        let first =
            "\x1b[?1049h\x1b[?25l\x1b[2;3H\x1b[2K\x1b[38;5;2mA 日e\u{301}x\x1b[0m\x1b[1;1Htop";
        let second = "\x1b[2;4H\x1b[2K\x1b[2;4Hnew";
        for part in [first.as_bytes(), MARK, second.as_bytes()] {
            for &byte in part {
                marks += usize::from(grid.feed(byte, &mut shown));
            }
            if marks == 0 {
                assert_eq!(grid.text(80, 24), "top\n  A 日e\u{301}x");
                assert_eq!(grid.text(3, 1), "top");
            }
        }
        assert_eq!(marks, 1);
        assert_eq!(grid.text(80, 24), "top\n   new");
        assert_eq!(shown, format!("{first}{second}").as_bytes());
    }

    #[test]
    fn keys_have_the_bytes_of_a_terminal() {
        let bytes = |name: &str| pressed(&super::super::stroke(name).unwrap());
        for (name, wanted) in [
            ("Enter", "\r"),
            ("Shift+Enter", "\x1b[13;2u"),
            ("Esc", "\x1b[27;1u"),
            ("Ctrl+Y", "\x19"),
            ("Ctrl+End", "\x1b[1;5F"),
            ("Up", "\x1b[A"),
            ("PageUp", "\x1b[5~"),
            ("F4", "\x1bOS"),
            ("F5", "\x1b[15~"),
            ("F6", "\x1b[17~"),
        ] {
            assert_eq!(bytes(name), wanted, "{name}");
        }
        let click = sequence(&Input::Click { x: 0, y: 4 });
        assert_eq!(click, "\x1b[<0;1;5M\x1b[<0;1;5m");
    }
}
