//! One `delegate` call of a chat. `Delegation` in `sdk/delegation.spec` decides
//! who starts, who may ask the model, who may ask the person and what the chat
//! reads. This file runs each sub-agent in a thread of its own and holds its
//! steps back until the rules let them go.
use super::{
    Progress, Result, Run,
    failure::failure,
    live::*,
    protocol::{DelegatedTask, Observation, Tool},
    sandbox::Asker,
};
use serde::Deserialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

/// The time that stays for the chat after the sub-agents. One of them can still
/// wait for the bill of its last call, 140 s at the most, and the chat needs a
/// call for its answer.
const LAST: Duration = Duration::from_secs(300);

/// The prompt of a sub-agent starts with this and the title of its part.
pub const PART: &str = "Do this part: ";

/// How soon a cancelled prompt reaches the sub-agents.
const TICK: Duration = Duration::from_millis(100);

/// One change that a sub-agent made. `to` is the new path of a move.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Act {
    pub tool: Tool,
    pub target: String,
    pub to: Option<String>,
}

/// The tool that a sub-agent runs or wants to run now. For a move the target
/// names both paths.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Doing {
    pub tool: Tool,
    pub target: String,
}

/// One sub-agent in the words of the Spec.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub title: String,
    pub state: String,
    pub note: String,
    pub doing: Option<Doing>,
    /// The open question to the person is from this one.
    pub asks: bool,
    /// This one wants to ask, after another one.
    pub queued: bool,
    /// This one does not change any more.
    pub ended: bool,
    pub calls: i64,
    pub units: i64,
    pub changed: Vec<String>,
}

/// All sub-agents of one call, as both clients show them.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub spent: i64,
    /// What open calls and calls without a bill can still cost.
    pub held: i64,
    pub ended: bool,
    pub next: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub tasks: i64,
    #[serde(rename = "atOnce")]
    pub at_once: i64,
    pub characters: i64,
}

struct Rules(native_Delegation);

impl Rules {
    fn new() -> Self {
        let empty = Map_::default();
        Self(native_Delegation_New(
            &empty,
            &empty,
            &V2_World(),
            &V2_None(),
        ))
    }

    fn fire(&mut self, op: &str, fields: &[(&str, Val)]) -> Result<()> {
        let (op, fields) = (key(op), args(fields));
        let (facts, world, handle) = (Map_::default(), V2_World(), V2_None());
        let call = native_Delegation_Call(
            &self.0,
            &op,
            &facts,
            &fields,
            &Map_::default(),
            &Val::default(),
            &world,
            &handle,
        );
        if &*call.outcome != b"moved" {
            return Err(reason(&call.refusal));
        }
        let checked = native_Delegation_Check(
            &call.next,
            &facts,
            true,
            &op,
            &fields,
            &call.after,
            &world,
            &handle,
        );
        if !checked.violations.is_empty() || !checked.unknown.is_empty() || !checked.open.is_empty()
        {
            return Err("invalid-delegation".into());
        }
        self.0 = call.next;
        Ok(())
    }

    fn ask(&self, query: &str) -> Result<Map_<Val>> {
        let call = native_Delegation_Call(
            &self.0,
            &key(query),
            &Map_::default(),
            &Map_::default(),
            &Map_::default(),
            &Val::default(),
            &V2_World(),
            &V2_None(),
        );
        if &*call.outcome != b"answered" {
            return Err(reason(&call.refusal));
        }
        Ok(call.after)
    }

    fn rows(&self) -> Result<Rows> {
        decode_record("native::DelegateView", self.ask("view")?)
    }

    fn part(&self) -> Result<i64> {
        let answer = self.ask("part")?;
        decode(answer.get(b"returns".as_slice()).ok_or("missing-part")?)
    }

    fn changes(&self) -> Result<Vec<Act>> {
        let answer = self.ask("changes")?;
        decode(answer.get(b"returns".as_slice()).ok_or("missing-changes")?)
    }

    fn report(&self) -> Result<Observation> {
        decode_record("agentic-sdk::WorkspaceResult", self.ask("report")?)
    }
}

pub fn limits() -> Result<Limits> {
    decode_record("native::DelegateLimits", Rules::new().ask("limits")?)
}

/// What a chat is told about its sub-agents. An `older` gateway has none.
pub(super) fn guide(older: bool) -> Result<String> {
    if older {
        return Ok(" The running gateway is older than this app, so there is no delegate tool and there are no sub-agents. Work without them. If the user asks for sub-agents, say why there are none.".into());
    }
    let Limits {
        tasks,
        at_once,
        characters,
    } = limits()?;
    Ok(format!(
        " You can hand parts of the work to sub-agents with delegate: up to {tasks} tasks in one call, {at_once} at the same time. Use it when several independent parts each need much reading, or when several files or sections have to be written. What a sub-agent reads does not fill your context. List the files first, then give each sub-agent its own files. It sees nothing of this chat, so its instruction must hold everything it needs: the goal, its files, the rules of the user and what to report. You get back only their answers, at most {characters} characters for one call, so let a sub-agent write a long result into a file. Do a small task yourself."
    ))
}

