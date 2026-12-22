//! Bind work's task, result, sandbox and service contracts. All host paths
//! come from trusted launch data. The model supplies only the result fields.
use super::{Result, worker::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub key: String,
    pub role: String,
    pub goal: String,
    pub directory: PathBuf,
    pub returns: Vec<Field>,
    pub ceiling: i64,
    pub deadline: i64,
}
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub model: String,
    pub tools: Vec<String>,
    pub writes: bool,
    pub ceiling: i64,
    pub deadline: i64,
    pub memory: String,
    pub cpu: String,
    pub processes: i64,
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

fn dict<'a>(items: impl Iterator<Item = (&'a String, Val)>) -> Val {
    let (names, values) = items.map(|(n, v)| (text(n), v)).unzip();
    V2_MapOf(&names, &values)
}

impl Role {
    pub fn workspace_tools(&self) -> Result<Vec<super::protocol::Tool>> {
        self.tools
            .iter()
            .filter(|s| s.as_str() != "finish")
            .map(|name| {
                serde_json::from_value(serde_json::Value::String(name.clone()))
                    .map_err(|_| "invalid-tool".into())
            })
            .collect()
    }
    fn limits(&self) -> Val {
        record(
            "work-sandbox::Limits",
            &[
                ("memory", text(&self.memory)),
                ("cpu", text(&self.cpu)),
                ("processes", V2_Int(self.processes)),
            ],
        )
    }
    fn value(&self) -> Val {
        record(
            "work-worker::Role",
            &[
                ("model", text(&self.model)),
                ("tools", strings(&self.tools)),
                ("writes", ValBool(self.writes)),
                ("ceiling", V2_Int(self.ceiling)),
                ("deadline", V2_Int(self.deadline)),
                ("limits", self.limits()),
            ],
        )
    }
}

impl Task {
    fn value(&self) -> Val {
        let fields = self
            .returns
            .iter()
            .map(|f| {
                record(
                    "work-worker::Field",
                    &[
                        ("name", text(&f.name)),
                        ("kind", member("work-worker::Kind", f.kind.name())),
                        ("required", ValBool(f.required)),
                    ],
                )
            })
            .collect();
        record(
            "work-worker::Task",
            &[
                ("key", text(&self.key)),
                ("role", text(&self.role)),
                ("goal", text(&self.goal)),
                ("returns", V2_ListOf(&fields)),
                ("ceiling", V2_Int(self.ceiling)),
                ("deadline", V2_Int(self.deadline)),
            ],
        )
    }

    pub fn admit(&self, role: &Role) -> Result<()> {
        let roles = dict(std::iter::once((&self.role, role.value())));
        if !decode::<bool>(&query(
            "admit",
            &[("task", self.value()), ("roles", roles)],
        )?)? {
            return Err("invalid-task".into());
        }
        Ok(())
    }

    pub fn accept(&self, fields: &Fields) -> Result<()> {
        let supplied = dict(fields.iter().map(|(k, v)| {
            let (variant, value) = match v {
                Given::Text(s) => ("text", text(s)),
                Given::Number(n) => ("number", V2_Int(*n)),
                Given::Flag(b) => ("flag", ValBool(*b)),
            };
            (
                k,
                V2_Ctor(&key("work-worker::Given"), &key(variant), &value),
            )
        }));
        if decode::<bool>(&query(
            "accept",
            &[("task", self.value()), ("fields", supplied)],
        )?)? {
            Ok(())
        } else {
            Err("bad-answer".into())
        }
    }

    pub fn unit(
        &self,
        role: &Role,
        unit: &str,
        environment: &BTreeMap<String, String>,
        command: &[String],
        after: &[String],
    ) -> Result<Vec<String>> {
        let config = record(
            "work-sandbox::Unit",
            &[
                ("name", text(unit)),
                ("limits", role.limits()),
                ("seconds", V2_Int(self.deadline)),
                ("env", dict(environment.iter().map(|(k, v)| (k, text(v))))),
                ("command", strings(command)),
                ("after", strings(after)),
            ],
        );
        decode(&query("unit", &[("config", config)])?)
    }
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
