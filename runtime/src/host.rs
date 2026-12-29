//! The journal holds concrete input commands. The generated checkpoint is compared in
//! full on restore, never deserialized into a partially initialized session.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::ops::Bound::{Excluded, Unbounded};
use std::path::Path;
use std::sync::LazyLock;

use crate::directory::{Browse, PAGE};
use crate::engine::{Engine, key, renamed};
use crate::storage::{Record, Store};
use crate::{Command, Error, Request, Result};

// Before interrupt was added, the journal format, events and checkpoint were identical.
// Only this known predecessor can migrate, after byte-for-byte replay under its own header.
const PRE_INTERRUPT: &str = "0a58d3f1679f2dc45de0a929d9b7fbbc2e462badafad713a78993a91961e4993";

// This predecessor dropped a dispatched call when its run was cancelled. Its other runs replay
// to the same bytes. A run with a dropped call does not. It alone is refused, its record is kept.
const PRE_KEPT_CALL: &str = "11643788345bc17ff4c95ed3a31e88305fbc1963106ae99f1c9d57731f480abb";

// Every model that stood on main since the kept call, oldest first, then the one of this build.
// The header and checkpoint of a run must still replay to the original bytes under its own digest,
// apart from the names of types that come from the package today.
// `task check` refuses a changed model until its digest is added.
#[derive(Deserialize)]
struct Digests {
    models: Vec<String>,
}

static DIGESTS: LazyLock<Digests> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../model/digests.json")).expect("a list of digests")
});

static MODEL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{:x}",
        Sha256::digest(include_bytes!("../../build/local-model.v2.json"))
    )
});

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    format: u16,
    model: String,
    owner: u32,
    run: String,
    inputs: Vec<Input>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Input {
    Client(Command),
    Advance,
    Lost { call: String },
    ReadBack { call: String },
}

struct Run {
    engine: Engine,
    log: Journal,
}

impl Run {
    fn new(run: &str, owner: u32) -> Result<Self> {
        Ok(Self {
            log: Journal {
                format: 1,
                model: MODEL.clone(),
                owner,
                run: run.into(),
                inputs: Vec::new(),
            },
            engine: Engine::new()?,
        })
    }

    fn header(&self) -> Result<String> {
        serde_json::to_string(&self.log).map_err(|_| Error::Model)
    }

    fn encode(&self) -> Result<String> {
        let body = format!("{}\n{}", self.header()?, self.engine.checkpoint()?);
        Ok(format!("{:x}\n{body}", Sha256::digest(body.as_bytes())))
    }

    fn snapshot(&mut self) -> Result<agents::V2_Val> {
        let value = self
            .engine
            .command(&self.log.run, self.log.owner, &Command::Snapshot {})?
            .ok_or(Error::Model)?;
        Ok(agents::V2_Of(&key(&value), 0))
    }

    fn recover(run: &str, owner: u32, record: &Record) -> Result<Self> {
        let (digest, body) = record.text.split_once('\n').ok_or(Error::Incompatible)?;
        if digest != format!("{:x}", Sha256::digest(body.as_bytes())) {
            return Err(Error::Incompatible);
        }
        let (header, checkpoint) = body.split_once('\n').ok_or(Error::Incompatible)?;
        let log: Journal = serde_json::from_str(header).map_err(|_| Error::Incompatible)?;
        let predecessor = DIGESTS.models.contains(&log.model)
            || log.model == PRE_KEPT_CALL
            || log.model == PRE_INTERRUPT
                && !log
                    .inputs
                    .iter()
                    .any(|entry| matches!(entry, Input::Client(Command::Interrupt { .. })));
        if log.format != 1
            || (log.model != *MODEL && !predecessor)
            || log.run != run
            || log.owner != owner
            || log.inputs.len() as i64 != record.version
            || record.version < 1
        {
            return Err(Error::Incompatible);
        }
        let may_have_dropped = log.model == PRE_KEPT_CALL
            && log.inputs.iter().any(|entry| {
                matches!(
                    entry,
                    Input::Client(Command::Cancel { .. } | Command::Interrupt { .. })
                )
            });
        // The types of an earlier model can have other names. The text of this model stands as it is.
        let stored = if log.model == *MODEL {
            checkpoint.to_owned()
        } else {
            renamed(checkpoint)
        };
        let mut current = Self::new(run, owner)?;
        current.log.model = log.model;
        for input in log.inputs {
            current.apply(input).map_err(|_| Error::Incompatible)?;
        }
        if current.header()? != header || current.engine.checkpoint()? != stored {
            return Err(if may_have_dropped {
                Error::DroppedCall
            } else {
                Error::Incompatible
            });
        }
        current.log.model = MODEL.clone();
        Ok(current)
    }