/// The run of one sub-agent and its prompt. It has the walls, the route and
/// the limits of its chat, and nothing of its dialogue.
fn member(
    chat: &Run,
    number: usize,
    task: &DelegatedTask,
    part: i64,
    until: Instant,
) -> (Run, String) {
    let mut run = chat.clone();
    run.delegates = false;
    run.instructions.push_str(&format!(
        " You are a sub-agent. Another agent gave you one part of its work, and you see nothing else of it. Nobody answers a question, so decide yourself and say what you assumed. Your last reply is your report to that agent. It has room for {part} characters, and the rest is cut off. A long result belongs in a file if the task asks for one."
    ));
    let title = task.title.clone();
    run.workspace = run.workspace.map(|workspace| {
        workspace.asked_by(Asker {
            number,
            title,
            until,
        })
    });
    let prompt = format!("{PART}{}\n\n{}", task.title, task.instruction);
    (run, prompt)
}

enum Said {
    Step(Progress),
    Ended(Result<String>),
}

/// What a sub-agent says, and where it waits until it may go on.
type Word = (usize, Said, mpsc::Sender<Result<()>>);

fn work(who: usize, run: &Run, prompt: &str, stop: &AtomicBool, tx: &mpsc::Sender<Word>) {
    let say = |said| -> Result<()> {
        let (go, wait) = mpsc::channel();
        tx.send((who, said, go)).map_err(|_| "cancelled")?;
        wait.recv().map_err(|_| "cancelled")?
    };
    let result = run.perform_stream(prompt, &[], stop, |step| say(Said::Step(step)));
    let _ = say(Said::Ended(result));
}

/// A step that the rules do not allow yet. A call brings what it can cost.
struct Held {
    who: usize,
    call: Option<(i64, Progress)>,
    go: mpsc::Sender<Result<()>>,
}

/// The only owner of the rules. It stays on the thread of the chat.
struct Desk<'a> {
    rules: Rules,
    rows: Rows,
    /// The bill of each sub-agent so far.
    billed: Vec<i64>,
    /// After how many tokens the report of each one was cut off.
    cut: Vec<Option<i64>>,
    held: Vec<Held>,
    emit: &'a mut dyn FnMut(Progress) -> Result<()>,
}

impl Desk<'_> {
    /// One operation about one sub-agent, and what the clients then show.
    fn note(&mut self, op: &str, who: usize, fields: &[(&str, Val)]) -> Result<()> {
        let mut all = vec![("who", V2_Int(who as i64))];
        all.extend_from_slice(fields);
        self.rules.fire(op, &all)?;
        self.show()
    }

    fn show(&mut self) -> Result<()> {
        let rows = self.rules.rows()?;
        if rows != self.rows {
            self.rows = rows;
            (self.emit)(Progress::Delegated(self.rows.clone()))?;
        }
        Ok(())
    }

    fn pass(&mut self, who: usize, step: Progress) -> Result<()> {
        (self.emit)(Progress::Sub {
            who,
            step: Box::new(step),
        })
    }

    fn hear(&mut self, (who, said, go): Word) -> Result<()> {
        let step = match said {
            Said::Step(step) => step,
            Said::Ended(result) => {
                match result {
                    Ok(mut answer) if !answer.trim().is_empty() => {
                        // The rules shorten a long report at its end.
                        if let Some(tokens) = self.cut[who] {
                            let note = "This report was cut off at the limit of";
                            answer = format!("[{note} {tokens} tokens.]\n{answer}");
                        }
                        self.pass(who, Progress::Answer(answer.clone()))?;
                        self.note("finish", who, &[("text", text(&answer))])?;
                    }
                    Ok(_) => self.fail(who, "empty-reply")?,
                    Err(reason) => self.fail(who, &reason)?,
                }
                let _ = go.send(Ok(()));
                return self.release(false);
            }
        };
        match &step {
            Progress::Reserved { ceiling, .. } => {
                let call = Some((*ceiling, step));
                self.held.push(Held { who, call, go });
                return self.release(false);
            }
            Progress::Tool { tool, target, to } => {
                let what = record(
                    "native::Act",
                    &[
                        ("tool", tool.value()),
                        ("target", text(target)),
                        ("to", to.as_deref().map_or_else(none, text)),
                    ],
                );
                self.note("act", who, &[("what", what)])?;
                self.pass(who, step)?;
                self.held.push(Held {
                    who,
                    call: None,
                    go,
                });
                return self.release(false);
            }
            Progress::Charged(usage) => {
                let units = usage.units - self.billed[who];
                self.billed[who] = usage.units;
                self.note("settle", who, &[("units", V2_Int(units))])?;
            }
            Progress::Observed { ok, .. } => self.note("acted", who, &[("ok", ValBool(*ok))])?,
            Progress::Cut(tokens) => self.cut[who] = Some(*tokens),
            _ => {}
        }
        let news = matches!(step, Progress::Charged(_) | Progress::Observed { .. });
        self.pass(who, step)?;
        let _ = go.send(Ok(()));
        if news { self.release(false) } else { Ok(()) }
    }

    fn fail(&mut self, who: usize, why: &str) -> Result<()> {
        self.note("fail", who, &[("reason", text(&failure(why)?))])
    }

    /// Let go what the rules allow now, in the order of the wishes.
    fn release(&mut self, halted: bool) -> Result<()> {
        for Held { who, call, go } in std::mem::take(&mut self.held) {
            let Some((ceiling, step)) = call else {
                // A read never waits. A change waits for its turn to ask.
                if halted {
                    let _ = go.send(Err("cancelled".into()));
                } else if self.rows.rows[who].queued {
                    let call = None;
                    self.held.push(Held { who, call, go });
                } else {
                    let _ = go.send(Ok(()));
                }
                continue;
            };
            match self.note("reserve", who, &[("ceiling", V2_Int(ceiling))]) {
                Ok(()) => {
                    self.pass(who, step)?;
                    let _ = go.send(Ok(()));
                }
                Err(reason) if reason == "no-room-yet" => {
                    let call = Some((ceiling, step));
                    self.held.push(Held { who, call, go });
                }
                Err(reason) => {
                    let _ = go.send(Err(reason));
                }
            }
        }
        Ok(())
    }
}

