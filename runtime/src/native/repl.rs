//! Terminal lifecycle and dialogue live in the generated Repl.
use super::{Result, RouteInfo, live::*, protocol::Round};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    Idle,
    Submit,
    Help,
    Usage,
    Stats,
    Settings,
    Create,
    Agents,
    Agent,
    Model,
    Theme,
    Audio,
    Compact,
    Changes,
    Export,
    Mcp,
    Shell,
    Context,
    Clear,
    Quit,
    Unknown,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub details: bool,
    pub draft: String,
    pub cursor: usize,
    pub intent: Intent,
    pub argument: String,
    pub agent: String,
    pub alias: String,
    pub pending: Option<String>,
    pub previous: Vec<Round>,
    pub spent: i64,
    /// Which tool output is open, counted over the rows that have one.
    pub opened: Option<usize>,
    /// Which sub-agent is on the page, counted over all of the chat.
    pub visited: Option<usize>,
    /// The draft stays until the running turn has ended.
    pub waits: bool,
}

/// One tool call of a turn, how it ended and the text that came back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deed {
    pub tool: String,
    pub target: String,
    pub end: String,
    pub output: String,
}

impl Deed {
    fn value(&self) -> Val {
        record(
            "live::Deed",
            &[
                ("tool", text(&self.tool)),
                ("target", text(&self.target)),
                ("end", text(&self.end)),
                ("output", text(&self.output)),
            ],
        )
    }
}

pub(super) fn catalog(routes: &[RouteInfo]) -> Val {
    let routes = routes
        .iter()
        .map(|route| {
            record(
                "live::RouteInfo",
                &[
                    ("alias", text(&route.alias)),
                    ("codex", ValBool(route.codex)),
                    ("claude", ValBool(route.claude)),
                ],
            )
        })
        .collect();
    V2_ListOf(&routes)
}

pub struct Repl {
    state: live_Repl,
    world: V2_W,
    handle: V2_H,
}

