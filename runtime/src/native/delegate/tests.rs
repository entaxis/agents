//! A chat and its sub-agents against a gateway of the test. Sub-agents ask in
//! any order, so each reply depends on the part that asks.
use super::*;
use crate::native::{
    listen,
    protocol::{Action, Bill, Call, Command, Content, Quote, Request, Response},
    read_frame,
    sandbox::{Approval, Look, Workspace},
    write_frame,
};
use std::sync::{Arc, Condvar, Mutex};

const CEILING: i64 = 5000;

fn quote() -> Quote {
    Quote {
        alias: "code".into(),
        context: 16384,
        output: 512,
        revision: 7,
        ceiling: CEILING,
    }
}

fn billed(units: i64, content: Content) -> Response {
    let bill = Bill {
        thinking: None,
        input: 20,
        output: 4,
        units,
    };
    Response::Billed {
        bill,
        content,
        thoughts: None,
    }
}

fn says(answer: &str) -> Response {
    billed(30, Content::Answer(answer.into()))
}

fn calls(id: &str, action: Action) -> Response {
    let id = id.into();
    billed(30, Content::Call(Call { id, action }))
}

fn delegates(titles: &[&str]) -> Response {
    let task = |title: &&str| DelegatedTask {
        title: title.to_string(),
        instruction: format!("Read the files of {title}."),
    };
    let tasks = titles.iter().map(task).collect();
    calls("parts", Action::Delegate { tasks })
}

/// The part that a request is about, or None for the chat itself.
fn part(body: &Request) -> Option<&str> {
    body.prompt.lines().next()?.strip_prefix(PART)
}

/// The text that the last tool call of a request brought back.
fn result(body: &Request) -> &str {
    let last = body.history.last().unwrap().entries().last().unwrap();
    &last.result.output
}

/// Something that one thread does and another one waits for.
#[derive(Debug, Default)]
struct Mark(Mutex<usize>, Condvar);

impl Mark {
    fn set(&self) {
        *self.0.lock().unwrap() += 1;
        self.1.notify_all();
    }
    fn wait(&self, times: usize) {
        let count = self.0.lock().unwrap();
        let limit = Duration::from_secs(5);
        let (_count, late) = self
            .1
            .wait_timeout_while(count, limit, |count| *count < times)
            .unwrap();
        assert!(!late.timed_out(), "nobody came");
    }
}

struct Seen {
    answer: Result<String>,
    /// All bills of the chat, with those of its sub-agents.
    units: i64,
    rows: Rows,
    older: usize,
    /// The tools that each sub-agent called, by its place.
    tools: Vec<(usize, Tool)>,
    /// The prompt and the answer of each sub-agent, by its place.
    said: Vec<(usize, String)>,
}

impl Seen {
    fn states(&self) -> Vec<&str> {
        self.rows.rows.iter().map(|r| r.state.as_str()).collect()
    }
}

struct Setup<'a> {
    budget: i64,
    timeout: Duration,
    tools: Vec<Tool>,
    person: Option<Person>,
    stop: &'a AtomicBool,
}

/// One prompt of a chat that may use sub-agents.
fn ask(setup: Setup<'_>, reply: &(dyn Fn(&Request) -> Response + Sync)) -> Seen {
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let socket = dir.path().join("model.sock");
    let listener = listen(&socket).unwrap();
    let ended = AtomicBool::new(false);
    let names: Vec<String> = setup.tools.iter().map(|t| t.name().into()).collect();
    let (ended, names) = (&ended, &names);
    let mut workspace = Workspace::without_tools(dir.path());
    if let Some(person) = setup.person {
        workspace = workspace.with_approval(person).unwrap();
    }
    let run = Run {
        gateway: socket.clone(),
        model: "code".into(),
        instructions: "Work on the project.".into(),
        workspace: Some(workspace),
        #[cfg(feature = "worker")]
        task: None,
        allowed: None,
        reviewer: false,
        delegates: true,
        max_turns: 8,
        budget: setup.budget,
        timeout: setup.timeout,
    };
    thread::scope(|scope| {
        scope.spawn(move || {
            loop {
                let (mut client, _) = listener.listener.accept().unwrap();
                if ended.load(Ordering::SeqCst) {
                    return;
                }
                scope.spawn(move || {
                    let response = match read_frame::<Command>(&mut client).unwrap() {
                        Command::Quote { .. } => Response::Quote(quote()),
                        Command::Tools {} => Response::Tools(names.clone()),
                        Command::Infer(body) | Command::Stream(body) => {
                            body.admit(&quote()).unwrap();
                            reply(&body)
                        }
                        other => panic!("{other:?}"),
                    };
                    write_frame(&mut client, &response).unwrap();
                });
            }
        });
        let mut seen = Seen {
            answer: Err(String::new()),
            units: 0,
            rows: Rows::default(),
            older: 0,
            tools: Vec::new(),
            said: Vec::new(),
        };
        seen.answer = run.perform("Explain the project", &[], setup.stop, |step| {
            match step {
                Progress::Charged(usage) => seen.units = usage.units,
                Progress::Delegated(rows) => {
                    // No moment can pass the budget of the chat.
                    let total = seen.units + rows.spent + rows.held;
                    assert!(total <= setup.budget - CEILING, "{total}");
                    seen.rows = rows;
                }
                Progress::OlderGateway => seen.older += 1,
                Progress::Sub { who, step } => match *step {
                    Progress::Tool { tool, .. } => seen.tools.push((who, tool)),
                    Progress::Prompt(text) | Progress::Answer(text) => seen.said.push((who, text)),
                    _ => {}
                },
                _ => {}
            }
            Ok(())
        });
        ended.store(true, Ordering::SeqCst);
        drop(crate::native::connect(&socket).unwrap());
        seen
    })
}

