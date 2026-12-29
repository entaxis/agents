//! Bind the generated two-instance world, including its deliveries and invariants.
use crate::{Command, Error, Result, names::conversation_new};
use agents::{V2_Val as Val, *};

pub(crate) fn key(s: &str) -> Str_ {
    s.as_bytes().to_vec().into()
}
pub(crate) fn text(s: &str) -> Val {
    Val {
        kind: key("text"),
        s: key(s),
        ..Default::default()
    }
}
pub(crate) fn boolean(b: bool) -> Val {
    Val {
        kind: key("bool"),
        b,
        ..Default::default()
    }
}

pub(crate) fn string(bytes: Str_) -> Result<String> {
    String::from_utf8(bytes.into_owned()).map_err(|_| Error::Model)
}

/// The same record with the names that its types have since they come from the package.
/// Only the key `type` names one: a quote inside a stored text is escaped.
pub(crate) fn renamed(raw: &str) -> String {
    const KEY: &str = "\"type\":\"";
    let mut parts = raw.split(KEY);
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_at(part.find('"').unwrap_or(part.len()));
        let own = match name {
            "agents::DelegatedTask" => "DelegatedWork",
            "agents::Exchange" => "SessionExchange",
            "agents::Outline" => "FileOutline",
            "agents::Phase" => "AgentRunPhase",
            "agents::Search" => "FileSearch",
            "inbound::Entry" => "InboundEntry",
            "inbound::Lease" => "InboundLease",
            "inbound::Origin" => "InboundOrigin",
            "inbound::Receipt" => "InboundReceipt",
            _ => name
                .strip_prefix("agents::")
                .or(name.strip_prefix("inbound::"))
                .unwrap_or_default(),
        };
        text.push_str(KEY);
        if own.is_empty() {
            text.push_str(name);
        } else {
            text.push_str("agentic-sdk::");
            text.push_str(own);
        }
        text.push_str(rest);
    }
    text
}

fn json(v: &Val) -> Result<String> {
    if v.kind.is_empty() {
        return Err(Error::Model);
    }
    string(V2_ToJson(v, &Default::default(), true))
}

fn checked(ck: V2_Ck) -> Result<()> {
    if ck.violations.is_empty() && ck.open.is_empty() && ck.unknown.is_empty() {
        Ok(())
    } else {
        Err(Error::Model)
    }
}

pub(crate) struct Engine(V2_W);

// The same ABI binding feeds the generated client and the authenticated service.
// Run selection and peer identity are supplied separately by the local transport.
impl Command {
    fn inputs(&self) -> (&'static str, Vec<(&'static str, Val)>) {
        match self {
            Self::Start {
                request,
                expected,
                prompt,
                paused,
            } => (
                "start",
                vec![
                    ("request", text(request)),
                    ("expected", V2_Int(*expected)),
                    ("prompt", text(prompt)),
                    ("paused", boolean(*paused)),
                ],
            ),
            Self::Resume {
                request,
                expected,
                single,
            } => (
                "resume",
                vec![
                    ("request", text(request)),
                    ("expected", V2_Int(*expected)),
                    ("single", boolean(*single)),
                ],
            ),
            Self::Interrupt { request, since } => (
                "interrupt",
                vec![("request", text(request)), ("since", V2_Int(*since))],
            ),
            Self::Cancel { request, expected } => (
                "cancel",
                vec![("request", text(request)), ("expected", V2_Int(*expected))],
            ),
            Self::Watch { after } => ("watch", vec![("after", V2_Int(*after))]),
            Self::Inspect {} => ("inspect", vec![]),
            Self::Snapshot {} => ("snapshot", vec![]),
        }
    }

    pub(crate) fn encode(&self, run: &str) -> Result<Str_> {
        let (op, entries) = self.inputs();
        let mut args: Map_<Val> = entries
            .into_iter()
            .map(|(name, val)| (key(name), val))
            .collect();
        args.insert(key("run"), text(run));
        let (world, handle, facts) = (V2_World(), V2_None(), Map_::default());
        let client = runtime_RunClient_New(&Map_::default(), &Map_::default(), &world, &handle);
        let mut out = runtime_RunClient_Call(
            &client,
            &key(op),
            &facts,
            &args,
            &Map_::default(),
            &Val::default(),
            &world,
            &handle,
        );
        if &*out.outcome != b"answered" || !out.ev.is_empty() {
            return Err(Error::Model);
        }
        // Record queries return their fields separately in the generated ABI.
        let names = [key("run"), key("command")];
        let values = names
            .iter()
            .map(|k| out.after.remove(k).ok_or(Error::Model))
            .collect::<Result<_>>()?;
        if !out.after.is_empty() {
            return Err(Error::Model);
        }
        Ok(V2_ToJson(
            &V2_RecOf(
                &key("runtime::Request"),
                &names.into_iter().collect(),
                &values,
            ),
            &Default::default(),
            true,
        ))
    }
}

