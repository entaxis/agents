//! The wire between a running client and a program in a person's place.
//! One Unix socket of the same user takes one request per connection. The
//! Spec in `tui/native/drive.spec` judges signs and approvals.
use super::{Result, Socket, connect, listen, live::*, peer, read_frame, repl::Need, write_frame};
use serde::{Deserialize, Serialize};
use std::{
    env, fmt,
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

/// The longest time an act may take. A wait names its own limit.
const ACT: Duration = Duration::from_secs(10);
const MAX_WAIT: u64 = 3600;
const MAX_PICTURE: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Chat,
    Agents,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Focus {
    Editor,
    Choices,
    Sessions,
    Palette,
    Waiting,
    Review,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Voice {
    User,
    Agent,
    Tool,
    Proposal,
    Note,
    Error,
    Summary,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Utterance {
    pub voice: Voice,
    pub text: String,
    /// The part that opens and closes the output of a tool call.
    pub part: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub area: Option<Area>,
    /// Absent for a part that cannot hold the selection.
    pub focus: Option<Vec<String>>,
    pub press: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatEntry {
    pub title: String,
    pub agent: String,
    pub model: String,
    pub state: String,
    /// The text on the card of this chat.
    pub card: String,
    pub running: bool,
    pub need: Need,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sight {
    pub page: Page,
    pub focus: Focus,
    pub theme: String,
    pub draft: String,
    pub cursor: i64,
    pub status: String,
    pub busy: bool,
    pub review: bool,
    pub messages: Vec<Utterance>,
    pub below: i64,
    pub menu: Vec<String>,
    pub selected: i64,
    pub chats: Vec<ChatEntry>,
    pub parts: Vec<Part>,
    pub labels: Vec<String>,
    pub lead: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sign {
    Idle,
    Answered,
    Review,
    Latest,
    Earlier,
    Page(Page),
    Focus(Focus),
    Theme(String),
    Draft(String),
    Text(String),
    Lacks(String),
    Streams(String),
    Offers(String),
    Part(String),
    Chats(i64),
    Unasked,
    Neutral,
}

/// The Spec gives a member the name that it has on this wire.
fn tag<T: Serialize>(ty: &str, value: &T) -> Val {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => member(ty, &name),
        _ => none(),
    }
}

fn list<T>(items: &[T], value: impl Fn(&T) -> Val) -> Val {
    V2_ListOf(&items.iter().map(value).collect())
}

impl Sign {
    fn value(&self) -> Val {
        let with = |name: &str, data: Val| V2_Ctor(&key("live::Sign"), &key(name), &data);
        match self {
            Self::Page(page) => with("page", tag("live::LivePage", page)),
            Self::Focus(focus) => with("focus", tag("live::PageFocus", focus)),
            Self::Theme(name) => with("theme", text(name)),
            Self::Draft(draft) => with("draft", text(draft)),
            Self::Text(part) => with("text", text(part)),
            Self::Lacks(part) => with("lacks", text(part)),
            Self::Streams(part) => with("streams", text(part)),
            Self::Offers(item) => with("offers", text(item)),
            Self::Part(name) => with("part", text(name)),
            Self::Chats(count) => with("chats", V2_Int(*count)),
            Self::Idle
            | Self::Answered
            | Self::Review
            | Self::Latest
            | Self::Earlier
            | Self::Unasked
            | Self::Neutral => tag("live::Sign", self),
        }
    }
}

impl Sight {
    fn value(&self) -> Val {
        let utterance = |m: &Utterance| {
            record(
                "live::Utterance",
                &[
                    ("voice", tag("live::Voice", &m.voice)),
                    ("text", text(&m.text)),
                    ("part", m.part.as_deref().map_or_else(none, text)),
                ],
            )
        };
        let area = |a: &Area| {
            record(
                "live::Area",
                &[
                    ("x", V2_Int(a.x)),
                    ("y", V2_Int(a.y)),
                    ("width", V2_Int(a.width)),
                    ("height", V2_Int(a.height)),
                ],
            )
        };
        let part = |p: &Part| {
            record(
                "live::Part",
                &[
                    ("name", text(&p.name)),
                    ("area", p.area.as_ref().map_or_else(none, area)),
                    ("focus", p.focus.as_deref().map_or_else(none, strings)),
                    ("press", p.press.as_deref().map_or_else(none, text)),
                ],
            )
        };
        let chat = |c: &ChatEntry| {
            record(
                "live::ChatEntry",
                &[
                    ("title", text(&c.title)),
                    ("agent", text(&c.agent)),
                    ("model", text(&c.model)),
                    ("state", text(&c.state)),
                    ("card", text(&c.card)),
                    ("running", ValBool(c.running)),
                    ("need", tag("live::Need", &c.need)),
                    ("active", ValBool(c.active)),
                ],
            )
        };
        record(
            "live::Sight",
            &[
                ("page", tag("live::LivePage", &self.page)),
                ("focus", tag("live::PageFocus", &self.focus)),
                ("theme", text(&self.theme)),
                ("draft", text(&self.draft)),
                ("cursor", V2_Int(self.cursor)),
                ("status", text(&self.status)),
                ("busy", ValBool(self.busy)),
                ("review", ValBool(self.review)),
                ("messages", list(&self.messages, utterance)),
                ("below", V2_Int(self.below)),
                ("menu", strings(&self.menu)),
                ("selected", V2_Int(self.selected)),
                ("chats", list(&self.chats, chat)),
                ("parts", list(&self.parts, part)),
                ("labels", strings(&self.labels)),
                ("lead", self.lead.as_deref().map_or_else(none, text)),
            ],
        )
    }

    pub fn shows(&self, sign: &Sign) -> Result<bool> {
        let answer = query("shows", &[("sight", self.value()), ("sign", sign.value())])?;
        decode(&answer)
    }
}

/// Refused for a driver of a client that has no test project.
pub fn decide(driven: bool, trial: bool) -> Result<()> {
    query(
        "decide",
        &[("driven", ValBool(driven)), ("trial", ValBool(trial))],
    )
    .map(|_| ())
}

fn query(op: &str, values: &[(&str, Val)]) -> Result<Val> {
    let (world, handle) = (V2_World(), V2_None());
    let drive = live_Drive_New(&Map_::default(), &Map_::default(), &world, &handle);
    let mut reply = live_Drive_Call(
        &drive,
        &key(op),
        &Map_::default(),
        &args(values),
        &Map_::default(),
        &Val::default(),
        &world,
        &handle,
    );
    if &*reply.outcome != b"answered" {
        return Err(reason(&reply.refusal));
    }
    reply
        .after
        .remove(b"returns".as_slice())
        .ok_or("missing-answer".into())
}

/// The page as text, for a person who drives a client from a shell.
impl fmt::Display for Sight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let named = |value: serde_json::Result<serde_json::Value>| match value {
            Ok(serde_json::Value::String(name)) => name,
            _ => String::new(),
        };
        writeln!(
            f,
            "page {} · focus {} · theme {}{}{}",
            named(serde_json::to_value(self.page)),
            named(serde_json::to_value(self.focus)),
            self.theme,
            if self.busy { " · busy" } else { "" },
            if self.review {
                " · approval pending"
            } else {
                ""
            },
        )?;
        if self.below > 0 {
            writeln!(f, "scrolled up by {}", self.below)?;
        }
        writeln!(f, "status {:?}", self.status)?;
        let at = self
            .draft
            .char_indices()
            .nth(self.cursor.max(0) as usize)
            .map_or(self.draft.len(), |(at, _)| at);
        let (before, after) = self.draft.split_at(at);
        writeln!(f, "draft {:?}", format!("{before}|{after}"))?;
        writeln!(f, "\naround the messages")?;
        for label in &self.labels {
            writeln!(f, "  {label}")?;
        }
        for m in &self.messages {
            let part = m.part.as_ref().map(|p| format!(" {p:?}"));
            writeln!(
                f,
                "\n[{}]{}",
                named(serde_json::to_value(m.voice)),
                part.unwrap_or_default()
            )?;
            writeln!(f, "{}", m.text)?;
        }
        if !self.menu.is_empty() {
            writeln!(f, "\nmenu")?;
        }
        for (i, item) in self.menu.iter().enumerate() {
            let mark = if i as i64 == self.selected {
                "›"
            } else {
                " "
            };
            writeln!(f, "{mark} {item}")?;
        }
        writeln!(f, "\nchats")?;
        for (i, c) in self.chats.iter().enumerate() {
            writeln!(
                f,
                "{} Chat {} · {} · {} · {} · {}{}",
                if c.active { "›" } else { " " },
                i + 1,
                c.title,
                c.agent,
                c.model,
                c.state,
                match c.need {
                    Need::None => "",
                    Need::Reply => " · unread reply",
                    Need::Failure => " · unread error",
                    Need::Approval => " · waits for approval",
                },
            )?;
        }
        writeln!(f, "\nparts")?;
        for part in &self.parts {
            write!(f, "  {:?}", part.name)?;
            if let Some(a) = part.area {
                write!(f, " at {},{} size {}x{}", a.x, a.y, a.width, a.height)?;
            }
            if let Some(key) = &part.press {
                write!(f, " key {key}")?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Ask {
    Snapshot {},
    /// The real frame of the window, or the cells of the terminal.
    Picture {},
    Click {
        part: String,
    },
    /// Points in the window, a column and a row from 0 in the terminal.
    Point {
        x: i64,
        y: i64,
    },
    Focus {
        part: String,
    },
    Type {
        text: String,
    },
    Press {
        key: String,
    },
    /// Notches of the wheel, up for a positive number.
    Scroll {
        notches: i64,
    },
    /// Points for the window, columns and rows for the terminal.
    Resize {
        width: i64,
        height: i64,
    },
    Wait {
        sign: Sign,
        seconds: u64,
    },
}

impl Ask {
    fn limit(&self) -> Duration {
        match self {
            Self::Wait { seconds, .. } => Duration::from_secs(*seconds),
            _ => ACT,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Reply {
    Sight(Box<Sight>),
    /// This many bytes of a PNG file follow the frame.
    Image {
        size: usize,
    },
    Cells(String),
    Refused(String),
    /// The sign did not come within the limit.
    Late(Box<Sight>),
    /// The client ended before it could show another page.
    Closed {},
}

#[derive(Debug)]
pub struct Answer {
    pub reply: Reply,
    pub image: Vec<u8>,
    /// Ends with the last use of this answer.
    sent: Option<mpsc::Sender<()>>,
}

impl From<Reply> for Answer {
    fn from(reply: Reply) -> Self {
        Self {
            reply,
            image: Vec::new(),
            sent: None,
        }
    }
}

/// One request on its way through the client's own event loop.
#[derive(Debug)]
pub struct Order {
    pub ask: Ask,
    /// Nobody waits for the answer after this time.
    pub until: Instant,
    back: mpsc::Sender<Answer>,
}

impl Order {
    pub fn new(ask: Ask) -> (Self, mpsc::Receiver<Answer>) {
        let (back, answer) = mpsc::channel();
        let until = Instant::now() + ask.limit();
        (Self { ask, until, back }, answer)
    }

    pub fn answer(self, reply: Reply) {
        // The driver can be gone. The client goes on.
        let _ = self.back.send(reply.into());
    }

    pub fn image(self, image: Vec<u8>) {
        let mut answer = Answer::from(Reply::Image { size: image.len() });
        answer.image = image;
        let _ = self.back.send(answer);
    }

    /// The last answer of a client that ends. It returns when the answer is
    /// on its way, so that the end of the process does not cut it off.
    pub fn close(self) {
        let (sent, gone) = mpsc::channel();
        let mut answer = Answer::from(Reply::Closed {});
        answer.sent = Some(sent);
        let _ = self.back.send(answer);
        let _ = gone.recv_timeout(Duration::from_secs(2));
    }
}

pub struct Server {
    pub orders: mpsc::Receiver<Order>,
    /// The way in. It closes with this value.
    pub socket: Socket,
}

/// The user's runtime directory.
pub fn runtime() -> Result<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or("Remote control needs XDG_RUNTIME_DIR".into())
}

/// A name, never a path: the socket is always in the private folder
/// `entaxis-drive` of the runtime directory.
pub fn socket(runtime: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || name.len() > 32
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return Err("The name of a client has 1 to 32 characters from a-z, 0-9 and -".into());
    }
    Ok(runtime.join(format!("entaxis-drive/{name}.sock")))
}

/// Pass requests to the client's event loop. `wake` ends its sleep.
pub fn serve(name: &str, wake: impl Fn() + Clone + Send + 'static) -> Result<Server> {
    let socket = listen(&socket(&runtime()?, name)?).map_err(|e| match e.as_str() {
        "gateway-already-running" | "gateway-path-in-use" => {
            format!("Another client has the name {name}")
        }
        _ => format!("No private socket for remote control · {e}"),
    })?;
    let listener = socket.listener.try_clone().map_err(|_| "remote-control")?;
    let (send, orders) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (send, wake) = (send.clone(), wake.clone());
            thread::spawn(move || {
                let _ = converse(stream, &send, wake);
            });
        }
    });
    Ok(Server { orders, socket })
}

fn converse(mut stream: UnixStream, orders: &mpsc::Sender<Order>, wake: impl Fn()) -> Result<()> {
    peer(&stream)?;
    let ask: Ask = read_frame(&mut stream)?;
    let post = |ask: Ask, limit: Duration| {
        let (order, answer) = Order::new(ask);
        orders
            .send(order)
            .map_err(|_| RecvTimeoutError::Disconnected)?;
        wake();
        answer.recv_timeout(limit)
    };
    let closing = || Answer::from(Reply::Closed {});
    let answer: Answer = match &ask {
        Ask::Wait { seconds, .. } if !(1..=MAX_WAIT).contains(seconds) => {
            Reply::Refused(format!("A wait takes 1 to {MAX_WAIT} seconds")).into()
        }
        Ask::Wait { .. } => match post(ask.clone(), ask.limit()) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Disconnected) => closing(),
            Err(RecvTimeoutError::Timeout) => match post(Ask::Snapshot {}, ACT) {
                Ok(Answer {
                    reply: Reply::Sight(sight),
                    ..
                }) => Reply::Late(sight).into(),
                Ok(answer) => answer,
                Err(_) => closing(),
            },
        },
        _ => match post(ask.clone(), ask.limit()) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Disconnected) => closing(),
            Err(RecvTimeoutError::Timeout) => {
                Reply::Refused("The client did not finish this in time".into()).into()
            }
        },
    };
    if let Err(e) = write_frame(&mut stream, &answer.reply) {
        if e == "gateway-frame-too-large" {
            write_frame(
                &mut stream,
                &Reply::Refused("The chat is too large for one answer".into()),
            )?;
        }
        return Err(e);
    }
    stream
        .write_all(&answer.image)
        .map_err(|_| "gateway-write".into())
}

/// Send one request to a running client and wait for its answer.
pub fn ask(socket: &Path, ask: &Ask) -> Result<Answer> {
    let mut stream = connect(socket).map_err(|e| {
        if e == "gateway-not-running" || !socket.exists() {
            format!("No client with remote control at {}", socket.display())
        } else {
            format!("Remote control at {} · {e}", socket.display())
        }
    })?;
    stream
        .set_read_timeout(Some(ask.limit() + 3 * ACT))
        .map_err(|_| "remote-control")?;
    write_frame(&mut stream, ask)?;
    let reply = read_frame(&mut stream).map_err(|_| "The client closed before it answered")?;
    let mut image = Vec::new();
    if let Reply::Image { size } = reply {
        if size > MAX_PICTURE {
            return Err("picture-too-large".into());
        }
        image.resize(size, 0);
        stream
            .read_exact(&mut image)
            .map_err(|_| "The picture is not complete")?;
    }
    let mut answer = Answer::from(reply);
    answer.image = image;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(voice: Voice, text: &str) -> Utterance {
        Utterance {
            voice,
            text: text.into(),
            part: None,
        }
    }

    fn sight() -> Sight {
        Sight {
            page: Page::Chat,
            focus: Focus::Editor,
            theme: "terminal".into(),
            draft: "Café|".into(),
            cursor: 4,
            status: "Responding…".into(),
            busy: true,
            review: false,
            messages: vec![said(Voice::User, "Go"), said(Voice::Agent, "One, two")],
            below: 0,
            menu: vec!["/theme".into()],
            selected: 0,
            chats: vec![ChatEntry {
                title: "Go".into(),
                agent: "Native".into(),
                model: "code".into(),
                state: "Awaiting approval".into(),
                card: "+ 1".into(),
                running: true,
                need: Need::Approval,
                active: false,
            }],
            parts: vec![
                Part {
                    name: "Send".into(),
                    area: Some(Area {
                        x: 1,
                        y: 2,
                        width: 30,
                        height: 4,
                    }),
                    focus: None,
                    press: Some("Enter".into()),
                },
                Part {
                    name: "editor".into(),
                    area: None,
                    focus: Some(Vec::new()),
                    press: None,
                },
            ],
            labels: vec!["Enter sends".into()],
            lead: Some("Send".into()),
        }
    }

    #[test]
    fn every_sign_reaches_the_generated_judge() {
        let mut sight = sight();
        for (sign, shown) in [
            (Sign::Idle, false),
            (Sign::Answered, false),
            (Sign::Review, false),
            (Sign::Latest, true),
            (Sign::Earlier, false),
            (Sign::Page(Page::Chat), true),
            (Sign::Focus(Focus::Review), false),
            (Sign::Theme("terminal".into()), true),
            (Sign::Draft("Café|".into()), true),
            (Sign::Text("Responding".into()), true),
            (Sign::Text("two".into()), true),
            (Sign::Text("Enter sends".into()), true),
            (Sign::Lacks("two".into()), false),
            (Sign::Streams("One".into()), true),
            (Sign::Offers("/theme".into()), true),
            (Sign::Part("Send".into()), true),
            (Sign::Part("Latest".into()), false),
            (Sign::Chats(1), true),
            (Sign::Unasked, true),
            (Sign::Neutral, false),
        ] {
            assert_eq!(sight.shows(&sign), Ok(shown), "{sign:?}");
        }
        sight.lead = None;
        assert_eq!(sight.shows(&Sign::Neutral), Ok(true));
        sight.busy = false;
        sight.messages.push(said(Voice::Summary, "1.2s"));
        assert_eq!(sight.shows(&Sign::Answered), Ok(true));
        assert_eq!(sight.shows(&Sign::Streams("One".into())), Ok(false));
        sight.messages.push(Utterance {
            part: Some("Output 1".into()),
            ..said(Voice::Tool, "read_file  a.rs")
        });
        let page = sight.to_string();
        for part in ["draft \"Café||\"", "[tool] \"Output 1\"", "waits for"] {
            assert!(page.contains(part), "{part}");
        }
    }

    #[test]
    fn a_client_that_ends_waits_until_its_answer_is_out() {
        let (order, answer) = Order::new(Ask::Snapshot {});
        let driver = thread::spawn(move || answer.recv().map(|a| a.reply));
        order.close();
        let reply = driver.join().unwrap();
        assert!(matches!(reply, Ok(Reply::Closed {})), "{reply:?}");
        // Nobody waits here.
        let (order, answer) = Order::new(Ask::Snapshot {});
        drop(answer);
        order.close();
    }

    #[test]
    fn a_name_cannot_leave_the_private_folder() {
        for name in ["", "../a", "a/b", "a.b", "A", &"a".repeat(33)] {
            assert!(socket(Path::new("/run"), name).is_err(), "{name}");
        }
        assert_eq!(
            socket(Path::new("/run"), "a-1").unwrap(),
            Path::new("/run/entaxis-drive/a-1.sock")
        );
    }
}
