systems 2

package workforce;

/// A supervisor that knows only the port `Supervision`. Its processes are invented.
/// `book` and `processes` outlive the supervisor: the notes are on a disk, and the processes run on without it.
/// `planned` is in its memory. A restart between the note and the start of the process loses it.
system Supervisor {
    port work: requires Supervision;

    event Spent { key: Key; used: Cost; at: Tick; }
    event Finished { key: Key; reply: Reply; used: Cost?; at: Tick; }
    event Lost { key: Key; }

    state {
        book: List<Key> = [];
        planned: List<Key> = [];
        processes: List<Key> = [];
        launches: List<Key> = [];
        /// Every key that the list showed with a stop.
        halted: List<Key> = [];
    }

    /// Compares one entry of the list with the notes and the processes. Without a note the worker is new and can start.
    /// With a note and no process its end was missed, so it is reported and never started again.
    operation compare(one: Open, at: Tick) {
        let noted = contains(state.book, one.key);
        let here = contains(state.processes, one.key) || contains(state.planned, one.key);
        let fresh = !noted && one.stop == null && !one.lost;
        let halt = one.stop != null && !one.lost && (here || !noted);
        let missed = noted && !here && !one.lost;
        emit Finished {key: one.key, reply: Reply.exited, used: one.used, at: at} when halt;
        emit Lost {key: one.key} when missed;
        update {
            book: if noted { state.book } else { state.book + [one.key] },
            planned: if fresh { state.planned + [one.key] } else if halt { filter(state.planned, |key| key != one.key) } else { state.planned },
            processes: if halt { filter(state.processes, |key| key != one.key) } else { state.processes },
            halted: if one.stop == null || contains(state.halted, one.key) { state.halted } else { state.halted + [one.key] },
        };
    }

    operation launch() {
        require len(state.planned) > 0 else nothing-planned;
        update { processes: state.processes + state.planned, launches: state.launches + state.planned, planned: [] };
    }

    operation pay(key: Key, used: Cost, at: Tick) {
        require contains(state.processes, key) else no-process;
        emit Spent {key: key, used: used, at: at};
        update {};
    }

    operation complete(key: Key, used: Cost, at: Tick) {
        require contains(state.processes, key) else no-process;
        emit Finished {key: key, reply: seen(Seen.fits), used: used, at: at};
        update { processes: filter(state.processes, |one| one != key) };
    }

    /// The process is gone and nobody saw how.
    operation vanish(key: Key) {
        require contains(state.processes, key) else no-process;
        update { processes: filter(state.processes, |one| one != key) };
    }

    operation restart() {
        update { planned: [] };
    }
}

