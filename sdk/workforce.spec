systems 2

package workforce;

use agents;
use harness;

/// The caller's name for one start. The same key never starts a second worker.
type Key = String;
type Role = String;
/// A tool by its name. This owner compares the names and defines none.
type ToolName = String;
type FieldName = String;
/// A name that the private binding resolves to a directory. No path of the machine appears here.
type Workspace = String;
type Tick = Int;
type Commit = String;
type PatchText = String;
/// Millionths of a dollar.
type Cost = Int;
type TaskDigest = String;
/// SHA-256 in hex of the UTF-8 bytes of the goal alone, so a caller can compare it without the JSON of a task.
type GoalDigest = String;
/// The name of a route at the gateway, as the record of a run has it.
type RouteName = String;
type ReplyDigest = String;
/// A hazard or a limit in the words of the sandbox that the supervisor uses. This owner compares the names and defines none.
type Hazard = String;
type Bound = String;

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
    /// The tools of this task, each of them one that its role has. The worker gets no other.
    tools: List<ToolName>;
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
    tools: List<ToolName>;
    ceiling: Cost;
    duration: Tick;
    /// False for a role that only reads. Such a worker cannot return a change.
    writes: Bool;
}

/// Why a worker was told to stop. The first cause stays.
enum Cause { caller, deadline, ceiling }

/// What the supervisor says about the sandbox of one worker: the hazards it stops and the limits it sets.
/// It is the word of the supervisor. `Crew` cannot see the process.
struct Confinement {
    stops: List<Hazard>;
    sets: List<Bound>;
}

struct Boots { before: String; now: String; }

/// Why it is certain that nothing of a run can still act. One of the two is given.
/// `restarted`: the start of the process manager found the mark of this run without an end. That start leaves no process of a unit.
/// `boots`: the machine ran under another boot id when the run began. A missing process or an old time is no proof.
struct Proof {
    run: Key;
    restarted: Bool?;
    boots: Boots?;
}

/// What the supervisor saw at the end of the worker. `exited` is a worker that ended by itself without an answer.
/// `stopped` is one that somebody stopped from outside before it answered. `limited` names the limit of the sandbox that ended it.
/// `lost`: nobody saw the end, and it is proven that the worker is gone.
enum Reply { answered(Result), failed(harness::Failure), exited, stopped, limited(Bound), lost(Proof) }

/// `unknown` is a worker whose end nobody saw. It can still run and can have done its work.
/// `abandoned` is such a worker after the caller asked to stop it. `stopped` means that the end was seen.
/// Until its end is seen it can write in its workspace, so no other worker starts there.
/// `lost` is a worker that is proven gone. It can have done its work, and nobody knows its cost. It can be released.
/// `released` is all that is left after the caller let go of the content.
enum End { completed(Result), failed(harness::Failure), stopped, limited(Bound), lost, unknown, abandoned, released(Ending) }

/// How a worker ended, without what it returned.
enum Ending { completed, failed(harness::Failure), stopped, limited(Bound), lost }

struct Worker {
    key: Key;
    task: Task;
    writes: Bool;
    /// Null until the supervisor has reported it.
    model: RouteName?;
    due: Tick;
    used: Cost;
    /// False while the cost is unknown, also after an end without a cost, as after a kill or a deadline.
    /// Then `used` is the last reported cost, and every total that contains it is a lower bound.
    measured: Bool;
    cause: Cause?;
    /// Null until the supervisor has reported its sandbox. Under `recorded` it stays null.
    confined: Confinement?;
    /// Tells a repeated end from another one. The content of the reply is only in `end`.
    reply: ReplyDigest?;
    end: End?;
    /// The true end of a worker that was `lost`, when it was seen after that. It changes nothing.
    late: Ending?;
}

/// What stays of a worker after its release. Its key never starts another one.
struct Past {
    key: Key;
    task: TaskDigest;
    goal: GoalDigest;
    model: RouteName?;
    end: Ending;
    used: Cost;
    measured: Bool;
    ceiling: Cost;
    late: Ending?;
}

