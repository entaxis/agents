//! Bind work's task, result, sandbox and service contracts. All host paths
//! come from trusted launch data. The model supplies only the result fields.
use super::{Result, worker::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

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

/// What a program in a sandbox can reach, read from the words that start it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walls {
    pub read: Vec<String>,
    pub write: Vec<String>,
    /// Empty at the start of the program, whatever the host has there.
    pub empty: Vec<String>,
    pub network: bool,
}

impl Walls {
    /// A word that is not known here is an error, so a sandbox with a new
    /// kind of way out cannot pass for the old one.
    pub(super) fn of(words: &[String]) -> Result<Self> {
        let mut walls = Self {
            network: true,
            ..Self::default()
        };
        let mut words = words.iter().map(String::as_str);
        let mut next = || words.next().unwrap_or_default();
        loop {
            match next() {
                "--ro-bind" => match (next(), next()) {
                    (from, to) if from == to => walls.lay(to).read.push(to.into()),
                    (_, to) => walls.lay(to).empty.push(to.into()),
                },
                "--ro-bind-try" => {
                    let (from, to) = (next(), next());
                    if Path::new(from).exists() {
                        walls.lay(to).read.push(to.into());
                    }
                }
                "--bind" => {
                    let (_, to) = (next(), next());
                    walls.lay(to).write.push(to.into());
                }
                "--tmpfs" => {
                    let to = next();
                    walls.lay(to).empty.push(to.into());
                }
                "--unshare-net" => walls.network = false,
                "--symlink" | "--setenv" => {
                    next();
                    next();
                }
                "--proc" | "--dev" | "--remount-ro" | "--chdir" => {
                    next();
                }
                "--unshare-user"
                | "--disable-userns"
                | "--unshare-ipc"
                | "--unshare-pid"
                | "--unshare-uts"
                | "--unshare-cgroup-try"
                | "--die-with-parent"
                | "--new-session"
                | "--clearenv" => {}
                word if word.starts_with("--") && word != "--" => {
                    return Err("unknown-sandbox-word".into());
                }
                _ => return Ok(walls),
            }
        }
    }

    /// A later mount covers what lies at its path.
    fn lay(&mut self, path: &str) -> &mut Self {
        for list in [&mut self.read, &mut self.write, &mut self.empty] {
            list.retain(|old| !Path::new(old).starts_with(path));
        }
        self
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
            ("env", V2_MapOf(&Default::default(), &Default::default())),
            ("files", strings(files)),
            ("command", strings(command)),
        ],
    );
    decode(&query("sandbox", &[("wanted", wanted)])?)
}
