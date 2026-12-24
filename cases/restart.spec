systems 2

/// Host supplies the two process traces. Keep only the public identifiers
/// needed to check the restart. Record contents never enter this system.
enum ServiceKind { resident, dispatch, worker, rehearsal }
enum MoveResult { moved, answered, refused }

type RecordKey = String;
type OperationName = String;

struct HostStep {
    step: Int;
    instance: RecordKey;
    event: OperationName;
    at: Time;
    run: agentic-sdk::RunId?;
    version: Int?;
}

struct RunSignal {
    step: Int;
    event: OperationName;
    cause: OperationName;
    run: agentic-sdk::RunId;
}

struct RecordChange {
    id: RecordKey;
    removed: Bool;
}

struct ProcessTrace {
    workers: List<RecordChange>;
    loaded: List<RecordKey>;
    steps: List<HostStep>;
    signals: List<RunSignal>;
    refusals: List<String>;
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

/// The first process hears five right answers, the second one the other fifteen. The two repeated starts in the second one make no new worker.
/// The last three starts ask for too long a task, for a tool that the role does not have and for a known key with another content. No other step of the two processes is refused.
fn resumedCrew(first: ProcessTrace, second: ProcessTrace) -> Bool {
    let users = "workforce::rehearsal";
    let crew = users + ".service.crew";
    contains(second.loaded, users) && contains(second.loaded, crew)
        && occurrences(first, users, "hear") == 5 && occurrences(second, users, "hear") == 15
        && occurrences(first, crew, "start") == 2 && occurrences(second, crew, "start") == 2
        && occurrences(first, users, "complete") == 0 && occurrences(second, users, "complete") == 1
        && len(first.refusals) == 0 && second.refusals == ["over-duration", "tool-not-allowed", "conflict"]
}

fn runs(trace: ProcessTrace, event: OperationName) -> List<agentic-sdk::RunId> {
    map(filter(trace.signals, |s| s.event == event), |s| s.run)
}

/// Host logs the logical worker part on a delivered finish. The corresponding
/// key is present in the record deletion. Check both for each process.
fn workerLifecycle(trace: ProcessTrace) -> Bool {
    let path = "resident.schedule.fleet.workers";
    let jobs = filter(trace.signals, |s| s.event == "Assigned");
    let done = filter(trace.signals, |s| s.event == "Finished");
    let starts = filter(trace.steps, |s| s.instance == path && s.event == "start");
    let finishes = filter(trace.steps, |s| s.instance == path && s.event == "finish");
    let created = map(filter(trace.workers, |r| !r.removed), |r| r.id);
    let retired = map(filter(trace.workers, |r| r.removed), |r| r.id);
    len(starts) == len(jobs) && len(finishes) == len(done)
        && all(range(0, len(jobs)), |i| starts[i].run == jobs[i].run && starts[i].step == jobs[i].step)
        && all(range(0, len(done)), |i| finishes[i].step == done[i].step)
        && len(created) == len(jobs) && len(retired) == len(done)
        && set(created) == set(map(jobs, |job| path + "." + job.run))
        && set(retired) == set(map(done, |job| path + "." + job.run))
}

fn resumedTeam(first: ProcessTrace, second: ProcessTrace) -> Bool {
    let steps = first.steps + second.steps;
    let jobs = runs(first, "Assigned");
    let started = jobs + runs(second, "Assigned");
    let returned = runs(second, "Finished");
    let done = runs(first, "Finished") + returned;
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
        && len(set(started)) == len(started) && workerLifecycle(first) && workerLifecycle(second)
        && len(done) + 1 == len(started) && all(range(0, len(done)), |i| done[i] == started[i])
        && len(set(due)) == len(due) && len(started) == 1 + len(due)
        && len(versions) == 1 + len(due) + count(steps, |s| s.event == "missed")
        && all(range(0, len(versions)), |i| versions[i].version == i + 1)
}

system RestartAudit {
    state {
        writes: Int = 0;
        pending: Int = 0;
        workers: List<RecordChange> = [];
        found: List<RecordKey> = [];
        steps: List<HostStep> = [];
        signals: List<RunSignal> = [];
        refusals: List<String> = [];
        first: ProcessTrace? = null;
    }
    let trace: ProcessTrace = ProcessTrace {workers: state.workers, loaded: state.found, steps: state.steps, signals: state.signals, refusals: state.refusals};

    operation rec_commit(writes: Int, conflict: String, failure: String, unknown: Bool) {
        require conflict == "" && failure == "" && !unknown else uncertain;
        require writes == state.pending else wrong-count;
        update { writes: state.writes + writes, pending: 0 };
    }

    operation rec_stage(collection: String, id: RecordKey, delete: Bool) {
        require collection == "instances" else wrong-store;
        let worker = matches_regex(id, "^resident[.]schedule[.]fleet[.]workers[.].+$");
        let change = RecordChange {id: id, removed: delete};
        update { pending: state.pending + 1, workers: if worker { append(state.workers, change) } else { state.workers } };
    }

    operation rec_get(collection: String, id: RecordKey, found: Bool, failure: String) {
        require collection == "instances" && failure == "" else failed-read;
        let restored = found && state.writes == 0 && state.pending == 0;
        update { found: if restored { append(state.found, id) } else { state.found } };
    }

    operation observed(step: Int, instance: RecordKey, event: OperationName, outcome: MoveResult, at: Time, run: agentic-sdk::RunId?, version: Int?, refusal: String?) {
        require outcome == if refusal == null { MoveResult.moved } else { MoveResult.refused } else unexpected;
        let row = HostStep {step: step, instance: instance, event: event, at: at, run: run, version: version};
        update {
            steps: if refusal == null { append(state.steps, row) } else { state.steps },
            refusals: if refusal == null { state.refusals } else { append(state.refusals, refusal) },
        };
    }

    operation signalled(step: Int, event: OperationName, cause: OperationName, run: agentic-sdk::RunId) {
        update { signals: append(state.signals, RunSignal {step: step, event: event, cause: cause, run: run}) };
    }

    operation restart() {
        require state.first == null && state.pending == 0 && state.writes > 0 && len(state.steps) > 0 else incomplete;
        update { first: trace, writes: 0, workers: [], found: [], steps: [], signals: [], refusals: [] };
    }

    operation verify(service: ServiceKind) {
        let first = state.first;
        require first != null && state.pending == 0 && state.writes > 0 && len(state.steps) > 0 else incomplete;
        require first.steps[len(first.steps) - 1].step < state.steps[0].step else reset;
        require service == ServiceKind.rehearsal || len(first.refusals) + len(state.refusals) == 0 else refused;
        require match service {
            ServiceKind.resident => resumedTeam(first, trace),
            ServiceKind.worker => resumedWorker(first, trace),
            ServiceKind.dispatch => resumedDispatch(first, trace),
            ServiceKind.rehearsal => resumedCrew(first, trace),
        } else wrong-resume;
        update {};
    }

    scenario originalReads {
        step rec_get("instances", "before", true, "");
        step rec_get("instances", "absent", false, "");
        step rec_stage("instances", "pending", false);
        step rec_get("instances", "pending", true, "");
        step rec_commit(1, "", "", false);
        step rec_get("instances", "written", true, "");
        step observed(1, "responder", "advance", MoveResult.moved, 0, null, null, null);
        step restart();
        step expect { state.first.loaded == ["before"]; state.found == []; };
        step rec_get("instances", "resumed", true, "");
        step rec_stage("instances", "replacement", false);
        step rec_commit(1, "", "", false);
        step rec_get("instances", "replacement", true, "");
        expect { state.found == ["resumed"]; }
    }

    scenario workerCompletion {
        step signalled(1, "Assigned", "due", "job");
        step observed(1, "resident.schedule.fleet.workers", "start", MoveResult.moved, 0, "job", null, null);
        step rec_stage("instances", "resident.schedule.fleet.workers.job", false);
        step rec_commit(1, "", "", false);
        step expect { workerLifecycle(trace); };
        step signalled(2, "Finished", "complete", "job");
        step rec_stage("instances", "resident.schedule.fleet.workers.job", true);
        step rec_commit(1, "", "", false);
        step expect { !workerLifecycle(trace); };
        step observed(2, "resident.schedule.fleet.workers", "finish", MoveResult.moved, 1, null, null, null);
        expect { workerLifecycle(trace); }
    }

    scenario incompleteProcess {
        step rec_commit(1, "", "", true) refused(uncertain);
        step rec_commit(1, "", "", false) refused(wrong-count);
        step rec_get("instances", "responder", true, "unavailable") refused(failed-read);
        step rec_commit(0, "", "", false);
        step restart() refused(incomplete);
        step rec_stage("instances", "responder", false);
        step rec_commit(1, "", "", false);
        step observed(1, "responder", "advance", MoveResult.moved, 0, null, null, null);
        step restart();
        step verify(ServiceKind.worker) refused(incomplete);
        step rec_stage("instances", "responder", false);
        step rec_commit(1, "", "", false);
        step observed(1, "responder", "advance", MoveResult.moved, 1, null, null, null);
        step verify(ServiceKind.worker) refused(reset);
    }

    /// Only the rehearsal expects a refused step. Every other program is refused with one.
    scenario refusedStep {
        step observed(1, "responder", "advance", MoveResult.refused, 0, null, null, null) refused(unexpected);
        step observed(1, "responder", "advance", MoveResult.moved, 0, null, null, "over-duration") refused(unexpected);
        step observed(1, "responder", "advance", MoveResult.moved, 0, null, null, null);
        step rec_stage("instances", "responder", false);
        step rec_commit(1, "", "", false);
        step restart();
        step observed(2, "responder", "advance", MoveResult.moved, 0, null, null, null);
        step observed(3, "responder", "start", MoveResult.refused, 0, null, null, "over-duration") expect { len(state.steps) == 1; state.refusals == ["over-duration"]; };
        step rec_stage("instances", "responder", false);
        step rec_commit(1, "", "", false);
        step verify(ServiceKind.worker) refused(refused);
        step verify(ServiceKind.rehearsal) refused(wrong-resume);
    }
}

instance audit {
    system: RestartAudit;
}
