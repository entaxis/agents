systems 2

package workforce;

use harness;

/// The crew, its supervisor, the units of one machine and a caller. Two workers may run at the same time.
/// A look and the step after it are one, so this search finds what two workers do to each other. `Outage` puts a kill between them.
system Shift {
    part crew: Crew { total: 100, capacity: 2, limits: [Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}] };
    part supervisor: Supervisor {};
    part units: Units {};

    #[atomic(true)]
    link reports: supervisor.work -> crew.supervisor {
        deliver supervisor.Confined => crew.confined;
        deliver supervisor.Routed => crew.routed;
        deliver supervisor.Spent => crew.spent;
        deliver supervisor.Finished => crew.finished;
        deliver supervisor.Lost => crew.lost;
    };

    event Asked { key: Key; task: Task; at: Tick; }
    event Stopped { key: Key; }
    event Passed { at: Tick; }
    event Shown { one: Open; sight: Sight; model: RouteName?; used: Cost?; at: Tick; }

    deliver { Asked: [crew.start]; Stopped: [crew.stop]; Passed: [crew.tick]; Shown: [supervisor.compare]; }

    /// Every key that a look showed with a stop.
    state { halted: List<Key> = []; }

    let open: List<Open> = openOf(parts.crew.workers, [], []);
    let keys: List<Key> = map(let.open, |one| one.key);

    operation start(key: Key, at: Tick) {
        emit Asked {key: key, task: small(key == "k2"), at: at};
        update {};
    }

    operation stop(key: Key) {
        emit Stopped {key: key};
        update {};
    }

    operation tick(at: Tick) {
        emit Passed {at: at};
        update {};
    }

    /// `used` is the cost that the unit has on record.
    operation look(key: Key, used: Cost?, at: Tick) {
        let found = filter(let.open, |one| one.key == key);
        require len(found) == 1 else not-listed;
        emit Shown {one: found[0], sight: sightOf(parts.units.live, parts.units.used, key), model: if contains(parts.units.begun, key) { "code" } else { null }, used: used, at: at};
        update { halted: if found[0].stop == null || contains(state.halted, key) { state.halted } else { state.halted + [key] } };
    }

    explore {
        actions: ["start", "stop", "tick", "look", "units.arrive", "units.fall", "units.note"];
        inputs: {
            start: {key: ["k1", "k2"], at: [0]},
            stop: {key: ["k1"]},
            tick: {at: [2]},
            look: {key: ["k1", "k2"], used: [3], at: [2]},
            "units.fall": {key: ["k1", "k2"]},
            "units.note": {key: ["k1", "k2"], what: ["fits"]},
        };
    }

    property shift-stays-valid { formula: "AG invariants"; }

    property no-worker-starts-twice {
        formula: "AG {len(set(parts.units.begun)) == len(parts.units.begun)}";
    }

    property a-process-is-always-listed {
        formula: "AG {all(parts.units.live, |key| contains(let.keys, key))}";
    }

    property every-listed-worker-can-leave {
        formula: "AG ({len(let.open) > 0} -> EF {len(let.open) == 0})";
    }

    property a-seen-stop-lets-nothing-begin {
        formula: "AG ({contains(state.halted, \"k1\") && !contains(parts.units.begun, \"k1\")} -> AG {!contains(parts.units.begun, \"k1\")})";
    }

    /// The supervisor learns the task from the list alone, starts it once and reports the answer.
    scenario startsFromTheList {
        step start(key: "k1", at: 0) expect { let.open == [Open {key: "k1", task: small(false), writes: true, due: 2, used: 0, stop: null, lost: false, hazards: [], bounds: [], confined: false, model: null}]; };
        step look(key: "k1", used: null, at: 0) expect { parts.units.sent == [Sent {key: "k1", task: taskDigest(small(false))}]; };
        step units.arrive() expect { parts.units.live == ["k1"]; };
        step look(key: "k1", used: 1, at: 0) expect { parts.units.sent == []; let.open[0].used == 1; let.open[0].stop == null; };
        step units.fall(key: "k1");
        step units.note(key: "k1", what: "fits");
        step look(key: "k1", used: 2, at: 1) expect { let.open == []; };
        step look(key: "k1", used: 2, at: 1) refused(not-listed);
        expect { parts.crew.workers[0].model == "code"; parts.crew.workers[0].used == 2; parts.crew.workers[0].measured; parts.units.begun == ["k1"]; }
    }

    scenario stopsForTheCaller {
        step start(key: "k1", at: 0);
        step look(key: "k1", used: null, at: 0);
        step units.arrive();
        step stop(key: "k1") expect { let.open[0].stop == Cause.caller; };
        step look(key: "k1", used: 1, at: 1) expect { map(filter(events, |e| e.event == "Told"), |e| e.data.word) == ["asked"]; len(let.open) == 1; };
        step units.fall(key: "k1");
        step units.note(key: "k1", what: "exited");
        step look(key: "k1", used: null, at: 1) expect { let.open == []; };
        expect { parts.crew.workers[0].end == End.stopped; }
    }

    scenario stopsAtTheDeadline {
        step start(key: "k1", at: 0);
        step look(key: "k1", used: null, at: 0);
        step units.arrive();
        step tick(at: 2) expect { let.open[0].stop == Cause.deadline; };
        step look(key: "k1", used: null, at: 2) expect { map(filter(events, |e| e.event == "Told"), |e| e.data.word) == ["asked"]; };
        step units.fall(key: "k1");
        step units.note(key: "k1", what: "fits");
        step look(key: "k1", used: 1, at: 2) expect { let.open == []; };
        expect { parts.crew.workers[0].end == End.failed(harness::Failure.timeout); }
    }

    /// The cost on record passes the ceiling while the worker runs. The next look asks it to stop.
    scenario stopsAtTheCeiling {
        step start(key: "k1", at: 0);
        step look(key: "k1", used: null, at: 0);
        step units.arrive();
        step look(key: "k1", used: 3, at: 1) expect { let.open[0].stop == Cause.ceiling; let.open[0].used == 3; };
        step look(key: "k1", used: 3, at: 1) expect { map(filter(events, |e| e.event == "Told"), |e| e.data.word) == ["asked"]; };
        step units.fall(key: "k1");
        step units.note(key: "k1", what: "exited");
        step look(key: "k1", used: null, at: 1) expect { let.open == []; };
        expect { parts.crew.workers[0].end == End.failed(harness::Failure.overBudget); parts.crew.workers[0].used == 3; }
    }

    /// Stopped before the supervisor saw it. The stop uses the key, so nothing begins, and the end is reported.
    scenario neverStartsAStoppedWorker {
        step start(key: "k1", at: 0);
        step stop(key: "k1");
        step look(key: "k1", used: null, at: 1) expect { parts.units.sent == []; };
        step look(key: "k1", used: null, at: 1) expect { let.open == []; };
        expect { parts.units.begun == []; parts.crew.workers[0].end == End.stopped; }
    }

    /// The end of one worker leaves the other one running.
    scenario twoWorkers {
        step start(key: "k1", at: 0);
        step start(key: "k2", at: 0);
        step look(key: "k1", used: null, at: 0);
        step look(key: "k2", used: null, at: 0);
        step units.arrive();
        step units.arrive() expect { parts.units.live == ["k1", "k2"]; };
        step units.fall(key: "k1");
        step look(key: "k1", used: null, at: 1) expect { let.open[0].lost; !let.open[1].lost; };
        step look(key: "k1", used: null, at: 1) expect { parts.units.sent == []; };
        step look(key: "k2", used: null, at: 1) expect { let.keys == ["k1", "k2"]; parts.units.live == ["k2"]; };
        expect { parts.units.begun == ["k1", "k2"]; }
    }
}

