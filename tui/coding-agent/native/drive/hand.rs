//! `coding-agent drive NAME …`: one request to a running client from a shell.
use agents_runtime::native::{
    Result,
    drive::{self, Ask, Reply, Sight, Sign},
};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "coding-agent drive",
    about = "See and use a client that was started with --drive NAME"
)]
struct Hand {
    /// The name that the client was started with.
    name: String,
    /// Print the page as JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    act: Act,
}

#[derive(Subcommand)]
enum Act {
    /// Print the page: every message in full, the draft, the chats and the parts.
    Snapshot,
    /// Save the window as a PNG file, or print the cells of the terminal.
    Picture { file: Option<PathBuf> },
    /// Use a part by the name that `snapshot` prints.
    Click { part: String },
    /// Click a point of the window, or a column and row of the terminal.
    Point { x: i64, y: i64 },
    /// Move the selection to a part without using it.
    Focus { part: String },
    /// Type a text into the client.
    Type { text: String },
    /// Press a key, such as Enter, Esc, PageUp, F5 or Ctrl+N.
    Key { key: String },
    /// Turn the wheel, up with a positive number.
    Scroll {
        #[arg(allow_negative_numbers = true)]
        notches: i64,
    },
    /// Resize the window in points, or a terminal without a person in cells.
    Resize { width: i64, height: i64 },
    /// Wait until the page shows a sign: idle, answered, review, unasked,
    /// neutral, latest, earlier, or one of page, focus, theme, draft, text,
    /// lacks, streams, offers, part and chats with a value.
    Wait {
        sign: String,
        value: Option<String>,
        /// The limit in seconds.
        #[arg(long, default_value_t = 60)]
        within: u64,
    },
}

fn sign(name: &str, value: Option<String>) -> Result<Sign> {
    let typed = match (name, value) {
        (_, None) => json!(name),
        ("chats", Some(count)) => {
            json!({name: count.parse::<i64>().map_err(|_| "chats takes a number")?})
        }
        (_, Some(value)) => json!({name: value}),
    };
    serde_json::from_value(typed)
        .map_err(|_| format!("Unknown sign {name:?}, or its value is missing · see wait --help"))
}

/// A reader such as `head` can close the pipe early. That is no failure.
fn print(text: &str) -> Result<()> {
    let mut out = io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn line(sight: &Sight) -> String {
    let text = sight.to_string();
    let end = text.find("\n\n").unwrap_or(text.len());
    text[..end].to_owned()
}

fn send(hand: Hand) -> Result<bool> {
    let socket = drive::socket(&drive::runtime()?, &hand.name)?;
    let whole = matches!(hand.act, Act::Snapshot);
    let mut file = None;
    let ask = match hand.act {
        Act::Snapshot => Ask::Snapshot {},
        Act::Picture { file: path } => {
            file = path;
            Ask::Picture {}
        }
        Act::Click { part } => Ask::Click { part },
        Act::Point { x, y } => Ask::Point { x, y },
        Act::Focus { part } => Ask::Focus { part },
        Act::Type { text } => Ask::Type { text },
        Act::Key { key } => Ask::Press { key },
        Act::Scroll { notches } => Ask::Scroll { notches },
        Act::Resize { width, height } => Ask::Resize { width, height },
        Act::Wait {
            sign: name,
            value,
            within,
        } => Ask::Wait {
            sign: sign(&name, value)?,
            seconds: within,
        },
    };
    let acts = !matches!(ask, Ask::Snapshot {} | Ask::Picture {} | Ask::Wait { .. });
    let answer = drive::ask(&socket, &ask)?;
    let show = |sight: &Sight, whole: bool| -> Result<()> {
        if hand.json {
            let value: Value = serde_json::to_value(sight).map_err(|_| "invalid-page")?;
            print(&format!("{value:#}\n"))
        } else if whole {
            print(&sight.to_string())
        } else {
            print(&format!("{}\n", line(sight)))
        }
    };
    match answer.reply {
        Reply::Sight(sight) => show(&sight, whole)?,
        Reply::Late(sight) => {
            show(&sight, true)?;
            eprintln!("The sign did not come in time");
            return Ok(false);
        }
        Reply::Refused(why) => return Err(why),
        Reply::Closed {} => {
            print("The client closed\n")?;
            return Ok(acts);
        }
        Reply::Cells(cells) => match file {
            Some(path) => fs::write(path, cells).map_err(|e| e.to_string())?,
            None => print(&format!("{cells}\n"))?,
        },
        Reply::Image { .. } => {
            let path = file.ok_or("The window needs a file: picture FILE.png")?;
            fs::write(&path, answer.image).map_err(|e| e.to_string())?;
            print(&format!("{}\n", path.display()))?;
        }
    }
    Ok(true)
}

/// Ends with 1 when the client refuses or a sign does not come.
pub(crate) fn hand(arguments: impl Iterator<Item = OsString>) -> ExitCode {
    let name = std::iter::once(OsString::from("coding-agent drive"));
    match send(Hand::parse_from(name.chain(arguments))) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents_runtime::native::drive::{Focus, Page};
    use clap::CommandFactory;

    #[test]
    fn a_shell_can_name_every_sign() {
        Hand::command().debug_assert();
        for (name, value, wanted) in [
            ("answered", None, Sign::Answered),
            ("page", Some("agents"), Sign::Page(Page::Agents)),
            ("focus", Some("review"), Sign::Focus(Focus::Review)),
            ("text", Some("12"), Sign::Text("12".into())),
            ("lacks", Some("12"), Sign::Lacks("12".into())),
            ("part", Some("Latest"), Sign::Part("Latest".into())),
            ("unasked", None, Sign::Unasked),
            ("chats", Some("2"), Sign::Chats(2)),
        ] {
            assert_eq!(sign(name, value.map(str::to_owned)), Ok(wanted));
        }
        for (name, value) in [("text", None), ("idle", Some("x")), ("chats", Some("x"))] {
            assert!(sign(name, value.map(str::to_owned)).is_err());
        }
        let hand = Hand::try_parse_from(["drive", "a", "scroll", "-3"]).unwrap();
        assert!(matches!(hand.act, Act::Scroll { notches: -3 }));
    }
}
