systems 2

package workforce;

use agents;
use harness;

/// The caller's name for one start. The same key never starts a second worker.
type Key = String;
type Role = String;
type FieldName = String;
/// A name that the private binding resolves to a directory. No path of the machine appears here.
type Workspace = String;
type Tick = Int;
type Commit = String;
type PatchText = String;
/// Millionths of a dollar.
type Cost = Int;

enum FieldType { text, number, flag, texts }
enum Answer { text(String), number(Int), flag(Bool), texts(List<String>) }

struct Field {
    name: FieldName;
    kind: FieldType;
    required: Bool;
}

struct Entry {
    name: FieldName;
    value: Answer;
}

/// What a worker changed, as the text of a patch against a commit. The worker's own tree stays with its supervisor.
struct Change {
    base: Commit;
    patch: PatchText;
}

struct Result {
    fields: List<Entry>;
    change: Change?;
}

/// One bounded call: one goal, one answer. It carries no item, lane, claim, program or credential.
struct Task {
    role: Role;
    goal: agents::Prompt;
    workspace: Workspace;
    fields: List<Field>;
    /// No new turn starts after it is reached. The turn that crosses it is paid in full, so the cost can be higher.
    /// The ceiling is held by the relay.
    ceiling: Cost;
    /// The ticks it may run, counted from its start. So a repeated start is the same task.
    duration: Tick;
}

/// The most that one task of a role may ask for.
struct Limit {
    role: Role;
    ceiling: Cost;
    duration: Tick;
    /// False for a role that only reads. Such a worker cannot return a change.
    writes: Bool;
}

/// Why a worker was told to stop. The first cause stays.
enum Cause { caller, deadline, ceiling }

/// What the supervisor saw at the end of the worker.
enum Reply { answered(Result), failed(harness::Failure), exited }

/// `unknown` is a worker whose end nobody saw. It can still run and can have done its work.
/// `abandoned` is such a worker after the caller asked to stop it. `stopped` means that the end was seen.
/// Until its end is seen it can write in its workspace, so no other worker starts there.
enum End { completed(Result), failed(harness::Failure), stopped, unknown, abandoned }

struct Worker {
    key: Key;
    task: Task;
    writes: Bool;
    due: Tick;
    used: Cost;
    /// False while the cost is unknown, also after an end without a cost, as after a kill or a deadline.
    /// Then `used` is the last reported cost, and every total that contains it is a lower bound.
    measured: Bool;
    cause: Cause?;
    reply: Reply?;
    end: End?;
}

struct Status {
    key: Key;
    used: Cost;
    measured: Bool;
    stopping: Bool;
    end: End?;
}

/// A worker whose end nobody saw, as its supervisor needs it. With `stop` it has to stop, and the first cause stays.
/// With `lost` the supervisor already said that it did not see the end. Such a worker is never started again.
struct Open {
    key: Key;
    task: Task;
    writes: Bool;
    due: Tick;
    used: Cost;
    stop: Cause?;
    lost: Bool;
}

fn kindOf(value: Answer) -> FieldType {
    match value {
        Answer.text(content) => FieldType.text,
        Answer.number(content) => FieldType.number,
        Answer.flag(content) => FieldType.flag,
        Answer.texts(content) => FieldType.texts,
    }
}

fn keyed(value: Key) -> Bool {
    matches_regex(value, "^[a-zA-Z0-9][a-zA-Z0-9._-]{0,79}$")
}

/// The answer has each required field once, each in its type, and no field that nobody asked for. The order is free.
fn fits(entries: List<Entry>, fields: List<Field>) -> Bool {
    let names = map(entries, |entry| entry.name);
    len(set(names)) == len(names) && all(fields, |field| !field.required || contains(names, field.name))
        && all(entries, |entry| any(fields, |field| field.name == entry.name && field.kind == kindOf(entry.value)))
}

fn unseen(end: End?) -> Bool {
    end == End.unknown || end == End.abandoned
}

fn accepted(result: Result, fields: List<Field>, writes: Bool) -> Bool {
    fits(result.fields, fields) && (result.change == null || writes && trim(result.change.patch) != ""
        && matches_regex(result.change.base, "^([0-9a-f]{40}|[0-9a-f]{64})$"))
}

fn valid(task: Task) -> Bool {
    harness::identifier(task.role) && harness::identifier(task.workspace) && trim(task.goal) != "" && task.ceiling > 0 && task.duration > 0
        && len(task.fields) > 0 && all(task.fields, |field| harness::identifier(field.name))
        && len(set(map(task.fields, |field| field.name))) == len(task.fields)
}

fn statusOf(worker: Worker) -> Status {
    Status {key: worker.key, used: worker.used, measured: worker.measured, stopping: worker.end == null && worker.cause != null, end: worker.end}
}

