systems 2

package workforce;

use agentic-sdk;
use worker-orders;

/// A start on its way to a unit.
struct Sent { key: worker-orders::Key; task: agentic-sdk::TaskDigest; }
struct Used { key: worker-orders::Key; task: agentic-sdk::TaskDigest; end: worker-orders::Reply?; }
struct Looked { key: worker-orders::Key; sight: Sight; }

fn sightOf(live: List<worker-orders::Key>, used: List<Used>, key: worker-orders::Key) -> Sight {
    let known = first(filter(used, |one| one.key == key));
    if contains(live, key) { Sight.runs }
    else if known == null { Sight.absent }
    else if known.end == null { Sight.unknown }
    else { Sight.ended(known.end) }
}

/// What outlives the service: the units, the used keys and the ends on the disk. It states what the host has to give, in whatever form:
/// a key begins at most once, a stop also uses a key that has not begun, and an end is on record only after every process is gone.
system Units {
    event Told { key: worker-orders::Key; word: String; }

    state {
        /// Starts that no unit has read yet. A kill of the service does not take them back.
        sent: List<Sent> = [];
        live: List<worker-orders::Key> = [];
        used: List<Used> = [];
        begun: List<worker-orders::Key> = [];
    }

    #[on([{system: Supervisor, event: Send, with: {key: event.key, task: agentic-sdk::task_digest(event.task)}}])]
    operation send(key: worker-orders::Key, task: agentic-sdk::TaskDigest) {
        require len(state.sent) < 2 else full;
        update { sent: state.sent + [Sent {key: key, task: task}] };
    }

    operation arrive() {
        require len(state.sent) > 0 else nothing-sent;
        let one = state.sent[0];
        let known = first(filter(state.used, |used| used.key == one.key));
        emit Told {key: one.key, word: if known.task == one.task { "already-started" } else { "conflict" }} when known != null;
        update {
            sent: slice(state.sent, 1, len(state.sent)),
            live: if known == null { state.live + [one.key] } else { state.live },
            used: if known == null { state.used + [Used {key: one.key, task: one.task, end: null}] } else { state.used },
            begun: if known == null { state.begun + [one.key] } else { state.begun },
        };
    }

    /// Every process of the unit is gone. The end is not on record yet.
    operation fall(key: worker-orders::Key) {
        require contains(state.live, key) else no-unit;
        update { live: filter(state.live, |one| one != key) };
    }

    /// The end comes on record after the processes are gone. After a kill of the whole unit this step can stay out.
    operation note(key: worker-orders::Key, what: Seen) {
        require any(state.used, |one| one.key == key && one.end == null) && !contains(state.live, key) else nothing-ended;
        update { used: map(state.used, |one| if one.key == key { Used {key: key, task: one.task, end: seen(what)} } else { one }) };
    }

    /// The unit at the start of the manager found the run without an end, after every process of it was gone.
    operation mark(key: worker-orders::Key) {
        require any(state.used, |one| one.key == key && one.end == null) && !contains(state.live, key) else nothing-ended;
        update { used: map(state.used, |one| if one.key == key { Used {key: key, task: one.task, end: worker-orders::Reply.lost(restarted(key))} } else { one }) };
    }

    #[on([{system: Supervisor, event: Halt, with: {key: event.key, task: agentic-sdk::task_digest(event.task)}}])]
    operation halt(key: worker-orders::Key, task: agentic-sdk::TaskDigest) {
        let sight = sightOf(state.live, state.used, key);
        emit Told {key: key, word: match sight { Sight.runs => "asked", Sight.unknown => "unknown", _ => "ended" }};
        update { used: if sight == Sight.absent { state.used + [Used {key: key, task: task, end: worker-orders::Reply.exited}] } else { state.used } };
    }
}

