//! Same-user, read-only commands for the terminal and other local views.
//! The generated directory projects committed Status values into public rows.
use std::path::Path;

use agents::{V2_Val as Val, *};
use serde::{Deserialize, Serialize};

use crate::engine::{boolean, key, text};
use crate::{Error, Result, socket};

pub(crate) const PAGE: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Backend {
    Recorded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunState {
    Running,
    Paused,
    Blocked,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Ready,
    Dispatched,
    Received,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Baseline,
    CheckBaseline,
    Propose,
    Stage,
    Verify,
    CheckPatch,
    Finish,
}

/// One committed revision, without a prompt, ticket, path or tool input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunSummary {
    pub run: String,
    pub backend: Backend,
    pub revision: i64,
    pub state: RunState,
    pub stage: Stage,
    pub action: Option<Action>,
    pub model_turns: i64,
    pub tool_replies: i64,
    pub verified: bool,
    pub unresolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPage {
    pub runs: Vec<RunSummary>,
    pub next: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Browse {
    List { after: Option<String> },
    Status { run: String },
}

// The generated ABI expands a record query into individual named outputs.
fn record(name: &str, outputs: Map_<Val>) -> Result<Vec<u8>> {
    if outputs.is_empty() {
        return Err(Error::Model);
    }
    let (keys, values) = outputs.into_iter().unzip();
    let value = V2_RecOf(&key(name), &keys, &values);
    Ok(V2_ToJson(&value, &Default::default(), true).into_owned())
}

impl Browse {
    fn inputs(&self) -> (Str_, Map_<Val>) {
        let (op, name, value) = match self {
            Self::List { after } => (
                "list",
                "after",
                after.as_deref().map(text).unwrap_or_else(|| Val {
                    kind: key("null"),
                    ..Default::default()
                }),
            ),
            Self::Status { run } => ("status", "run", text(run)),
        };
        (key(op), [(key(name), value)].into_iter().collect())
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let (op, inputs) = self.inputs();
        let (world, handle, facts) = (V2_World(), V2_None(), Map_::default());
        let client =
            runtime_DirectoryClient_New(&Map_::default(), &Map_::default(), &world, &handle);
        let out = runtime_DirectoryClient_Call(
            &client,
            &op,
            &facts,
            inputs,
            &Map_::default(),
            &Val::default(),
            &world,
            &handle,
        );
        if &*out.outcome != b"answered" || !out.ev.is_empty() {
            return Err(Error::Model);
        }
        let name = match self {
            Self::List { .. } => "runtime::ListRuns",
            Self::Status { .. } => "runtime::ReadRun",
        };
        record(name, out.after)
    }

    pub(crate) fn answer(&self, snapshots: Vec<Val>, more: bool) -> Result<String> {
        let (op, inputs) = self.inputs();
        let (world, handle, facts) = (V2_World(), V2_None(), Map_::default());
        let params = [
            (key("snapshots"), V2_ListOf(&snapshots.into())),
            (key("more"), boolean(more)),
        ]
        .into_iter()
        .collect();
        let service = runtime_Directory_New(&params, &Map_::default(), &world, &handle);
        let out = runtime_Directory_Call(
            &service,
            &op,
            &facts,
            inputs,
            &Map_::default(),
            &Val::default(),
            &world,
            &handle,
        );
        if &*out.outcome == b"refused" {
            return Err(match &*out.refusal {
                b"unknown-run" => Error::Missing,
                _ => Error::Invalid,
            });
        }
        if &*out.outcome != b"answered" || !out.ev.is_empty() {
            return Err(Error::Model);
        }
        let name = match self {
            Self::List { .. } => "runtime::RunPage",
            Self::Status { .. } => "runtime::RunSummary",
        };
        String::from_utf8(record(name, out.after)?).map_err(|_| Error::Model)
    }

    fn send<T: serde::de::DeserializeOwned>(&self, root: &Path) -> Result<T> {
        let body = socket::exchange(root, &self.encode()?).map_err(|error| match error {
            Error::Refused(reason) if reason == "unknown run" => Error::Missing,
            Error::Refused(reason) if reason == "invalid request" => Error::Invalid,
            Error::Refused(_) => Error::Unavailable,
            other => other,
        })?;
        serde_json::from_str(&body).map_err(|_| Error::Invalid)
    }
}

impl RunSummary {
    // A reply is untrusted at the terminal. Only the run ID is text.
    fn validate(&self) -> Result<()> {
        if self.run.len() > 64
            || !self
                .run
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !self
                .run
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || self.revision < 1
            || self.model_turns < 0
            || self.tool_replies < 0
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

/// Read the next page, in run ID order. Pass the previous page's next ID as after.
pub fn list(root: &Path, after: Option<&str>) -> Result<RunPage> {
    let page: RunPage = Browse::List {
        after: after.map(str::to_owned),
    }
    .send(root)?;
    if page.runs.len() > PAGE {
        return Err(Error::Invalid);
    }
    let mut previous = after;
    for row in &page.runs {
        row.validate()?;
        if previous.is_some_and(|id| id >= row.run.as_str()) {
            return Err(Error::Invalid);
        }
        previous = Some(&row.run);
    }
    if page.next.is_some() && (page.runs.is_empty() || page.next.as_deref() != previous) {
        return Err(Error::Invalid);
    }
    Ok(page)
}

/// Read the same row as list, checking that the daemon answered for the requested run.
pub fn status(root: &Path, run: &str) -> Result<RunSummary> {
    let row: RunSummary = Browse::Status {
        run: run.to_owned(),
    }
    .send(root)?;
    row.validate()?;
    if row.run != run {
        return Err(Error::Invalid);
    }
    Ok(row)
}