fn openOf(workers: List<Worker>) -> List<Open> {
    map(filter(workers, |worker| worker.reply == null), |worker| Open {
        key: worker.key, task: worker.task, writes: worker.writes, due: worker.due, used: worker.used, stop: worker.cause, lost: worker.end != null,
    })
}

/// Workers that reach their deadline and were not told to stop before.
fn overdue(workers: List<Worker>, at: Tick) -> List<Key> {
    map(filter(workers, |worker| worker.cause == null && at >= worker.due), |worker| worker.key)
}

/// The cause of a stop decides before the reply does. A result over the ceiling or after the deadline is no result.
fn judge(task: Task, writes: Bool, due: Tick, cause: Cause?, reply: Reply, used: Cost, at: Tick) -> End {
    if cause == Cause.caller { End.stopped }
    else if cause == Cause.ceiling || used > task.ceiling { End.failed(harness::Failure.overBudget) }
    else if cause == Cause.deadline || at >= due { End.failed(harness::Failure.timeout) }
    else {
        match reply {
            Reply.answered(result) => if accepted(result, task.fields, writes) { End.completed(result) } else { End.failed(harness::Failure.invalidOutput) },
            Reply.failed(reason) => End.failed(reason),
            Reply.exited => End.failed(harness::Failure.invalidOutput),
        }
    }
}

#[operations([start, stop, running, result])]
#[signatures({
    start: {input: {key: Key, task: Task, at: Tick}, refuses: [invalid, conflict, unavailable, unknown-role, over-ceiling, over-duration, busy, occupied, stale]},
    stop: {input: {key: Key}, refuses: [unknown-key, ended]},
    running: {kind: query, input: {}, returns: List<Key>},
    result: {kind: query, input: {key: Key}, returns: Status, refuses: [unknown-key]},
})]
/// After a restart of an implementation every key, every end and every worker that runs is still there.
contract Workforce {
    guarantee len(set(map(state.workers, |worker| worker.key))) == len(state.workers);
}

#[operations([spent, finished, lost, tick, open])]
#[signatures({
    spent: {input: {key: Key, used: Cost, at: Tick}, refuses: [unknown-key, ended, stale]},
    finished: {input: {key: Key, reply: Reply, used: Cost?, at: Tick}, refuses: [unknown-key, ended, stale, no-cost]},
    lost: {input: {key: Key}, refuses: [unknown-key, ended]},
    tick: {input: {at: Tick}, refuses: [stale]},
    open: {kind: query, input: {}, returns: List<Open>},
})]
/// A supervisor compares `open` with its own processes. So a lost message or a restart of the supervisor loses nothing.
contract Supervision {
    guarantee state.clock >= 0;
}