/// Run all tasks and return what they cost, with the text for the chat and all
/// that they changed. `rest` is what the chat has left, and `kept` is what one
/// more call of it can cost.
pub(super) fn run(
    chat: &Run,
    tasks: &[DelegatedTask],
    (rest, kept): (i64, i64),
    deadline: Instant,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Progress) -> Result<()>,
) -> Result<(i64, Observation, Vec<Act>)> {
    let mut rules = Rules::new();
    rules.fire(
        "begin",
        &[
            (
                "tasks",
                V2_ListOf(&tasks.iter().map(DelegatedTask::value).collect()),
            ),
            ("rest", V2_Int(rest)),
            ("kept", V2_Int(kept)),
        ],
    )?;
    let part = rules.part()?;
    let until = deadline
        .checked_sub(LAST.min(chat.timeout / 4))
        .ok_or("no-clock")?;
    let members: Vec<_> = tasks
        .iter()
        .enumerate()
        .map(|(i, task)| member(chat, i + 1, task, part, until))
        .collect();
    let mut desk = Desk {
        rules,
        rows: Rows::default(),
        billed: vec![0; tasks.len()],
        cut: vec![None; tasks.len()],
        held: Vec::new(),
        emit,
    };
    let stop = AtomicBool::new(false);
    let ended = thread::scope(|scope| {
        let (tx, rx) = mpsc::channel::<Word>();
        let mut jobs = Vec::new();
        let ended = (|| -> Result<()> {
            desk.show()?;
            for (who, (_, prompt)) in members.iter().enumerate() {
                desk.pass(who, Progress::Prompt(prompt.clone()))?;
            }
            loop {
                while let Some(who) = desk.rows.next {
                    desk.note("start", who, &[])?;
                    let (run, prompt) = &members[who];
                    let (tx, stop) = (tx.clone(), &stop);
                    match thread::Builder::new()
                        .spawn_scoped(scope, move || work(who, run, prompt, stop, &tx))
                    {
                        Ok(job) => jobs.push((who, job)),
                        Err(_) => desk.fail(who, "no-thread")?,
                    }
                }
                if desk.rows.ended {
                    return Ok(());
                }
                let word = rx.recv_timeout(TICK);
                // First of all, so that no reply after the end starts a step.
                let halt = if stop.load(Ordering::Acquire) {
                    None
                } else if cancel.load(Ordering::Acquire) {
                    Some("cancel")
                } else if Instant::now() >= until {
                    Some("expire")
                } else {
                    None
                };
                if let Some(halt) = halt {
                    stop.store(true, Ordering::Release);
                    desk.rules.fire(halt, &[])?;
                    desk.show()?;
                    desk.release(true)?;
                }
                match word {
                    Ok(word) => desk.hear(word)?,
                    // Nothing more comes from a thread that broke.
                    Err(RecvTimeoutError::Timeout) => {
                        let (done, open): (Vec<_>, Vec<_>) = std::mem::take(&mut jobs)
                            .into_iter()
                            .partition(|(_, job)| job.is_finished());
                        jobs = open;
                        for (who, job) in done {
                            if job.join().is_err() {
                                desk.fail(who, "sub-agent-broke")?;
                                desk.release(false)?;
                            }
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err("lost-sub-agents".into());
                    }
                }
            }
        })();
        // Whoever still waits here gets no answer and ends.
        stop.store(true, Ordering::Release);
        desk.held.clear();
        drop((tx, rx));
        for (_, job) in jobs {
            let _ = job.join();
        }
        ended
    });
    ended?;
    let units = desk.rows.spent + desk.rows.held;
    Ok((units, desk.rules.report()?, desk.rules.changes()?))
}

#[cfg(test)]
mod tests;
