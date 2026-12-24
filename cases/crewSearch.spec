systems 2

package workforce;

use agentic-sdk;
use worker-orders;

enum Seen { fits, misses, failed, exited, stopped }

fn seen(what: Seen) -> worker-orders::Reply {
    match what {
        Seen.fits => worker-orders::Reply.answered(worker-orders::TaskResult {fields: [worker-orders::FieldEntry {name: "passed", value: worker-orders::FieldAnswer.flag(true)}], change: null}),
        Seen.misses => worker-orders::Reply.answered(worker-orders::TaskResult {fields: [], change: null}),
        Seen.failed => worker-orders::Reply.failed(worker-orders::WorkerFailure.rateLimited),
        Seen.exited => worker-orders::Reply.exited,
        Seen.stopped => worker-orders::Reply.stopped,
    }
}

fn small(second: Bool) -> worker-orders::Task {
    worker-orders::Task {
        role: "implementer", goal: if second { "Second goal." } else { "First goal." }, workspace: if second { "copy-2" } else { "copy-1" },
        tools: ["read_file"], fields: [worker-orders::TaskField {name: "passed", kind: worker-orders::FieldType.flag, required: true}], ceiling: 2, duration: 2,
    }
}

/// Every order of two keys, two tasks in two workspaces, a stop, a limit, a lost worker and an end that arrives late or twice.
/// The search cannot write a task or a reply as an input. So this owner builds them.
system CrewSearch {
    params { held: Int? = null; }
    part crew: agentic-sdk::Crew { total: 100, limits: [worker-orders::Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}], held: params.held };

    event Asked { key: worker-orders::Key; task: worker-orders::Task; at: agentic-sdk::WorkforceTick; }
    event Stopped { key: worker-orders::Key; }
    event Counted { key: worker-orders::Key; used: worker-orders::Cost; at: agentic-sdk::WorkforceTick; }
    event Seen { key: worker-orders::Key; reply: worker-orders::Reply; used: worker-orders::Cost; at: agentic-sdk::WorkforceTick; }
    event Missed { key: worker-orders::Key; }
    event Passed { at: agentic-sdk::WorkforceTick; }
    event Read { key: worker-orders::Key; }

    deliver {
        Asked: [crew.start];
        Stopped: [crew.stop];
        Counted: [crew.spent];
        Seen: [crew.finished];
        Missed: [crew.lost];
        Passed: [crew.tick];
        Read: [crew.release];
    }

    let one: agentic-sdk::CrewWorker? = first(filter(parts.crew.workers, |worker| worker.key == "k1"));
    let running: Bool = one != null && one.end == null;
    let unknown: Bool = one != null && one.end == worker-orders::End.unknown;
    let abandoned: Bool = one != null && one.end == worker-orders::End.abandoned;
    let gone: agentic-sdk::Past? = first(filter(parts.crew.past, |past| past.key == "k1"));
    let settled: Bool = gone != null || one != null && one.reply != null;
    let completed: Bool = if gone != null { gone.end == worker-orders::Ending.completed } else { one != null && match one.end { worker-orders::End.completed(entries) => true, _ => false } };
    let stopping: Bool = running && one.cause == worker-orders::Cause.caller;
    let listed: List<worker-orders::Open> = agentic-sdk::open_work(parts.crew.workers, [], []);

    operation start(key: worker-orders::Key, second: Bool, at: agentic-sdk::WorkforceTick) {
        emit Asked {key: key, task: small(second), at: at};
        update {};
    }

    operation stop(key: worker-orders::Key) {
        emit Stopped {key: key};
        update {};
    }

    operation spent(key: worker-orders::Key, used: worker-orders::Cost, at: agentic-sdk::WorkforceTick) {
        emit Counted {key: key, used: used, at: at};
        update {};
    }

    operation finished(key: worker-orders::Key, what: Seen, used: worker-orders::Cost, at: agentic-sdk::WorkforceTick) {
        emit Seen {key: key, reply: seen(what), used: used, at: at};
        update {};
    }

    operation lost(key: worker-orders::Key) {
        emit Missed {key: key};
        update {};
    }

    operation tick(at: agentic-sdk::WorkforceTick) {
        emit Passed {at: at};
        update {};
    }

    operation release(key: worker-orders::Key) {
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
        formula: "AG ({let.one != null && let.one.task.goal == \"First goal.\"} -> AG {if let.gone != null { let.gone.task == agentic-sdk::task_digest(workforce::small(false)) } else { let.one != null && let.one.task.goal == \"First goal.\" }})";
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
        formula: "AG {map(let.listed, |open| open.key) == map(filter(parts.crew.workers, |worker| worker.end == null || agentic-sdk::unseen(worker.end)), |worker| worker.key)}";
    }

    property the-list-says-what-has-to-stop {
        formula: "AG {all(let.listed, |open| any(parts.crew.workers, |worker| worker.key == open.key && worker.task == open.task && worker.cause == open.stop && (worker.end != null) == open.unseen))}";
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
