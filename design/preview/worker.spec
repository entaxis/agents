systems 2

/// Proposed types for the catalog: the order for a worker, one form for the service, its callers and its supervisor.
/// They replace `sdk/workforce.spec` up to its contracts, and the copies in other repositories. Nothing here runs a worker.
package worker;

/// The caller's name for one start. It is also the name of a directory and of a unit, and the id in the frame of the orders.
/// So it is what all three take without a change of a letter: no capital, no dot, no underscore.
type Key = String;
/// A free name. The settings of a service say which roles it has. No role is built in.
type Role = String;
/// A tool, a workspace, a route at the gateway, a hazard and a limit of a sandbox are names too. Whoever owns the thing defines the name.
type Name = String;
/// Seconds.
type Seconds = Int;
/// Whole millionths of a dollar. A cost that was measured in fractions is rounded up. How a cost is shown is left to whoever shows it.
type Cost = Int;
/// SHA-256 in hex.
type HexDigest = String;

enum FieldType { text, number, flag, texts }
enum Answer { text(String), number(Int), flag(Bool), texts(List<String>) }

struct Field { name: Name; kind: FieldType; required: Bool; }
struct Entry { name: Name; value: Answer; }

/// What a worker changed, as the text of a patch against a full commit id.
struct Change { base: String; patch: String; }
struct Result { fields: List<Entry>; change: Change?; }

/// The content of an order. The same key with another content is a conflict.
struct Task {
    role: Role;
    goal: String;
    workspace: Name;
    tools: List<Name>;
    fields: List<Field>;
    ceiling: Cost;
    duration: Seconds;
}

/// The most that a task of a role may ask for.
struct Limit { role: Role; tools: List<Name>; ceiling: Cost; duration: Seconds; writes: Bool; }

enum Cause { caller, deadline, ceiling }

/// What a sandbox stops and which limits it sets, in its own words.
struct Confinement { stops: List<Name>; sets: List<Name>; }

/// `outputLimit`: the answer was cut off because it used all the output tokens of the route.
enum Failure { invalidOutput, outputLimit, timeout, rateLimited, unavailable, toolDenied, overBudget }

/// Why it is certain that nothing of a run can still act. One of the two is given.
struct Boots { before: String; now: String; }
struct Proof { run: Key; restarted: Bool?; boots: Boots?; }

/// What a supervisor saw at the end.
enum Reply { answered(Result), failed(Failure), exited, stopped, limited(Name), lost(Proof) }

/// What a caller reads. `unknown`: nobody saw the end, and the worker can still act. `lost`: nobody saw it, and it is proven gone.
enum End { completed(Result), failed(Failure), stopped, limited(Name), lost, unknown, abandoned, released(Ending) }
enum Ending { completed, failed(Failure), stopped, limited(Name), lost }

/// Whether a run used up a try of its caller, or whether the caller decides that.
enum Attempt { used, caller }

struct Status {
    key: Key;
    goal: HexDigest;
    model: Name?;
    used: Cost;
    measured: Bool;
    stopping: Bool;
    end: End?;
    late: Ending?;
}

/// A part of the record of a run. A line is one event as JSON.
struct Page { lines: List<String>; next: Int; ended: Bool; }

/// A worker whose end nobody saw, as its supervisor needs it. `unseen`: the supervisor has already said so.
struct Open {
    key: Key;
    task: Task;
    writes: Bool;
    model: Name?;
    due: Seconds;
    used: Cost;
    stop: Cause?;
    unseen: Bool;
    hazards: List<Name>;
    bounds: List<Name>;
    confined: Bool;
}

/// The six orders of a caller. `look` is the `result` of today.
#[operations([start, look, stop, running, release, record])]
#[signatures({
    start: {input: {key: Key, task: Task}, refuses: [invalid, conflict, unavailable, unknown-role, tool-not-allowed, over-ceiling, over-duration, over-total, unreleased, busy, occupied]},
    look: {kind: query, input: {key: Key}, returns: Status, refuses: [unknown-key]},
    stop: {input: {key: Key}, refuses: [unknown-key, ended]},
    running: {kind: query, input: {}, returns: List<Key>},
    release: {input: {key: Key}, refuses: [unknown-key, unfinished]},
    record: {kind: query, input: {key: Key, from: Int}, returns: Page, refuses: [invalid, unknown-key, released, unavailable]},
})]
contract Workforce {}

/// The other side of the same service. `unseen` is the `lost` of today, so that `lost` has one meaning: proven gone.
#[operations([confined, routed, spent, finished, unseen, open])]
#[signatures({
    confined: {input: {key: Key, confinement: Confinement}, refuses: [unknown-key, ended, unavailable, conflict, stopping, open-hazard, unset-limit]},
    routed: {input: {key: Key, model: Name}, refuses: [invalid, unknown-key, ended, conflict]},
    spent: {input: {key: Key, used: Cost}, refuses: [unknown-key, ended]},
    finished: {input: {key: Key, reply: Reply, used: Cost?}, refuses: [unknown-key, ended, stale, no-cost, no-proof, unconfined, unset-limit]},
    unseen: {input: {key: Key}, refuses: [unknown-key, ended]},
    open: {kind: query, input: {}, returns: List<Open>},
})]
contract Supervision {}

