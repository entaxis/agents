//! The settings of the app and the rows of their page live in the generated
//! Settings. This binding carries values, and the client applies them.
use super::{
    Report, Result, RouteInfo,
    audio::{Devices, listed},
    live::*,
    protocol::{Quote, RouteDetail},
    repl::catalog,
    work::Walls,
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Setting {
    Calls,
    Budget,
    Agent,
    Model,
    Access,
    Theme,
    Effects,
    Motion,
    Text,
    Microphone,
    Output,
}

impl Setting {
    pub fn name(self) -> &'static str {
        match self {
            Self::Calls => "calls",
            Self::Budget => "budget",
            Self::Agent => "agent",
            Self::Model => "model",
            Self::Access => "access",
            Self::Theme => "theme",
            Self::Effects => "effects",
            Self::Motion => "motion",
            Self::Text => "text",
            Self::Microphone => "microphone",
            Self::Output => "output",
        }
    }

    fn value(self) -> Val {
        member("live::Setting", self.name())
    }
}

/// A line of the settings file, or an option at the start.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    pub text: String,
}

impl Entry {
    pub fn new(setting: Setting, text: impl Into<String>) -> Self {
        Self {
            name: setting.name().into(),
            text: text.into(),
        }
    }
}

fn entries(items: &[Entry]) -> Val {
    let entry = |e: &Entry| {
        record(
            "live::Entry",
            &[("name", text(&e.name)), ("text", text(&e.text))],
        )
    };
    V2_ListOf(&items.iter().map(entry).collect())
}

#[derive(Deserialize)]
struct Choice {
    setting: Setting,
    text: String,
}

#[derive(Deserialize)]
struct Preferences {
    choices: Vec<Choice>,
}

/// What a change has to respect.
pub struct Around<'a> {
    /// The most that one chat has spent or reserved, in millionths.
    pub floor: i64,
    pub routes: &'a [RouteInfo],
    pub writable: bool,
    /// A program presses the key.
    pub driven: bool,
    /// The client was started for a test project.
    pub trial: bool,
}

impl Around<'_> {
    fn value(&self) -> Val {
        record(
            "live::Around",
            &[
                ("floor", V2_Int(self.floor)),
                ("routes", catalog(self.routes)),
                ("writable", ValBool(self.writable)),
                ("driven", ValBool(self.driven)),
                ("trial", ValBool(self.trial)),
            ],
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub setting: Option<Setting>,
    pub label: String,
    pub value: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub sections: Vec<Section>,
    /// The page asks whether to reset everything.
    pub asks: bool,
    pub notice: String,
}

impl Page {
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sections.iter().flat_map(|section| &section.rows)
    }
}

/// What the app measures about itself when the page opens.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub project: Option<String>,
    pub writable: bool,
    pub asks: bool,
    /// The sandbox of a tool that reads, of an approved change and of a
    /// vendor agent.
    pub reading: Option<Walls>,
    pub changing: Option<Walls>,
    pub vendor: Option<Walls>,
    /// What the agent gets when it asks for a check.
    pub check: Option<String>,
    pub agent: String,
    pub alias: String,
    pub routes: Vec<RouteInfo>,
    pub devices: Devices,
    pub socket: String,
    pub gateway: Report,
    pub version: String,
    pub renderer: String,
    /// The name of the remote control, if it is on.
    pub remote: Option<String>,
    pub trial: bool,
}

fn walls(walls: &Walls) -> Val {
    record(
        "live::Walls",
        &[
            ("read", strings(&walls.read)),
            ("write", strings(&walls.write)),
            ("empty", strings(&walls.empty)),
            ("network", ValBool(walls.network)),
        ],
    )
}

fn detail(route: &RouteDetail) -> Val {
    record(
        "live::RouteDetail",
        &[
            ("alias", text(&route.alias)),
            ("model", text(&route.model)),
            ("upstreams", strings(&route.upstreams)),
            ("provider", maybe(route.provider.as_ref())),
            ("prompt", V2_Int(route.prompt)),
            ("completion", V2_Int(route.completion)),
            ("limit", V2_Int(route.limit)),
            ("used", V2_Int(route.used)),
        ],
    )
}

fn maybe(value: Option<&String>) -> Val {
    value.map_or_else(none, |value| text(value))
}