fn setup(stop: &AtomicBool) -> Setup<'_> {
    Setup {
        budget: 50_000,
        timeout: Duration::from_secs(60),
        tools: Tool::ALL.to_vec(),
        person: None,
        stop,
    }
}

#[test]
fn sub_agents_work_at_the_same_time_and_the_chat_pays_and_reads() {
    let both = Mark::default();
    let seen = ask(setup(&AtomicBool::new(false)), &|body| match part(body) {
        None if body.history.is_empty() => {
            assert_eq!(body.tools.last(), Some(&Tool::Delegate));
            for told in ["up to 6 tasks", "3 at the same time", "24000 characters"] {
                assert!(body.instructions.contains(told), "{}", body.instructions);
            }
            delegates(&["Start", "Limits"])
        }
        None => {
            assert_eq!(
                result(body),
                "[1] Start: done\nAnswer of Start\n\n[2] Limits: done\nAnswer of Limits"
            );
            says("Both parts are read.")
        }
        Some(title) => {
            // A sub-agent knows its part and nothing of the chat.
            assert_eq!(
                body.prompt,
                format!("Do this part: {title}\n\nRead the files of {title}.")
            );
            assert!(body.previous.is_empty() && body.history.is_empty());
            assert!(!body.tools.is_empty() && !body.tools.contains(&Tool::Delegate));
            assert!(body.instructions.contains("room for 12000 characters"));
            assert!(!body.instructions.contains("up to 6 tasks"));
            both.set();
            both.wait(2);
            says(&format!("Answer of {title}"))
        }
    });
    assert_eq!(seen.answer.unwrap(), "Both parts are read.");
    assert_eq!(seen.units, 4 * 30);
    let mut said = seen.said.clone();
    said.sort_by_key(|(who, _)| *who);
    let said: Vec<_> = said.iter().map(|(who, text)| (*who, &text[..])).collect();
    assert_eq!(
        said,
        [
            (0, "Do this part: Start\n\nRead the files of Start."),
            (0, "Answer of Start"),
            (1, "Do this part: Limits\n\nRead the files of Limits."),
            (1, "Answer of Limits"),
        ]
    );
    assert!(seen.rows.ended && seen.rows.held == 0);
    for row in &seen.rows.rows {
        assert_eq!((row.state.as_str(), row.calls, row.units), ("done", 1, 30));
    }
    assert_eq!(seen.older, 0);
}

#[test]
fn a_part_that_fails_leaves_the_others_and_says_why() {
    let seen =
        ask(setup(&AtomicBool::new(false)), &|body| match part(body) {
            None if body.history.is_empty() => delegates(&["Start", "Lost", "Limits"]),
            None => {
                let report = result(body);
                assert!(report.starts_with("[1] Start: failed, upstream-error\n\n"));
                assert!(report.contains(
                    "[2] Lost: failed, the gateway went away before the reply was complete"
                ));
                assert!(report.ends_with("[3] Limits: done\nThere are no limits."));
                says("One part is read.")
            }
            Some("Start") => Response::Refused("upstream-error".into()),
            Some("Lost") => Response::Uncertain("charge-unknown".into()),
            Some(_) => says("There are no limits."),
        });
    assert_eq!(seen.answer.unwrap(), "One part is read.");
    assert_eq!(
        seen.rows.rows.iter().map(|r| r.units).collect::<Vec<_>>(),
        [0, CEILING, 30]
    );
    // The call without a bill counts with all that it can have cost.
    assert_eq!(seen.units, 3 * 30 + CEILING);
}

