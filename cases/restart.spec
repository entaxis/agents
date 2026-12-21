systems 2

use agents;

/// Host supplies the two process traces. Keep only the public identifiers
/// needed to check the restart. Record contents never enter this system.
enum ServiceKind { resident, dispatch, worker }
enum MoveResult { moved, answered, refused }

type RecordKey = String;
type OperationName = String;

struct HostStep {
    step: Int;
    instance: RecordKey;
    event: OperationName;
    at: Time;
    run: agents::RunId?;
    version: Int?;
}

struct RunSignal {
    event: OperationName;
    cause: OperationName;
    run: agents::RunId;
}

struct ProcessTrace {
    loaded: List<RecordKey>;
    steps: List<HostStep>;
    signals: List<RunSignal>;
}

fn occurrences(trace: ProcessTrace, key: RecordKey, event: OperationName) -> Int {
    count(trace.steps, |s| s.instance == key && s.event == event)
}

fn resumedWorker(first: ProcessTrace, second: ProcessTrace) -> Bool {
    let owner = "responder.desk.worker.bot.session";
    contains(second.loaded, "responder.desk.inbox") && contains(second.loaded, owner)
        && contains(second.loaded, owner + ".agent")
        && occurrences(first, owner, "missingCharge") == 1
        && occurrences(second, owner, "settle") == 2
        && occurrences(second, "responder.desk.inbox", "finish") == 1
        && all(second.steps, |s| s.event != "start" && s.event != "claim")
}

fn resumedDispatch(first: ProcessTrace, second: ProcessTrace) -> Bool {
    let outbox = "delivery.support.outbox";
    contains(second.loaded, "delivery.support.inbox") && contains(second.loaded, outbox)
        && occurrences(first, outbox, "issue") == 2
        && all(first.steps, |s| s.event != "record" && s.event != "returned" && s.event != "audit")
        && all(second.steps, |s| s.event != "reserve" && s.event != "issue" && s.event != "confirm")
        && occurrences(second, outbox, "record") == 2 && occurrences(second, outbox, "returned") == 2
        && occurrences(second, "delivery.support", "audit") == 1
}

fn runs(trace: ProcessTrace, event: OperationName) -> List<agents::RunId> {
    map(filter(trace.signals, |s| s.event == event), |s| s.run)
}

fn resumedTeam(first: ProcessTrace, second: ProcessTrace) -> Bool {
    let steps = first.steps + second.steps;
    let jobs = runs(first, "Assigned");
    let started = jobs + runs(second, "Assigned");
    let returned = runs(second, "Finished");
    let done = runs(first, "Finished") + returned;
    let calls = filter(steps, |s| s.event == "start");
    let due = map(filter(steps, |s| s.event == "due"), |s| s.at);
    let versions = filter(steps, |s| s.version != null);
    let inbox = "resident.schedule.source";
    len(jobs) >= 3 && len(returned) > 0 && jobs[len(jobs) - 1] == returned[0]
        && contains(second.loaded, "resident.schedule.fleet.workers." + returned[0])
        && contains(second.loaded, inbox)
        && count(steps, |s| s.event == "activate") == 1 && count(steps, |s| s.event == "claim") == 1
        && count(steps, |s| s.instance == inbox && s.event == "finish") == 1
        && count(steps, |s| s.instance == inbox && s.event == "receive") > 1
        && map(filter(first.signals + second.signals, |s| s.event == "Assigned" && s.cause == "receive"), |s| s.run) == [started[0]]
        && len(set(started)) == len(started) && len(started) == len(calls)
        && all(range(0, len(calls)), |i| calls[i].run == started[i])
        && len(done) + 1 == len(started) && all(range(0, len(done)), |i| done[i] == started[i])
        && len(set(due)) == len(due) && len(started) == 1 + len(due)
        && len(versions) == 1 + len(due) + count(steps, |s| s.event == "missed")
        && all(range(0, len(versions)), |i| versions[i].version == i + 1)
}

system RestartAudit {
    state {
        writes: Int = 0;
        found: List<RecordKey> = [];
        steps: List<HostStep> = [];
        signals: List<RunSignal> = [];
        first: ProcessTrace? = null;
    }
    let trace: ProcessTrace = ProcessTrace {loaded: state.found, steps: state.steps, signals: state.signals};

    operation saved(writes: Int, conflict: String, failure: String, unknown: Bool) {
        require conflict == "" && failure == "" && !unknown && writes >= 0 else uncertain;
        update { writes: state.writes + writes };
    }

    operation loaded(id: RecordKey, found: Bool) {
        update { found: if found { append(state.found, id) } else { state.found } };
    }

    operation observed(step: Int, instance: RecordKey, event: OperationName, outcome: MoveResult, at: Time, run: agents::RunId?, version: Int?) {
        require outcome == MoveResult.moved else refused;
        let row = HostStep {step: step, instance: instance, event: event, at: at, run: run, version: version};
        update { steps: append(state.steps, row) };
    }

    operation signalled(event: OperationName, cause: OperationName, run: agents::RunId) {
        update { signals: append(state.signals, RunSignal {event: event, cause: cause, run: run}) };
    }

    operation restart() {
        require state.first == null && state.writes > 0 && len(state.steps) > 0 else incomplete;
        update { first: trace, writes: 0, found: [], steps: [], signals: [] };
    }

    operation verify(service: ServiceKind) {
        let first = state.first;
        require first != null && state.writes > 0 && len(state.steps) > 0 else incomplete;
        require first.steps[len(first.steps) - 1].step < state.steps[0].step else reset;
        require match service {
            ServiceKind.resident => resumedTeam(first, trace),
            ServiceKind.worker => resumedWorker(first, trace),
            ServiceKind.dispatch => resumedDispatch(first, trace),
        } else wrong-resume;
        update {};
    }

    scenario incompleteProcess {
        step saved(1, "", "", true) refused(uncertain);
        step saved(0, "", "", false);
        step restart() refused(incomplete);
        step saved(1, "", "", false);
        step observed(1, "responder", "advance", MoveResult.moved, 0, null, null);
        step restart();
        step verify(ServiceKind.worker) refused(incomplete);
        step saved(1, "", "", false);
        step observed(1, "responder", "advance", MoveResult.moved, 1, null, null);
        step verify(ServiceKind.worker) refused(reset);
    }
}

instance audit {
    system: RestartAudit;
}