impl Facts {
    fn value(&self) -> Val {
        let rules = |of: &Option<Walls>| of.as_ref().map_or_else(none, walls);
        let gateway = &self.gateway;
        record(
            "live::Facts",
            &[
                ("project", maybe(self.project.as_ref())),
                ("writable", ValBool(self.writable)),
                ("asks", ValBool(self.asks)),
                ("reading", rules(&self.reading)),
                ("changing", rules(&self.changing)),
                ("vendor", rules(&self.vendor)),
                ("check", maybe(self.check.as_ref())),
                ("agent", member("live::Engine", &self.agent)),
                ("alias", text(&self.alias)),
                ("routes", catalog(&self.routes)),
                ("microphones", listed(&self.devices.inputs)),
                ("outputs", listed(&self.devices.outputs)),
                ("socket", text(&self.socket)),
                (
                    "quote",
                    gateway.quote.as_ref().map_or_else(none, Quote::value),
                ),
                ("tools", gateway.tools.as_deref().map_or_else(none, strings)),
                ("detail", gateway.detail.as_ref().map_or_else(none, detail)),
                ("version", text(&self.version)),
                ("renderer", text(&self.renderer)),
                ("remote", maybe(self.remote.as_ref())),
                ("trial", ValBool(self.trial)),
            ],
        )
    }
}

pub struct Settings {
    state: live_Settings,
    world: V2_W,
    handle: V2_H,
}

impl Default for Settings {
    fn default() -> Self {
        let (world, handle) = (V2_World(), V2_None());
        let state = live_Settings_New(&Map_::default(), &Map_::default(), &world, &handle);
        Self {
            state,
            world,
            handle,
        }
    }
}

impl Settings {
    /// `kept` is the settings file, and `given` the options at the start.
    pub fn load(&mut self, kept: &[Entry], given: &[Entry], routes: &[RouteInfo]) -> Result<()> {
        self.fire(
            "load",
            &[
                ("kept", entries(kept)),
                ("given", entries(given)),
                ("routes", catalog(routes)),
            ],
        )
    }

    pub fn text(&self, setting: Setting) -> Result<String> {
        let view: Preferences = decode(&live_Settings_Let(
            &self.state,
            &key("view"),
            &self.world,
            &self.handle,
        ))?;
        let choice = view.choices.into_iter().find(|c| c.setting == setting);
        choice.map(|c| c.text).ok_or("missing-setting".into())
    }

    /// A setting that holds a number.
    pub fn number(&self, setting: Setting) -> Result<i64> {
        let text = self.text(setting)?;
        text.parse().map_err(|_| "invalid-setting".into())
    }

    pub fn on(&self, setting: Setting) -> Result<bool> {
        Ok(self.text(setting)? == "on")
    }

    pub fn next(&self, setting: Setting, up: bool, facts: &Facts) -> Result<Option<String>> {
        let fields = [
            ("setting", setting.value()),
            ("up", ValBool(up)),
            ("facts", facts.value()),
        ];
        decode(&self.returned("next", &fields)?)
    }

    pub fn change(&mut self, setting: Setting, value: &str, around: &Around<'_>) -> Result<()> {
        self.fire(
            "change",
            &[
                ("setting", setting.value()),
                ("text", text(value)),
                ("around", around.value()),
            ],
        )
    }

    /// The reset waits for a second word.
    pub fn ask_reset(&mut self) -> Result<()> {
        self.fire("askReset", &[])
    }

    pub fn keep(&mut self) -> Result<()> {
        self.fire("keep", &[])
    }

    pub fn reset(&mut self, around: &Around<'_>) -> Result<()> {
        self.fire("reset", &[("around", around.value())])
    }

    /// The lines of the settings file.
    pub fn kept(&self) -> Result<Vec<Entry>> {
        decode(&self.returned("kept", &[])?)
    }

    pub fn page(&self, facts: &Facts) -> Result<Page> {
        decode_record(
            "live::SettingsPage",
            self.ask("page", &[("facts", facts.value())])?,
        )
    }

    fn returned(&self, op: &str, fields: &[(&str, Val)]) -> Result<Val> {
        self.ask(op, fields)?
            .remove(b"returns".as_slice())
            .ok_or("missing-setting".into())
    }

    fn ask(&self, op: &str, fields: &[(&str, Val)]) -> Result<Map_<Val>> {
        let reply = live_Settings_Call(
            &self.state,
            &key(op),
            &Map_::default(),
            &args(fields),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*reply.outcome != b"answered" {
            return Err(reason(&reply.refusal));
        }
        Ok(reply.after)
    }

    fn fire(&mut self, op: &str, fields: &[(&str, Val)]) -> Result<()> {
        let (op, facts, fields) = (key(op), Map_::default(), args(fields));
        let reply = live_Settings_Call(
            &self.state,
            &op,
            &facts,
            &fields,
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*reply.outcome != b"moved" {
            return Err(reason(&reply.refusal));
        }
        let checked = live_Settings_Check(
            &reply.next,
            &facts,
            true,
            &op,
            &fields,
            &reply.after,
            &self.world,
            &self.handle,
        );
        if !checked.violations.is_empty() || !checked.unknown.is_empty() || !checked.open.is_empty()
        {
            return Err("invalid-setting".into());
        }
        self.state = reply.next;
        Ok(())
    }
}
