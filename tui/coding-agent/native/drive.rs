//! A program in a person's place. Its requests become the input of a real
//! person, and its answers come from the page that was drawn last.
mod hand;
mod host;

use super::{
    Surface, permission,
    screen::{self, SessionRow, Theme, View},
};
use agents_runtime::native::{
    Result, Socket,
    drive::{self, Ask, Order, Part, Reply, Server, Sight},
};
use clap::Args;
use crossterm::event::{Event, KeyEvent};
pub(crate) use hand::hand;
use host::Host;
pub(super) use host::size;
use std::{
    collections::VecDeque,
    sync::{OnceLock, mpsc},
    time::Instant,
};

const WAITS: usize = 16;
/// One write of this size reaches the terminal client in one piece.
const TEXT: usize = 3000;
const KEYS: [&str; 17] = [
    "Enter",
    "Esc",
    "Tab",
    "Up",
    "Down",
    "Left",
    "Right",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Backspace",
    "Delete",
    "F2",
    "F3",
    "F4",
    "F5",
];

#[derive(Args)]
pub(super) struct DriveOptions {
    /// Let a program of the same user see and use this client under NAME.
    #[arg(long, value_name = "NAME", requires = "native", conflicts_with_all = ["print", "write", "prompt"])]
    pub drive: Option<String>,
    /// The workspace is a throwaway project: the program may also approve changes.
    #[arg(long, requires_all = ["drive", "workspace"])]
    test_project: bool,
}

impl DriveOptions {
    pub fn on(&self) -> bool {
        self.drive.is_some()
    }

    /// Off without a name. `wake` ends the sleep of the client's event loop.
    pub fn open(
        &self,
        host: Option<Host>,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Result<Option<Remote>> {
        let Some(name) = &self.drive else {
            return Ok(None);
        };
        let Server { orders, socket } = drive::serve(name, wake)?;
        eprint!("remote control as {name}\r\n");
        SIGN.get_or_init(|| {
            if self.test_project {
                "Remote control, may approve"
            } else {
                "Remote control"
            }
        });
        let mut remote = Remote::new(orders, self.test_project);
        remote.name = name.clone();
        remote.socket = Some(socket);
        remote.host = host;
        Ok(Some(remote))
    }

    /// `person` tells whether the standard streams are a person's terminal.
    pub fn terminal(&self, person: bool) -> Result<Option<Remote>> {
        if !self.on() {
            return Ok(None);
        }
        let host = Host::open(person)?;
        let wake = host.wake();
        self.open(Some(host), wake)
    }
}

static SIGN: OnceLock<&str> = OnceLock::new();

/// What both clients show for as long as a program can use them.
pub(super) fn sign() -> Option<&'static str> {
    SIGN.get().copied()
}

/// One key as a person names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stroke {
    pub ctrl: bool,
    pub shift: bool,
    pub key: String,
}

fn stroke(name: &str) -> Result<Stroke> {
    let (ctrl, shift, key) = match name.split_once('+') {
        Some(("Ctrl", key)) => (true, false, key),
        Some(("Shift", key)) => (false, true, key),
        _ => (false, false, name),
    };
    if name == "Ctrl+V" {
        return Err("There is no clipboard · enter the text with type".into());
    }
    let letter = key.len() == 1 && key.bytes().all(|c| c.is_ascii_uppercase());
    let plain = !ctrl && !shift;
    if letter && ctrl || KEYS.contains(&key) && (plain || !key.starts_with('F')) {
        return Ok(Stroke {
            ctrl,
            shift,
            key: key.into(),
        });
    }
    Err(format!(
        "Unknown key {name:?} · use {}, Shift+ or Ctrl+ with one of them, or Ctrl+A to Ctrl+Z",
        KEYS.join(" ")
    ))
}

/// What a person does with a hand on the keyboard, the pointer or the edge
/// of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Input {
    Click {
        x: i64,
        y: i64,
    },
    Key(Stroke),
    Text(String),
    /// One notch of the wheel.
    Wheel {
        up: bool,
    },
    Size {
        width: i64,
        height: i64,
    },
}

