//! Terminal lifecycle and dialogue live in the generated Repl.
use super::{Result, live::*, protocol::Round};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    Idle,
    Submit,
    Help,
    Usage,
    Clear,
    Quit,
    Unknown,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub draft: String,
    pub cursor: usize,
    pub intent: Intent,
    pub pending: Option<String>,
    pub previous: Vec<Round>,
    pub spent: i64,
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
}
