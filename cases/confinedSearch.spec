systems 2

package workforce;

use agentic-sdk;
use worker-orders;

enum Sandbox { full, open, unlimited }

fn sandboxed(kind: Sandbox) -> worker-orders::Confinement {
    worker-orders::Confinement {stops: if kind == Sandbox.open { [] } else { ["write-outside-root"] }, sets: if kind == Sandbox.unlimited { [] } else { ["memory"] }}
}

enum Close { fits, exited, memory, processes }

fn closing(what: Close) -> worker-orders::Reply {
    match what {
        Close.fits => seen(Seen.fits),
        Close.exited => worker-orders::Reply.exited,
        Close.memory => worker-orders::Reply.limited("memory"),
        Close.processes => worker-orders::Reply.limited("processes"),
    }
}

/// Every order of a start, a report of the sandbox, a stop, a loss and an end for two supervised workers.
system ConfinedSearch {
    part crew: agentic-sdk::Crew {
        total: 100, mode: agentic-sdk::HarnessMode.supervised, hazards: ["write-outside-root"], bounds: ["memory"], capacity: 2,
        limits: [worker-orders::Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}],
    };

    event Asked { key: worker-orders::Key; task: worker-orders::Task; at: agentic-sdk::WorkforceTick; }
    event Stopped { key: worker-orders::Key; }
    event Reported { key: worker-orders::Key; confinement: worker-orders::Confinement; }
    event Seen { key: worker-orders::Key; reply: worker-orders::Reply; used: worker-orders::Cost; at: agentic-sdk::WorkforceTick; }
    event Missed { key: worker-orders::Key; }
    event Read { key: worker-orders::Key; }

    deliver {
        Asked: [crew.start];
        Stopped: [crew.stop];
        Reported: [crew.confined];
        Seen: [crew.finished];
        Missed: [crew.lost];
        Read: [crew.release];
    }

    let one: agentic-sdk::CrewWorker? = first(filter(parts.crew.workers, |worker| worker.key == "k1"));
    let gone: agentic-sdk::Past? = first(filter(parts.crew.past, |past| past.key == "k1"));
    let bare: Bool = one != null && one.confined == null;
    let told: Bool = one != null && one.cause != null;
    let completed: Bool = if gone != null { gone.end == worker-orders::Ending.completed } else { one != null && match one.end { worker-orders::End.completed(result) => true, _ => false } };
    let limited: Bool = if gone != null { gone.end == worker-orders::Ending.limited("memory") } else { one != null && one.end == worker-orders::End.limited("memory") };

    operation start(key: worker-orders::Key, second: Bool) {
        emit Asked {key: key, task: small(second), at: 0};
        update {};
    }

    operation stop(key: worker-orders::Key) {
        emit Stopped {key: key};
        update {};
    }

    operation confined(key: worker-orders::Key, kind: Sandbox) {
        emit Reported {key: key, confinement: sandboxed(kind)};
        update {};
    }

    operation finished(key: worker-orders::Key, what: Close) {
        emit Seen {key: key, reply: closing(what), used: 1, at: 1};
        update {};
    }

    operation lost(key: worker-orders::Key) {
        emit Missed {key: key};
        update {};
    }

    operation release(key: worker-orders::Key) {
        emit Read {key: key};
        update {};
    }

    explore {
        actions: ["start", "stop", "confined", "finished", "lost", "release"];
        inputs: {
            start: {key: ["k1", "k2"], second: [false, true]},
            stop: {key: ["k1", "k2"]},
            confined: {key: ["k1", "k2"], kind: ["full", "open", "unlimited"]},
            finished: {key: ["k1", "k2"], what: ["fits", "exited", "memory", "processes"]},
            lost: {key: ["k1", "k2"]},
            release: {key: ["k1", "k2"]},
        };
    }

    property confined-crew-stays-valid {
        formula: "AG invariants";
    }

    property only-a-full-sandbox-counts {
        formula: "AG {all(parts.crew.workers, |worker| worker.confined == null || worker.confined == workforce::sandboxed(workforce::Sandbox.full))}";
    }

    property no-result-without-a-sandbox {
        formula: "AG ({let.bare} -> AX {!let.completed && !let.limited})";
    }

    property a-stopped-worker-gets-no-sandbox {
        formula: "AG ({let.bare && let.told} -> AG {let.one == null || let.one.confined == null})";
    }

    property a-lost-worker-gets-no-sandbox {
        formula: "AG ({let.bare && let.one.end == worker-orders::End.unknown} -> AG {let.one == null || let.one.confined == null})";
    }

    property a-worker-without-a-sandbox-can-end {
        formula: "AG ({let.bare} -> EF {let.gone != null})";
    }

    property a-confined-worker-can-complete {
        formula: "EF {let.completed}";
    }

    property a-limit-can-end-a-worker {
        formula: "EF {let.limited}";
    }
}
