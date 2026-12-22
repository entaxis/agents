//! Bind work's task, result, sandbox and service contracts. All host paths
//! come from trusted launch data. The model supplies only the result fields.
use super::{Result, worker::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(feature = "worker")]
mod binding;
#[cfg(feature = "worker")]
pub use binding::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    #[serde(rename = "type", alias = "kind")]
    pub kind: Kind,
    pub required: bool,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Number,
    Flag,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Flag => "flag",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Given {
    Text(String),
    Number(i64),
    Flag(bool),
}
pub type Fields = BTreeMap<String, Given>;

fn query(op: &str, values: &[(&str, Val)]) -> Result<Val> {
    let (w, h) = (V2_World(), V2_None());
    let model = worknative_Contract_New(&Map_::default(), &Map_::default(), &w, &h);
    let mut reply = worknative_Contract_Call(
        &model,
        &key(op),
        &Map_::default(),
        &args(values),
        &Map_::default(),
        &Val::default(),
        &w,
        &h,
    );
    if &*reply.outcome != b"answered" {
        return Err(reason(&reply.refusal));
    }
    reply
        .after
        .remove(b"returns".as_slice())
        .ok_or("work-missing-result".into())
}

pub(super) fn sandbox(
    home: &str,
    root: &str,
    repository: &str,
    ways: &str,
    writes: bool,
    files: &[String],
    command: &[String],
) -> Result<Vec<String>> {
    let wanted = record(
        "work-sandbox::Wanted",
        &[
            ("home", text(home)),
            ("directory", text(root)),
            ("repository", text(repository)),
            ("writes", ValBool(writes)),
            ("ways", text(ways)),
            ("offer", none()),
            ("env", V2_MapOf(&Vec::new(), &Vec::new())),
            ("files", strings(files)),
            ("command", strings(command)),
        ],
    );
    decode(&query("sandbox", &[("wanted", wanted)])?)
}
