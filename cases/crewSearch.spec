systems 2

package workforce;

use harness;

enum Seen { fits, misses, failed, exited, stopped }

fn seen(what: Seen) -> Reply {
    match what {
        Seen.fits => Reply.answered(Result {fields: [Entry {name: "passed", value: Answer.flag(true)}], change: null}),
        Seen.misses => Reply.answered(Result {fields: [], change: null}),
        Seen.failed => Reply.failed(harness::Failure.rateLimited),
        Seen.exited => Reply.exited,
        Seen.stopped => Reply.stopped,
    }
}

fn small(second: Bool) -> Task {
    Task {
        role: "implementer", goal: if second { "Second goal." } else { "First goal." }, workspace: if second { "copy-2" } else { "copy-1" },
        tools: ["read_file"], fields: [Field {name: "passed", kind: FieldType.flag, required: true}], ceiling: 2, duration: 2,
    }
}

/// Every order of two keys, two tasks in two workspaces, a stop, a limit, a lost worker and an end that arrives late or twice.
/// The search cannot write a task or a reply as an input. So this owner builds them.
system CrewSearch {
    params { held: Int? = null; }
    part crew: Crew { total: 100, limits: [Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}], held: params.held };

    event Asked { key: Key; task: Task; at: Tick; }
    event Stopped { key: Key; }
    event Counted { key: Key; used: Cost; at: Tick; }
    event Seen { key: Key; reply: Reply; used: Cost; at: Tick; }
    event Missed { key: Key; }
    event Passed { at: Tick; }
    event Read { key: Key; }

    deliver {
        Asked: [crew.start];
        Stopped: [crew.stop];
        Counted: [crew.spent];
        Seen: [crew.finished];
        Missed: [crew.lost];
        Passed: [crew.tick];
        Read: [crew.release];
    }

    let one: Worker? = first(filter(parts.crew.workers, |worker| worker.key == "k1"));
    let running: Bool = one != null && one.end == null;
    let unknown: Bool = one != null && one.end == End.unknown;
    let abandoned: Bool = one != null && one.end == End.abandoned;
    let gone: Past? = first(filter(parts.crew.past, |past| past.key == "k1"));
    let settled: Bool = gone != null || one != null && one.reply != null;
    let completed: Bool = if gone != null { gone.end == Ending.completed } else { one != null && match one.end { End.completed(entries) => true, _ => false } };
    let stopping: Bool = running && one.cause == Cause.caller;
    let listed: List<Open> = openOf(parts.crew.workers, [], []);

    operation start(key: Key, second: Bool, at: Tick) {
        emit Asked {key: key, task: small(second), at: at};
        update {};
    }

    operation stop(key: Key) {
        emit Stopped {key: key};
        update {};
    }

    operation spent(key: Key, used: Cost, at: Tick) {
        emit Counted {key: key, used: used, at: at};
        update {};
    }

    operation finished(key: Key, what: Seen, used: Cost, at: Tick) {
        emit Seen {key: key, reply: seen(what), used: used, at: at};
        update {};
    }

    operation lost(key: Key) {
        emit Missed {key: key};
        update {};
    }

    operation tick(at: Tick) {
        emit Passed {at: at};
        update {};
    }

    operation release(key: Key) {
        emit Read {key: key};
        update {};
    }

    explore {
        actions: ["start", "stop", "spent", "finished", "lost", "tick", "release"];
        inputs: {
            start: {key: ["k1", "k2"], second: [false, true], at: [0, 1]},
            stop: {key: ["k1", "k2"]},
            spent: {key: ["k1", "k2"], used: [1, 3], at: [1]},
            finished: {key: ["k1", "k2"], what: ["fits", "misses", "failed", "exited"], used: [1, 3], at: [1, 2]},
            lost: {key: ["k1", "k2"]},
            tick: {at: [1, 2]},
            release: {key: ["k1", "k2"]},
        };
    }

    property crew-stays-valid {
        formula: "AG invariants";
    }

    property one-worker-at-a-time {
        formula: "AG {len(filter(parts.crew.workers, |worker| worker.end == null)) <= 1}";
    }

    property one-writer-in-a-workspace {
        formula: "AG {len(parts.crew.workers) < 2 || any(parts.crew.workers, |worker| worker.reply != null) || len(set(map(parts.crew.workers, |worker| worker.task.workspace))) == 2}";
    }

    property an-unseen-worker-keeps-its-workspace {
        formula: "EF ({let.unknown} && EX {len(parts.crew.workers) == 2 && let.unknown})";
    }

    property a-key-starts-once {
        formula: "AG {len(parts.crew.workers) + len(parts.crew.past) <= 2 && (let.one == null || let.gone == null)}";
    }

    property a-key-keeps-its-task {
        formula: "AG ({let.one != null && let.one.task.goal == \"First goal.\"} -> AG {if let.gone != null { let.gone.task == workforce::taskDigest(workforce::small(false)) } else { let.one != null && let.one.task.goal == \"First goal.\" }})";
    }

    property an-ended-worker-never-runs-again {
        formula: "AG ({let.settled || let.unknown || let.abandoned} -> AG {!let.running})";
    }

    property a-seen-end-stays {
        formula: "AG ({let.completed} -> AG {let.completed}) && AG ({let.settled && !let.completed} -> AG {let.settled && !let.completed})";
    }

    property a-stopped-worker-has-no-result {
        formula: "AG ({let.stopping} -> AG {!let.completed || let.gone != null || let.one.cause == null}) && AG ({let.stopping} -> AG {!let.completed})";
    }

    property no-result-over-the-ceiling {
        formula: "AG {!let.completed || (if let.gone != null { let.gone.used } else { let.one.used }) <= 2}";
    }

    property every-running-worker-can-end {
        formula: "AG ({let.running} -> EF {let.settled})";
    }

    property an-unknown-end-can-be-settled {
        formula: "AG ({let.unknown || let.abandoned} -> EF {let.settled})";
    }

    property an-unknown-worker-can-be-stopped {
        formula: "AG ({let.unknown} -> EX {let.abandoned})";
    }

    property a-stop-outlives-a-loss {
        formula: "AG ({let.stopping} -> AG {!let.unknown})";
    }

    property an-abandoned-worker-is-never-unknown-again {
        formula: "AG ({let.abandoned} -> AG {!let.unknown && !let.completed})";
    }

    property a-lost-worker-can-have-a-result {
        formula: "EF ({let.unknown} && EX {let.completed})";
    }

    property the-list-is-every-worker-without-a-seen-end {
        formula: "AG {map(let.listed, |open| open.key) == map(filter(parts.crew.workers, |worker| worker.end == null || workforce::unseen(worker.end)), |worker| worker.key)}";
    }

    property the-list-says-what-has-to-stop {
        formula: "AG {all(let.listed, |open| any(parts.crew.workers, |worker| worker.key == open.key && worker.task == open.task && worker.cause == open.stop && (worker.end != null) == open.lost))}";
    }

    property a-listed-worker-can-leave {
        formula: "AG ({len(let.listed) > 0} -> EF {len(let.listed) == 0})";
    }

    property only-a-seen-end-is-released {
        formula: "AG ({let.running || let.unknown || let.abandoned} -> AX {let.gone == null})";
    }

    property a-released-worker-never-comes-back {
        formula: "AG ({let.gone != null} -> AG {let.gone != null && let.one == null})";
    }

    property a-release-keeps-the-cost {
        formula: "AG ({let.one != null && let.one.reply != null && let.one.used == 1} -> AX {if let.gone != null { let.gone.used == 1 } else { let.one != null }})";
    }

    property every-ended-worker-can-be-released {
        formula: "AG ({let.settled} -> EF {let.gone != null})";
    }

    property a-worker-can-complete {
        formula: "EF {let.completed}";
    }
}

/// One crew for the comparison of the native programs. Its places are taken when the releases begin.
instance bounded { system: CrewSearch; params: {held: 10}; }