/// No provider has worked for a call that it refused, so nothing is lost.
#[test]
fn a_part_outlasts_a_busy_provider() {
    let refused = AtomicBool::new(false);
    let seen = ask(setup(&AtomicBool::new(false)), &|body| match part(body) {
        None if body.history.is_empty() => delegates(&["Start"]),
        None => {
            assert_eq!(result(body), "[1] Start: done\nIt is read.");
            says("The part is read.")
        }
        Some(_) if !refused.swap(true, Ordering::SeqCst) => {
            Response::Refused("provider-busy-local".into())
        }
        Some(_) => says("It is read."),
    });
    assert_eq!(seen.answer.unwrap(), "The part is read.");
    assert_eq!(seen.units, 3 * 30);
}

/// The tries come to an end, and the chat reads why and does the part itself.
#[test]
fn a_part_whose_provider_stays_busy_says_why() {
    let tries = Mark::default();
    let seen = ask(setup(&AtomicBool::new(false)), &|body| match part(body) {
        None if body.history.is_empty() => delegates(&["Start"]),
        None => {
            let why = "[1] Start: failed, the provider local has no room now";
            assert_eq!(result(body), why);
            says("I read it myself.")
        }
        Some(_) => {
            tries.set();
            Response::Refused("provider-busy-local".into())
        }
    });
    assert_eq!(seen.answer.unwrap(), "I read it myself.");
    assert_eq!(*tries.0.lock().unwrap(), 5);
    assert_eq!(seen.units, 2 * 30);
}

/// No tool runs in this workspace. The chat pays three calls of the part and not
/// all that the part may make.
#[test]
fn a_part_whose_tools_always_break_says_why() {
    let tries = Mark::default();
    let seen = ask(setup(&AtomicBool::new(false)), &|body| match part(body) {
        None if body.history.is_empty() => delegates(&["Start"]),
        None => {
            let why = "[1] Start: failed, the tools of the agent cannot run on this computer";
            assert!(result(body).starts_with(why), "{}", result(body));
            says("Nothing can run here.")
        }
        Some(_) => {
            tries.set();
            let path = "src".into();
            let id = format!("read{}", body.history.len());
            calls(&id, Action::ListFiles { path })
        }
    });
    assert_eq!(seen.answer.unwrap(), "Nothing can run here.");
    assert_eq!(*tries.0.lock().unwrap(), 3);
    assert_eq!(seen.units, 5 * 30);
}

/// Answers the questions of the sub-agents, always with no.
#[derive(Clone, Debug, Default)]
struct Person {
    asked: Arc<Mutex<Vec<String>>>,
    open: Arc<AtomicBool>,
    /// What has to happen while the first question is open.
    meanwhile: Arc<Mark>,
    /// Never answers, so the time ends the question.
    away: bool,
}

impl Approval for Person {
    fn confirm(&self, action: &Action, _: &Look, asker: Option<&Asker>) -> Result<bool> {
        let asker = asker.expect("a sub-agent asks");
        assert!(!self.open.swap(true, Ordering::SeqCst), "two questions");
        self.asked.lock().unwrap().push(format!(
            "{} {} {}",
            asker.number,
            asker.title,
            action.target()
        ));
        self.meanwhile.wait(1);
        if self.away {
            thread::sleep(asker.until.saturating_duration_since(Instant::now()));
        }
        self.open.store(false, Ordering::SeqCst);
        if self.away {
            Err("approval-timeout".into())
        } else {
            Ok(false)
        }
    }
}

fn writes(title: &str) -> Response {
    let path = format!("{title}.md");
    let content = "text\n".into();
    calls("write", Action::WriteFile { path, content })
}

