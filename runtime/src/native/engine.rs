//! Drive the generated NativeSession and its ConversationSession part. Only
//! settled, delivered workspace intents can reach the private tool runner.
use super::{
    Result, connect,
    context::Touched,
    delegate,
    failure::{Patient, ToolUse, broken, failure, pause, renewed, span, wait},
    live::*,
    protocol::*,
    read_frame,
    sandbox::Workspace,
    write_frame,
};
use crate::names::live::{Conversation, conversation_new, session_expr, session_let, session_new};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const SESSION: &str = "live::codingSession";
const AGENT: &str = "live::codingSession.agent";
/// How often a conversation asks again after a reply it cannot use.
const REPAIRS: i64 = 3;

#[derive(Clone, Copy, Debug, Default)]
pub struct Usage {
    pub units: i64,
    pub input: i64,
    pub output: i64,
    pub turns: i64,
    /// Of the last reply alone, and a part of its output. Only a task asks
    /// for it, and not every provider counts it.
    pub thinking: Option<i64>,
}

#[derive(Debug)]
pub enum Progress {
    Reserved {
        turn: i64,
        ceiling: i64,
    },
    /// Preview only. The final, settled answer replaces this text. Before a
    /// call it is a remark of the model and no part of the call.
    Delta(String),
    Charged(Usage),
    /// `to` is the new path of a move.
    Tool {
        tool: Tool,
        target: String,
        to: Option<String>,
    },
    /// The call cost nothing and goes out again after this pause.
    Waiting {
        why: String,
        seconds: u64,
    },
    /// The live MCP ExtraCall tool that is about to run.
    ExtraTool {
        name: String,
    },
    /// The result of the oldest open tool call, with the text that came back.
    Observed {
        ok: bool,
        output: String,
    },
    /// The session refused this reply, so nothing ran. `call` is absent when
    /// the reply holds no single call. `reason` is a name such as
    /// `tool-denied`, and `why` says it in words. `fault` names what is wrong
    /// with the arguments, when they are the reason.
    Refused {
        call: Option<(Tool, String)>,
        reason: String,
        fault: Option<Fault>,
        why: String,
    },
    Completed(super::work::Fields),
    /// The oldest prompts and answers of the chat have no room. It comes once
    /// for a prompt.
    Forgotten,
    /// The running gateway does not know the tool for sub-agents.
    OlderGateway,
    /// The sub-agents of the open `delegate` call, after each of their steps.
    Delegated(delegate::Rows),
    /// What the sub-agent at this place, counted from 0, did.
    Sub {
        who: usize,
        step: Box<Progress>,
    },
    /// The prompt of a sub-agent, before its other steps.
    Prompt(String),
    /// The settled answer of a sub-agent. It replaces the preview.
    Answer(String),
    /// The answer that ends this prompt was cut off after so many tokens.
    Cut(i64),
}

#[derive(Clone)]
pub struct Run {
    pub gateway: PathBuf,
    pub model: String,
    pub instructions: String,
    pub workspace: Option<Workspace>,
    pub allowed: Option<Vec<Tool>>,
    #[cfg(feature = "worker")]
    pub task: Option<super::work::Task>,
    pub reviewer: bool,
    /// The agent may hand parts of its work to sub-agents. Only a client that
    /// shows them sets this.
    pub delegates: bool,
    pub max_turns: i64,
    pub budget: i64,
    pub timeout: Duration,
}

fn send_command(
    connection: &mut std::os::unix::net::UnixStream,
    command: &Command,
) -> Result<Option<Response>> {
    // Only the encoder can establish that no bytes left this process.
    // Once a write started, the charge can already be uncertain.
    match write_frame(connection, command) {
        Err(reason) if reason == "gateway-frame-too-large" => {
            Ok(Some(Response::Refused("context-full".into())))
        }
        other => other.map(|()| None),
    }
}

/// Ask the gateway about its settings.
fn request(path: &std::path::Path, command: Command, cancel: &AtomicBool) -> Result<Response> {
    let mut call = Patient::question(connect(path)?, cancel)?;
    if let Some(refusal) = send_command(&mut call.connection, &command)? {
        return Ok(refusal);
    }
    read_frame(&mut call).map_err(|reason| {
        if cancel.load(Ordering::Acquire) {
            "cancelled".into()
        } else {
            reason
        }
    })
}

#[test]
fn oversized_frame_refused_early() {
    use std::{io::Read, os::unix::net::UnixStream};
    let (mut client, mut peer) = UnixStream::pair().unwrap();
    let command = Command::Quote {
        alias: "x".repeat(2 * 1024 * 1024),
    };
    assert!(matches!(
        send_command(&mut client, &command),
        Ok(Some(Response::Refused(reason))) if reason == "context-full"
    ));
    drop(client);
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);
}

fn checked(result: V2_Ck) -> Result<()> {
    if result.unknown.is_empty() && result.open.is_empty() && result.violations.is_empty() {
        Ok(())
    } else {
        Err("native-invariant".into())
    }
}

