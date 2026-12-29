//! Trusted, receive-only connector binding. A separate owner-only store holds one subscription.
//! Returned acknowledgements are for the connector. Workers receive only the generated work view.
use agents::{V2_Val as Val, *};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::LazyLock;

use crate::{
    Error, Result,
    engine::{key, renamed, string, text},
    storage::Store,
};

static MODEL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{:x}",
        Sha256::digest(include_bytes!("../../build/inbox-model.v2.json"))
    )
});
const RECORD: &str = "inbox";
// The previous model persisted the exact history record, before dispositions existed.
const PRE_EXHAUST: &str = "cbb489c4c7928ca3cca9c0a3803ac81463101477faaf313805bc9eeccc712792";
// The checkpoint is identical. This model did not yet refuse a claim past the last instant.
const PRE_LIMIT: &str = "9be8b81874240f58e85b4af13c10f5d0091bc4f485f290a00e23cf7efc05c6f8";
// The checkpoint is identical. This model had its own names for the types.
const PRE_PACKAGE: &str = "4edb34247d5b214445a0c6e240250722f718b25c9479c22521416656e310e826";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Subscription {
    pub tenant: i64,
    pub app: String,
    pub installation: String,
    pub workspace: String,
    pub channel: String,
    pub member: String,
    pub revision: i64,
    pub capacity: i64,
    pub lease: i64,
    pub attempts: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Member,
    Bot,
    App,
    Edit,
    External,
    Unsupported,
}

#[derive(Clone, Debug)]
pub struct Mention {
    pub event: String,
    pub workspace: String,
    pub channel: String,
    pub sender: String,
    pub origin: Origin,
    pub timestamp: String,
    pub thread: Option<String>,
    pub issue: i64,
}

#[derive(Clone, Debug)]
pub struct Envelope {
    pub tenant: i64,
    pub app: String,
    pub installation: String,
    pub revision: i64,
    pub connection: u64,
    pub envelope: String,
    pub message: Mention,
}

