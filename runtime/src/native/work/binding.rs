//! Bound only for hosts that launch an assigned Work task.
use super::*;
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

fn dict<'a>(items: impl Iterator<Item = (&'a String, Val)>) -> Val {
    let (names, values) = items.map(|(n, v)| (text(n), v)).unzip();
    V2_MapOf(&names, &values)
}

pub fn accepts_key(name: &str) -> Result<bool> {
    decode(&query("accepts_key", &[("key", text(name))])?)
}

pub fn profile(roles: &BTreeMap<String, Role>) -> Result<()> {
    let selected = dict(roles.iter().map(|(name, role)| (name, role.value())));
    query("profile", &[("roles", selected)]).map(|_| ())
}

pub fn cents(units: i64) -> Result<i64> {
    decode(&query("cents", &[("units", V2_Int(units))])?)
}

pub fn instructions() -> Result<String> {
    decode(&query("instructions", &[])?)
}

impl Role {
    pub fn workspace_tools(&self) -> Result<Vec<crate::native::protocol::Tool>> {
        decode(&query("grants", &[("role", self.value())])?)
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

    pub fn budget(&self, quote: i64) -> Result<i64> {
        decode(&query(
            "budget",
            &[("ceiling", V2_Int(self.ceiling)), ("quote", V2_Int(quote))],
        )?)
    }

    pub fn reviewer(&self) -> Result<bool> {
        decode(&query("reviewer", &[("role", text(&self.role))])?)
    }

    pub fn unit(
        &self,
        role: &Role,
        unit: &str,
        environment: &BTreeMap<String, String>,
        executable: &str,
        wait: bool,
    ) -> Result<Vec<String>> {
        decode(&query(
            "command",
            &[
                ("name", text(unit)),
                ("limits", role.limits()),
                ("seconds", V2_Int(self.deadline)),
                ("env", dict(environment.iter().map(|(k, v)| (k, text(v))))),
                ("executable", text(executable)),
                ("key", text(&self.key)),
                ("wait", ValBool(wait)),
            ],
        )?)
    }
}