fn isKey(value: String) -> Bool {
    matches_regex(value, "^[a-z0-9][a-z0-9-]{0,63}$")
}

fn isName(value: String) -> Bool {
    matches_regex(value, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

/// A limit in cents is the same limit in this unit.
fn fromCents(cents: Int) -> Cost {
    cents * 10000
}

/// Only to compare a cost with a ceiling in cents. It rounds up, so it never reads less than was paid. It is no form for showing a cost.
fn toCents(cost: Cost) -> Int {
    floor((cost + 9999) / 10000)
}

/// Whether a run with this end used up a try. A key never starts a second run, so another try always has a new key.
/// Settled: `lost` is a used try, never a result.
/// From the rules of `Workforce`: `completed` has the result. `stopped` made no mistake, so the caller decides. `unavailable` with the cost 0 never began, so the caller decides.
/// Chosen here: `rateLimited` is left to the caller, because the provider refused the run. `invalidOutput`, `outputLimit`, `timeout`, `toolDenied`, `overBudget` and `limited` are used tries, because the worker ran.
fn attemptOf(ending: Ending) -> Attempt {
    match ending {
        Ending.completed => Attempt.used,
        Ending.lost => Attempt.used,
        Ending.stopped => Attempt.caller,
        Ending.limited(bound) => Attempt.used,
        Ending.failed(reason) => if reason == Failure.unavailable || reason == Failure.rateLimited { Attempt.caller } else { Attempt.used },
    }
}

/// Null for `unknown` and `abandoned`: the worker can still do its work, so it is neither a used try nor left to the caller before the end is seen.
fn endingOf(end: End) -> Ending? {
    match end {
        End.completed(result) => Ending.completed,
        End.failed(reason) => Ending.failed(reason),
        End.stopped => Ending.stopped,
        End.limited(bound) => Ending.limited(bound),
        End.lost => Ending.lost,
        End.unknown => null,
        End.abandoned => null,
        End.released(ending) => ending,
    }
}

/// The forms on which the present types disagree.
system Forms {
    query key(value: String) -> Bool { isKey(value) }
    query name(value: String) -> Bool { isName(value) }
    query cents(cost: Cost) -> Int { toCents(cost) }
    query cost(cents: Int) -> Cost { fromCents(cents) }
    query attempt(end: End) -> Attempt? {
        let ending = endingOf(input.end);
        if ending == null { null } else { attemptOf(ending) }
    }

    scenario keys {
        step key("pins-2-build-3") expect { result == true; };
        step key(join_with(map(range(64), |i| "a"), "")) expect { result == true; };
        step key(join_with(map(range(65), |i| "a"), "")) expect { result == false; };
        step key("pins-2.5.1-build-3") expect { result == false; };
        step key("Pins") expect { result == false; };
        step key("pins_2") expect { result == false; };
        step key("-pins") expect { result == false; };
        step key("..") expect { result == false; };
        step key("") expect { result == false; };
    }

    scenario names {
        step name("read_file") expect { result == true; };
        step name("reviewer") expect { result == true; };
        step name("write-outside-root") expect { result == true; };
        step name("../copy-1") expect { result == false; };
    }

    scenario costs {
        step cost(100) expect { result == 1000000; };
        step cents(1000000) expect { result == 100; };
        step cents(1) expect { result == 1; };
        step cents(10001) expect { result == 2; };
        step cents(0) expect { result == 0; };
    }

    scenario usedTries {
        step attempt(End.completed(Result {fields: [], change: null})) expect { result == Attempt.used; };
        step attempt(End.lost) expect { result == Attempt.used; };
        step attempt(End.limited("memory")) expect { result == Attempt.used; };
        step attempt(End.failed(Failure.invalidOutput)) expect { result == Attempt.used; };
        step attempt(End.failed(Failure.outputLimit)) expect { result == Attempt.used; };
        step attempt(End.failed(Failure.timeout)) expect { result == Attempt.used; };
        step attempt(End.failed(Failure.toolDenied)) expect { result == Attempt.used; };
        step attempt(End.failed(Failure.overBudget)) expect { result == Attempt.used; };
        step attempt(End.released(Ending.lost)) expect { result == Attempt.used; };
    }

    scenario triesOfTheCaller {
        step attempt(End.stopped) expect { result == Attempt.caller; };
        step attempt(End.failed(Failure.unavailable)) expect { result == Attempt.caller; };
        step attempt(End.failed(Failure.rateLimited)) expect { result == Attempt.caller; };
        step attempt(End.released(Ending.stopped)) expect { result == Attempt.caller; };
        step attempt(End.unknown) expect { result == null; };
        step attempt(End.abandoned) expect { result == null; };
    }
}