#[derive(Clone, Copy, Deserialize, Debug, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Queued,
    Ignored,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Ack {
    pub connection: u64,
    pub envelope: String,
    pub decision: Decision,
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Support,
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub run: String,
    pub role: Role,
    pub generation: i64,
    pub expires: i64,
    pub issue: i64,
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lease {
    pub event: String,
    pub worker: String,
    pub generation: i64,
    pub expires: i64,
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    pub queued: i64,
    pub claimed: i64,
    pub awaiting: i64,
    pub exhausted: i64,
    pub completed: i64,
    pub ignored: i64,
    pub expired: i64,
    pub revoked: bool,
}

fn checked(check: runtime_Inbox_Checked) -> Result<()> {
    if !check.violations.is_empty() || !check.unknown.is_empty() || !check.open.is_empty() {
        return Err(Error::Model);
    }
    Ok(())
}

fn member(name: &str) -> Val {
    Val {
        kind: key("member"),
        s: key(name),
        ..Default::default()
    }
}

fn fields(values: &[(&str, Val)]) -> Map_<Val> {
    values.iter().map(|(k, v)| (key(k), v.clone())).collect()
}

fn typed(name: &str, values: &[(&str, Val)]) -> Val {
    let (keys, values) = values.iter().map(|(k, v)| (key(k), v.clone())).unzip();
    V2_RecOf(&key(name), &keys, &values)
}

impl Subscription {
    fn value(&self) -> Val {
        typed(
            "agentic-sdk::Subscription",
            &[
                ("tenant", V2_Int(self.tenant)),
                ("app", text(&self.app)),
                ("installation", text(&self.installation)),
                ("workspace", text(&self.workspace)),
                ("channel", text(&self.channel)),
                ("member", text(&self.member)),
                ("revision", V2_Int(self.revision)),
                ("capacity", V2_Int(self.capacity)),
                ("lease", V2_Int(self.lease)),
                ("attempts", V2_Int(self.attempts)),
            ],
        )
    }
}

impl Mention {
    fn value(&self) -> Val {
        let origin = match self.origin {
            Origin::Member => "member",
            Origin::Bot => "bot",
            Origin::App => "app",
            Origin::Edit => "edit",
            Origin::External => "external",
            Origin::Unsupported => "unsupported",
        };
        typed(
            "agentic-sdk::Mention",
            &[
                ("event", text(&self.event)),
                ("workspace", text(&self.workspace)),
                ("channel", text(&self.channel)),
                ("sender", text(&self.sender)),
                (
                    "origin",
                    member(&format!("agentic-sdk::InboundOrigin.{origin}")),
                ),
                ("timestamp", text(&self.timestamp)),
                (
                    "thread",
                    self.thread.as_deref().map(text).unwrap_or_else(|| Val {
                        kind: key("null"),
                        ..Default::default()
                    }),
                ),
                ("issue", V2_Int(self.issue)),
            ],
        )
    }
}

pub struct Inbox {
    store: Store,
    model: runtime_Inbox,
    version: i64,
    usable: bool,
    world: V2_W,
    handle: V2_H,
}

impl Inbox {
    pub fn open(path: &Path, route: &Subscription) -> Result<Self> {
        let mut store = Store::open(path)?;
        if store.ids()?.iter().any(|id| id != RECORD) {
            return Err(Error::Incompatible);
        }
        let existing = store.load(RECORD)?;
        let world = V2_World();
        let handle = V2_None();
        let mut state = Map_::default();
        let mut view = "checkpoint";
        let mut stored = String::new();
        if let Some(record) = &existing {
            let (digest, body) = record.text.split_once('\n').ok_or(Error::Incompatible)?;
            let (schema, raw) = body.split_once('\n').ok_or(Error::Incompatible)?;
            let current = schema == MODEL.as_str();
            if !(current || [PRE_EXHAUST, PRE_LIMIT, PRE_PACKAGE].contains(&schema))
                || record.version < 1
                || digest != format!("{:x}", Sha256::digest(body.as_bytes()))
            {
                return Err(Error::Incompatible);
            }
            stored = if current {
                raw.to_owned()
            } else {
                renamed(raw)
            };
            let saved = V2_Of(&key(&stored), 0);
            if &*saved.kind != b"record" {
                return Err(Error::Incompatible);
            }
            let history = if schema == PRE_EXHAUST {
                view = "history";
                saved
            } else {
                state.insert(key("exhausted"), V2_RecField(&saved, &key("exhausted")));
                V2_RecField(&saved, &key("history"))
            };
            state.extend(
                V2_Entries(&history, 0)
                    .into_iter()
                    .map(|name| name.s)
                    .zip(V2_Entries(&history, 1)),
            );
        }
        let model = runtime_Inbox_New(&Map_::default(), &state, &world, &handle);
        let mut inbox = Self {
            store,
            model,
            usable: true,
            version: existing.as_ref().map_or(0, |r| r.version),
            world,
            handle,
        };
        if existing.is_some() {
            checked(runtime_Inbox_Check(
                &inbox.model,
                &Map_::default(),
                false,
                &key(""),
                &Map_::default(),
                &Map_::default(),
                &inbox.world,
                &inbox.handle,
            ))?;
            if inbox.snapshot(&inbox.model, view)? != stored
                || inbox.model.s_subscription != route.value()
            {
                return Err(Error::Incompatible);
            }
        } else {
            inbox.write("install", &[("subscription", route.value())])?;
        }
        Ok(inbox)
    }

    fn snapshot(&self, model: &runtime_Inbox, view: &str) -> Result<String> {
        let snapshot = runtime_Inbox_Let(model, &key(view), &self.world, &self.handle);
        if &*snapshot.kind != b"record" {
            return Err(Error::Model);
        }
        string(V2_Json(&snapshot))
    }

    fn encode(&self, model: &runtime_Inbox) -> Result<String> {
        let body = format!("{}\n{}", *MODEL, self.snapshot(model, "checkpoint")?);
        Ok(format!("{:x}\n{body}", Sha256::digest(body.as_bytes())))
    }

    fn call(&self, op: &str, values: &[(&str, Val)], caller: &Val) -> Result<runtime_Inbox_Called> {
        if !self.usable {
            return Err(Error::Unavailable);
        }
        let args = fields(values);
        let facts = Map_::default();
        let response = runtime_Inbox_Call(
            &self.model,
            &key(op),
            &facts,
            &args,
            &Map_::default(),
            caller,
            &self.world,
            &self.handle,
        );
        if &*response.outcome == b"refused" {
            return Err(Error::Refused(string(response.refusal)?));
        }
        if &*response.outcome == b"moved" {
            checked(runtime_Inbox_Check(
                &response.next,
                &facts,
                true,
                &key(op),
                &args,
                &response.after,
                &self.world,
                &self.handle,
            ))?;
        }
        Ok(response)
    }

    fn write(&mut self, op: &str, args: &[(&str, Val)]) -> Result<()> {
        let reply = self.call(op, args, &Val::default())?;
        self.commit(reply)
    }

    fn commit(&mut self, reply: runtime_Inbox_Called) -> Result<()> {
        if &*reply.outcome != b"moved" || !reply.ev.is_empty() {
            return Err(Error::Model);
        }
        if self.model != reply.next {
            let data = self.encode(&reply.next)?;
            self.usable = false;
            self.version = self.store.save(RECORD, self.version, &data)?;
            self.model = reply.next;
            self.usable = true;
        }
        Ok(())
    }

    /// The caller can send the returned acknowledgement only on this envelope's connection.
    pub fn receive(&mut self, envelope: Envelope) -> Result<Ack> {
        if envelope.connection == 0
            || envelope.envelope.is_empty()
            || envelope.envelope.len() > 128
            || !envelope
                .envelope
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(Error::Invalid);
        }
        self.write(
            "receive",
            &[
                ("tenant", V2_Int(envelope.tenant)),
                ("app", text(&envelope.app)),
                ("installation", text(&envelope.installation)),
                ("revision", V2_Int(envelope.revision)),
                ("message", envelope.message.value()),
            ],
        )?;
        let mut decision = self.call(
            "decision",
            &[("event", text(&envelope.message.event))],
            &Val::default(),
        )?;
        Ok(Ack {
            connection: envelope.connection,
            envelope: envelope.envelope,
            decision: decode(
                &decision
                    .after
                    .remove(b"returns".as_slice())
                    .ok_or(Error::Model)?,
            )?,
        })
    }

    pub fn claim(
        &mut self,
        event: &str,
        root: &str,
        worker: &str,
        revision: i64,
        at: i64,
    ) -> Result<Work> {
        self.write(
            "claim",
            &[
                ("event", text(event)),
                ("root", text(root)),
                ("worker", text(worker)),
                ("revision", V2_Int(revision)),
                ("at", V2_Int(at)),
            ],
        )?;
        self.work(event, worker, revision, at)
    }

    pub fn work(&self, event: &str, worker: &str, revision: i64, at: i64) -> Result<Work> {
        let mut response = self.call(
            "work",
            &[
                ("event", text(event)),
                ("worker", text(worker)),
                ("revision", V2_Int(revision)),
                ("at", V2_Int(at)),
            ],
            &Val::default(),
        )?;
        let mut take = |name: &str| response.after.remove(name.as_bytes()).ok_or(Error::Model);
        decode(&typed(
            "agentic-sdk::InboundWork",
            &[
                ("run", take("run")?),
                ("role", take("role")?),
                ("generation", take("generation")?),
                ("expires", take("expires")?),
                ("issue", take("issue")?),
            ],
        ))
    }

    pub fn finish(
        &mut self,
        event: &str,
        worker: &str,
        generation: i64,
        revision: i64,
        at: i64,
        result: crate::reads::Outcome,
    ) -> Result<()> {
        let status = match result {
            crate::reads::Outcome::Open => "agentic-sdk::IssueStatus.open",
            crate::reads::Outcome::Closed => "agentic-sdk::IssueStatus.closed",
            _ => return Err(Error::Invalid),
        };
        self.write(
            "finish",
            &[
                ("event", text(event)),
                ("worker", text(worker)),
                ("generation", V2_Int(generation)),
                ("revision", V2_Int(revision)),
                ("at", V2_Int(at)),
                ("status", member(status)),
            ],
        )
    }

    /// List final expired leases for the owner, including after a restart.
    pub fn pending(&self, revision: i64, at: i64) -> Result<Vec<Lease>> {
        let response = self.call(
            "pending",
            &[("revision", V2_Int(revision)), ("at", V2_Int(at))],
            &text("owner"),
        )?;
        decode(
            response
                .after
                .get(b"returns".as_slice())
                .ok_or(Error::Model)?,
        )
    }

    /// Only the trusted host holding the private store can bind the owner caller.
    pub fn exhaust(
        &mut self,
        event: &str,
        worker: &str,
        generation: i64,
        revision: i64,
        at: i64,
    ) -> Result<()> {
        let reply = self.call(
            "exhaust",
            &[
                ("event", text(event)),
                ("worker", text(worker)),
                ("generation", V2_Int(generation)),
                ("revision", V2_Int(revision)),
                ("at", V2_Int(at)),
            ],
            &text("owner"),
        )?;
        self.commit(reply)
    }

    pub fn revoke(&mut self, revision: i64) -> Result<()> {
        self.write("revoke", &[("revision", V2_Int(revision))])
    }

    pub fn progress(&self) -> Result<Progress> {
        if !self.usable {
            return Err(Error::Unavailable);
        }
        decode(&runtime_Inbox_Let(
            &self.model,
            &key("progress"),
            &self.world,
            &self.handle,
        ))
    }
}

fn decode<T: serde::de::DeserializeOwned>(v: &Val) -> Result<T> {
    serde_json::from_slice(&V2_ToJson(v, &Default::default(), true)).map_err(|_| Error::Model)
}