    fn apply(&mut self, input: Input) -> Result<()> {
        match &input {
            Input::Client(cmd) => {
                if cmd.request_id().is_none() {
                    return Err(Error::Invalid);
                }
                self.engine.command(&self.log.run, self.log.owner, cmd)?;
            }
            Input::Advance => self.engine.advance()?,
            Input::Lost { call } => self.engine.lost(call)?,
            Input::ReadBack { call } => self.engine.read_back(call)?,
        }
        self.log.inputs.push(input);
        Ok(())
    }

    fn transact(&mut self, store: &mut Store, input: Input) -> Result<String> {
        if let Input::Client(cmd) = &input {
            let Some(id) = cmd.request_id() else {
                return self
                    .engine
                    .command(&self.log.run, self.log.owner, cmd)?
                    .ok_or(Error::Model);
            };
            for (index, item) in self.log.inputs.iter().enumerate() {
                if let Input::Client(prior) = item
                    && prior.request_id() == Some(id)
                {
                    if prior != cmd {
                        return Err(Error::Conflict);
                    }
                    return self.engine.receipt(index);
                }
            }
        }
        let old_version = self.log.inputs.len();
        self.apply(input)?;
        let receipt = self.engine.receipt(old_version)?;
        store.save(&self.log.run, old_version as i64, &self.encode()?)?;
        Ok(receipt)
    }
}

/// One writer per store. The queue only schedules runs whose committed model says
/// they can progress. Restart reconstructs it from each verified record.
pub struct Host {
    owner: u32,
    store: Store,
    runs: BTreeMap<String, Run>,
    ready: VecDeque<String>,
}

impl Host {
    pub fn open(path: &Path) -> Result<Self> {
        // SAFETY: geteuid has no preconditions.
        Self::open_as(path, unsafe { libc::geteuid() })
    }

    fn open_as(path: &Path, owner: u32) -> Result<Self> {
        let mut store = Store::open(path)?;
        let mut runs = BTreeMap::new();
        let mut ready = VecDeque::new();
        for id in store.ids()? {
            let record = store.load(&id)?.ok_or(Error::Incompatible)?;
            let run = match Run::recover(&id, owner, &record) {
                // Every request for this run gets the same refusal. The other runs stay usable.
                Err(Error::DroppedCall) => continue,
                run => run?,
            };
            if run.engine.runnable()? {
                ready.push_back(id.clone());
            }
            runs.insert(id, run);
        }
        Ok(Self {
            owner,
            store,
            runs,
            ready,
        })
    }

    /// A local terminal uses the same generated command and strict decoder as a socket client.
    pub fn submit(&mut self, request: &Request) -> Result<String> {
        let bytes = request.command.encode(&request.run)?;
        self.request(crate::object(&bytes)?)
    }

    pub fn request(&mut self, input: Request) -> Result<String> {
        self.execute(input.run, Input::Client(input.command))
    }

    /// Take one page between commits. A read neither journals a command nor changes queue order.
    pub(crate) fn browse(&mut self, query: Browse) -> Result<String> {
        let mut snapshots = Vec::new();
        let more = match &query {
            Browse::List { after } => {
                let lower = after.as_deref().map_or(Unbounded, Excluded);
                let mut runs = self.runs.range_mut::<str, _>((lower, Unbounded));
                for (_, run) in runs.by_ref().take(PAGE) {
                    snapshots.push(run.snapshot()?);
                }
                runs.next().is_some()
            }
            Browse::Status { run } => {
                if let Some(record) = self.runs.get_mut(run) {
                    snapshots.push(record.snapshot()?);
                }
                false
            }
        };
        query.answer(snapshots, more)
    }

    pub fn has_work(&self) -> bool {
        !self.ready.is_empty()
    }

    pub fn drive(&mut self) -> Result<bool> {
        let Some(id) = self.ready.pop_front() else {
            return Ok(false);
        };
        self.execute(id, Input::Advance)?;
        Ok(true)
    }