struct Status {
    key: Key;
    /// Both stay after the release. `model` is the route that the worker ran with, null until the supervisor has reported it.
    goal: GoalDigest;
    model: RouteName?;
    used: Cost;
    measured: Bool;
    stopping: Bool;
    end: End?;
    /// Only after `lost`: the end that was seen later. `lost` stays the end.
    late: Ending?;
}

/// A part of the record of a run. Each line is the text that the worker wrote, one event as JSON.
/// `next` is the number of lines that the caller has read. It is the next `from`. After `ended` no line follows.
struct Page {
    lines: List<String>;
    next: Int;
    ended: Bool;
}

/// A worker whose end nobody saw, as its supervisor needs it. With `stop` it has to stop, and the first cause stays.
/// With `lost` the supervisor already said that it did not see the end. Such a worker is never started again.
struct Open {
    key: Key;
    task: Task;
    writes: Bool;
    model: RouteName?;
    due: Tick;
    used: Cost;
    stop: Cause?;
    lost: Bool;
    /// What its sandbox has to stop and to set. Both are empty under `recorded`.
    hazards: List<Hazard>;
    bounds: List<Bound>;
    /// Under `supervised` a worker may start only after this is true.
    confined: Bool;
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

/// The record of a run has 1000 lines at most, and a page 100. Without its line feed a line is still being written.
/// A quote inside a value is escaped, so the text of the last test stands in no value.
fn page(text: String, from: Int) -> Page {
    let parts = split(text, "\n");
    let whole = slice(parts, 0, min([len(parts) - 1, 1000]));
    let begin = min([from, len(whole)]);
    let lines = slice(whole, begin, min([begin + 100, len(whole)]));
    let next = begin + len(lines);
    Page {lines: lines, next: next, ended: next == len(whole) && len(whole) > 0 && matches_regex(whole[len(whole) - 1], ".*\"event\":\\{\"run_ended\":.*")}
}

fn unseen(end: End?) -> Bool {
    end == End.unknown || end == End.abandoned
}

fn proves(proof: Proof, key: Key) -> Bool {
    proof.run == key && if proof.boots == null { proof.restarted == true }
        else { proof.restarted == null && proof.boots.before != "" && proof.boots.now != "" && proof.boots.before != proof.boots.now }
}

fn accepted(result: Result, fields: List<Field>, writes: Bool) -> Bool {
    fits(result.fields, fields) && (result.change == null || writes && trim(result.change.patch) != ""
        && matches_regex(result.change.base, "^([0-9a-f]{40}|[0-9a-f]{64})$"))
}

fn valid(task: Task) -> Bool {
    harness::identifier(task.role) && harness::identifier(task.workspace) && trim(task.goal) != "" && task.ceiling > 0 && task.duration > 0
        && len(task.fields) > 0 && all(task.fields, |field| harness::identifier(field.name))
        && len(set(map(task.fields, |field| field.name))) == len(task.fields)
        && all(task.tools, |tool| harness::identifier(tool)) && len(set(task.tools)) == len(task.tools)
}

fn statusOf(worker: Worker) -> Status {
    Status {key: worker.key, goal: goalDigest(worker.task.goal), model: worker.model, used: worker.used, measured: worker.measured, stopping: worker.end == null && worker.cause != null, end: worker.end, late: worker.late}
}

fn pastStatus(past: Past) -> Status {
    Status {key: past.key, goal: past.goal, model: past.model, used: past.used, measured: past.measured, stopping: false, end: End.released(past.end), late: past.late}
}

/// Null for a key that nobody started.
fn lookup(workers: List<Worker>, past: List<Past>, key: Key) -> Status? {
    let known = first(filter(workers, |worker| worker.key == key));
    let gone = first(filter(past, |entry| entry.key == key));
    if known != null { statusOf(known) } else if gone != null { pastStatus(gone) } else { null }
}

/// What a worker counts toward the limit of all runs. Without a known cost its whole ceiling is reserved, so a sum never reads too small.
fn charge(used: Cost, measured: Bool, ceiling: Cost) -> Cost {
    if measured { used } else { max([used, ceiling]) }
}

fn taskDigest(task: Task) -> TaskDigest {
    sha256(to_json(task))
}

fn goalDigest(goal: String) -> GoalDigest {
    replace(sha256(goal), "sha256:", "")
}

fn replyDigest(reply: Reply) -> ReplyDigest {
    match reply {
        Reply.answered(result) => sha256("answered\n" + to_json(result)),
        Reply.failed(reason) => sha256("failed\n" + to_json(reason)),
        Reply.exited => sha256("exited"),
        Reply.stopped => sha256("stopped"),
        Reply.limited(bound) => sha256("limited\n" + bound),
        Reply.lost(proof) => sha256("lost"),
    }
}

/// The kind of an end as the supervisor saw it, without a look at the answer. Null for a proof, which is no end that somebody saw.
fn sawOf(reply: Reply) -> Ending? {
    match reply {
        Reply.answered(result) => Ending.completed,
        Reply.failed(reason) => Ending.failed(reason),
        Reply.exited => Ending.failed(harness::Failure.invalidOutput),
        Reply.stopped => Ending.stopped,
        Reply.limited(bound) => Ending.limited(bound),
        Reply.lost(proof) => null,
    }
}

/// Null while nobody saw the end.
fn endingOf(end: End?) -> Ending? {
    match end {
        End.completed(result) => Ending.completed,
        End.failed(reason) => Ending.failed(reason),
        End.stopped => Ending.stopped,
        End.limited(bound) => Ending.limited(bound),
        End.lost => Ending.lost,
        _ => null,
    }
}

fn openOf(workers: List<Worker>, hazards: List<Hazard>, bounds: List<Bound>) -> List<Open> {
    map(filter(workers, |worker| worker.reply == null), |worker| Open {
        key: worker.key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, used: worker.used, stop: worker.cause, lost: worker.end != null,
        hazards: hazards, bounds: bounds, confined: worker.confined != null,
    })
}

/// Workers that reach their deadline and were not told to stop before.
fn overdue(workers: List<Worker>, at: Tick) -> List<Key> {
    map(filter(workers, |worker| worker.cause == null && at >= worker.due), |worker| worker.key)
}

fn covers(confined: Confinement?, hazards: List<Hazard>, bounds: List<Bound>) -> Bool {
    confined != null && all(hazards, |hazard| contains(confined.stops, hazard)) && all(bounds, |bound| contains(confined.sets, bound))
}

/// The cause of a stop decides before the reply does. A limit of the sandbox and a stop from outside decide before the clock does, as long as no `tick` has recorded the deadline as the cause. A result over the ceiling or after the deadline is no result.
fn judge(task: Task, writes: Bool, due: Tick, cause: Cause?, reply: Reply, used: Cost, at: Tick) -> End {
    if match reply { Reply.lost(proof) => true, _ => false } { End.lost }
    else if cause == Cause.caller { End.stopped }
    else if cause == Cause.ceiling || used > task.ceiling { End.failed(harness::Failure.overBudget) }
    else if cause == Cause.deadline { End.failed(harness::Failure.timeout) }
    else {
        match reply {
            Reply.limited(bound) => End.limited(bound),
            Reply.stopped => End.stopped,
            _ => if at >= due { End.failed(harness::Failure.timeout) } else { ended(task, writes, reply) },
        }
    }
}

fn ended(task: Task, writes: Bool, reply: Reply) -> End {
    match reply {
        Reply.answered(result) => if accepted(result, task.fields, writes) { End.completed(result) } else { End.failed(harness::Failure.invalidOutput) },
        Reply.failed(reason) => End.failed(reason),
        Reply.exited => End.failed(harness::Failure.invalidOutput),
        Reply.stopped => End.stopped,
        Reply.limited(bound) => End.limited(bound),
        Reply.lost(proof) => End.lost,
    }
}

#[operations([start, stop, release, record, running, result])]
#[signatures({
    start: {input: {key: Key, task: Task, at: Tick}, refuses: [invalid-limit, invalid, conflict, unavailable, unknown-role, tool-not-allowed, over-ceiling, over-duration, over-total, unreleased, busy, occupied, stale]},
    stop: {input: {key: Key}, refuses: [unknown-key, ended]},
    release: {input: {key: Key}, refuses: [unknown-key, unfinished]},
    record: {input: {key: Key, from: Int}, refuses: [invalid, unknown-key, released]},
    running: {kind: query, input: {}, returns: List<Key>},
    result: {kind: query, input: {key: Key}, returns: Status, refuses: [unknown-key]},
})]
/// `record` asks for the lines after the first `from`, while the worker runs and after its end. The answer is a `Page`.
/// A caller releases a worker after it has read the end. Then the goal and the result are gone, and the key, the kind of the end and the cost stay.
/// After a restart of an implementation every key, every end and every worker that runs is still there.
contract Workforce {
    guarantee len(set(map(state.workers, |worker| worker.key))) == len(state.workers);
}