/// The crew, a supervisor on its port, and a caller. Two workers may run at the same time.
system Shift {
    part crew: Crew { total: 100, capacity: 2, limits: [Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}] };
    part supervisor: Supervisor {};

    #[atomic(true)]
    link reports: supervisor.work -> crew.supervisor {
        deliver supervisor.Spent => crew.spent;
        deliver supervisor.Finished => crew.finished;
        deliver supervisor.Lost => crew.lost;
    };

    event Asked { key: Key; task: Task; at: Tick; }
    event Stopped { key: Key; }
    event Passed { at: Tick; }
    event Shown { one: Open; at: Tick; }

    deliver { Asked: [crew.start]; Stopped: [crew.stop]; Passed: [crew.tick]; Shown: [supervisor.compare]; }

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

    operation look(key: Key, at: Tick) {
        let found = filter(let.open, |one| one.key == key);
        require len(found) == 1 else not-listed;
        emit Shown {one: found[0], at: at};
        update {};
    }

    explore {
        actions: ["start", "stop", "tick", "look", "supervisor.launch", "supervisor.pay", "supervisor.complete", "supervisor.vanish", "supervisor.restart"];
        inputs: {
            start: {key: ["k1", "k2"], at: [0]},
            stop: {key: ["k1", "k2"]},
            tick: {at: [2]},
            look: {key: ["k1", "k2"], at: [2]},
            "supervisor.pay": {key: ["k1", "k2"], used: [3], at: [2]},
            "supervisor.complete": {key: ["k1", "k2"], used: [1], at: [2]},
            "supervisor.vanish": {key: ["k1", "k2"]},
        };
    }

    property shift-stays-valid { formula: "AG invariants"; }

    property no-worker-starts-twice {
        formula: "AG {len(set(parts.supervisor.launches)) == len(parts.supervisor.launches)}";
    }

    property a-process-is-always-listed {
        formula: "AG {all(parts.supervisor.processes, |key| contains(let.keys, key))}";
    }

    property every-listed-worker-can-leave {
        formula: "AG ({len(let.open) > 0} -> EF {len(let.open) == 0 || all(let.open, |one| one.lost)})";
    }

    property a-seen-stop-ends-the-process {
        formula: "AG {all(parts.supervisor.halted, |key| !contains(parts.supervisor.processes, key) && !contains(parts.supervisor.planned, key))}";
    }

    property a-stopped-worker-never-starts {
        formula: "AG ({any(let.open, |one| one.key == \"k1\" && one.stop != null) && !contains(parts.supervisor.launches, \"k1\") && !contains(parts.supervisor.book, \"k1\")} -> AG {!contains(parts.supervisor.launches, \"k1\")})";
    }

    /// The supervisor learns the task from the list alone, starts it once and reports the answer.
    scenario startsFromTheList {
        step start(key: "k1", at: 0) expect { let.open == [Open {key: "k1", task: small(false), writes: true, due: 2, used: 0, stop: null, lost: false, hazards: [], bounds: [], confined: false}]; };
        step look(key: "k1", at: 0);
        step supervisor.launch() expect { parts.supervisor.processes == ["k1"]; };
        step look(key: "k1", at: 0) expect { parts.supervisor.launches == ["k1"]; parts.supervisor.planned == []; };
        step supervisor.complete(key: "k1", used: 1, at: 1) expect { let.open == []; parts.supervisor.processes == []; };
        step look(key: "k1", at: 1) refused(not-listed);
    }

    scenario stopsForTheCaller {
        step start(key: "k1", at: 0);
        step look(key: "k1", at: 0);
        step supervisor.launch();
        step stop(key: "k1") expect { let.open == [Open {key: "k1", task: small(false), writes: true, due: 2, used: 0, stop: Cause.caller, lost: false, hazards: [], bounds: [], confined: false}]; };
        step look(key: "k1", at: 1) expect { parts.supervisor.processes == []; let.open == []; };
        expect { parts.crew.workers[0].end == End.stopped; }
    }

    scenario stopsAtTheDeadline {
        step start(key: "k1", at: 0);
        step look(key: "k1", at: 0);
        step supervisor.launch();
        step tick(at: 2) expect { let.open[0].stop == Cause.deadline; };
        step look(key: "k1", at: 2) expect { parts.supervisor.processes == []; let.open == []; };
        expect { parts.crew.workers[0].end == End.failed(harness::Failure.timeout); }
    }

    scenario stopsAtTheCeiling {
        step start(key: "k1", at: 0);
        step look(key: "k1", at: 0);
        step supervisor.launch();
        step supervisor.pay(key: "k1", used: 3, at: 1) expect { let.open[0].stop == Cause.ceiling; let.open[0].used == 3; };
        step look(key: "k1", at: 1) expect { parts.supervisor.processes == []; let.open == []; };
        expect { parts.crew.workers[0].end == End.failed(harness::Failure.overBudget); }
    }

    /// The restart comes between the note and the start of the first process, and after the start of the second one.
    /// The first is reported as lost and stays listed. The second is found again. Neither starts a second time.
    scenario findsTheOpenWorkersAfterItsRestart {
        step start(key: "k2", at: 0);
        step look(key: "k2", at: 0);
        step supervisor.launch();
        step start(key: "k1", at: 0);
        step look(key: "k1", at: 0);
        step supervisor.restart() expect { let.keys == ["k2", "k1"]; };
        step look(key: "k1", at: 1) expect { let.open[1].lost == true; };
        step look(key: "k2", at: 1);
        step supervisor.launch() refused(nothing-planned);
        expect { parts.supervisor.launches == ["k2"]; parts.supervisor.processes == ["k2"]; let.keys == ["k2", "k1"]; }
    }

    /// Stopped before the supervisor saw it. It never starts, and its end is reported.
    scenario neverStartsAStoppedWorker {
        step start(key: "k1", at: 0);
        step stop(key: "k1");
        step look(key: "k1", at: 1) expect { let.open == []; };
        expect { parts.supervisor.launches == []; parts.crew.workers[0].end == End.stopped; }
    }
}