/// The next work of the surface for the driver.
pub(super) enum Step {
    Enter(Vec<Input>),
    Picture(Order),
}

fn part<'a>(name: &str, sight: &'a Sight) -> Result<&'a Part> {
    sight
        .parts
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| format!("There is no part {name:?} on this page"))
}

fn keys(names: &[String]) -> Result<Vec<Input>> {
    names.iter().map(|k| stroke(k).map(Input::Key)).collect()
}

fn plan(ask: &Ask, sight: &Sight) -> Result<Vec<Input>> {
    match ask {
        Ask::Click { part: name } => {
            let part = part(name, sight)?;
            if let Some(area) = part.area {
                return Ok(vec![Input::Click {
                    x: area.x + area.width / 2,
                    y: area.y + area.height / 2,
                }]);
            }
            // Most parts of a terminal take no click. Their keys do the same.
            let mut names = part.focus.clone().unwrap_or_default();
            names.extend(part.press.clone());
            keys(&names)
        }
        Ask::Focus { part: name } => match &part(name, sight)?.focus {
            Some(names) => keys(names),
            None => Err(format!("{name:?} cannot hold the selection · click it")),
        },
        Ask::Point { x, y } if *x < 0 || *y < 0 => Err("A point starts at 0,0".into()),
        Ask::Point { x, y } => Ok(vec![Input::Click { x: *x, y: *y }]),
        Ask::Type { text } if text.is_empty() || text.len() > TEXT => {
            Err(format!("Type 1 to {TEXT} bytes at a time"))
        }
        Ask::Type { text } if text.chars().any(|c| c.is_control() && c != '\n') => {
            Err("A text has no control characters · use key".into())
        }
        Ask::Type { text } => Ok(vec![Input::Text(text.clone())]),
        Ask::Press { key } => Ok(vec![Input::Key(stroke(key)?)]),
        Ask::Scroll { notches } if !(1..=100).contains(&notches.unsigned_abs()) => {
            Err("Scroll 1 to 100 notches, up with a positive number".into())
        }
        Ask::Scroll { notches } => {
            let notch = Input::Wheel { up: *notches > 0 };
            Ok(vec![notch; notches.unsigned_abs() as usize])
        }
        Ask::Resize { width, height } => Ok(vec![Input::Size {
            width: *width,
            height: *height,
        }]),
        Ask::Snapshot {} | Ask::Picture {} | Ask::Wait { .. } => Ok(Vec::new()),
    }
}

pub(super) struct Remote {
    pub name: String,
    orders: mpsc::Receiver<Order>,
    socket: Option<Socket>,
    host: Option<Host>,
    pub trial: bool,
    queue: VecDeque<Order>,
    waits: Vec<Order>,
    /// The request whose input is on its way through the client.
    act: Option<Order>,
    refused: Option<String>,
    /// The terminal reads the input of an act between two marks.
    begun: bool,
    ended: bool,
}

impl Remote {
    pub(super) fn new(orders: mpsc::Receiver<Order>, trial: bool) -> Self {
        Self {
            name: String::new(),
            orders,
            socket: None,
            host: None,
            trial,
            queue: VecDeque::new(),
            waits: Vec::new(),
            act: None,
            refused: None,
            begun: false,
            ended: false,
        }
    }

    /// Somebody waits for an answer that needs the page.
    pub fn curious(&mut self) -> bool {
        while let Ok(order) = self.orders.try_recv() {
            if !matches!(order.ask, Ask::Wait { .. }) {
                self.queue.push_back(order);
            } else if self.waits.len() < WAITS {
                self.waits.push(order);
            } else {
                order.answer(Reply::Refused("Too many programs wait".into()));
            }
        }
        self.act.is_some() || !self.queue.is_empty() || !self.waits.is_empty()
    }