impl Default for Repl {
    fn default() -> Self {
        let (world, handle) = (V2_World(), V2_None());
        let state = live_Repl_New(&Map_::default(), &Map_::default(), &world, &handle);
        Self {
            state,
            world,
            handle,
        }
    }
}
impl Repl {
    pub fn screen(&self) -> Result<Screen> {
        decode(&live_Repl_Let(
            &self.state,
            &key("view"),
            &self.world,
            &self.handle,
        ))
    }
    pub fn menu(&self, models: &[String], themes: &[String]) -> Result<Vec<String>> {
        let response = live_Repl_Call(
            &self.state,
            &key("menu"),
            &Map_::default(),
            args(&[("models", strings(models)), ("themes", strings(themes))]),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*response.outcome != b"answered" {
            return Err(reason(&response.refusal));
        }
        decode(
            response
                .after
                .get(b"returns".as_slice())
                .ok_or("missing-menu")?,
        )
    }

    pub fn complete(&mut self, index: usize, models: &[String], themes: &[String]) -> Result<()> {
        self.fire(
            "complete",
            &[
                ("index", V2_Int(index as i64)),
                ("models", strings(models)),
                ("themes", strings(themes)),
            ],
        )
    }

    pub fn aliases(&self, agent: &str, routes: &[RouteInfo]) -> Result<Vec<String>> {
        let reply = live_Repl_Call(
            &self.state,
            &key("aliases"),
            &Map_::default(),
            args(&[("agent", text(agent)), ("routes", catalog(routes))]),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        decode(
            reply
                .after
                .get(b"returns".as_slice())
                .ok_or("missing-aliases")?,
        )
    }
    pub fn select(&mut self, agent: &str, alias: &str, routes: &[RouteInfo]) -> Result<()> {
        self.fire(
            "select",
            &[
                ("agent", text(agent)),
                ("alias", text(alias)),
                ("routes", catalog(routes)),
            ],
        )
    }

    fn fire(&mut self, op: &str, fields: &[(&str, Val)]) -> Result<()> {
        let (op, values, facts) = (key(op), args(fields), Map_::default());
        let call = live_Repl_Call(
            &self.state,
            &op,
            &facts,
            values.clone(),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*call.outcome != b"moved" {
            return Err(reason(&call.refusal));
        }
        let ck = live_Repl_Check(
            &call.next,
            &facts,
            true,
            &op,
            &values,
            &call.after,
            &self.world,
            &self.handle,
        );
        if !ck.violations.is_empty() || !ck.unknown.is_empty() || !ck.open.is_empty() {
            return Err("invalid-view".into());
        }
        self.state = call.next;
        Ok(())
    }
    pub fn insert(&mut self, line: &str) -> Result<()> {
        self.fire("insert", &[("text", text(line))])
    }
    pub fn key(&mut self, name: &str) -> Result<()> {
        self.fire("edit", &[("key", member("live::Key", name))])
    }
    pub fn inspect(&mut self) -> Result<()> {
        self.fire("inspect", &[])
    }
    pub fn reveal(&mut self, row: Option<usize>, rows: usize) -> Result<()> {
        let row = row.map_or_else(none, |n| V2_Int(n as i64));
        self.fire("reveal", &[("row", row), ("rows", V2_Int(rows as i64))])
    }
    /// Show a sub-agent in place of the chat, or the one after it without a
    /// `row`. `newest` is the first one of the newest call.
    pub fn visit(&mut self, row: Option<usize>, newest: usize, rows: usize) -> Result<()> {
        let row = row.map_or_else(none, |n| V2_Int(n as i64));
        self.fire(
            "visit",
            &[
                ("row", row),
                ("newest", V2_Int(newest as i64)),
                ("rows", V2_Int(rows as i64)),
            ],
        )
    }
    pub fn leave(&mut self) -> Result<()> {
        self.fire("leave", &[])
    }
    pub fn enter(&mut self) -> Result<Screen> {
        self.fire("enter", &[])?;
        self.screen()
    }
    pub fn finish(&mut self, answer: Option<&str>, units: i64) -> Result<()> {
        self.fire(
            "finish",
            &[
                ("reply", answer.map(text).unwrap_or_else(none)),
                ("units", V2_Int(units)),
            ],
        )
    }
    /// End the turn without an answer. The next prompt carries the reason and
    /// what the turn did.
    pub fn fail(
        &mut self,
        problem: &str,
        limit: bool,
        calls: i64,
        deeds: &[Deed],
        units: i64,
    ) -> Result<()> {
        let deeds = deeds.iter().map(Deed::value).collect();
        self.fire(
            "fail",
            &[
                ("problem", text(problem)),
                ("limit", ValBool(limit)),
                ("calls", V2_Int(calls)),
                ("deeds", V2_ListOf(&deeds)),
                ("units", V2_Int(units)),
            ],
        )
    }
}

/// What a chat wants from the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Need {
    None,
    Reply,
    Failure,
    Approval,
}

fn needs(chats: &[Need]) -> Val {
    let value = |need: &Need| {
        let name = match need {
            Need::None => "none",
            Need::Reply => "reply",
            Need::Failure => "failure",
            Need::Approval => "approval",
        };
        member("live::Need", name)
    };
    V2_ListOf(&chats.iter().map(value).collect())
}

#[derive(Debug, Deserialize)]
pub struct Focus {
    pub active: usize,
    pub selected: usize,
    pub count: usize,
    pub browsing: bool,
}

pub struct Sessions {
    state: live_Sessions,
    world: V2_W,
    handle: V2_H,
}

impl Default for Sessions {
    fn default() -> Self {
        let (world, handle) = (V2_World(), V2_None());
        let state = live_Sessions_New(&Map_::default(), &Map_::default(), &world, &handle);
        Self {
            state,
            world,
            handle,
        }
    }
}

impl Sessions {
    pub fn focus(&self) -> Result<Focus> {
        decode(&live_Sessions_Let(
            &self.state,
            &key("view"),
            &self.world,
            &self.handle,
        ))
    }

    /// How many chats want something, without the one on the page. `settings`
    /// tells that the settings cover that one.
    pub fn attention(&self, chats: &[Need], settings: bool) -> Result<usize> {
        let reply = live_Sessions_Call(
            &self.state,
            &key("attention"),
            &Map_::default(),
            &args(&[("needs", needs(chats)), ("settings", ValBool(settings))]),
            &Map_::default(),
            &Val::default(),
            &self.world,
            &self.handle,
        );
        if &*reply.outcome != b"answered" {
            return Err(reason(&reply.refusal));
        }
        decode(
            reply
                .after
                .get(b"returns".as_slice())
                .ok_or("missing-attention")?,
        )
    }

    pub fn navigate(&mut self, action: &str) -> Result<()> {
        let action = member("live::Navigation", action);
        self.fire("navigate", &[("action", action)])
    }

    /// Open the chat with the most urgent need.
    pub fn attend(&mut self, chats: &[Need], settings: bool) -> Result<()> {
        self.fire(
            "attend",
            &[("needs", needs(chats)), ("settings", ValBool(settings))],
        )
    }

    fn fire(&mut self, op: &str, fields: &[(&str, Val)]) -> Result<()> {
        let (op, facts, fields) = (key(op), Map_::default(), args(fields));
        let reply = live_Sessions_Call(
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
        let checked = live_Sessions_Check(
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
            return Err("invalid-session-focus".into());
        }
        self.state = reply.next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_different_agent_gets_new_context_and_the_remaining_budget() {
        let mut ui = Repl::default();
        let initial = ui.screen().unwrap();
        assert_eq!(initial.agent, "native");
        assert_eq!(initial.alias, "code");
        ui.insert("One\ntwo").unwrap();
        assert_eq!(ui.enter().unwrap().pending.as_deref(), Some("One\ntwo"));
        ui.finish(Some("Reply"), 5).unwrap();
        ui.insert("/ag").unwrap();
        assert_eq!(ui.menu(&[], &[]).unwrap(), ["/agent"]);
        ui.insert("ent codex").unwrap();
        let command = ui.enter().unwrap();
        assert_eq!(command.intent, Intent::Agent);
        assert_eq!(command.argument, "codex");
        let routes = [RouteInfo {
            alias: "code".into(),
            codex: true,
            claude: false,
        }];
        assert_eq!(
            ui.select("claude", "code", &routes).unwrap_err(),
            "incompatible-model"
        );
        assert_eq!(ui.screen().unwrap().previous.len(), 1);
        // One more stays than a request takes, so that the loss is seen.
        for _ in 0..40 {
            ui.insert("Next").unwrap();
            ui.enter().unwrap();
            ui.finish(Some("Reply"), 0).unwrap();
        }
        let previous = ui.screen().unwrap().previous;
        assert_eq!(
            (
                previous.len(),
                super::super::protocol::recent(&previous).len()
            ),
            (33, 32)
        );
        ui.select("codex", "code", &routes).unwrap();
        let selected = ui.screen().unwrap();
        assert_eq!(selected.agent, "codex");
        assert_eq!(selected.spent, 5);
        assert!(selected.previous.is_empty());
    }

    #[test]
    fn completing_a_command_or_value_only_edits_the_draft() {
        let mut ui = Repl::default();
        let models = ["coding".into(), "code".into()];
        let themes = ["terminal".into(), "warm".into()];
        ui.insert("/mo").unwrap();
        ui.complete(0, &models, &themes).unwrap();
        assert_eq!(ui.screen().unwrap().draft, "/model ");
        ui.insert("co").unwrap();
        assert_eq!(
            ui.menu(&models, &themes).unwrap(),
            ["/model coding", "/model code"]
        );
        ui.complete(1, &models, &themes).unwrap();
        let screen = ui.screen().unwrap();
        assert_eq!(screen.draft, "/model code");
        assert_eq!(screen.cursor, screen.draft.len());
        assert_eq!(screen.intent, Intent::Idle);
        assert!(screen.pending.is_none());
        ui.key("clear").unwrap();
        ui.insert("/theme w").unwrap();
        assert_eq!(ui.complete(1, &models, &themes).unwrap_err(), "no-match");
        ui.complete(0, &models, &themes).unwrap();
        let screen = ui.enter().unwrap();
        assert_eq!(screen.intent, Intent::Theme);
        assert_eq!(screen.argument, "warm");
        assert!(screen.pending.is_none());
    }
}
