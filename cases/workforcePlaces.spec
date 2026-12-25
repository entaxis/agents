systems 2

package workforce;

use agentic-sdk;
use worker-orders;

/// What the units of one place do. The worker's unit takes the request, takes the permit, begins the worker and ends with it.
enum Phase { idle, opening, claimed, running, ending }

/// The unit that stops: it takes request and permit away, then stops the worker's unit, then answers.
enum Halter { idle, cleared, quiet }

/// `foreign`: another text stood there, so nothing was written.
struct Tried { path: String; foreign: Bool; failed: Bool; }

/// The files and the units of place 1, as the probe with real units showed them. They outlive the service.
system Site {
    state {
        writable: Bool = true;
        ready: String? = "start 1";
        /// The run whose order stands in `may`.
        order: worker-orders::Key? = null;
        permit: String? = null;
        start: String? = null;
        stop: String? = null;
        halted: String? = null;
        started: String? = null;
        gone: String? = null;
        ended: String? = null;
        phase: Phase = Phase.idle;
        halter: Halter = Halter.idle;
        how: String = "";
        begun: List<worker-orders::Key> = [];
        /// The unit refused a key that was used. The permit has to be enough, so this stays false.
        refused: Bool = false;
    }

    /// Writes only where nothing stands.
    operation put(path: String, text: String) {
        update {
            order: if startswith(path, "may/order-") && state.order == null && state.writable { slice(path, 10, len(path)) } else { state.order },
            permit: if path == "may/start-1" && state.permit == null && state.writable { text } else { state.permit },
            start: if path == "ask/start-1" && state.start == null && state.writable { text } else { state.start },
            stop: if path == "ask/stop-1" && state.stop == null && state.writable { text } else { state.stop },
        };
    }

    operation take() {
        require state.phase == Phase.idle && state.start != null else nothing-asked;
        update { start: null, phase: Phase.opening };
    }

    operation claim() {
        require state.phase == Phase.opening else no-request;
        update { started: if state.permit == null { state.started } else { state.permit }, permit: null, phase: if state.permit == null { Phase.idle } else { Phase.claimed } };
    }

    operation begin() {
        require state.phase == Phase.claimed else no-permit;
        let key = valueIn(state.started, "KEY");
        let used = contains(state.begun, key);
        update {
            phase: if used { Phase.ending } else { Phase.running },
            how: if used { "RESULT=exit-code\nCODE=\n" } else { state.how },
            begun: if used { state.begun } else { state.begun + [key] },
            refused: state.refused || used,
        };
    }

    /// Every process of the worker is gone. A unit without its limits ends in the same way, before its worker begins.
    operation fall(result: String, code: String) {
        require state.phase == Phase.running else no-worker;
        update { phase: Phase.ending, how: "RESULT=" + result + "\nCODE=" + code + "\n" };
    }

    /// The unit that notes the end and takes the order away. The worker's unit does not begin again before it.
    operation note() {
        require state.phase == Phase.ending else nothing-ended;
        update { ended: "KEY=" + valueIn(state.started, "KEY") + "\n" + state.how, started: null, order: null, phase: Phase.idle };
    }

    operation clear() {
        require state.halter == Halter.idle && state.stop != null else nothing-asked;
        update { start: null, permit: null, halter: Halter.cleared };
    }

    operation halt() {
        require state.halter == Halter.cleared else nothing-asked;
        let works = state.phase == Phase.claimed || state.phase == Phase.running;
        update {
            halter: Halter.quiet,
            phase: if works { Phase.ending } else if state.phase == Phase.opening { Phase.idle } else { state.phase },
            how: if works { "RESULT=success\nCODE=killed\n" } else { state.how },
        };
    }

    /// The worker is gone, so nobody reads the order any more.
    operation answer() {
        require state.halter == Halter.quiet else nothing-asked;
        update { halted: state.stop, stop: null, order: null, halter: Halter.idle };
    }

    /// The process manager starts again and no process of a unit is left. What stands as started without an end is gone, and its order goes with it. One time is enough here.
    operation reboot() {
        require state.ready == "start 1" else enough;
        update {
            ready: "start 2",
            gone: if state.started == null { state.gone } else { state.started },
            order: if state.started == null { state.order } else { null },
            started: null, phase: Phase.idle, halter: Halter.idle,
        };
    }

    /// The owner takes the right to write away and gives it back.
    operation lock(writable: Bool) {
        update { writable: writable };
    }
}

