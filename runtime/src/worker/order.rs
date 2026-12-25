//! One run in a place. The units hand over the names of the run and of its
//! workspace. The order is a file of the workforce, and the answer goes into
//! `left.json`, which the workforce reads.
use super::{
    Spent, TURNS,
    activity::{self, Activity},
    ended, perform, quote, read, roles, save,
};
use agents_runtime::native::{
    Result, default_socket, limits, private_dir,
    sandbox::Workspace,
    work::{self, Field, Fields, Given, Role, Task},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    path::{Path, PathBuf},
};

/// The tools that change a file, of those that Work lets a role have.
const WRITERS: [&str; 2] = ["edit_file", "write_file"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    key: String,
    task: Wanted,
}

/// The cost is in millionths of a dollar, the duration in seconds.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wanted {
    role: String,
    goal: String,
    workspace: String,
    tools: Vec<String>,
    fields: Vec<Field>,
    ceiling: i64,
    duration: i64,
}

/// What the workforce reads. `used` is null while nobody knows the cost.
#[derive(Serialize)]
struct Left<'a> {
    model: Option<&'a str>,
    used: Option<i64>,
    reply: Option<Value>,
    reason: Option<&'a str>,
}

impl<'a> Left<'a> {
    fn running(role: &'a Role, used: Option<i64>) -> Self {
        Self {
            model: Some(&role.model),
            used,
            reply: None,
            reason: None,
        }
    }
}

struct Job {
    task: Task,
    role: Role,
    socket: PathBuf,
    budget: i64,
}

impl Wanted {
    /// The role with the tools of this order and no other. A tool that the
    /// role does not have refuses the order.
    fn narrow(&self, role: &mut Role) -> Result<()> {
        if self.tools.iter().any(|tool| !role.tools.contains(tool)) {
            return Err("unknown-tool".into());
        }
        role.tools
            .retain(|tool| tool == "finish" || self.tools.contains(tool));
        role.writes &= role.tools.iter().any(|t| WRITERS.contains(&t.as_str()));
        Ok(())
    }

    /// The name of a run can have letters that the rules of a task refuse, so
    /// the task gets a key made from it. Its ceiling is in whole cents,
    /// rounded up. The budget of the run is the ceiling of the order.
    fn task(self, key: &str, directory: PathBuf) -> Result<Task> {
        Ok(Task {
            key: format!("{:x}", Sha256::digest(key)),
            role: self.role,
            goal: self.goal,
            directory,
            returns: self.fields,
            ceiling: work::cents(self.ceiling)?,
            deadline: self.duration,
        })
    }
}

