//! The private writer advances the model. Local peers can only submit these commands.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub run: String,
    pub command: Command,
}

#[derive(Debug, Clone, Serialize, Deserialize, Eq, PartialEq)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    Start {
        request: String,
        expected: i64,
        prompt: String,
        paused: bool,
    },
    Inspect {},
    Snapshot {},
    Watch {
        after: i64,
    },
    Resume {
        request: String,
        expected: i64,
        single: bool,
    },
    Interrupt {
        request: String,
        since: i64,
    },
    Cancel {
        request: String,
        expected: i64,
    },
}

impl Command {
    pub(crate) fn request_id(&self) -> Option<&str> {
        match self {
            Self::Start { request, .. }
            | Self::Resume { request, .. }
            | Self::Interrupt { request, .. }
            | Self::Cancel { request, .. } => Some(request),
            Self::Inspect {} | Self::Snapshot {} | Self::Watch { .. } => None,
        }
    }
}