fn work(second: Bool) -> worker-orders::Task {
    let base = small(second);
    worker-orders::Task {role: base.role, goal: base.goal, workspace: base.workspace, tools: base.tools, fields: base.fields, ceiling: base.ceiling, duration: 100}
}

fn workIn(workspace: agentic-sdk::Workspace) -> worker-orders::Task {
    let base = work(false);
    worker-orders::Task {role: base.role, goal: base.goal, workspace: workspace, tools: base.tools, fields: base.fields, ceiling: base.ceiling, duration: base.duration}
}

/// The service with one place, and a kill of the service between any two steps. `seen` and `tried` are only in its memory:
/// what it read is old when it is used, and a file that it wrote is not saved as written.
system Installed {
    part crew: agentic-sdk::Crew { total: 100, limits: [worker-orders::Limit {role: "implementer", tools: ["read_file"], ceiling: 2, duration: 100, writes: true}] };
    part supervisor: Supervisor {};
    part places: Places { count: 1, patience: 5 };
    part site: Site {};

    #[atomic(true)]
    link reports: supervisor.work -> crew.supervisor {
        deliver supervisor.Confined => crew.confined;
        deliver supervisor.Routed => crew.routed;
        deliver supervisor.Spent => crew.spent;
        deliver supervisor.Finished => crew.finished;
        deliver supervisor.Lost => crew.lost;
    };

    #[atomic(true)]
    link ends: places.work -> crew.supervisor {
        deliver places.Closed => crew.finished;
    };

    event Asked { key: worker-orders::Key; task: worker-orders::Task; at: agentic-sdk::WorkforceTick; }
    event Stopped { key: worker-orders::Key; }
    event Read { key: worker-orders::Key; }
    event Put { path: String; text: String; }
    event Wrote { path: String; foreign: Bool; failed: Bool; at: agentic-sdk::WorkforceTick; }
    event Looked { files: Files; left: Left?; open: List<worker-orders::Open>; at: agentic-sdk::WorkforceTick; }
    event Waits { one: worker-orders::Open; at: agentic-sdk::WorkforceTick; }

    deliver {
        Asked: [crew.start];
        Stopped: [crew.stop];
        Read: [crew.release];
        Put: [site.put];
        Wrote: [places.wrote];
        Looked: [{to: places.look, with: {place: 1, files: event.files, left: event.left, open: event.open, at: event.at, met: state.met}}];
        Waits: [places.unplaced];
    }

    /// `met`: when the service met its first caller after its start.
    state { clock: agentic-sdk::WorkforceTick = 0; seen: Files? = null; tried: Tried? = null; met: agentic-sdk::WorkforceTick? = 0; }

    let open: List<worker-orders::Open> = agentic-sdk::open_work(parts.crew.workers, [], []);
    let one: agentic-sdk::CrewWorker? = first(filter(parts.crew.workers, |worker| worker.key == "k1"));
    let released: Bool = any(parts.crew.past, |past| past.key == "k1");
    let settled: Bool = released || one != null && one.reply != null;
    let files: Files = Files {
        ready: parts.site.ready, halted: valueIn(parts.site.halted, "KEY"), begun: valueIn(parts.site.started, "KEY"), gone: valueIn(parts.site.gone, "KEY"),
        ended: endedIn(parts.site.ended), waiting: parts.site.permit != null || parts.site.start != null || parts.site.stop != null,
    };
    /// The run whose worker has a process.
    let process: worker-orders::Key? = if parts.site.phase == Phase.running { valueIn(parts.site.started, "KEY") } else { null };
    let waits: worker-orders::Open? = first(filter(let.open, |entry| all(parts.places.orders, |order| order.key != entry.key)));
    /// The worker leaves its answer before it ends by itself.
    let left: Left? = if let.files.ended == null { null } else {
        Left {model: "code", used: 1, reply: if let.files.ended.result == "success" && let.files.ended.code == "exited" { seen(Seen.fits) } else { null }}
    };

    operation start(key: worker-orders::Key) {
        emit Asked {key: key, task: work(key == "k2"), at: state.clock};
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

    operation look() {
        update { seen: let.files };
    }

    operation act() {
        require state.seen != null else nothing-seen;
        emit Looked {files: state.seen, left: let.left, open: let.open, at: state.clock};
        emit Waits {one: let.waits, at: state.clock} when let.waits != null;
        update { seen: null };
    }

    operation write() {
        require parts.places.let.next != null else nothing-to-write;
        let next: Write = parts.places.let.next;
        let text = if next.text == null { next.key } else { next.text };
        let there: String? = if next.text == null { parts.site.order } else if next.path == "may/start-1" { parts.site.permit } else if next.path == "ask/start-1" { parts.site.start } else { parts.site.stop };
        emit Put {path: next.path, text: text};
        update { tried: Tried {path: next.path, foreign: there != null && there != text, failed: !parts.site.writable} };
    }

    operation save() {
        require state.tried != null else nothing-written;
        emit Wrote {path: state.tried.path, foreign: state.tried.foreign, failed: state.tried.failed, at: state.clock} when parts.places.let.next != null && parts.places.let.next.path == state.tried.path;
        update { tried: null };
    }

    operation wait(ticks: agentic-sdk::WorkforceTick) {
        require state.clock < 6 else enough;
        update { clock: state.clock + ticks };
    }

    #[restart(true)]
    operation kill() {
        update { seen: null, tried: null };
    }
}

/// Single courses of one run.
#[extends(Installed)]
system Placed {
    /// The kill comes between the written file and its save. The service writes again and finds its own text, or the unit has taken the file.
    scenario killedBeforeTheSave {
        step start(key: "k1");
        step look();
        step act() expect { parts.places.let.next == Write {place: 1, key: "k1", path: "may/order-k1", text: null}; };
        step write() expect { parts.site.order == "k1"; };
        step kill() expect { parts.places.let.next.path == "may/order-k1"; };
        step write();
        step save() expect { parts.places.let.next == Write {place: 1, key: "k1", path: "may/start-1", text: "KEY=k1\nTREE=copy-1\n"}; };
        step write() expect { parts.site.permit == "KEY=k1\nTREE=copy-1\n"; };
        step kill() expect { parts.places.let.next.path == "may/start-1"; };
        step site.take() refused(nothing-asked);
        step write();
        step save() expect { parts.places.let.next.path == "ask/start-1"; };
        step write();
        step site.take();
        step site.claim();
        step site.begin() expect { let.process == "k1"; parts.site.order == "k1"; };
        step kill();
        step write() expect { parts.site.start != null; };
        step save() expect { parts.places.let.next == null; };
        step look();
        step act() expect { let.one.end == null; len(parts.places.orders) == 1; };
        step site.fall(result: "success", code: "exited");
        step site.take() refused(nothing-asked);
        step site.note() expect { parts.site.order == null; };
        step look();
        step act() expect { match let.one.end { worker-orders::End.completed(result) => true, _ => false }; };
        step look();
        step act() expect { parts.places.orders[0].closed; };
        step look();
        step act() expect { len(parts.places.orders) == 1; };
        step site.take();
        step site.claim() expect { parts.site.phase == Phase.idle; };
        step look();
        step act() expect { parts.places.orders == []; };
        expect { parts.site.begun == ["k1"]; !parts.site.refused; }
    }

    /// The unit puts the key and the workspace into paths. No other form comes as far as a permit.
    scenario aNameIsNoPath {
        step start(key: "") refused(invalid);
        step start(key: "..") refused(invalid);
        step start(key: "../k1") refused(invalid);
        step start(key: "k1/k2") refused(invalid);
        step start(key: "k1\nTREE=copy-2") refused(invalid);
        step crew.start(key: "k1", task: workIn(""), at: 0) refused(invalid);
        step crew.start(key: "k1", task: workIn(".."), at: 0) refused(invalid);
        step crew.start(key: "k1", task: workIn("copy-1/.."), at: 0) refused(invalid);
        step crew.start(key: "k1", task: workIn("copy-1\nKEY=k2"), at: 0) refused(invalid);
        step crew.start(key: "k1", task: workIn("copy-1"), at: 0) expect { len(let.open) == 1; };
    }

    /// A second run waits for the place and gets it when the first one is saved. Its request does not reach the place before.
    scenario thePlaceIsUsedAgain {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step site.take();
        step site.claim();
        step site.begin();
        step start(key: "k2") refused(busy);
        step site.fall(result: "success", code: "exited");
        step site.note();
        step look();
        step act();
        step start(key: "k2");
        step look();
        step act() expect { map(parts.places.orders, |order| order.key) == ["k1"]; };
        step look();
        step act() expect { map(parts.places.orders, |order| order.key) == ["k2"]; };
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step site.take();
        step site.claim();
        step site.begin() expect { let.process == "k2"; };
        step look();
        step act() expect { len(let.open) == 1; };
        expect { parts.site.begun == ["k1", "k2"]; !parts.site.refused; }
    }

    /// The stop comes while the request stands. The unit that stops takes it away, and nothing begins.
    scenario stoppedBeforeTheUnitReadsIt {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step stop(key: "k1");
        step look();
        step act() expect { parts.places.let.next == Write {place: 1, key: "k1", path: "ask/stop-1", text: "KEY=k1\n"}; };
        step write();
        step kill();
        step write();
        step save();
        step site.clear();
        step site.take() refused(nothing-asked);
        step site.halt();
        step site.answer();
        step look();
        step act() expect { let.one.end == worker-orders::End.stopped; let.one.used == 0; let.one.measured; };
        step look();
        step act();
        step look();
        step act() expect { parts.places.orders == []; };
        expect { parts.site.begun == []; parts.site.order == null; }
    }

    /// The caller stops a worker that runs. The end is noted by the unit that sees it.
    scenario stoppedWhileItRuns {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step site.take();
        step site.claim();
        step site.begin();
        step stop(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step site.clear();
        step site.halt() expect { let.process == null; };
        step site.answer();
        step look();
        step act() expect { let.one.end == null; };
        step site.note();
        step look();
        step act() expect { let.one.end == worker-orders::End.stopped; };
        expect { parts.site.begun == ["k1"]; }
    }

    /// Somebody stops the unit from outside. The caller asked for no stop and reads `stopped`.
    scenario stoppedByAnother {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step site.take();
        step site.claim();
        step site.begin();
        step kill();
        step site.fall(result: "success", code: "killed");
        step site.note();
        step look();
        step act();
        expect { let.one.end == worker-orders::End.stopped; let.one.cause == null; !let.one.measured; }
    }

    /// The same with `KILL`. The end is noted, so nothing of the worker runs.
    scenario killedByAnother {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step site.take();
        step site.claim();
        step site.begin();
        step kill();
        step site.fall(result: "signal", code: "killed");
        step site.note();
        step look();
        step act();
        expect { let.one.end == worker-orders::End.stopped; let.one.cause == null; !let.one.measured; }
    }

    /// The process manager was killed with the worker. At its next start it finds the mark, and the worker reads `lost`.
    scenario theManagerWasKilled {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step site.take();
        step site.claim();
        step site.begin();
        step site.reboot();
        step look();
        step act() expect { let.one.end == worker-orders::End.lost; !let.one.measured; };
        step release(key: "k1");
        step look();
        step act();
        step look();
        step act() expect { parts.places.orders == []; };
        expect { parts.site.begun == ["k1"]; }
    }

    /// No unit answers. The place is reported by name, the end is unknown and the request is not written again.
    /// A late answer takes the fault away, and the run goes on to its end.
    scenario aSilentPlace {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save();
        step wait(ticks: 5);
        step look();
        step act() expect { let.one.end == null; parts.places.let.broken == []; };
        step wait(ticks: 1);
        step look();
        step act() expect { let.one.end == worker-orders::End.unknown; parts.places.let.broken == [Station {place: 1, ready: "start 1", fault: Fault.silent}]; };
        step release(key: "k1") refused(unfinished);
        step site.take();
        step site.claim();
        step site.begin();
        step look();
        step act() expect { parts.places.let.broken == []; };
        step site.fall(result: "success", code: "exited");
        step site.note();
        step look();
        step act() expect { match let.one.end { worker-orders::End.completed(result) => true, _ => false }; };
        expect { parts.site.begun == ["k1"]; }
    }

    /// The folder of the requests cannot be written. The place is reported by name, nothing begins, and the run ends without a cost.
    /// After the owner has repaired it and the units were started anew, the place takes runs again.
    scenario aPlaceThatCannotBeWritten {
        step site.lock(writable: false);
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save() expect { parts.places.let.broken == [Station {place: 1, ready: "start 1", fault: Fault.unwritable}]; parts.places.orders == []; };
        step look();
        step act() expect { let.one.end == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); let.one.used == 0; let.one.measured; };
        step site.lock(writable: true);
        step look();
        step act() expect { len(parts.places.let.broken) == 1; };
        step site.reboot();
        step look();
        step act() expect { parts.places.let.broken == []; };
        expect { parts.site.begun == []; }
    }

    /// The right to write goes away between the permit and the request. Nobody can say whether the run began, so it is not placed again.
    scenario theRequestCannotBeWritten {
        step start(key: "k1");
        step look();
        step act();
        step write();
        step save();
        step write();
        step save();
        step site.lock(writable: false);
        step write();
        step save() expect { len(parts.places.orders) == 1; parts.places.let.next == null; };
        step wait(ticks: 6);
        step look();
        step act() expect { let.one.end == worker-orders::End.unknown; map(parts.places.let.broken, |station| station.fault) == [Fault.unwritable]; };
        step stop(key: "k1");
        step look();
        step act() expect { parts.places.let.next == null; let.one.end == worker-orders::End.abandoned; };
        step site.lock(writable: true);
        step site.reboot();
        step look();
        step act() expect { parts.places.let.next.path == "ask/stop-1"; };
        step write();
        step save();
        step site.clear();
        step site.halt();
        step site.answer();
        step look();
        step act() expect { let.one.end == worker-orders::End.stopped; };
        expect { parts.site.begun == []; }
    }
}

/// Every order of a start, its files and its units, with a kill of the service between any two steps and one new start of the process manager.
#[extends(Installed)]
system PlacedStart {
    explore {
        actions: ["start", "look", "act", "write", "save", "kill", "site.take", "site.claim", "site.begin", "site.fall", "site.note", "site.reboot"];
        inputs: {start: {key: ["k1"]}, "site.fall": {result: ["success"], code: ["exited"]}};
    }

    property places-stay-valid { formula: "AG invariants"; }

    property a-key-begins-at-most-once {
        formula: "AG {len(set(parts.site.begun)) == len(parts.site.begun)}";
    }

    property the-permit-alone-is-enough {
        formula: "AG {!parts.site.refused}";
    }

    property a-seen-end-has-no-process {
        formula: "AG ({let.settled} -> AG {let.process != \"k1\"})";
    }

    property no-file-is-left-for-the-next-run {
        formula: "AG {(parts.places.orders != [] || !let.files.waiting) && all(parts.places.stations, |station| station.fault == null)}";
    }

    property a-running-worker-has-its-order {
        formula: "AG {let.process == null || parts.site.order == let.process}";
    }

    property no-order-stands-without-a-run {
        formula: "AG {parts.places.orders != [] || parts.site.order == null}";
    }

    property a-place-becomes-free {
        formula: "AG ({let.settled} -> EF {parts.places.orders == []})";
    }
}

/// The same with a stop of the caller at any moment. When the process manager dies between the request and the permit, nothing tells the service.
/// A stop settles that too.
#[extends(Installed)]
system PlacedStop {
    explore {
        actions: ["start", "stop", "look", "act", "write", "save", "kill", "site.take", "site.claim", "site.begin", "site.note", "site.clear", "site.halt", "site.answer", "site.reboot"];
        inputs: {start: {key: ["k1"]}, stop: {key: ["k1"]}};
    }

    property places-stay-valid { formula: "AG invariants"; }

    property a-key-begins-at-most-once {
        formula: "AG {len(set(parts.site.begun)) == len(parts.site.begun) && !parts.site.refused}";
    }

    property a-seen-end-has-no-process {
        formula: "AG ({let.settled} -> AG {let.process != \"k1\"})";
    }

    property no-file-is-left-for-the-next-run {
        formula: "AG {(parts.places.orders != [] || !let.files.waiting) && all(parts.places.stations, |station| station.fault != Fault.foreign)}";
    }

    property a-run-without-an-answer-is-stopped-or-lost {
        formula: "AG {!let.settled || let.one.end == worker-orders::End.stopped || let.one.end == worker-orders::End.lost}";
    }

    property every-run-can-be-ended {
        formula: "AG ({let.one != null} -> EF {let.settled})";
    }

    property a-running-worker-has-its-order {
        formula: "AG {let.process == null || parts.site.order == let.process}";
    }

    property no-order-stands-without-a-run {
        formula: "AG {parts.places.orders != [] || parts.site.order == null}";
    }

    property a-place-becomes-free {
        formula: "AG ({let.settled} -> EF {parts.places.orders == []})";
    }
}

/// A place that answers late or not at all, with a stop of the caller. No process manager starts anew here.
#[extends(Installed)]
system PlacedLate {
    explore {
        actions: ["start", "stop", "look", "act", "write", "save", "kill", "wait", "site.take", "site.claim", "site.begin", "site.note", "site.clear", "site.halt", "site.answer"];
        inputs: {start: {key: ["k1"]}, stop: {key: ["k1"]}, wait: {ticks: [6]}};
    }

    property places-stay-valid { formula: "AG invariants"; }

    property a-key-begins-at-most-once {
        formula: "AG {len(set(parts.site.begun)) == len(parts.site.begun) && !parts.site.refused}";
    }

    property a-seen-end-has-no-process {
        formula: "AG ({let.settled} -> AG {let.process != \"k1\"})";
    }

    property a-silent-place-reads-as-unknown {
        formula: "EF {let.one != null && let.one.end == worker-orders::End.unknown && len(parts.places.let.broken) == 1}";
    }

    property an-unknown-run-can-still-run {
        formula: "EF ({let.one != null && let.one.end == worker-orders::End.unknown} && EF {let.process == \"k1\"})";
    }

    property every-run-can-be-ended {
        formula: "AG ({let.one != null} -> EF {let.settled})";
    }

    property a-running-worker-has-its-order {
        formula: "AG {let.process == null || parts.site.order == let.process}";
    }

    property no-order-stands-without-a-run {
        formula: "AG {parts.places.orders != [] || parts.site.order == null}";
    }

    property a-place-becomes-free {
        formula: "AG ({let.settled} -> EF {parts.places.orders == []})";
    }
}

/// A service that needs a while to start. After a kill the clock runs on, and nothing of that time counts before the service has met a caller again.
#[extends(Installed)]
system PlacedSlow {
    #[override]
    #[restart(true)]
    operation kill() {
        update { seen: null, tried: null, met: null };
    }

    operation meet() {
        require state.met == null else met;
        update { met: state.clock };
    }

    /// The program starts a minute late and looks at once. The place had no time to answer, so it is not silent.
    /// From the first caller on the time counts.
    scenario aSlowStart {
        step start(key: "k1");
        step look();
        step act();
        step kill();
        step write();
        step save();
        step write();
        step save();
        step write();
        step save() expect { parts.places.orders[0].step == Step.asked; };
        step wait(ticks: 5);
        step wait(ticks: 60);
        step look();
        step act() expect { let.one.end == null; parts.places.let.broken == []; };
        step meet();
        step look();
        step act() expect { let.one.end == null; parts.places.let.broken == []; };
        step site.take();
        step site.claim();
        step site.begin();
        step look();
        step act() expect { let.one.end == null; parts.places.let.broken == []; parts.site.begun == ["k1"]; };
    }

    explore {
        actions: ["start", "look", "act", "write", "save", "kill", "meet", "wait", "site.take", "site.claim", "site.begin"];
        inputs: {start: {key: ["k1"]}, wait: {ticks: [6]}};
    }

    property places-stay-valid { formula: "AG invariants"; }

    property a-key-begins-at-most-once {
        formula: "AG {len(set(parts.site.begun)) == len(parts.site.begun) && !parts.site.refused}";
    }

    property no-place-becomes-silent-before-a-caller {
        formula: "AG ({state.met == null && all(parts.places.stations, |station| station.fault != Fault.silent)} -> AX {all(parts.places.stations, |station| station.fault != Fault.silent)})";
    }

    property a-place-can-be-silent-after-a-start {
        formula: "EF ({state.met == null && all(parts.places.stations, |station| station.fault != Fault.silent)} && EF {any(parts.places.stations, |station| station.fault == Fault.silent)})";
    }
}

fn quiet(ready: String?) -> Files {
    Files {ready: ready, halted: null, begun: null, gone: null, ended: null, waiting: false}
}

extend system Places {
    /// Two places take two runs. The third one waits, and a place that is not installed takes none.
    #[cases([{name: "three", params: {count: 3}}])]
    scenario oneRunInAPlace {
        step look(1, quiet("a"), null, [], 0, 0);
        step look(2, quiet("a"), null, [], 0, 0);
        step look(3, quiet(null), null, [], 0, 0) expect { let.broken == [Station {place: 3, ready: null, fault: null}]; };
        step look(4, quiet("a"), null, [], 0, 0) refused(no-place);
        step order("k1", "copy-1", 0);
        step order("k1", "copy-1", 0);
        step order("k2", "copy-2", 0);
        step order("k3", "copy-3", 0);
        expect { map(state.orders, |order| order.place) == [1, 2]; map(state.orders, |order| order.key) == ["k1", "k2"]; events == []; }
    }

    /// A place that is not installed is not waited for.
    #[cases([{name: "none", params: {}}, {name: "one", params: {count: 1}}])]
    scenario noPlaceIsInstalled {
        step look(1, quiet(null), null, [], 0, 0) when params.count != null;
        step order("k1", "copy-1", 7);
        expect { state.orders == []; map(events, |e| e.data.reply) == [worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable)]; map(events, |e| e.data.used) == [0]; }
    }

    /// Before the first look nobody knows whether a place is installed.
    #[cases([{name: "one", params: {count: 1}}])]
    scenario nothingWasLookedAt {
        step order("k1", "copy-1", 0);
        expect { state.orders == []; events == []; }
    }

    /// A stop of a run that never had a place needs no unit.
    #[cases([{name: "one", params: {count: 1}}])]
    scenario stoppedWithoutAPlace {
        step halt("k1", 3);
        expect { map(events, |e| e.data.reply) == [worker-orders::Reply.stopped]; map(events, |e| e.data.used) == [0]; }
    }

    /// The permit of an old store stands in place 1. The run goes to place 2, and nobody overwrites the old file.
    #[cases([{name: "two", params: {count: 2}}])]
    scenario anotherPlaceForTheRun {
        step look(1, quiet("a"), null, [], 0, 0);
        step look(2, quiet("a"), null, [], 0, 0);
        step order("k1", "copy-1", 0) expect { let.next.path == "may/order-k1"; };
        step wrote("may/order-k1", false, false, 0) expect { let.next.path == "may/start-1"; };
        step wrote("may/start-2", false, false, 0) refused(not-asked);
        step wrote("may/start-1", true, false, 0) expect { state.orders == []; let.broken == [Station {place: 1, ready: "a", fault: Fault.foreign}]; };
        step order("k1", "copy-1", 1) expect { let.next.path == "may/order-k1"; };
        step wrote("may/order-k1", false, false, 1) expect { let.next.path == "may/start-2"; };
        step wrote("may/start-2", false, false, 1);
        expect { let.next.path == "ask/start-2"; }
    }
}