/// A name of the permit, as the workforce checks it. It is one part of a path.
fn named(value: &str) -> bool {
    value.len() <= 64
        && value.starts_with(|c: char| c.is_ascii_alphanumeric())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn permitted(variable: &str) -> Result<String> {
    env::var(variable)
        .ok()
        .filter(|value| named(value))
        .ok_or("no-permit".into())
}

fn folder(variable: &str) -> Result<PathBuf> {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("no-places".into())
}

fn prepare(places: &Path, key: &str, tree: &str) -> Result<Job> {
    let Order { key: own, task } = read(&places.join("may").join(format!("order-{key}")))?;
    if own != key || task.workspace != tree {
        return Err("wrong-task".into());
    }
    let mut role = roles()
        .map_err(|_| "no-roles")?
        .remove(&task.role)
        .ok_or("unknown-role")?;
    task.narrow(&mut role)?;
    let budget = task.ceiling;
    let workspace = Workspace::open(&folder("WORKER_TREES")?.join(tree), role.writes)?;
    let task = task.task(key, workspace.root().to_owned())?;
    task.admit(&role)?;
    let socket = default_socket()?;
    if places.starts_with(&task.directory) || socket.starts_with(&task.directory) {
        return Err("private-path-inside-workspace".into());
    }
    if quote(&socket, &role.model)?.ceiling > budget {
        return Err("over-ceiling".into());
    }
    Ok(Job {
        task,
        role,
        socket,
        budget,
    })
}

fn answer(fields: Fields) -> Value {
    let fields: Vec<_> = fields
        .into_iter()
        .map(|(name, value)| {
            let value = match value {
                Given::Text(text) => json!({"text": text}),
                Given::Number(number) => json!({"number": number}),
                Given::Flag(flag) => json!({"flag": flag}),
            };
            json!({"name": name, "value": value})
        })
        .collect();
    json!({"answered": {"fields": fields, "change": null}})
}

/// The end of an order that cannot run. Its record has the reason as its last
/// line, and no model was asked.
fn refuse(directory: &Path, reason: &str) -> Result<()> {
    activity::finish(&directory.join("activity.jsonl"), reason)?;
    let refused = Left {
        model: None,
        used: Some(0),
        reply: Some(json!({"failed": "unavailable"})),
        reason: Some(reason),
    };
    save(&directory.join("left.json"), &refused, false)
}

/// What has to be there before the walls. The worker behind them cannot see the
/// limits of its unit, and the walls need the workspace and its `.git`.
fn ready() -> Result<()> {
    if limits::held() != Ok(true) {
        return Err("limits-not-held".into());
    }
    let tree = folder("WORKER_TREES")?.join(permitted("TREE")?);
    Workspace::open(&tree, true).map(|_| ())
}

/// The step of the unit before the walls.
pub fn held() -> Result<()> {
    let places = private_dir(&folder("WORKER_PLACES")?, false)?;
    let directory = places.join("workers").join(permitted("KEY")?);
    let directory = private_dir(&directory, false).map_err(|_| "state-create")?;
    ready().or_else(|reason| {
        refuse(&directory, &reason)?;
        Err(reason)
    })
}

/// The unit makes the folder of the run, which is all that the run sees of the other runs. What
/// the worker leaves there marks that the key was used, so it comes before the model is asked.
/// An order that cannot run costs nothing.
pub fn run() -> Result<()> {
    let (key, tree) = (permitted("KEY")?, permitted("TREE")?);
    let places = private_dir(&folder("WORKER_PLACES")?, false)?;
    let directory = places.join("workers").join(&key);
    let directory = private_dir(&directory, true).map_err(|_| "state-create")?;
    let left = directory.join("left.json");
    if left.exists() {
        return Err("already-started".into());
    }
    let Job {
        task,
        role,
        socket,
        budget,
    } = match prepare(&places, &key, &tree) {
        Ok(job) => job,
        Err(reason) => {
            refuse(&directory, &reason)?;
            return Err(reason);
        }
    };
    save(&left, &Left::running(&role, Some(0)), false)?;
    let record = directory.join("activity.jsonl");
    let mut activity = Activity::create(&record, &role.model, TURNS, &task)?;
    let (mut turns, mut used) = (0, Some(0));
    let result = perform(
        &task,
        &role,
        socket,
        budget,
        &mut activity,
        |spent: Spent| {
            (turns, used) = (spent.turns, spent.units);
            save(&left, &Left::running(&role, used), true)
        },
    )
    .map_err(|reason| match ended(reason) {
        // The price of one call was checked before, so only the limit can end a run after it.
        reason if reason == "no-route" && turns > 0 => "over-budget".into(),
        reason => reason,
    });
    let noted = activity.leave();
    let reason = result.as_ref().err().cloned();
    // Who reads the answer finds the end of the record too.
    let closed = activity::finish(&record, reason.as_deref().unwrap_or("completed"));
    let end = Left {
        reply: result.ok().map(answer),
        reason: reason.as_deref(),
        ..Left::running(&role, used)
    };
    save(&left, &end, true)?;
    noted.and(closed)?;
    reason.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(task: Value) -> serde_json::Result<Order> {
        let mut whole = json!({"role":"agent","goal":"Read it.","workspace":"copy-1","tools":["read_file"],
            "fields":[{"name":"summary","kind":"text","required":true}],"ceiling":1_000_001,"duration":60});
        whole
            .as_object_mut()
            .unwrap()
            .extend(task.as_object().unwrap().clone());
        serde_json::from_value(json!({"key":"Run_1","task":whole}))
    }

    fn agent() -> Role {
        serde_json::from_value(json!({"model":"code","tools":["read_file","search","edit_file","write_file","finish"],
            "writes":true,"ceiling":2000,"deadline":3600,"memory":"8G","cpu":"400%","processes":2048}))
        .unwrap()
    }

    #[test]
    fn a_run_gets_the_tools_of_its_order() {
        let mut role = agent();
        order(json!({})).unwrap().task.narrow(&mut role).unwrap();
        assert_eq!(role.tools, ["read_file", "finish"]);
        assert!(!role.writes);
        let mut role = agent();
        let wanted = order(json!({"tools":["edit_file"]})).unwrap().task;
        wanted.narrow(&mut role).unwrap();
        assert_eq!(role.tools, ["edit_file", "finish"]);
        assert!(role.writes);
    }

    #[test]
    fn a_tool_that_the_role_does_not_have_refuses_the_order() {
        let wanted = order(json!({"tools":["read_file","shell"]})).unwrap().task;
        assert_eq!(wanted.narrow(&mut agent()).unwrap_err(), "unknown-tool");
    }

    #[test]
    fn a_task_takes_the_goal_and_rounds_the_ceiling_up() {
        let wanted = order(json!({})).unwrap().task;
        let task = wanted.task("Run_1", "/tmp".into()).unwrap();
        assert_eq!((task.ceiling, task.deadline), (101, 60));
        assert_eq!(task.goal, "Read it.");
        assert_eq!(task.key.len(), 64);
        task.admit(&agent()).unwrap();
    }

    #[test]
    fn an_order_with_another_kind_or_member_is_not_read() {
        let texts = json!({"fields":[{"name":"files","kind":"texts","required":true}]});
        assert!(order(texts).is_err());
        assert!(order(json!({"path":"/etc"})).is_err());
    }

    /// The text that the scenario `lockedFolder` of the workforce writes.
    #[test]
    fn an_order_of_the_workforce_is_read() {
        let text = r#"{"key":"k1","task":{"ceiling":500,"duration":99,"fields":[{"kind":"text","name":"summary","required":true}],"goal":"Fix the retry rule.","role":"implementer","tools":[],"workspace":"copy-1"}}"#;
        let order: Order = serde_json::from_str(text).unwrap();
        assert_eq!((order.key.as_str(), order.task.ceiling), ("k1", 500));
        assert_eq!(order.task.goal, "Fix the retry rule.");
    }

    #[test]
    fn a_name_is_one_part_of_a_path() {
        assert!(named("Run_1-a") && named(&"a".repeat(64)));
        for name in ["", ".", "..", "a/b", "-a", "a.b", "a\n", &"a".repeat(65)] {
            assert!(!named(name), "{name}");
        }
    }

    #[test]
    fn an_answer_has_the_form_that_the_workforce_reads() {
        let fields = Fields::from([
            ("count".into(), Given::Number(2)),
            ("done".into(), Given::Flag(true)),
            ("summary".into(), Given::Text("ok".into())),
        ]);
        assert_eq!(
            answer(fields),
            json!({"answered":{"fields":[{"name":"count","value":{"number":2}},{"name":"done","value":{"flag":true}},
                {"name":"summary","value":{"text":"ok"}}],"change":null}})
        );
    }
}