    /// The terminal reads the input of an act between two focus reports.
    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::FocusLost => self.begun = self.act.is_some(),
            Event::FocusGained if self.begun => {
                self.begun = false;
                self.ended = true;
            }
            Event::Resize(..) => {
                if let Some(host) = &self.host {
                    host.follow();
                }
            }
            _ => {}
        }
    }

    /// Judge the page that was just drawn, and start the next act on it.
    pub fn look(
        &mut self,
        painter: &mut Surface<'_>,
        view: &View<'_>,
        theme: Theme,
        scroll: usize,
        chats: &[SessionRow<'_>],
    ) -> Result<()> {
        let (drawn, pointer) = match painter {
            Surface::Terminal(painter) => (painter.drawn(), false),
            #[cfg(feature = "gpu")]
            Surface::Window(canvas, _) => (canvas.drawn(), true),
        };
        let page = screen::sight(view, theme, scroll, chats, &drawn, pointer)
            .map_err(|_| "invalid-page")?;
        loop {
            let settled = match painter {
                Surface::Terminal(_) => self.ended,
                #[cfg(feature = "gpu")]
                Surface::Window(canvas, ctx) => {
                    let late = self.act.as_ref().is_some_and(|a| a.until < Instant::now());
                    canvas.settled(ctx, late)
                }
            };
            let Some(step) = self.show(&page, settled) else {
                return Ok(());
            };
            let done = match painter {
                Surface::Terminal(_) => match &self.host {
                    Some(host) => host.perform(step),
                    None => Err("no-terminal".into()),
                },
                #[cfg(feature = "gpu")]
                Surface::Window(canvas, ctx) => canvas.perform(ctx, step),
            };
            if let Err(why) = done {
                self.refuse(why);
            }
        }
    }

    /// Answer from the page that is on the screen now. `settled` tells that
    /// the input of the last act went through the client.
    fn show(&mut self, sight: &Sight, settled: bool) -> Option<Step> {
        let now = Instant::now();
        for order in std::mem::take(&mut self.waits) {
            let Ask::Wait { sign, .. } = &order.ask else {
                continue;
            };
            match sight.shows(sign) {
                Ok(true) => order.answer(Reply::Sight(Box::new(sight.clone()))),
                Ok(false) if now < order.until => self.waits.push(order),
                Ok(false) => {}
                Err(why) => order.answer(Reply::Refused(why)),
            }
        }
        if self.act.is_some() {
            if !settled {
                return None;
            }
            self.finish(sight);
        }
        while let Some(order) = self.queue.pop_front() {
            if order.until < now {
                continue;
            }
            if matches!(order.ask, Ask::Picture {}) {
                return Some(Step::Picture(order));
            }
            match plan(&order.ask, sight) {
                Err(why) => order.answer(Reply::Refused(why)),
                Ok(inputs) if inputs.is_empty() => {
                    order.answer(Reply::Sight(Box::new(sight.clone())));
                }
                Ok(inputs) => {
                    self.act = Some(order);
                    self.ended = false;
                    return Some(Step::Enter(inputs));
                }
            }
        }
        None
    }

    fn finish(&mut self, sight: &Sight) {
        self.ended = false;
        let Some(order) = self.act.take() else {
            return;
        };
        order.answer(match self.refused.take() {
            Some(why) => Reply::Refused(why),
            None => Reply::Sight(Box::new(sight.clone())),
        });
    }

    /// The surface cannot do the act.
    fn refuse(&mut self, why: String) {
        if let Some(order) = self.act.take() {
            order.answer(Reply::Refused(why));
        }
    }

    /// While an act runs, every key counts as the driver's.
    pub fn acting(&self) -> bool {
        self.act.is_some()
    }

    /// The answer to an act that only a person may do.
    pub fn deny(&mut self, why: &str) {
        self.refused = Some(format!(
            "{why} · only a client started with --test-project takes this from a program"
        ));
    }

    /// An approval stays with the person, unless the client was started for
    /// a test project.
    pub fn decide(&mut self, key: KeyEvent) -> Option<permission::Decision> {
        let decision = permission::decision(key)?;
        match drive::decide(self.acting(), self.trial) {
            Ok(()) => Some(decision),
            Err(why) => {
                self.deny(&why);
                None
            }
        }
    }
}