/// The supervisor alone, with what a list and a unit can show it.
extend system Supervisor {
    /// The worker began and ended between two looks. The model is reported first, because nothing is reported after the end.
    scenario modelBeforeTheEnd {
        step compare(one: listedAs(true, false), sight: Sight.ended(Reply.exited), model: "code", used: 7, at: 1) expect { map(events, |e| e.event) == ["Routed", "Finished"]; events[0].data.model == "code"; };
        step compare(one: listedAs(true, false), sight: Sight.runs, model: null, used: null, at: 1) expect { len(events) == 2; };
    }

    /// A worker that needs a sandbox starts only after the sandbox was reported.
    #[cases([{name: "both", params: {stops: ["read-hidden", "write-outside-root"], sets: ["memory"]}}])]
    scenario sandboxFirst {
        step compare(one: listedAs(false, false), sight: Sight.absent, model: null, used: null, at: 1) expect { map(events, |e| e.event) == ["Confined"]; events[0].data.confinement == Confinement {stops: ["read-hidden", "write-outside-root"], sets: ["memory"]}; };
        step compare(one: listedAs(true, false), sight: Sight.absent, model: null, used: null, at: 1) expect { map(events, |e| e.event) == ["Confined", "Send"]; };
    }

    /// The sandbox of the units cannot do what the list asks for. Nothing starts, no model is asked, and the caller reads `unavailable`.
    #[cases([{name: "nothing", params: {stops: [], sets: []}}, {name: "noLimit", params: {stops: ["write-outside-root"], sets: []}}, {name: "otherHazard", params: {stops: ["read-hidden"], sets: ["memory"]}}])]
    scenario sandboxThatIsNotEnough {
        step compare(one: listedAs(false, false), sight: Sight.absent, model: null, used: null, at: 1) expect { map(events, |e| e.event) == ["Finished"]; events[0].data.reply == Reply.failed(harness::Failure.unavailable); events[0].data.used == 0; };
    }

    /// The end was missed and reported. Then somebody removed what the unit had left. That is no reason to start it again.
    #[cases([{name: "both", params: {stops: ["write-outside-root"], sets: ["memory"]}}])]
    scenario lostStaysLost {
        step compare(one: listedAs(true, true), sight: Sight.absent, model: null, used: null, at: 1);
        step compare(one: listedAs(true, true), sight: Sight.unknown, model: null, used: null, at: 1);
        expect { events == []; }
    }
}

fn listedAs(confined: Bool, lost: Bool) -> Open {
    Open {key: "k1", task: small(false), writes: true, due: 2, used: 0, stop: null, lost: lost, hazards: ["write-outside-root"], bounds: ["memory"], confined: confined, model: null}
}
