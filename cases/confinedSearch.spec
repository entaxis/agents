systems 2

package workforce;

use harness;

enum Sandbox { full, open, unlimited }

fn sandboxed(kind: Sandbox) -> Confinement {
    Confinement {stops: if kind == Sandbox.open { [] } else { ["write-outside-root"] }, sets: if kind == Sandbox.unlimited { [] } else { ["memory"] }}
}

enum Close { fits, exited, memory, processes }

fn closing(what: Close) -> Reply {
    match what {
        Close.fits => seen(Seen.fits),
        Close.exited => Reply.exited,
        Close.memory => Reply.limited("memory"),
        Close.processes => Reply.limited("processes"),
    }
}

/// Every order of a start, a report of the sandbox, a stop, a loss and an end for two supervised workers.
system ConfinedSearch {
    part crew: Crew {
        total: 100, mode: harness::Mode.supervised, hazards: ["write-outside-root"], bounds: ["memory"], capacity: 2,
        limits: [Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}],
    };

    event Asked { key: Key; task: Task; at: Tick; }
    event Stopped { key: Key; }
    event Reported { key: Key; confinement: Confinement; }
    event Seen { key: Key; reply: Reply; used: Cost; at: Tick; }
    event Missed { key: Key; }
    event Read { key: Key; }

    deliver {
        Asked: [crew.start];
        Stopped: [crew.stop];
        Reported: [crew.confined];
        Seen: [crew.finished];
        Missed: [crew.lost];
        Read: [crew.release];
    }

    let one: Worker? = first(filter(parts.crew.workers, |worker| worker.key == "k1"));
    let gone: Past? = first(filter(parts.crew.past, |past| past.key == "k1"));
    let bare: Bool = one != null && one.confined == null;
    let told: Bool = one != null && one.cause != null;
    let completed: Bool = if gone != null { gone.end == Ending.completed } else { one != null && match one.end { End.completed(result) => true, _ => false } };
    let limited: Bool = if gone != null { gone.end == Ending.limited("memory") } else { one != null && one.end == End.limited("memory") };

    operation start(key: Key, second: Bool) {
        emit Asked {key: key, task: small(second), at: 0};
        update {};
    }

    operation stop(key: Key) {
        emit Stopped {key: key};
        update {};
    }

    operation confined(key: Key, kind: Sandbox) {
        emit Reported {key: key, confinement: sandboxed(kind)};
        update {};
    }

    operation finished(key: Key, what: Close) {
        emit Seen {key: key, reply: closing(what), used: 1, at: 1};
        update {};
    }

    operation lost(key: Key) {
        emit Missed {key: key};
        update {};
    }

    operation release(key: Key) {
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
        formula: "AG ({let.bare && let.one.end == End.unknown} -> AG {let.one == null || let.one.confined == null})";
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