impl Drop for Remote {
    /// The input of the last act can be the one that ends the client.
    fn drop(&mut self) {
        let orders = self.act.take().into_iter();
        let orders = orders.chain(self.queue.drain(..));
        for order in orders.chain(self.waits.drain(..)) {
            order.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents_runtime::native::drive::{Answer, Area, Focus, Page};
    use crossterm::event::{KeyCode, KeyModifiers};

    fn sight(parts: Vec<Part>) -> Sight {
        Sight {
            page: Page::Chat,
            focus: Focus::Review,
            theme: "terminal".into(),
            draft: String::new(),
            cursor: 0,
            status: String::new(),
            busy: true,
            review: true,
            messages: Vec::new(),
            below: 0,
            menu: Vec::new(),
            selected: 0,
            chats: Vec::new(),
            parts,
            labels: Vec::new(),
            lead: None,
        }
    }

    fn remote(trial: bool) -> (Remote, mpsc::Sender<Order>) {
        let (send, orders) = mpsc::channel();
        (Remote::new(orders, trial), send)
    }

    fn allow(area: Option<Area>) -> Vec<Part> {
        vec![Part {
            name: "Allow once".into(),
            area,
            focus: None,
            press: Some("Ctrl+Y".into()),
        }]
    }

    fn refusal(answer: &mpsc::Receiver<Answer>) -> String {
        match answer.try_recv().unwrap().reply {
            Reply::Refused(why) => why,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn only_a_test_project_takes_an_approval_from_a_program() {
        let area = Area {
            x: 10,
            y: 20,
            width: 100,
            height: 40,
        };
        let click = Ask::Click {
            part: "Allow once".into(),
        };
        let press = Ask::Press {
            key: "Ctrl+Y".into(),
        };
        let point = Ask::Point { x: 60, y: 40 };
        for (area, ask) in [
            (Some(area), click.clone()),
            (Some(area), point),
            (None, click),
            (None, press),
        ] {
            for trial in [false, true] {
                let (mut remote, orders) = remote(trial);
                let (order, answer) = Order::new(ask.clone());
                orders.send(order).unwrap();
                assert!(remote.curious());
                let page = sight(allow(area));
                let Some(Step::Enter(inputs)) = remote.show(&page, true) else {
                    panic!("no input for {ask:?}")
                };
                assert_eq!(inputs.len(), 1);
                // Both surfaces hand the decision to the controller as a key.
                for (letter, wanted) in [
                    ('y', permission::Decision::Allow),
                    ('x', permission::Decision::Deny),
                ] {
                    let key = KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL);
                    assert_eq!(remote.decide(key), trial.then_some(wanted));
                }
                assert!(remote.show(&page, true).is_none());
                if trial {
                    let reply = answer.try_recv().unwrap().reply;
                    assert!(matches!(reply, Reply::Sight(_)), "{reply:?}");
                } else {
                    assert!(refusal(&answer).starts_with("approval-needs-a-person"));
                }
                // With no act on its way the key is the person's own.
                let key = KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL);
                assert_eq!(remote.decide(key), Some(permission::Decision::Allow));
            }
        }
    }

    /// The controller asks this before it changes a setting for a key.
    #[test]
    fn only_a_test_project_lets_a_program_raise_a_limit() {
        use super::super::{Chat, sample, settings::Preferences};
        for trial in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (mut remote, orders) = remote(trial);
            let folder = Some(dir.path().to_owned());
            let mut prefs = Preferences::at(folder, None, &[], &[]).unwrap();
            let chats = [Chat::new(sample(), "native".into())];
            prefs.show(&chats[0], Some(&remote), String::new()).unwrap();
            let page = sight(Vec::new());
            // Calls and budget up, both down, and everything to the defaults.
            for (keys, code, control, calls, raises) in [
                (&["Right"][..], KeyCode::Right, false, 96, true),
                (&["Left"], KeyCode::Left, false, 48, false),
                (&["Ctrl+R"], KeyCode::Char('r'), true, 64, true),
            ] {
                let before = prefs.now.calls;
                let (order, answer) = Order::new(Ask::Press {
                    key: keys[0].into(),
                });
                orders.send(order).unwrap();
                assert!(remote.curious());
                assert!(remote.show(&page, true).is_some());
                let modifiers = if control {
                    KeyModifiers::CONTROL
                } else {
                    KeyModifiers::NONE
                };
                let key = KeyEvent::new(code, modifiers);
                prefs.key(key, &chats, Some(&mut remote)).unwrap();
                assert!(remote.show(&page, true).is_none());
                if raises && !trial {
                    assert_eq!(prefs.now.calls, before);
                    assert!(refusal(&answer).starts_with("raising-needs-a-person"));
                } else {
                    let step = if trial && code == KeyCode::Left {
                        64
                    } else {
                        calls
                    };
                    assert_eq!(prefs.now.calls, step);
                    let reply = answer.try_recv().unwrap().reply;
                    assert!(matches!(reply, Reply::Sight(_)), "{reply:?}");
                }
            }
            // With no act on its way the key is the person's own.
            let key = KeyEvent::new(KeyCode::Right, KeyModifiers::NONE);
            prefs.key(key, &chats, Some(&mut remote)).unwrap();
            assert_eq!(prefs.now.calls, if trial { 96 } else { 64 });
        }
    }

    #[test]
    fn a_wait_ends_with_the_page_that_shows_its_sign() {
        let (mut remote, orders) = remote(false);
        let (order, answer) = Order::new(Ask::Wait {
            sign: drive::Sign::Draft("Go".into()),
            seconds: 60,
        });
        orders.send(order).unwrap();
        assert!(remote.curious());
        let mut page = sight(Vec::new());
        assert!(remote.show(&page, true).is_none());
        assert!(answer.try_recv().is_err());
        page.draft = "Go".into();
        assert!(remote.show(&page, true).is_none());
        assert!(matches!(answer.try_recv().unwrap().reply, Reply::Sight(_)));
        assert!(!remote.curious());

        let (order, answer) = Order::new(Ask::Press {
            key: "Ctrl+D".into(),
        });
        orders.send(order).unwrap();
        assert!(remote.curious());
        assert!(remote.show(&page, true).is_some());
        let driver = std::thread::spawn(move || answer.recv().unwrap().reply);
        drop(remote);
        assert!(matches!(driver.join().unwrap(), Reply::Closed {}));
    }

    #[test]
    fn requests_become_the_input_of_a_person() {
        let mut page = sight(allow(None));
        page.parts.push(Part {
            name: "dark".into(),
            area: None,
            focus: Some(vec!["Down".into(), "Down".into()]),
            press: Some("Enter".into()),
        });
        let click = |part: &str| plan(&Ask::Click { part: part.into() }, &page);
        let focus = |part: &str| plan(&Ask::Focus { part: part.into() }, &page);
        let key = |name: &str| Input::Key(stroke(name).unwrap());
        assert_eq!(click("Allow once").unwrap(), [key("Ctrl+Y")]);
        assert_eq!(
            click("dark").unwrap(),
            [key("Down"), key("Down"), key("Enter")]
        );
        assert_eq!(focus("dark").unwrap(), [key("Down"), key("Down")]);
        assert!(focus("Allow once").is_err());
        assert!(click("light").is_err());
        for name in ["", "a", "A", "Ctrl+a", "Ctrl+V", "Ctrl+F2", "Alt+Up", "F6"] {
            assert!(stroke(name).is_err(), "{name}");
        }
        for text in ["", "\u{1b}[I", "a\tb", &"a".repeat(TEXT + 1)] {
            assert!(plan(&Ask::Type { text: text.into() }, &page).is_err());
        }
        let wheel = plan(&Ask::Scroll { notches: -2 }, &page).unwrap();
        assert_eq!(wheel, vec![Input::Wheel { up: false }; 2]);
        assert!(plan(&Ask::Scroll { notches: 0 }, &page).is_err());
    }
}