#[test]
fn one_question_is_open_at_a_time_and_the_others_go_on() {
    let person = Person::default();
    let stop = AtomicBool::new(false);
    let setup = Setup {
        person: Some(person.clone()),
        ..setup(&stop)
    };
    let seen = ask(setup, &|body| match part(body) {
        None if body.history.is_empty() => delegates(&["Guide", "Usage", "Limits"]),
        None => says("Nothing is written."),
        Some("Limits") => {
            // The person answers the first question only after this reply.
            person.meanwhile.set();
            says("There are no limits.")
        }
        Some(title) if body.history.is_empty() => writes(title),
        Some(_) => {
            assert_eq!(result(body), "User denied this action. Do not retry it.");
            says("I may not write.")
        }
    });
    assert_eq!(seen.answer.as_ref().unwrap(), "Nothing is written.");
    let mut asked = person.asked.lock().unwrap().clone();
    asked.sort();
    assert_eq!(asked, ["1 Guide Guide.md", "2 Usage Usage.md"]);
    assert_eq!(seen.states(), ["done"; 3]);
    assert!(seen.rows.rows.iter().all(|row| row.changed.is_empty()));
    assert_eq!(seen.tools.len(), 2);
}

#[test]
fn the_time_ends_a_question_and_the_finished_answers_still_arrive() {
    let person = Person {
        away: true,
        ..Person::default()
    };
    let stop = AtomicBool::new(false);
    let setup = Setup {
        person: Some(person.clone()),
        timeout: Duration::from_secs(4),
        ..setup(&stop)
    };
    let seen = ask(setup, &|body| match part(body) {
        None if body.history.is_empty() => delegates(&["Guide", "Limits"]),
        None => {
            assert_eq!(
                result(body),
                "[1] Guide: stopped, the time of the prompt was over\n\n[2] Limits: done\nThere are no limits."
            );
            says("One part is read.")
        }
        Some("Limits") => {
            person.meanwhile.set();
            says("There are no limits.")
        }
        Some(title) => writes(title),
    });
    assert_eq!(seen.answer.as_ref().unwrap(), "One part is read.");
    assert_eq!(seen.states(), ["stopped", "done"]);
}

#[test]
fn a_cancelled_prompt_stops_all_and_counts_what_they_cost() {
    let stop = AtomicBool::new(false);
    let (asked, cancelled) = (Mark::default(), Mark::default());
    let seen = ask(setup(&stop), &|body| match part(body) {
        None => delegates(&["Start", "Limits", "Usage", "Later"]),
        Some("Later") => panic!("it started after the end"),
        Some("Start") => {
            asked.wait(2);
            stop.store(true, Ordering::SeqCst);
            cancelled.set();
            says("Too late.")
        }
        Some(_) => {
            asked.set();
            cancelled.wait(1);
            says("Too late.")
        }
    });
    assert_eq!(seen.answer.as_ref().unwrap_err(), "cancelled");
    assert_eq!(seen.states(), ["cancelled"; 4]);
    assert_eq!(seen.units, 4 * 30);
}

/// One reply takes most of the budget. The other sub-agent never asks, and the
/// chat still has the call that uses the answer.
#[test]
fn the_budget_ends_for_a_sub_agent_and_not_for_its_chat() {
    let stop = AtomicBool::new(false);
    let setup = Setup {
        budget: 30 + CEILING + 7000,
        ..setup(&stop)
    };
    let asked = Mark::default();
    let seen = ask(setup, &|body| match part(body) {
        None if body.history.is_empty() => delegates(&["One", "Two"]),
        None => {
            let note = "the budget of the chat covers no other call; raise it in /settings";
            assert!(result(body).contains(note), "{}", result(body));
            says("Half of it is read.")
        }
        Some(_) => {
            asked.set();
            billed(4000, Content::Answer("Read.".into()))
        }
    });
    assert_eq!(seen.answer.as_ref().unwrap(), "Half of it is read.");
    assert_eq!(*asked.0.lock().unwrap(), 1);
    let mut states = seen.states();
    states.sort();
    assert_eq!(states, ["done", "stopped"]);
    assert_eq!(seen.units, 30 + 4000 + 30);
}

#[test]
fn an_older_gateway_has_no_sub_agents_and_the_agent_goes_on() {
    let stop = AtomicBool::new(false);
    let setup = Setup {
        tools: Tool::ALL[..8].to_vec(),
        ..setup(&stop)
    };
    let seen = ask(setup, &|body| {
        assert!(!body.tools.contains(&Tool::Delegate));
        assert!(body.instructions.contains("gateway is older than this app"));
        if body
            .prompt
            .contains("older than this app, so it has no delegate")
        {
            says("I read it alone.")
        } else {
            // The gateway cannot say which tool it did not know.
            billed(30, Content::Invalid)
        }
    });
    assert_eq!(seen.answer.unwrap(), "I read it alone.");
    assert_eq!(seen.older, 1);
    assert!(seen.rows.rows.is_empty());
}