#[operations([confined, routed, spent, finished, lost, tick, open])]
#[signatures({
    confined: {input: {key: Key, confinement: Confinement}, refuses: [unknown-key, ended, unavailable, conflict, stopping, open-hazard, unset-limit]},
    routed: {input: {key: Key, model: RouteName}, refuses: [invalid, unknown-key, ended, conflict]},
    spent: {input: {key: Key, used: Cost, at: Tick}, refuses: [unknown-key, ended, stale]},
    finished: {input: {key: Key, reply: Reply, used: Cost?, at: Tick}, refuses: [unknown-key, ended, stale, no-cost, no-proof, unconfined, unset-limit]},
    lost: {input: {key: Key}, refuses: [unknown-key, ended]},
    tick: {input: {at: Tick}, refuses: [stale]},
    open: {kind: query, input: {}, returns: List<Open>},
})]
/// A supervisor compares `open` with its own processes. So a lost message or a restart of the supervisor loses nothing.
contract Supervision {
    guarantee state.clock >= 0;
}

/// Runs bounded workers for a caller that decides what runs and judges what comes back.
/// Under `supervised` a worker runs in a sandbox of the supervisor. `Crew` takes no answer from a worker before the supervisor
/// has said that this sandbox stops each of `hazards` and sets each of `bounds`. With one of the two empty every start is refused.
/// Under `recorded` a binding must not hand in a result that no recorded reply gave. `Crew` cannot see where a result comes from.
system Crew {
    port planner: offers Workforce;
    port supervisor: offers Supervision;

    params {
        mode: harness::Mode = harness::Mode.recorded;
        limits: List<Limit> = [Limit {role: "implementer", tools: [], ceiling: 1000000, duration: 3000, writes: true}];
        /// The longest deadline of any task, whatever its role allows.
        longestTask: Tick = 3000;
        /// The most that all runs together may cost, also those that ended long ago. Null means that nobody has set it. Then no worker starts.
        total: Cost? = null;
        capacity: Int = 1;
        /// The most workers whose goal and result are kept, also those that still run. Null means twice the capacity.
        /// It bounds the memory, because a caller can forget to release.
        held: Int? = null;
        /// What a sandbox has to stop and which limits it has to set, in its own words. Only `supervised` reads them.
        hazards: List<Hazard> = [];
        bounds: List<Bound> = [];
    }

    event Started { key: Key; task: Task; }
    event Halted { keys: List<Key>; }
    event Ended { key: Key; end: End; }
    /// The true end of a worker that already counts as `lost`.
    event Late { key: Key; end: Ending; }
    event Released { key: Key; }
    /// The binding that holds the records answers it with a `Page`.
    event Wanted { key: Key; from: Int; }

    state {
        workers: List<Worker> = [];
        past: List<Past> = [];
        clock: Tick = 0;
    }

    let active: List<Worker> = filter(state.workers, |worker| worker.end == null);

    /// Nobody saw the end of these, so each can still write in its workspace.
    let writing: List<Worker> = filter(state.workers, |worker| worker.reply == null);

    let held: Int = if params.held == null { 2 * params.capacity } else { params.held };
    let supervised: Bool = params.mode == harness::Mode.supervised;
    let gone: List<Key> = map(state.past, |past| past.key);
    let total: Cost = if params.total == null { 0 } else { params.total };
    let charged: Cost = sum(map(state.workers, |worker| charge(worker.used, worker.measured, worker.task.ceiling)))
        + sum(map(state.past, |past| charge(past.used, past.measured, past.ceiling)));

    invariant len(active) <= params.capacity;
    invariant len(state.workers) <= held;
    /// Only the last turn of a run can cost more than was reserved for it.
    invariant sum(map(state.workers, |worker| min([charge(worker.used, worker.measured, worker.task.ceiling), worker.task.ceiling])))
        + sum(map(state.past, |past| min([charge(past.used, past.measured, past.ceiling), past.ceiling]))) <= total;
    invariant len(set(map(state.past, |past| past.key))) == len(state.past) && all(state.past, |past| past.used >= 0 && all(state.workers, |worker| worker.key != past.key));
    invariant len(set(map(writing, |worker| worker.task.workspace))) == len(writing);
    invariant all(state.workers, |worker| worker.confined == null || supervised && covers(worker.confined, params.hazards, params.bounds));
    invariant !supervised || all(state.workers, |worker| match worker.end {
        End.completed(result) => worker.confined != null,
        End.limited(bound) => worker.confined != null && contains(worker.confined.sets, bound),
        _ => true,
    });
    invariant all(state.workers, |worker| valid(worker.task) && worker.used >= 0 && any(params.limits, |limit| limit.role == worker.task.role
        && all(worker.task.tools, |tool| contains(limit.tools, tool)) && worker.task.ceiling <= limit.ceiling && worker.task.duration <= min([limit.duration, params.longestTask])));
    invariant all(state.workers, |worker| (worker.end == null || unseen(worker.end)) == (worker.reply == null));
    invariant all(state.workers, |worker| match worker.end {
        End.completed(result) => accepted(result, worker.task.fields, worker.writes) && worker.measured && worker.used <= worker.task.ceiling && worker.cause == null,
        _ => true,
    });
    /// A proven end has no known cost, and only such an end can have another one beside it.
    invariant all(state.workers, |worker| (worker.end != End.lost || !worker.measured) && (worker.late == null || worker.end == End.lost));
    invariant all(state.past, |past| (past.end != Ending.lost || !past.measured) && (past.late == null || past.end == Ending.lost));
    invariant all(active, |worker| worker.used <= worker.task.ceiling || worker.cause != null);

    /// `unreleased` passes when the caller releases a worker whose end it has read, and `busy` when a worker ends. `occupied` can last, so a caller that cannot wait names another workspace.
    operation start(key: Key, task: Task, at: Tick) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        let past = first(filter(state.past, |past| past.key == key));
        let repeat = known != null && known.task == task || past != null && past.task == taskDigest(task);
        let limit = first(filter(params.limits, |limit| limit.role == task.role));
        require params.capacity > 0 && held >= params.capacity else invalid-limit;
        require keyed(key) && valid(task) else invalid;
        require known == null && past == null || repeat else conflict;
        require repeat || !supervised || len(params.hazards) > 0 && len(params.bounds) > 0 else unavailable;
        require repeat || limit != null else unknown-role;
        require repeat || all(task.tools, |tool| contains(limit.tools, tool)) else tool-not-allowed;
        require repeat || task.ceiling <= limit.ceiling else over-ceiling;
        require repeat || task.duration <= min([limit.duration, params.longestTask]) else over-duration;
        require repeat || charged + task.ceiling <= total else over-total;
        require repeat || len(state.workers) < held else unreleased;
        require repeat || len(active) < params.capacity else busy;
        require repeat || all(writing, |worker| worker.task.workspace != task.workspace) else occupied;
        require repeat || at >= state.clock else stale;
        emit Started {key: key, task: task} when !repeat;
        update {
            workers: if repeat { state.workers } else {
                state.workers + [Worker {key: key, task: task, writes: limit.writes, model: null, due: at + task.duration, used: 0, measured: false, cause: null, confined: null, reply: null, end: null, late: null}]
            },
            clock: if repeat { state.clock } else { at },
        };
    }

    /// The worker counts as running until its end is seen. One whose end is unknown can still run.
    /// It can be stopped too and is then abandoned until its end is seen.
    operation stop(key: Key) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null || contains(gone, key) else unknown-key;
        require known != null else ended;
        require known.end == null || unseen(known.end) else ended;
        let again = known.end == End.abandoned || known.end == null && known.cause != null;
        emit Halted {keys: [key]} when !again;
        update {
            workers: map(state.workers, |worker| if worker.key == key && !again {
                Worker {key: key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: worker.confined, measured: false, used: worker.used, cause: if worker.cause == null { Cause.caller } else { worker.cause }, reply: null,
                    end: if worker.end == null { null } else { End.abandoned }, late: null}
            } else { worker }),
        };
    }

    /// The supervisor names the sandbox before it starts the worker. After a refusal the worker must not start.
    /// The same report twice changes nothing.
    operation confined(key: Key, confinement: Confinement) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null || contains(gone, key) else unknown-key;
        require known != null else ended;
        require known.end == null else ended;
        require supervised else unavailable;
        require known.confined == null || known.confined == confinement else conflict;
        require known.cause == null else stopping;
        require all(params.hazards, |hazard| contains(confinement.stops, hazard)) else open-hazard;
        require all(params.bounds, |bound| contains(confinement.sets, bound)) else unset-limit;
        update {
            workers: map(state.workers, |worker| if worker.key == key {
                Worker {key: key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: confinement, used: worker.used, measured: worker.measured, cause: null, reply: null, end: null, late: null}
            } else { worker }),
        };
    }

    /// The route that the worker runs with. It is reported before the end, also for a worker whose end is unknown.
    operation routed(key: Key, model: RouteName) {
        require harness::identifier(model) else invalid;
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null || contains(gone, key) else unknown-key;
        require known != null else ended;
        require known.reply == null else ended;
        require known.model == null || known.model == model else conflict;
        update {
            workers: map(state.workers, |worker| if worker.key == key {
                Worker {key: key, task: worker.task, writes: worker.writes, model: model, due: worker.due, confined: worker.confined, used: worker.used, measured: worker.measured, cause: worker.cause, reply: null, end: worker.end, late: null}
            } else { worker }),
        };
    }

    operation spent(key: Key, used: Cost, at: Tick) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null || contains(gone, key) else unknown-key;
        require known != null else ended;
        require known.end == null else ended;
        require used >= known.used && at >= state.clock else stale;
        let over = known.cause == null && used > known.task.ceiling;
        emit Halted {keys: [key]} when over;
        update {
            workers: map(state.workers, |worker| if worker.key == key {
                Worker {key: key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: worker.confined, measured: false, used: used, cause: if over { Cause.ceiling } else { worker.cause }, reply: null, end: null, late: null}
            } else { worker }),
            clock: at,
        };
    }

    /// The end of a worker, also of one whose end was unknown. The same end twice changes nothing.
    /// After `lost` the first true end is noted beside it, also after the release. It changes neither the end nor the cost.
    operation finished(key: Key, reply: Reply, used: Cost?, at: Tick) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        let past = first(filter(state.past, |past| past.key == key));
        require known != null || past != null else unknown-key;
        let late = if known != null && known.end == End.lost || past != null && past.end == Ending.lost { sawOf(reply) } else { null };
        let before = if known == null { past.late } else { known.late };
        require known != null || late != null else ended;
        require late == null || before == null || before == late else ended;
        let total = if used == null { known.used } else { used };
        let proven = match reply { Reply.lost(proof) => true, _ => false };
        let measured = used != null && !proven;
        let answered = match reply { Reply.answered(result) => true, _ => false };
        let repeat = known.reply == replyDigest(reply) && known.used == total && known.measured == measured;
        require late != null || repeat || known.reply == null else ended;
        require late != null || repeat || total >= known.used && at >= state.clock else stale;
        require match reply { Reply.lost(proof) => proves(proof, key), _ => true } else no-proof;
        require late != null || !answered || used != null else no-cost;
        require late != null || !answered || !supervised || known.confined != null else unconfined;
        require late != null || match reply { Reply.limited(bound) => known.confined != null && contains(known.confined.sets, bound), _ => true } else unset-limit;
        let end = if late == null { judge(known.task, known.writes, known.due, known.cause, reply, total, at) } else { null };
        emit Ended {key: key, end: end} when late == null && !repeat;
        emit Late {key: key, end: late} when late != null && before == null;
        update {
            workers: map(state.workers, |worker| if worker.key == key && late != null {
                Worker {key: key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: worker.confined, used: worker.used, measured: false, cause: worker.cause, reply: worker.reply, end: End.lost, late: late}
            } else if worker.key == key && !repeat {
                Worker {key: key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: worker.confined, used: total, measured: measured, cause: worker.cause, reply: replyDigest(reply), end: end, late: null}
            } else { worker }),
            past: map(state.past, |past| if past.key == key && late != null {
                Past {key: key, task: past.task, goal: past.goal, model: past.model, end: past.end, used: past.used, measured: past.measured, ceiling: past.ceiling, late: late}
            } else { past }),
            clock: if late != null || repeat { state.clock } else { at },
        };
    }

    /// Nobody saw the end. After a stop by the caller the worker is `abandoned` at once.
    operation lost(key: Key) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null || contains(gone, key) else unknown-key;
        require known != null else ended;
        require known.end == null else ended;
        let end = if known.cause == Cause.caller { End.abandoned } else { End.unknown };
        emit Ended {key: key, end: end};
        update {
            workers: map(state.workers, |worker| if worker.key == key {
                Worker {key: key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: worker.confined, measured: false, used: worker.used, cause: worker.cause, reply: null, end: end, late: null}
            } else { worker }),
        };
    }

    /// The caller has read the end. A worker whose end nobody saw cannot be released. A second release changes nothing.
    operation release(key: Key) {
        let known = first(filter(state.workers, |worker| worker.key == key));
        require known != null || contains(gone, key) else unknown-key;
        let ending = if known == null { null } else { endingOf(known.end) };
        require known == null || ending != null else unfinished;
        emit Released {key: key} when known != null;
        update {
            workers: filter(state.workers, |worker| worker.key != key),
            past: if known == null { state.past } else { state.past + [Past {key: key, task: taskDigest(known.task), goal: goalDigest(known.task.goal), model: known.model, end: ending, used: known.used, measured: known.measured, ceiling: known.task.ceiling, late: known.late}] },
        };
    }

    /// The record stays with the supervisor. It can be long, so `Crew` keeps none of it.
    operation record(key: Key, from: Int) {
        require from >= 0 else invalid;
        require any(state.workers, |worker| worker.key == key) || contains(gone, key) else unknown-key;
        require !contains(gone, key) else released;
        emit Wanted {key: key, from: from};
        update {};
    }

    operation tick(at: Tick) {
        require at >= state.clock else stale;
        let late = overdue(active, at);
        emit Halted {keys: late} when len(late) > 0;
        update {
            workers: map(state.workers, |worker| if contains(late, worker.key) {
                Worker {key: worker.key, task: worker.task, writes: worker.writes, model: worker.model, due: worker.due, confined: worker.confined, measured: false, used: worker.used, cause: Cause.deadline, reply: null, end: null, late: null}
            } else { worker }),
            clock: at,
        };
    }

    query running() -> List<Key> {
        map(active, |worker| worker.key)
    }

    query open() -> List<Open> {
        openOf(state.workers, if supervised { params.hazards } else { [] }, if supervised { params.bounds } else { [] })
    }

    query result(key: Key) -> Status {
        let status = lookup(state.workers, state.past, key);
        require status != null else unknown-key;
        status
    }
}