impl Engine {
    pub fn new() -> Result<Self> {
        let mut world = V2_World();
        world.i0 = New_run();
        world.made = 1;
        let profile = V2_MemberOf(&world.i0.p_setup, &key("profile"));
        // The profile is stored with a name of its own for this one parameter.
        let params = V2_Entries(&profile, 0)
            .into_iter()
            .map(|k| match &*k.s {
                b"maxTurns" => key("max_turns"),
                _ => k.s,
            })
            .zip(V2_Entries(&profile, 1))
            .collect();
        world.i1 = conversation_new(&params, &Map_::default(), &world, &V2_None());
        world.made = 2;
        let engine = Self(V2_Carry(world));
        engine.verify()?;
        Ok(engine)
    }

    fn verify(&self) -> Result<()> {
        for name in ["run", "run.agent"] {
            let h = V2_Find(&self.0, &key(name));
            if h.k < 0 {
                return Err(Error::Model);
            }
            checked(V2_CkAt(
                &self.0,
                &h,
                &Map_::default(),
                false,
                &key(""),
                &Map_::default(),
                &Map_::default(),
            ))?;
        }
        Ok(())
    }

    fn field(&self, name: &str) -> Val {
        runtime_RecordedRun_Let(
            &self.0.i0,
            &key(name),
            &self.0,
            &V2_Find(&self.0, &key("run")),
        )
    }

    pub fn runnable(&self) -> Result<bool> {
        let value = self.field("runnable");
        if &*value.kind != b"bool" {
            return Err(Error::Model);
        }
        Ok(value.b)
    }

    pub fn checkpoint(&self) -> Result<String> {
        let snapshot = self.field("checkpoint");
        if &*snapshot.kind != b"record" {
            return Err(Error::Model);
        }
        string(V2_Json(&snapshot))
    }

    pub fn receipt(&self, index: usize) -> Result<String> {
        let events = V2_Items(&self.0.i0.s_events);
        json(events.get(index).ok_or(Error::Model)?)
    }

    fn call(&mut self, op: &str, entries: &[(&str, Val)]) -> Result<Option<String>> {
        let facts = Map_::default();
        let args = entries
            .iter()
            .map(|(name, val)| (key(name), val.clone()))
            .collect();
        let h = V2_Find(&self.0, &key("run"));
        let before = V2_Hold(&self.0);
        let mut ran = V2_RunAt(
            V2_Ran {
                w: self.0.clone(),
                ..Default::default()
            },
            &h,
            &key(op),
            &facts,
            &args,
            &Map_::default(),
            &Val::default(),
        );
        if &*ran.line.outcome == b"refused" {
            return Err(Error::Refused(string(ran.line.refusal)?));
        }
        if &*ran.line.outcome == b"answered" {
            // A record answer expands into named outputs. Read its typed projection intact.
            if op == "snapshot" {
                return string(V2_Json(&self.field("status"))).map(Some);
            }
            let response = if op == "inspect" {
                self.field("status")
            } else {
                ran.after
                    .remove(b"returns".as_slice())
                    .ok_or(Error::Model)?
            };
            return json(&response).map(Some);
        }
        let queue = V2_Queue(Default::default(), &ran, 0);
        let first = V2_E {
            line: ran.line,
            ..Default::default()
        };
        let result = V2_Transition(
            V2_Tr {
                w: std::mem::take(&mut ran.w),
                es: vec![first].into(),
            },
            queue,
            &before,
            &facts,
        );
        if result.es.is_empty() || result.es.iter().any(|e| &*e.line.outcome != b"moved") {
            return Err(Error::Model);
        }
        let next = Self(V2_Clear(V2_Carry(result.w)));
        checked(V2_CkAt(
            &next.0,
            &h,
            &facts,
            true,
            &key(op),
            &args,
            &ran.after,
        ))?;
        next.verify()?;
        *self = next;
        Ok(None)
    }