#[test]
fn rule_breaking_session_refused() {
    let quote = Quote {
        alias: "code".into(),
        context: 16384,
        output: 512,
        ceiling: 5000,
        revision: 7,
    };
    let options = Run {
        gateway: PathBuf::new(),
        model: "code".into(),
        instructions: String::new(),
        workspace: None,
        allowed: None,
        #[cfg(feature = "worker")]
        task: None,
        reviewer: false,
        delegates: false,
        max_turns: 2,
        budget: 50000,
        timeout: Duration::from_secs(30),
    };
    let started = || {
        let mut engine = Engine::new(&options, &quote, None, "").unwrap();
        let (run, at) = (engine.run.clone(), engine.at());
        let fields = [("run", run), ("prompt", text("Look")), ("at", at)];
        engine.step("start", &fields).unwrap();
        engine
    };
    started().reserve().unwrap();
    // Paid without a charge.
    let mut engine = started();
    engine.world.i0.s_spent = V2_Int(1);
    assert_eq!(engine.reserve().unwrap_err(), "native-invariant");
    // Answered, but still running. Only the check of the conversation sees it.
    let mut engine = started();
    engine.world.i1.s_answer = text("early");
    assert_eq!(engine.reserve().unwrap_err(), "native-invariant");
}

struct Engine {
    world: V2_W,
    /// The conversation that last passed its check.
    passed: Conversation,
    handle: V2_H,
    offer: Val,
    run: Val,
    revision: Val,
    started: Instant,
    touched: Touched,
    /// How many replies in a row had only tools that broke.
    broken: i64,
}