/// Runs bounded workers for a caller that decides what runs and judges what comes back.
/// Only recorded replies are admitted. A supervised start is refused until a provider enforces confinement.
/// Under `recorded` a binding must not hand in a result that no recorded reply gave. `Crew` cannot see where a result comes from.
system Crew {
    port planner: offers Workforce;
    port supervisor: offers Supervision;

    params {
        mode: harness::Mode = harness::Mode.recorded;
        limits: List<Limit> = [Limit {role: "implementer", ceiling: 1000000, duration: 3600, writes: true}];
        capacity: Int = 1;
    }

    event Started { key: Key; task: Task; }
    event Halted { keys: List<Key>; }
    event Ended { key: Key; end: End; }

    state {
        workers: List<Worker> = [];
        clock: Tick = 0;
    }

    let active: List<Worker> = filter(state.workers, |worker| worker.end == null);

    /// Nobody saw the end of these, so each can still write in its workspace.
    let writing: List<Worker> = filter(state.workers, |worker| worker.reply == null);

    invariant len(active) <= params.capacity;
    invariant len(set(map(writing, |worker| worker.task.workspace))) == len(writing);
    invariant params.mode == harness::Mode.recorded || len(state.workers) == 0;
    invariant all(state.workers, |worker| valid(worker.task) && worker.used >= 0 && any(params.limits, |limit| limit.role == worker.task.role
        && worker.task.ceiling <= limit.ceiling && worker.task.duration <= limit.duration));
    invariant all(state.workers, |worker| (worker.end == null || unseen(worker.end)) == (worker.reply == null));
    invariant all(state.workers, |worker| match worker.end {
        End.completed(result) => accepted(result, worker.task.fields, worker.writes) && worker.measured && worker.used <= worker.task.ceiling && worker.cause == null,
        _ => true,
    });
    invariant all(active, |worker| worker.used <= worker.task.ceiling || worker.cause != null);

    /// `busy` passes when a worker ends. `occupied` can last, so a caller that cannot wait names another workspace.
    operation start(key: Key, task: Task, at: Tick) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        let repeat = known != null && known.task == task;
        let limit = first(filter(params.limits, |limit| limit.role == task.role));
        require keyed(key) && valid(task) else invalid;
        require known == null || repeat else conflict;
        require repeat || params.mode == harness::Mode.recorded else unavailable;
        require repeat || limit != null else unknown-role;
        require repeat || task.ceiling <= limit.ceiling else over-ceiling;
        require repeat || task.duration <= limit.duration else over-duration;
        require repeat || len(active) < params.capacity else busy;
        require repeat || all(writing, |worker| worker.task.workspace != task.workspace) else occupied;
        require repeat || at >= state.clock else stale;
        emit Started {key: key, task: task} when !repeat;
        update {
            workers: if repeat { state.workers } else {
                state.workers + [Worker {key: key, task: task, writes: limit.writes, due: at + task.duration, used: 0, measured: false, cause: null, reply: null, end: null}]
            },
            clock: if repeat { state.clock } else { at },
        };
    }

    /// The worker counts as running until its end is seen. One whose end is unknown can still run.
    /// It can be stopped too and is then abandoned until its end is seen.
    operation stop(key: Key) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null else unknown-key;
        require known.end == null || unseen(known.end) else ended;
        let again = known.end == End.abandoned || known.end == null && known.cause != null;
        emit Halted {keys: [key]} when !again;
        update {
            workers: map(state.workers, |worker| if worker.key == key && !again {
                Worker {key: key, task: worker.task, writes: worker.writes, due: worker.due, measured: false, used: worker.used, cause: if worker.cause == null { Cause.caller } else { worker.cause }, reply: null,
                    end: if worker.end == null { null } else { End.abandoned }}
            } else { worker }),
        };
    }

    operation spent(key: Key, used: Cost, at: Tick) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null else unknown-key;
        require known.end == null else ended;
        require used >= known.used && at >= state.clock else stale;
        let over = known.cause == null && used > known.task.ceiling;
        emit Halted {keys: [key]} when over;
        update {
            workers: map(state.workers, |worker| if worker.key == key {
                Worker {key: key, task: worker.task, writes: worker.writes, due: worker.due, measured: false, used: used, cause: if over { Cause.ceiling } else { worker.cause }, reply: null, end: null}
            } else { worker }),
            clock: at,
        };
    }

    /// The end of a worker, also of one whose end was unknown. The same end twice changes nothing.
    operation finished(key: Key, reply: Reply, used: Cost?, at: Tick) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null else unknown-key;
        let total = if used == null { known.used } else { used };
        let answered = match reply { Reply.answered(result) => true, _ => false };
        let repeat = known.reply == reply && known.used == total && known.measured == (used != null);
        require repeat || known.reply == null else ended;
        require repeat || total >= known.used && at >= state.clock else stale;
        require !answered || used != null else no-cost;
        let end = judge(known.task, known.writes, known.due, known.cause, reply, total, at);
        emit Ended {key: key, end: end} when !repeat;
        update {
            workers: map(state.workers, |worker| if worker.key == key && !repeat {
                Worker {key: key, task: worker.task, writes: worker.writes, due: worker.due, used: total, measured: used != null, cause: worker.cause, reply: reply, end: end}
            } else { worker }),
            clock: if repeat { state.clock } else { at },
        };
    }

    /// Nobody saw the end. After a stop by the caller the worker is `abandoned` at once.
    operation lost(key: Key) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null else unknown-key;
        require known.end == null else ended;
        let end = if known.cause == Cause.caller { End.abandoned } else { End.unknown };
        emit Ended {key: key, end: end};
        update {
            workers: map(state.workers, |worker| if worker.key == key {
                Worker {key: key, task: worker.task, writes: worker.writes, due: worker.due, measured: false, used: worker.used, cause: worker.cause, reply: null, end: end}
            } else { worker }),
        };
    }

    operation tick(at: Tick) {
        require at >= state.clock else stale;
        let late = overdue(active, at);
        emit Halted {keys: late} when len(late) > 0;
        update {
            workers: map(state.workers, |worker| if contains(late, worker.key) {
                Worker {key: worker.key, task: worker.task, writes: worker.writes, due: worker.due, measured: false, used: worker.used, cause: Cause.deadline, reply: null, end: null}
            } else { worker }),
            clock: at,
        };
    }

    query running() -> List<Key> {
        map(active, |worker| worker.key)
    }

    query open() -> List<Open> {
        openOf(state.workers)
    }

    query result(key: Key) -> Status {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null else unknown-key;
        statusOf(known)
    }
}