/// The service and the units of one machine. `crew` is what the service has saved, and `looked` is only in its memory.
/// A kill comes between any two steps. The caller then sends its last order again.
system Outage {
    part crew: agentic-sdk::Crew { total: 100, limits: [worker-orders::Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 2, writes: true}] };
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

    event Asked { key: worker-orders::Key; task: worker-orders::Task; }
    event Stopped { key: worker-orders::Key; }
    event Read { key: worker-orders::Key; }
    event Shown { one: worker-orders::Open; sight: Sight; model: worker-orders::Name?; used: worker-orders::Cost?; }

    deliver {
        Asked: [{to: crew.start, with: {key: event.key, task: event.task, at: 0}}];
        Stopped: [crew.stop];
        Read: [crew.release];
        Shown: [{to: supervisor.compare, with: {one: event.one, sight: event.sight, model: event.model, used: event.used, at: 0}}];
    }

    state { looked: Looked? = null; }

    let open: List<worker-orders::Open> = agentic-sdk::open_work(parts.crew.workers, [], []);
    let one: agentic-sdk::CrewWorker? = first(filter(parts.crew.workers, |worker| worker.key == "k1"));
    let released: Bool = any(parts.crew.past, |past| past.key == "k1");
    let settled: Bool = released || one != null && one.reply != null;
    let unseen: Bool = one != null && agentic-sdk::unseen(one.end);
    let process: Bool = contains(parts.units.live, "k1");
    let noted: Bool = any(parts.units.used, |used| used.key == "k1" && used.end != null);

    /// Somebody stopped the unit from outside.
    let interrupted: Bool = any(parts.units.used, |used| used.key == "k1" && used.end == worker-orders::Reply.stopped);

    operation start(key: worker-orders::Key, second: Bool) {
        emit Asked {key: key, task: small(second)};
        update {};
    }

    operation stop(key: worker-orders::Key) {
        emit Stopped {key: key};
        update {};
    }

    operation release(key: worker-orders::Key) {
        emit Read {key: key};
        update {};
    }

    operation look(key: worker-orders::Key) {
        require any(let.open, |entry| entry.key == key) else not-listed;
        update { looked: Looked {key: key, sight: sightOf(parts.units.live, parts.units.used, key)} };
    }

    operation act() {
        require state.looked != null else nothing-seen;
        let entry = first(filter(let.open, |entry| entry.key == state.looked.key));
        let sight = state.looked.sight;
        emit Shown {one: entry, sight: sight, model: if sight == Sight.absent { null } else { "code" }, used: if sight == Sight.ended(seen(Seen.fits)) { 1 } else { null }} when entry != null;
        update { looked: null };
    }

    #[restart(true)]
    operation kill() {
        update {};
    }

    explore {
        actions: ["start", "stop", "release", "look", "act", "kill", "units.arrive", "units.fall", "units.note", "units.mark"];
        inputs: {
            start: {key: ["k1"], second: [false]},
            stop: {key: ["k1"]},
            release: {key: ["k1"]},
            look: {key: ["k1"]},
            "units.fall": {key: ["k1"]},
            "units.note": {key: ["k1"], what: ["fits", "exited", "stopped"]},
            "units.mark": {key: ["k1"]},
        };
    }

    property outage-stays-valid { formula: "AG invariants"; }

    property no-worker-begins-twice {
        formula: "AG {len(set(parts.units.begun)) == len(parts.units.begun)}";
    }

    property nothing-runs-after-a-seen-end {
        formula: "AG ({let.settled} -> AG {!let.process})";
    }

    property a-seen-end-is-on-record {
        formula: "AG {!let.settled || let.noted}";
    }

    property an-unseen-end-has-no-process {
        formula: "AG {!let.unseen || !let.process}";
    }

    property a-stop-from-outside-reads-as-stopped {
        formula: "AG {!let.interrupted || !let.settled || let.released || let.one.end == worker-orders::End.stopped} && EF {let.interrupted && let.one != null && let.one.cause == null && let.one.end == worker-orders::End.stopped}";
    }

    property a-lost-worker-is-gone-for-good {
        formula: "AG ({let.one != null && let.one.end == worker-orders::End.lost} -> AG {!let.process && len(parts.units.begun) == 1}) && EF {let.one != null && let.one.end == worker-orders::End.lost}";
    }

    property a-kill-of-the-unit-can-stay-unknown {
        formula: "EF ({let.unseen} && EG {let.unseen})";
    }

    property every-started-worker-can-be-released {
        formula: "AG ({let.one != null} -> EF {let.released})";
    }

    /// The kill comes after each step of a start. The caller got no answer and asks again, and the start that the first service sent still arrives.
    scenario killedDuringAStart {
        step start(key: "k1", second: false) expect { len(let.open) == 1; };
        step kill();
        step start(key: "k1", second: false) expect { len(let.open) == 1; };
        step look(key: "k1") expect { state.looked.sight == Sight.absent; };
        step kill() expect { state.looked == null; };
        step act() refused(nothing-seen);
        step look(key: "k1");
        step act() expect { len(parts.units.sent) == 1; };
        step kill() expect { len(parts.units.sent) == 1; };
        step look(key: "k1") expect { state.looked.sight == Sight.absent; };
        step act() expect { len(parts.units.sent) == 2; };
        step units.arrive() expect { let.process; };
        step kill() expect { let.process; };
        step units.arrive() expect { map(filter(events, |e| e.event == "Told"), |e| e.data.word) == ["already-started"]; };
        step look(key: "k1") expect { state.looked.sight == Sight.runs; };
        step act();
        expect { parts.units.begun == ["k1"]; let.process; let.one.end == null; parts.units.sent == []; }
    }

    /// The kill comes after each step of a stop. The worker goes on until the stop reaches it, and `stopped` waits for the end on record.
    scenario killedDuringAStop {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step units.arrive();
        step stop(key: "k1");
        step kill() expect { let.process; let.one.cause == worker-orders::Cause.caller; };
        step stop(key: "k1");
        step look(key: "k1");
        step kill();
        step look(key: "k1");
        step act() expect { map(filter(events, |e| e.event == "Told"), |e| e.data.word) == ["asked"]; };
        step kill();
        step units.fall(key: "k1") expect { !let.process; let.one.end == null; };
        step units.note(key: "k1", what: "exited");
        step kill();
        step look(key: "k1");
        step kill() expect { let.one.end == null; };
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.stopped; };
        step kill();
        step stop(key: "k1") refused(ended);
        expect { parts.units.begun == ["k1"]; let.one.end == worker-orders::End.stopped; }
    }

    /// The stop comes while the start of the killed service is still on its way. The stop uses the key, so that start begins nothing.
    scenario stoppedBeforeTheStartArrives {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step kill() expect { len(parts.units.sent) == 1; };
        step stop(key: "k1");
        step look(key: "k1") expect { state.looked.sight == Sight.absent; };
        step act();
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.stopped; };
        step units.arrive() expect { parts.units.sent == []; };
        expect { parts.units.begun == []; !let.process; }
    }

    /// The kill comes after each step of a release. The key stays used, and a start that arrives late begins nothing.
    scenario killedDuringARelease {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step look(key: "k1");
        step act() expect { len(parts.units.sent) == 2; };
        step units.arrive();
        step release(key: "k1") refused(unfinished);
        step kill() expect { let.process; };
        step units.fall(key: "k1");
        step units.note(key: "k1", what: "fits");
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.completed(worker-orders::TaskResult {fields: [worker-orders::FieldEntry {name: "passed", value: worker-orders::FieldAnswer.flag(true)}], change: null}); };
        step kill();
        step release(key: "k1") expect { let.released; };
        step kill();
        step release(key: "k1");
        step start(key: "k1", second: false);
        step look(key: "k1") refused(not-listed);
        step units.arrive();
        expect { parts.units.begun == ["k1"]; !let.process; let.released; }
    }

    /// Somebody stops the unit from outside while the service is down. The caller asked for no stop and reads `stopped`.
    scenario stoppedFromOutside {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step units.arrive();
        step kill();
        step units.fall(key: "k1");
        step units.note(key: "k1", what: "stopped");
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.stopped; let.one.cause == null; !let.one.measured; };
        step start(key: "k1", second: false);
        step look(key: "k1") refused(not-listed);
        expect { parts.units.begun == ["k1"]; }
    }

    /// The whole unit was killed and left no end. Nobody can know what the worker did, and it never starts again.
    scenario killedUnit {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step units.arrive();
        step units.fall(key: "k1");
        step look(key: "k1") expect { state.looked.sight == Sight.unknown; };
        step kill();
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.unknown; };
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act() expect { parts.units.sent == []; };
        step release(key: "k1") refused(unfinished);
        step stop(key: "k1") expect { let.one.end == worker-orders::End.abandoned; };
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.abandoned; };
        expect { parts.units.begun == ["k1"]; !let.settled; }
    }

    /// The mark comes after `unknown` was reported. The worker reads `lost`, can be released and never starts again.
    scenario provenGoneAfterUnknown {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step units.arrive();
        step units.mark(key: "k1") refused(nothing-ended);
        step units.fall(key: "k1");
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.unknown; };
        step units.mark(key: "k1");
        step kill();
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.lost; !let.one.measured; };
        step release(key: "k1");
        step start(key: "k1", second: false);
        step look(key: "k1") refused(not-listed);
        expect { parts.units.begun == ["k1"]; let.released; }
    }

    /// The service looks after the processes are gone and before the end is on record. The end still arrives.
    scenario lookedBeforeTheEndWasNoted {
        step start(key: "k1", second: false);
        step look(key: "k1");
        step act();
        step units.arrive();
        step units.fall(key: "k1");
        step look(key: "k1");
        step act() expect { let.one.end == worker-orders::End.unknown; };
        step units.note(key: "k1", what: "fits");
        step look(key: "k1");
        step act() expect { let.settled; let.one.used == 1; };
        step release(key: "k1");
    }

    /// Another order under the same key is a conflict for the service, and for the units too.
    scenario otherContentUnderTheKey {
        step start(key: "k1", second: false);
        step start(key: "k1", second: true) refused(conflict);
        step units.send(key: "k1", task: agentic-sdk::task_digest(small(true)));
        step units.arrive();
        step units.send(key: "k1", task: agentic-sdk::task_digest(small(false)));
        step units.arrive();
        expect { map(filter(events, |e| e.event == "Told"), |e| e.data.word) == ["conflict"]; parts.units.live == ["k1"]; }
    }
}