impl Engine {
    fn new(
        options: &Run,
        quote: &Quote,
        served: Option<Vec<Tool>>,
        instructions: &str,
    ) -> Result<Self> {
        let role = member(
            "agentic-sdk::ActorRole",
            if options.reviewer {
                "reviewer"
            } else {
                "coder"
            },
        );
        let workspace = member(
            "agentic-sdk::WorkspaceAccess",
            match &options.workspace {
                None => "disabled",
                Some(w) if w.asks() => "ask",
                Some(w) if w.writes => "write",
                Some(_) => "read",
            },
        );
        let mut profile = client(
            "profile",
            &[
                ("quote", quote.value()),
                ("role", role),
                ("budget", V2_Int(options.budget)),
                (
                    "expires",
                    V2_Int(
                        options
                            .timeout
                            .as_millis()
                            .try_into()
                            .map_err(|_| "invalid-deadline")?,
                    ),
                ),
            ],
        )?;
        let mut world = V2_World();
        let grants = |tools: Option<&Vec<Tool>>| {
            tools.map_or_else(none, |tools| {
                V2_ListOf(&tools.iter().map(|t| t.value()).collect())
            })
        };
        let params = args(&[
            (
                "needs",
                profile.remove(b"needs".as_slice()).ok_or("no-policy")?,
            ),
            ("allowed_workspace", grants(options.allowed.as_ref())),
            ("served", grants(served.as_ref())),
            ("workspace", workspace),
            ("delegates", ValBool(options.delegates)),
            ("instructions", text(instructions)),
            ("max_turns", V2_Int(options.max_turns)),
            ("repairs", V2_Int(REPAIRS)),
        ]);
        world.i0 = session_new(&params, &Map_::default(), &world, &V2_None());
        world.made = 1;
        let handle = V2_Find(&world, &key(SESSION));
        if handle.k < 0 {
            return Err("missing-native-session".into());
        }
        // The four generated part parameter expressions, in declaration order.
        let agent_params = ["model", "instructions", "tools", "max_turns"]
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (
                    key(name),
                    session_expr(
                        &world.i0,
                        &world,
                        &handle,
                        &Map_::default(),
                        i as i64,
                        &Val::default(),
                        &Val::default(),
                    ),
                )
            })
            .collect();
        world.i1 = conversation_new(&agent_params, &Map_::default(), &world, &V2_None());
        world.made = 2;
        let mut bytes = [0u8; 16];
        getrandom::getrandom(&mut bytes).map_err(|_| "no-run-id")?;
        let engine = Self {
            passed: world.i1.clone(),
            world: V2_Carry(world),
            handle,
            offer: profile.remove(b"offer".as_slice()).ok_or("no-offer")?,
            run: text(&format!("r{:032x}", u128::from_be_bytes(bytes))),
            revision: V2_Int(quote.revision),
            started: Instant::now(),
            touched: Touched::new(),
            broken: 0,
        };
        engine.verify(SESSION)?;
        engine.verify(AGENT)?;
        Ok(engine)
    }

    fn verify(&self, name: &str) -> Result<()> {
        let h = V2_Find(&self.world, &key(name));
        if h.k < 0 {
            return Err("missing-native-part".into());
        }
        checked(V2_CkAt(
            &self.world,
            &h,
            &Map_::default(),
            false,
            &key(""),
            &Map_::default(),
            &Map_::default(),
        ))
    }

    fn field(&self, name: &str) -> Val {
        session_let(&self.world.i0, &key(name), &self.world, &self.handle)
    }
    /// What the chat paid, with its sub-agents.
    fn paid(&self) -> i64 {
        self.world.i0.s_spent.n + self.world.i0.s_delegated.n
    }
    fn at(&self) -> Val {
        V2_Int(self.started.elapsed().as_millis() as i64)
    }

    fn step(&mut self, operation: &str, fields: &[(&str, Val)]) -> Result<()> {
        let before = V2_Hold(&self.world);
        let facts = Map_::default();
        let op = key(operation);
        let values = args(fields);
        let ran = V2_RunAt(
            V2_Ran {
                w: self.world.clone(),
                ..Default::default()
            },
            &self.handle,
            &op,
            &facts,
            &values,
            &Map_::default(),
            &Val::default(),
        );
        if &*ran.line.outcome != b"moved" {
            return Err(reason(&ran.line.refusal));
        }
        let deliveries = V2_Queue(Default::default(), &ran, 0);
        let result = V2_Transition(
            V2_Tr {
                w: ran.w,
                es: vec![V2_E {
                    line: ran.line,
                    ..Default::default()
                }]
                .into(),
            },
            deliveries,
            &before,
            &facts,
        );
        if let Some(failed) = result.es.iter().find(|e| &*e.line.outcome != b"moved") {
            return Err(reason(&failed.line.refusal));
        }
        self.world = V2_Clear(V2_Carry(result.w));
        // This covers every rule that the check without a step has.
        checked(V2_CkAt(
            &self.world,
            &self.handle,
            &facts,
            true,
            &op,
            &values,
            &ran.after,
        ))?;
        // The check of the conversation reads the conversation alone.
        if self.world.i1 != self.passed {
            self.verify(AGENT)?;
            self.passed = self.world.i1.clone();
        }
        Ok(())
    }

    /// Reserve and send. Returns the attempt and the number of its model call.
    fn reserve(&mut self) -> Result<(Val, i64)> {
        let (turn, call) = (self.field("turn"), self.field("modelCall"));
        self.step(
            "reserve",
            &[
                ("run", self.run.clone()),
                ("forTurn", turn),
                ("offers", V2_ListOf(&vec![self.offer.clone()].into())),
                ("at", self.at()),
            ],
        )?;
        let id = V2_MemberOf(&self.world.i0.s_reservation, &key("id"));
        self.step(
            "sendModel",
            &[
                ("id", id.clone()),
                ("revision", self.revision.clone()),
                ("at", self.at()),
            ],
        )?;
        Ok((id, call.n))
    }

    fn settle(&mut self, id: &Val, bill: &Bill) -> Result<()> {
        let charge = record(
            "agentic-sdk::Charge",
            &[
                ("id", id.clone()),
                ("route", member("agentic-sdk::RouteTier", "primary")),
                ("input", V2_Int(bill.input)),
                ("output", V2_Int(bill.output)),
                ("units", V2_Int(bill.units)),
            ],
        );
        self.step("settle", &[("charge", charge)])
    }

    fn receive(&mut self, id: &Val, content: Content) -> Result<Option<String>> {
        let (op, reply) = match content {
            Content::Answer(s) => (
                "receive",
                record(
                    "agentic-sdk::ModelCompletion",
                    &[
                        ("id", id.clone()),
                        ("complete", ValBool(true)),
                        ("projection", member("agentic-sdk::Projection", "accepted")),
                        ("calls", V2_ListOf(&Default::default())),
                        ("answer", text(&s)),
                    ],
                ),
            ),
            Content::Call(c) => (
                "receiveWorkspace",
                record(
                    "agentic-sdk::WorkspaceCompletion",
                    &[
                        ("id", id.clone()),
                        ("complete", ValBool(true)),
                        ("projection", member("agentic-sdk::Projection", "accepted")),
                        ("calls", V2_ListOf(&vec![c.value()].into())),
                    ],
                ),
            ),
            Content::Reads(calls) => (
                "receiveReads",
                record(
                    "agentic-sdk::WorkspaceCompletion",
                    &[
                        ("id", id.clone()),
                        ("complete", ValBool(true)),
                        ("projection", member("agentic-sdk::Projection", "accepted")),
                        ("calls", V2_ListOf(&calls.iter().map(Call::value).collect())),
                    ],
                ),
            ),
            Content::Invalid
            | Content::Unfit(_)
            | Content::Cut(_)
            | Content::Finish { .. }
            | Content::ExtraCall { .. } => {
                return Err("invalid-provider-result".into());
            }
        };
        self.step(
            op,
            &[
                ("reply", reply),
                ("revision", self.revision.clone()),
                ("at", self.at()),
            ],
        )?;
        decode(&self.field("answer"))
    }

    /// Give up a settled reply. False when the run may not ask again.
    fn discard(&mut self, id: &Val) -> Result<bool> {
        let given_up = self.step(
            "discard",
            &[
                ("id", id.clone()),
                ("revision", self.revision.clone()),
                ("at", self.at()),
            ],
        );
        match given_up {
            Err(reason) if reason == "repair-limit" => Ok(false),
            other => other.map(|()| true),
        }
    }

    fn reads(
        &mut self,
        id: Val,
        workspace: &Workspace,
        cancel: &AtomicBool,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<()> {
        let pending = V2_MemberOf(&self.world.i0.s_reads_pending, &key("calls"));
        let calls: Vec<Call> = decode(&pending)?;
        self.step(
            "sendReads",
            &[
                ("id", id.clone()),
                ("calls", pending),
                ("revision", self.revision.clone()),
                ("at", self.at()),
            ],
        )?;
        for call in &calls {
            emit(Progress::Tool {
                tool: call.action.tool(),
                target: call.action.target().to_owned(),
                to: None,
            })?;
        }
        if cancel.load(Ordering::Acquire) {
            self.cancel()?;
        }
        let uses = Mutex::new(Vec::new());
        let observations = parallel_reads(
            &calls,
            |action| {
                let (used, answer) = workspace.attempt(action, cancel)?;
                uses.lock().map_err(|_| "read-interrupted")?.push(used);
                Ok(answer)
            },
            |Observation { ok, output }| emit(Progress::Observed { ok, output }),
        );
        let observations = match observations {
            Ok(observations) => observations,
            Err(reason) => {
                self.step("missingReads", &[("id", id)])?;
                return Err(reason);
            }
        };
        self.step(
            "observeReads",
            &[
                ("id", id),
                (
                    "observations",
                    V2_ListOf(&observations.iter().map(Exchange::value).collect()),
                ),
                ("revision", self.revision.clone()),
                ("at", self.at()),
            ],
        )?;
        self.used(&uses.into_inner().map_err(|_| "read-interrupted")?)
    }

    /// The person and the record have the results, so the turn can end here.
    fn used(&mut self, calls: &[ToolUse]) -> Result<()> {
        self.broken = broken(self.broken, calls)?;
        Ok(())
    }

    /// Run the sub-agents of one call and book what they cost.
    fn delegate(
        &mut self,
        chat: &Run,
        kept: i64,
        (id, call): (&Val, &str),
        tasks: &[DelegatedTask],
        cancel: &AtomicBool,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Observation> {
        let rest = chat.budget - self.paid();
        let deadline = self.started + chat.timeout;
        let (units, report, changes) =
            delegate::run(chat, tasks, (rest, kept), deadline, cancel, emit)?;
        self.touched.insert(call.to_owned(), changes);
        self.step(
            "bookDelegated",
            &[
                ("id", id.clone()),
                ("call", text(call)),
                ("units", V2_Int(units)),
            ],
        )?;
        Ok(report)
    }

    fn cancel(&mut self) -> Result<()> {
        self.step("cancel", &[("run", self.run.clone())])?;
        Err("cancelled".into())
    }
}

// Only the sandbox calls cross threads. The generated owner, ordered
// progress and billing all stay on the original thread.
fn parallel_reads(
    calls: &[Call],
    execute: impl Fn(&Action) -> Result<Observation> + Sync,
    mut observed: impl FnMut(Observation) -> Result<()>,
) -> Result<Vec<Exchange>> {
    let mut report = |call: &Call, outcome: Result<Observation>| {
        let seen = match &outcome {
            Ok(result) => result.clone(),
            Err(reason) => Observation {
                ok: false,
                output: reason.clone(),
            },
        };
        observed(seen)?;
        outcome.map(|result| Exchange {
            call: call.clone(),
            result,
        })
    };
    // One call needs no thread.
    if let [call] = calls {
        return Ok(vec![report(call, execute(&call.action))?]);
    }
    std::thread::scope(|scope| {
        let execute = &execute;
        let jobs = calls
            .iter()
            .map(|call| {
                std::thread::Builder::new().spawn_scoped(scope, move || execute(&call.action))
            })
            .collect::<Vec<_>>();
        let mut results = Vec::with_capacity(calls.len());
        for (call, job) in calls.iter().zip(jobs) {
            let outcome = job
                .map_err(|_| String::from("read-unavailable"))
                .and_then(|job| job.join().map_err(|_| String::from("read-interrupted"))?);
            results.push(report(call, outcome));
        }
        results.into_iter().collect()
    })
}

#[test]
fn reads_overlap_and_report_in_call_order() {
    use std::sync::{Mutex, mpsc};
    let calls = ["first", "second"].map(|id| Call {
        id: id.into(),
        action: Action::ListFiles { path: id.into() },
    });
    let (release, latch) = mpsc::channel();
    let latch = Mutex::new(latch);
    let mut seen = Vec::new();
    let output = parallel_reads(
        &calls,
        |action| {
            let second = action.target() == "second";
            if second {
                release.send(()).unwrap();
            } else {
                latch
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(3))
                    .map_err(|_| "reads did not overlap")?;
            }
            Ok(Observation {
                ok: !second,
                output: action.target().to_owned(),
            })
        },
        |entry| {
            seen.push((entry.ok, entry.output));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, [(true, "first".into()), (false, "second".into())]);
    assert_eq!(output[0].result.output, "first");
    assert_eq!(output[1].result.output, "second");
}

/// Why a reply cannot be used, for the refusals that a new reply can avoid.
/// `limit` is the number of output tokens that a reply can have.
fn objection(
    reason: &str,
    action: Option<&Action>,
    tools: bool,
    limit: i64,
) -> Result<Option<Objection>> {
    let why = match (reason, action) {
        ("output-limit", _) => {
            let why = crate::native::policy::output_limit_guidance(limit, tools)?;
            return Ok(Some(Objection { fault: None, why }));
        }
        (
            "invalid-call"
            | "invalid-provider-result"
            | "invalid-batch"
            | "reused-id"
            | "tool-denied",
            _,
        ) if !tools => "this request offered no tool, so only an answer in text counts",
        ("invalid-call", Some(action)) => return action.objection().map(Some),
        ("invalid-provider-result", _) => {
            "the reply is neither an answer nor a call that a tool can take. A group takes 2 to 8 reads, a change or check must be the only call in a reply, and the arguments must be valid"
        }
        ("invalid-batch", _) => "a group takes 2 to 8 valid reads and nothing else",
        ("reused-id", _) => "the call repeats the ID of an earlier call",
        ("tool-denied", _) => "this tool is not offered",
        _ => return Ok(None),
    };
    Ok(Some(Objection {
        fault: None,
        why: why.into(),
    }))
}

#[test]
fn output_limit_guidance_asks_for_smaller_writes() {
    let guided = objection("output-limit", None, true, 4096)
        .unwrap()
        .unwrap();
    assert!(
        guided.why.contains("output limit of 4096 tokens"),
        "{}",
        guided.why
    );
    assert!(guided.why.contains("150 lines"), "{}", guided.why);
    assert!(guided.why.contains("write_file"), "{}", guided.why);
    let brief = objection("output-limit", None, false, 4096)
        .unwrap()
        .unwrap();
    assert!(
        brief.why.contains("Keep your answer brief"),
        "{}",
        brief.why
    );
    assert!(!brief.why.contains("write_file"), "{}", brief.why);
}

impl Run {
    /// A worker runs an assigned task, a chat has none.
    fn works(&self) -> bool {
        #[cfg(feature = "worker")]
        let works = self.task.is_some();
        #[cfg(not(feature = "worker"))]
        let works = false;
        works
    }

    /// The rest of the budget of a chat does not cover another call.
    fn spent_up(&self, engine: &Engine, quote: &Quote) -> bool {
        !self.works() && self.budget - engine.paid() < quote.ceiling
    }

    fn quote(&self, cancel: &AtomicBool) -> Result<Quote> {
        let alias = self.model.clone();
        match request(&self.gateway, Command::Quote { alias }, cancel)? {
            Response::Quote(q) if q.alias == self.model => Ok(q),
            Response::Refused(reason) => Err(reason),
            _ => Err("invalid-quote".into()),
        }
    }

    /// The tools that the gateway knows, and the names of all that it can do.
    /// The tools matter only to a session that can offer delete_file or a later
    /// one. A gateway from before them refuses the question, and the Spec then
    /// leaves them out.
    fn served(&self, cancel: &AtomicBool) -> Result<(Option<Vec<Tool>>, Vec<String>)> {
        let later = |tool: &Tool| tool.needs_person() || *tool == Tool::Outline;
        let named = self.allowed.as_ref();
        let settled =
            self.workspace.is_none() || named.is_some_and(|tools| !tools.iter().any(later));
        match request(&self.gateway, Command::Tools {}, cancel)? {
            Response::Tools(names) => {
                let knows = |tool: &Tool| names.iter().any(|known| known == tool.name());
                let tools = Tool::ALL.into_iter().filter(knows);
                let served = (!settled).then(|| tools.collect());
                Ok((served, names))
            }
            Response::Refused(_) => Ok((None, Vec::new())),
            _ => Err("invalid-tools".into()),
        }
    }

    pub fn perform(
        &self,
        prompt: &str,
        prior: &[Round],
        cancel: &AtomicBool,
        emit: impl FnMut(Progress) -> Result<()>,
    ) -> Result<String> {
        let path = (!cfg!(test))
            .then(super::mcp::default_config_path)
            .flatten();
        self.perform_turn(prompt, prior, cancel, false, path.as_deref(), emit)
    }

    #[cfg(test)]
    pub(crate) fn perform_with_mcp_config(
        &self,
        prompt: &str,
        prior: &[Round],
        cancel: &AtomicBool,
        mcp_config: Option<&std::path::Path>,
        emit: impl FnMut(Progress) -> Result<()>,
    ) -> Result<String> {
        self.perform_turn(prompt, prior, cancel, false, mcp_config, emit)
    }

    pub fn perform_stream(
        &self,
        prompt: &str,
        prior: &[Round],
        cancel: &AtomicBool,
        emit: impl FnMut(Progress) -> Result<()>,
    ) -> Result<String> {
        let path = (!cfg!(test))
            .then(super::mcp::default_config_path)
            .flatten();
        self.perform_turn(prompt, prior, cancel, true, path.as_deref(), emit)
    }

    fn perform_turn(
        &self,
        prompt: &str,
        prior: &[Round],
        cancel: &AtomicBool,
        streaming: bool,
        mcp_config: Option<&std::path::Path>,
        mut emit: impl FnMut(Progress) -> Result<()>,
    ) -> Result<String> {
        if !(1..=128).contains(&self.max_turns) || self.budget < 0 {
            return Err("invalid-limits".into());
        }
        let quote = self.quote(cancel)?;
        // The gateway takes only its own quote, and a new one after a restart.
        let mut current = quote.clone();
        let (served, names) = self.served(cancel)?;
        let able = |name: &str| names.iter().any(|known| known == name);
        let knows = served.as_ref().is_some_and(|t| t.contains(&Tool::Delegate));
        let wanted = self.delegates && self.workspace.is_some();
        let older = wanted && !knows;
        let mut instructions = self.instructions.clone();
        if wanted {
            instructions.push_str(&delegate::guide(older)?);
        }
        if older {
            emit(Progress::OlderGateway)?;
        }
        let mut engine = Engine::new(self, &quote, served, &instructions)?;
        engine.step(
            "start",
            &[
                ("run", engine.run.clone()),
                ("prompt", text(prompt)),
                ("at", engine.at()),
            ],
        )?;
        let mut usage = Usage::default();
        let mut forgotten = false;
        // Why the last reply was refused. The history does not hold that
        // reply, so only the attempt that replaces it carries the reason.
        let mut refusal = String::new();
        // Only this prompt has them. The session does not know them.
        let mut thoughts = able(THOUGHTS).then(Vec::new);
        let mut mcp_broker = (!self.reviewer)
            .then(|| mcp_config.and_then(load_mcp_broker_from))
            .flatten();
        let mut extra_tools = mcp_broker
            .as_ref()
            .map_or_else(Vec::new, super::mcp::McpBroker::extra_tools);
        if super::surf::browse_enabled() {
            extra_tools.extend(super::surf::extra_tools());
        }
        let mut surf_session: Option<super::surf::SurfSession> = None;
        let mut extra_history: Vec<ExtraExchange> = Vec::new();
        loop {
            if cancel.load(Ordering::Acquire) {
                engine.cancel()?;
            }
            let (id, turn) = match engine.reserve() {
                Err(reason) if reason == "no-route" && self.spent_up(&engine, &quote) => {
                    return Err("over-budget".into());
                }
                reserved => reserved?,
            };
            #[cfg(feature = "worker")]
            let fields: &[super::work::Field] =
                self.task.as_ref().map_or(&[], |t| t.returns.as_slice());
            #[cfg(not(feature = "worker"))]
            let fields = &[];
            let asked = engine.field("modelRequest");
            let limit = self.max_turns;
            let call = (turn, limit);
            let mut body = Request::project(asked, &quote, prior, fields, call, &refusal)?;
            body.thinking = self.works() && able(THINKING);
            body.thoughts = thoughts.clone();
            body.reasons = able(REASONS);
            body.cut = able(CUT);
            body.quote = current;
            body.extra_tools = extra_tools.clone();
            body.extra_history = extra_history.clone();
            let more = body.previous.len() < prior.len();
            let mut body = body.framed(more, &engine.touched)?;
            refusal.clear();
            if !forgotten && body.previous.len() < prior.len() {
                forgotten = true;
                emit(Progress::Forgotten)?;
            }
            emit(Progress::Reserved {
                turn,
                ceiling: quote.ceiling,
            })?;
            let until = engine.started + self.timeout;
            let response = self.send_with_mcp(
                &mut body,
                &quote,
                streaming,
                until,
                usage.units,
                &mut mcp_broker,
                &mut surf_session,
                &mut extra_history,
                cancel,
                &mut emit,
            );
            current = body.quote.clone();
            let (bill, content, said) = match response {
                Ok(Response::Billed {
                    bill,
                    content,
                    thoughts,
                }) => (bill, content, thoughts),
                Ok(Response::Refused(reason)) => {
                    // Only a positively unsent or explicitly unbilled rejection can release this reservation.
                    engine.settle(&id, &Bill::default())?;
                    emit(Progress::Charged(usage))?;
                    return Err(reason);
                }
                failed => {
                    engine.step("missingCharge", &[("id", id)])?;
                    return Err(match failed {
                        Ok(Response::Uncertain(reason)) => reason,
                        _ if cancel.load(Ordering::Acquire) => "cancelled".into(),
                        _ => "charge-unknown".into(),
                    });
                }
            };
            engine.settle(&id, &bill)?;
            usage = Usage {
                turns: turn,
                units: engine.paid(),
                input: usage.input + bill.input,
                output: usage.output + bill.output,
                thinking: bill.thinking,
            };
            emit(Progress::Charged(usage))?;
            if cancel.load(Ordering::Acquire) {
                engine.cancel()?;
            }
            let action = match &content {
                Content::Call(call) => Some(call.action.clone()),
                _ => None,
            };
            let grouped = matches!(content, Content::Reads(_));
            let mut rule = None;
            let mut cut = None;
            let received = match content {
                #[cfg(feature = "worker")]
                Content::Finish {
                    id: call_id,
                    fields,
                } if self.task.is_some() => {
                    body.finish(&call_id)?;
                    self.task.as_ref().ok_or("tool-denied")?.accept(&fields)?;
                    let answer = engine
                        .receive(&id, Content::Answer("Task completed".into()))?
                        .ok_or("not-completed")?;
                    emit(Progress::Completed(fields))?;
                    return Ok(answer);
                }
                #[cfg(feature = "worker")]
                Content::Answer(_) if self.task.is_some() => return Err("missing-finish".into()),
                // Only a task has it. A model can know the name from elsewhere.
                Content::Finish { .. } => {
                    rule = Some("no tool has the name finish".into());
                    Err("tool-denied".into())
                }
                Content::Call(ref call) if !body.allows_program(&call.action) => {
                    Err("tool-denied".into())
                }
                Content::Reads(_) if !body.parallel() => Err("tool-denied".into()),
                Content::Cut(text) if answers(&text, self.works())? => {
                    cut = Some(Progress::Cut(bill.output.min(quote.output)));
                    engine.receive(&id, Content::Answer(text))
                }
                Content::Invalid | Content::Cut(_) => Err(unreadable(bill.output, &quote)?),
                Content::Unfit(why) => {
                    rule = Some(why);
                    Err(unreadable(bill.output, &quote)?)
                }
                other => engine.receive(&id, other),
            };
            match received {
                Ok(Some(answer)) => {
                    cut.map_or(Ok(()), &mut emit)?;
                    return Ok(answer);
                }
                Ok(None) => {
                    if let Some(thoughts) = &mut thoughts {
                        thoughts.extend(said.map(|said| *said));
                    }
                }
                Err(reason) => {
                    let tools = !body.tools.is_empty();
                    let works = self.works();
                    let limit = quote.output;
                    let found = objection(&reason, action.as_ref(), tools || works, limit)?;
                    let Some(Objection { fault, mut why }) = found else {
                        return Err(reason);
                    };
                    if let Some(rule) =
                        rule.filter(|_| (tools || works) && reason != "output-limit")
                    {
                        why = rule;
                    } else if older && tools && reason == "invalid-provider-result" {
                        // An older gateway drops the name of a tool it does not know.
                        why.push_str(", and the running gateway is older than this app, so it has no delegate");
                    }
                    let call = action.map(|action| (action.tool(), action.target().to_owned()));
                    let subject = call.as_ref().map_or(String::new(), |(tool, target)| {
                        format!(" {} {target}:", tool.name())
                    });
                    let next = if tools {
                        "a valid tool call or with "
                    } else {
                        ""
                    };
                    let end = if works { "finish" } else { "the answer" };
                    refusal = format!(
                        "Your last reply was refused and nothing ran.{subject} {why}. Continue with {next}{end}."
                    );
                    emit(Progress::Refused {
                        call,
                        reason: reason.clone(),
                        fault,
                        why,
                    })?;
                    if replaceable(&reason, works)? && engine.discard(&id)? {
                        continue;
                    }
                    // The prompt is out of calls. That is no fault of its reply.
                    let ended = !works && !tools && !body.history.is_empty();
                    return Err(if ended { "turn-limit".into() } else { reason });
                }
            }
            if grouped {
                let workspace = self.workspace.as_ref().ok_or("no-workspace")?;
                engine.reads(id, workspace, cancel, &mut emit)?;
                continue;
            }
            let pending = &engine.world.i0.s_workspace_pending;
            let call: Call = decode(&V2_MemberOf(pending, &key("call")))?;
            let workspace = self.workspace.as_ref().ok_or("no-workspace")?;
            let tool = call.action.tool();
            if cancel.load(Ordering::Acquire) {
                engine.cancel()?;
            }
            engine.step(
                "sendWorkspace",
                &[
                    ("id", id.clone()),
                    ("call", text(&call.id)),
                    ("revision", engine.revision.clone()),
                    ("at", engine.at()),
                ],
            )?;
            emit(Progress::Tool {
                tool,
                target: call.action.target().to_owned(),
                to: call.action.to().map(str::to_owned),
            })?;
            let mut used = ToolUse::Idle;
            let ran = match &call.action {
                Action::Delegate { tasks } => {
                    let at = (&id, call.id.as_str());
                    let ran = engine.delegate(self, quote.ceiling, at, tasks, cancel, &mut emit);
                    usage.units = engine.paid();
                    emit(Progress::Charged(usage))?;
                    ran
                }
                action => workspace.attempt(action, cancel).map(|(what, answer)| {
                    used = what;
                    answer
                }),
            };
            let observation = match ran {
                Ok(result) => result,
                Err(reason) => {
                    engine.step("missingWorkspace", &[("id", id), ("call", text(&call.id))])?;
                    return Err(reason);
                }
            };
            engine.step(
                "observeWorkspace",
                &[
                    ("id", id),
                    ("call", text(&call.id)),
                    ("tool", tool.value()),
                    ("result", observation.value()),
                    ("revision", engine.revision.clone()),
                    ("at", engine.at()),
                ],
            )?;
            let Observation { ok, output } = observation;
            emit(Progress::Observed { ok, output })?;
            engine.used(&[used])?;
        }
    }

    /// Send a model call and resolve any allowlisted MCP `ExtraCall` rounds
    /// before returning the settled built-in content and summed bill.
    #[allow(clippy::too_many_arguments)]
    fn send_with_mcp(
        &self,
        request: &mut Request,
        agreed: &Quote,
        streaming: bool,
        until: Instant,
        spent_so_far: i64,
        mcp_broker: &mut Option<super::mcp::McpBroker>,
        surf_session: &mut Option<super::surf::SurfSession>,
        extra_history: &mut Vec<ExtraExchange>,
        cancel: &AtomicBool,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Response> {
        let mut acc = Bill::default();
        let mut rounds = 0usize;
        let max_rounds = self.max_turns.max(1) as usize;
        loop {
            let reply = self.send(request, agreed, streaming, until, cancel, emit)?;
            match reply {
                Response::Billed {
                    bill,
                    content:
                        Content::ExtraCall {
                            id,
                            name,
                            arguments,
                        },
                    ..
                } => {
                    acc.input += bill.input;
                    acc.output += bill.output;
                    acc.units += bill.units;
                    if let Some(thinking) = bill.thinking {
                        acc.thinking = Some(acc.thinking.unwrap_or(0) + thinking);
                    }
                    rounds += 1;
                    if !request.allows_extra_tool(&name)
                        || rounds > max_rounds
                        || spent_so_far + acc.units > self.budget
                    {
                        return Ok(Response::Billed {
                            bill: acc,
                            content: Content::Invalid,
                            thoughts: None,
                        });
                    }
                    if cancel.load(Ordering::Acquire) {
                        return Err("cancelled".into());
                    }
                    let observation = if name.starts_with("surf__") {
                        emit(Progress::ExtraTool { name: name.clone() })?;
                        let approved = match &self.workspace {
                            Some(ws) => ws.confirm_extra(&name, &arguments)?,
                            None => super::surf::browse_enabled(),
                        };
                        if !approved {
                            Observation {
                                ok: false,
                                output: "person denied surf browse tool call".into(),
                            }
                        } else {
                            match serde_json::from_str::<serde_json::Value>(&arguments) {
                                Ok(parsed) => {
                                    match super::surf::execute_tool(surf_session, &name, &parsed) {
                                        Ok(output) => Observation { ok: true, output },
                                        Err(output) => Observation { ok: false, output },
                                    }
                                }
                                Err(err) => Observation {
                                    ok: false,
                                    output: format!("invalid surf arguments JSON: {err}"),
                                },
                            }
                        }
                    } else {
                        let Some(broker) = mcp_broker.as_mut() else {
                            return Ok(Response::Billed {
                                bill: acc,
                                content: Content::Invalid,
                                thoughts: None,
                            });
                        };
                        emit(Progress::ExtraTool { name: name.clone() })?;
                        if !broker.is_auto_approved(&name)
                            && let Some(ws) = &self.workspace
                            && !ws.confirm_extra(&name, &arguments)?
                        {
                            Observation {
                                ok: false,
                                output: "person denied MCP tool call".into(),
                            }
                        } else {
                            broker.execute_call(&name, &arguments)
                        }
                    };
                    emit(Progress::Observed {
                        ok: observation.ok,
                        output: observation.output.clone(),
                    })?;
                    extra_history.push(ExtraExchange {
                        id,
                        name,
                        arguments,
                        observation,
                    });
                    request.extra_history = extra_history.clone();
                }
                Response::Billed {
                    mut bill,
                    content,
                    thoughts,
                } => {
                    bill.input += acc.input;
                    bill.output += acc.output;
                    bill.units += acc.units;
                    if let Some(acc_t) = acc.thinking {
                        bill.thinking = Some(bill.thinking.unwrap_or(0) + acc_t);
                    }
                    return Ok(Response::Billed {
                        bill,
                        content,
                        thoughts,
                    });
                }
                other => return Ok(other),
            }
        }
    }

    /// Send one model call. Only a refusal that surely cost nothing lets it go
    /// out again, and then under the reservation that it has. An error means
    /// that its charge is not known.
    fn send(
        &self,
        request: &mut Request,
        agreed: &Quote,
        streaming: bool,
        until: Instant,
        cancel: &AtomicBool,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Response> {
        let mut tries = 0;
        loop {
            let reason = match self.stream(request, streaming, cancel, emit) {
                Ok(Response::Refused(reason)) => reason,
                other => return other,
            };
            tries += 1;
            let Ok(Some(seconds)) = pause(&reason, tries) else {
                return Ok(Response::Refused(reason));
            };
            if reason == "stale-quote" {
                match self
                    .quote(cancel)
                    .and_then(|offered| renewed(agreed, offered))
                {
                    Ok(quote) => request.quote = quote,
                    Err(why) => return Ok(Response::Refused(why)),
                }
                continue;
            }
            let pause = span(Duration::from_secs(seconds));
            if Instant::now() + pause >= until {
                return Ok(Response::Refused(reason));
            }
            let why = failure(&reason).unwrap_or(reason);
            if let Err(gone) = emit(Progress::Waiting { why, seconds }) {
                return Ok(Response::Refused(gone));
            }
            if !wait(pause, cancel) {
                return Ok(Response::Refused("cancelled".into()));
            }
        }
    }

    fn stream(
        &self,
        request: &Request,
        streaming: bool,
        cancel: &AtomicBool,
        emit: &mut impl FnMut(Progress) -> Result<()>,
    ) -> Result<Response> {
        let command = if streaming {
            Command::Stream
        } else {
            Command::Infer
        };
        // Without a connection no byte of the call left this process.
        let connected = connect(&self.gateway).and_then(|socket| Patient::new(socket, cancel));
        let mut call = match connected {
            Ok(call) => call,
            Err(reason) => return Ok(Response::Refused(reason)),
        };
        if let Some(refusal) = send_command(&mut call.connection, &command(request.clone()))? {
            return Ok(refusal);
        }
        let mut remaining = 2 * 1024 * 1024;
        loop {
            match read_frame::<Response>(&mut call)? {
                Response::Delta(text) => {
                    if text.is_empty() || text.len() > remaining {
                        return Err("invalid-stream".into());
                    }
                    remaining -= text.len();
                    // Cancellation stops display, but keep the connection for a
                    // while: the terminal usage report settles this reservation.
                    if !cancel.load(Ordering::Acquire) {
                        emit(Progress::Delta(text))?;
                    }
                }
                reply => return Ok(reply),
            }
        }
    }
}

fn load_mcp_broker_from(path: &std::path::Path) -> Option<super::mcp::McpBroker> {
    let config = super::mcp::load_config(path).ok()?;
    if config.servers.is_empty() {
        return None;
    }
    super::mcp::McpBroker::from_config(&config).ok()
}