    /// A standalone client advances its selected run only. Other runs can
    /// be recovered separately or driven by a dedicated background writer.
    pub fn drive_run(&mut self, run: &str) -> Result<bool> {
        let Some(at) = self.ready.iter().position(|id| id == run) else {
            return Ok(false);
        };
        let id = self.ready.remove(at).ok_or(Error::Model)?;
        self.execute(id, Input::Advance)?;
        Ok(true)
    }

    fn execute(&mut self, id: String, input: Input) -> Result<String> {
        let mut current = match self.runs.remove(&id) {
            Some(run) => run,
            None => match self.store.load(&id)? {
                Some(record) => Run::recover(&id, self.owner, &record)?,
                None if matches!(input, Input::Client(Command::Start { .. })) => {
                    Run::new(&id, self.owner)?
                }
                None => return Err(Error::Missing),
            },
        };
        let result = current.transact(&mut self.store, input);
        // Never publish speculative state. After a storage error a fresh read is mandatory.
        if !current.log.inputs.is_empty()
            && (result.is_ok() || matches!(result, Err(Error::Conflict | Error::Refused(_))))
        {
            if current.engine.runnable()? {
                if !self.ready.contains(&id) {
                    self.ready.push_back(id.clone());
                }
            } else {
                self.ready.retain(|candidate| candidate != &id);
            }
            self.runs.insert(id, current);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_only_the_compatible_journal_after_exact_replay() {
        let mut run = Run::new("r", 7).unwrap();
        run.apply(Input::Client(Command::Start {
            request: "one".into(),
            expected: 0,
            prompt: "Retry a 503 once. Never retry a 404.".into(),
            paused: false,
        }))
        .unwrap();
        run.apply(Input::Advance).unwrap();
        run.log.model = PRE_INTERRUPT.into();
        let before = Record {
            text: run.encode().unwrap(),
            version: 2,
        };
        let next = Run::recover("r", 7, &before).unwrap();
        assert_eq!(next.log.model, *MODEL);
        assert_eq!(
            run.engine.checkpoint().unwrap(),
            next.engine.checkpoint().unwrap()
        );
        run.log.model = PRE_KEPT_CALL.into();
        let earlier = Record {
            text: run.encode().unwrap(),
            version: 2,
        };
        assert_eq!(Run::recover("r", 7, &earlier).unwrap().log.model, *MODEL);
        run.log.model = "other".into();
        assert!(
            Run::recover(
                "r",
                7,
                &Record {
                    text: run.encode().unwrap(),
                    version: 2
                }
            )
            .is_err()
        );
        run.log.model = PRE_INTERRUPT.into();
        run.apply(Input::Client(Command::Interrupt {
            request: "stop".into(),
            since: 1,
        }))
        .unwrap();
        assert!(
            Run::recover(
                "r",
                7,
                &Record {
                    text: run.encode().unwrap(),
                    version: 3
                }
            )
            .is_err()
        );
    }

    #[test]
    fn recorded_builds_need_the_original_header_and_checkpoint() {
        let start = |paused| {
            let mut run = Run::new("migration", 7).unwrap();
            run.apply(Input::Client(Command::Start {
                request: "one".into(),
                expected: 0,
                prompt: "Retry a 503 once. Never retry a 404.".into(),
                paused,
            }))
            .unwrap();
            run
        };
        let mut completed = start(true);
        completed
            .apply(Input::Client(Command::Resume {
                request: "two".into(),
                expected: 1,
                single: false,
            }))
            .unwrap();
        for _ in 0..21 {
            completed.apply(Input::Advance).unwrap();
        }
        assert!(!completed.engine.runnable().unwrap());
        // Each of these models keeps a call open that was sent before its run was cancelled.
        let mut cancelled = start(false);
        cancelled.apply(Input::Advance).unwrap();
        cancelled
            .apply(Input::Client(Command::Cancel {
                request: "two".into(),
                expected: 2,
            }))
            .unwrap();
        for mut run in [start(true), completed, cancelled] {
            for model in &DIGESTS.models {
                run.log.model = model.clone();
                let mut record = Record {
                    text: run.encode().unwrap(),
                    version: run.log.inputs.len() as i64,
                };
                let recovered = Run::recover("migration", 7, &record).unwrap();
                assert_eq!(recovered.log.model, *MODEL);
                assert_eq!(
                    run.engine.checkpoint().unwrap(),
                    recovered.engine.checkpoint().unwrap()
                );
                let (_, body) = record.text.split_once('\n').unwrap();
                for damaged in [format!(" {body}"), format!("{body} ")] {
                    record.text = format!("{:x}\n{damaged}", Sha256::digest(damaged.as_bytes()));
                    assert!(matches!(
                        Run::recover("migration", 7, &record),
                        Err(Error::Incompatible)
                    ));
                }
            }
        }
    }

    // The files are the ones that program left in its store. Its host and model are those of
    // acf36944, where no `agentsd` was built. One run was left while a check was out, the other
    // was cancelled while a call was out.
    #[test]
    fn records_written_by_the_coding_agent_of_16553bc_open_continue_and_close() {
        const OWNER: u32 = 1000;
        const WRITER: &str = "2b022842d0ad7c14edd66c3736a409c258781f5bbde3c3f94ffddefa79b92196";
        const CALL: &str =
            "sha256:d1519a3436f21de6592a0dc96a27dbabc994b670375860c3bbd4736f71a1f080";
        assert_ne!(*MODEL, WRITER);
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = root.join("../target/test-update");
        if path.exists() {
            std::fs::remove_dir_all(&path).unwrap();
        }
        drop(Store::open(&path).unwrap());
        std::fs::create_dir_all(path.join("runs")).unwrap();
        for entry in std::fs::read_dir(root.join("tests/runs-16553bc")).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), path.join("runs").join(entry.file_name())).unwrap();
        }
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.ids().unwrap(), ["cancelled", "open"]);
        for id in ["cancelled", "open"] {
            assert!(store.load(id).unwrap().unwrap().text.contains(WRITER));
        }
        drop(store);

        let inspect = |host: &mut Host, run: &str| {
            host.request(Request {
                run: run.into(),
                command: Command::Inspect {},
            })
            .unwrap()
        };
        let mut host = Host::open_as(&path, OWNER).unwrap();
        assert!(inspect(&mut host, "open").contains("\"stage\":\"dispatched\""));
        while host.drive().unwrap() {}
        let completed = inspect(&mut host, "open");
        assert!(completed.contains("\"phase\":\"completed\""), "{completed}");
        assert!(inspect(&mut host, "cancelled").contains(CALL));
        host.execute("cancelled".into(), Input::ReadBack { call: CALL.into() })
            .unwrap();
        let cancelled = inspect(&mut host, "cancelled");
        assert!(cancelled.contains("\"unresolved\":null"), "{cancelled}");
        drop(host);

        // Both runs carry the new header now, and the next start reads them.
        let mut store = Store::open(&path).unwrap();
        for id in ["cancelled", "open"] {
            let text = store.load(id).unwrap().unwrap().text;
            assert!(text.contains(MODEL.as_str()) && !text.contains(WRITER));
        }
        drop(store);
        let mut host = Host::open_as(&path, OWNER).unwrap();
        assert!(!host.has_work());
        assert_eq!(inspect(&mut host, "open"), completed);
        assert_eq!(inspect(&mut host, "cancelled"), cancelled);
    }

    #[test]
    fn a_run_with_a_dropped_call_does_not_hold_up_the_store() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-dropped");
        if path.exists() {
            std::fs::remove_dir_all(&path).unwrap();
        }
        // SAFETY: geteuid has no preconditions.
        let owner = unsafe { libc::geteuid() };
        let start = || {
            Input::Client(Command::Start {
                request: "start".into(),
                expected: 0,
                prompt: "Retry a 503 once. Never retry a 404.".into(),
                paused: false,
            })
        };
        let mut good = Run::new("good", owner).unwrap();
        good.apply(start()).unwrap();
        good.log.model = PRE_KEPT_CALL.into();
        let mut lost = Run::new("lost", owner).unwrap();
        lost.apply(start()).unwrap();
        lost.apply(Input::Advance).unwrap();
        lost.apply(Input::Client(Command::Cancel {
            request: "stop".into(),
            expected: 2,
        }))
        .unwrap();
        lost.log.model = PRE_KEPT_CALL.into();
        // The earlier version wrote no open call. Any other checkpoint takes the same path.
        let header = serde_json::to_string(&lost.log).unwrap();
        let body = format!("{header}\n{}", good.engine.checkpoint().unwrap());
        let dropped = format!("{:x}\n{body}", Sha256::digest(body.as_bytes()));
        let mut store = Store::open(&path).unwrap();
        store.save("good", 0, &good.encode().unwrap()).unwrap();
        for version in 0..3 {
            store.save("lost", version, &dropped).unwrap();
        }
        drop(store);

        let mut host = Host::open(&path).unwrap();
        assert!(host.drive().unwrap());
        for command in [
            Command::Inspect {},
            Command::Start {
                request: "again".into(),
                expected: 0,
                prompt: "Retry a 503 once. Never retry a 404.".into(),
                paused: false,
            },
        ] {
            let reply = host.request(Request {
                run: "lost".into(),
                command,
            });
            assert!(matches!(reply, Err(Error::DroppedCall)));
        }
        drop(host);
        let mut store = Store::open(&path).unwrap();
        let kept = store.load("lost").unwrap().unwrap();
        assert_eq!((kept.text, kept.version), (dropped, 3));
    }

    #[test]
    fn lost_result_survives_restart_without_a_second_dispatch() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-lost");
        if path.exists() {
            std::fs::remove_dir_all(&path).unwrap();
        }
        let call = format!("sha256:{:x}", Sha256::digest(b"retry_matrix\nr\n1"));
        let mut host = Host::open(&path).unwrap();
        let request = |command| Request {
            run: "r".into(),
            command,
        };
        host.request(request(Command::Start {
            request: "start".into(),
            expected: 0,
            prompt: "Retry a 503 once. Never retry a 404.".into(),
            paused: false,
        }))
        .unwrap();
        for _ in 0..4 {
            assert!(host.drive().unwrap());
        }
        host.execute("r".into(), Input::Lost { call: call.clone() })
            .unwrap();
        drop(host);

        let mut host = Host::open(&path).unwrap();
        assert!(!host.drive().unwrap());
        let reply = host.request(request(Command::Resume {
            request: "resume".into(),
            expected: 6,
            single: false,
        }));
        assert!(matches!(reply, Err(Error::Refused(reason)) if reason == "needs-reconciliation"));
        assert!(
            host.execute(
                "r".into(),
                Input::ReadBack {
                    call: "wrong".into()
                }
            )
            .is_err()
        );
        assert!(!host.has_work());
        host.execute("r".into(), Input::ReadBack { call }).unwrap();
        host.request(request(Command::Resume {
            request: "resume".into(),
            expected: 7,
            single: true,
        }))
        .unwrap();
        assert!(host.drive().unwrap());
        let events = host.request(request(Command::Watch { after: 4 })).unwrap();
        assert_eq!(events.matches("\"kind\":\"dispatched\"").count(), 1);
        assert!(events.contains("\"kind\":\"reconciled\""));
        assert_eq!(events.matches("\"kind\":\"applied\"").count(), 1);
        assert!(!host.has_work());
    }

    #[test]
    fn verify_before_restoring() {
        let mut current = Run::new("r", 7).unwrap();
        current
            .apply(Input::Client(Command::Start {
                request: "begin".into(),
                expected: 0,
                prompt: "Retry a 503 once. Never retry a 404.".into(),
                paused: false,
            }))
            .unwrap();
        let mut record = Record {
            text: current.encode().unwrap(),
            version: 1,
        };
        assert!(Run::recover("r", 7, &record).is_ok());
        assert!(Run::recover("r", 8, &record).is_err());
        assert!(Run::recover("other", 7, &record).is_err());
        record.version = 2;
        assert!(Run::recover("r", 7, &record).is_err());
        record.version = 1;
        record.text.pop();
        assert!(Run::recover("r", 7, &record).is_err());
        let header = serde_json::to_string(&current.log).unwrap();
        // Recompute the checksum to exercise the separate replay comparison.
        let body = format!("{header}\n{{}}");
        record.text = format!("{:x}\n{body}", Sha256::digest(body.as_bytes()));
        assert!(Run::recover("r", 7, &record).is_err());
        current.log.model = "other revision".into();
        record.text = current.encode().unwrap();
        assert!(Run::recover("r", 7, &record).is_err());
    }
}