/// How the words of the process manager and what the worker left become one answer.
system EndOfAUnit {
    query read(result: String, code: String, left: worker-orders::Reply?, memory: Bool) -> worker-orders::Reply {
        replyFor(endedIn("KEY=k1\nRESULT=" + input.result + "\nCODE=" + input.code + "\n"), input.left, input.memory)
    }

    query note(text: String?) -> Ended? { endedIn(input.text) }

    scenario oneAnswer {
        step read("success", "exited", seen(Seen.fits), true) expect { result == seen(Seen.fits); };
        step read("signal", "killed", seen(Seen.fits), true) expect { result == seen(Seen.fits); };
        step read("success", "killed", null, true) expect { result == worker-orders::Reply.stopped; };
        step read("signal", "killed", null, true) expect { result == worker-orders::Reply.stopped; };
        step read("oom-kill", "killed", null, true) expect { result == worker-orders::Reply.limited("memory"); };
        step read("oom-kill", "killed", null, false) expect { result == worker-orders::Reply.exited; };
        step read("timeout", "killed", null, true) expect { result == worker-orders::Reply.failed(worker-orders::WorkerFailure.timeout); };
        step read("exit-code", "exited", worker-orders::Reply.failed(worker-orders::WorkerFailure.outputLimit), true) expect { result == worker-orders::Reply.failed(worker-orders::WorkerFailure.outputLimit); };
        step read("exit-code", "exited", null, true) expect { result == worker-orders::Reply.exited; };
    }

    /// A note that is empty, half written or not clear is no end.
    scenario halfANote {
        step note(null) expect { result == null; };
        step note("") expect { result == null; };
        step note("KEY=k1\nRESULT=success\n") expect { result == null; };
        step note("KEY=k1\nKEY=k2\nRESULT=success\nCODE=exited\n") expect { result == null; };
        step note("KEY=k1\nRESULT=success\nCODE=exited\n") expect { result == Ended {key: "k1", result: "success", code: "exited"}; };
    }
}