    pub fn command(&mut self, run: &str, owner: u32, op: &Command) -> Result<Option<String>> {
        let (name, mut entries) = op.inputs();
        entries.push(("owner", V2_Int(owner.into())));
        if matches!(op, Command::Start { .. }) {
            entries.push(("run", text(run)));
        }
        self.call(name, &entries)
    }

    pub fn lost(&mut self, call: &str) -> Result<()> {
        self.call("lost", &[("call", text(call))]).map(|_| ())
    }

    pub fn read_back(&mut self, call: &str) -> Result<()> {
        self.call("readBack", &[("call", text(call))]).map(|_| ())
    }

    pub fn advance(&mut self) -> Result<()> {
        self.call("advance", &[]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_requests_match_the_published_local_format() {
        for command in [
            Command::Start {
                request: "begin".into(),
                expected: 0,
                prompt: "one\n\"abc\" \u{1f310}".into(),
                paused: true,
            },
            Command::Inspect {},
            Command::Snapshot {},
            Command::Watch { after: 12 },
            Command::Resume {
                request: "continue".into(),
                expected: 6,
                single: false,
            },
            Command::Interrupt {
                request: "halt".into(),
                since: 5,
            },
            Command::Cancel {
                request: "stop".into(),
                expected: 7,
            },
        ] {
            let frame = command.encode("r").unwrap();
            let round_trip: crate::Request = serde_json::from_slice(&frame).unwrap();
            assert_eq!(round_trip.run, "r");
            assert_eq!(round_trip.command, command);
        }
    }

    #[test]
    fn complete_run() {
        let mut engine = Engine::new().unwrap();
        engine
            .command(
                "r",
                7,
                &Command::Start {
                    request: "begin".into(),
                    expected: 0,
                    prompt: "Retry a 503 once. Never retry a 404.".into(),
                    paused: false,
                },
            )
            .unwrap();
        for _ in 0..21 {
            assert!(engine.runnable().unwrap());
            engine.advance().unwrap();
        }
        assert!(!engine.runnable().unwrap());
        assert!(!engine.checkpoint().unwrap().is_empty());
        let status = engine
            .command("r", 7, &Command::Inspect {})
            .unwrap()
            .unwrap();

        assert!(status.contains("\"verified\":true"));
        assert!(status.contains("\"toolReplies\":3"));
        assert!(engine.receipt(0).unwrap().contains("\"cursor\":1"));
        assert_eq!(
            engine
                .command("r", 7, &Command::Watch { after: 22 })
                .unwrap()
                .unwrap(),
            "[]"
        );

        let saved = engine.0.i1.clone();
        let receipts = V2_Items(&saved.s_checks);
        assert_eq!(receipts.len(), 2);
        engine.0.i1.s_checks = V2_ListOf(&vec![receipts[0].clone(), receipts[0].clone()].into());
        assert!(engine.verify().is_err());
        engine.0.i1 = saved;
        engine.0.i1.s_prompt = V2_Int(1);
        assert!(engine.verify().is_err());
    }

    #[test]
    fn only_the_types_of_a_stored_record_get_the_names_of_the_package() {
        let record = |search: &str, call: &str| {
            format!(
                "{{\"kind\":\"record\",\"type\":\"{search}\",\"fields\":[{{\"field\":\"type\",\"value\":\
                 {{\"kind\":\"string\",\"value\":\"agents::Search\"}}}},{{\"field\":\"text\",\"value\":\
                 {{\"kind\":\"string\",\"value\":\"\\\"type\\\":\\\"agents::Call\\\"\"}}}},\
                 {{\"kind\":\"member\",\"type\":\"{call}\"}},{{\"type\":\"runtime::Status\"}}]}}"
            )
        };
        let now = record("agentic-sdk::FileSearch", "agentic-sdk::Call");
        assert_eq!(renamed(&record("agents::Search", "agents::Call")), now);
        assert_eq!(renamed(&now), now);
        assert_eq!(renamed("no record"), "no record");
    }
}
