systems 2

package runtime;

use agentic-sdk;

/// Only the run ID comes from a client. Omit prompts, replies, paths, request IDs and tool arguments.
enum RunState { running, paused, blocked, completed, failed, cancelled }

struct RunSummary {
    run: agentic-sdk::RunId;
    backend: Backend;
    revision: Revision;
    state: RunState;
    stage: Stage;
    action: Action?;
    modelTurns: Int;
    toolReplies: Int;
    verified: Bool;
    unresolved: Bool;
}

struct RunPage {
    runs: List<RunSummary>;
    next: agentic-sdk::RunId?;
}

fn runState(snapshot: Status) -> RunState {
    if snapshot.metrics.phase == agentic-sdk::AgentRunPhase.cancelled { RunState.cancelled }
    else if snapshot.metrics.phase == agentic-sdk::AgentRunPhase.failed { RunState.failed }
    else if snapshot.metrics.phase == agentic-sdk::AgentRunPhase.completed { RunState.completed }
    else if snapshot.unresolved != null { RunState.blocked }
    else if snapshot.mode == Mode.paused { RunState.paused }
    else { RunState.running }
}

fn summaryOf(snapshot: Status) -> RunSummary {
    RunSummary {
        run: snapshot.run,
        backend: snapshot.setup.backend,
        revision: snapshot.revision,
        state: runState(snapshot),
        stage: snapshot.stage,
        action: if snapshot.pending == null { null } else { snapshot.pending.action },
        modelTurns: snapshot.metrics.modelTurns,
        toolReplies: snapshot.metrics.toolReplies,
        verified: snapshot.verified,
        unresolved: snapshot.unresolved != null,
    }
}

#[operations([list, status])]
#[signatures({
    list: {kind: query, input: {after: agentic-sdk::RunId?}, returns: RunPage, refuses: [invalid-cursor]},
    status: {kind: query, input: {run: agentic-sdk::RunId}, returns: RunSummary, refuses: [invalid-request, unknown-run]},
})]
contract RunDirectory {}

/// The authenticated host supplies an ordered page of committed snapshots from the owner's store.
system Directory {
    port directory: offers RunDirectory;
    params {
        snapshots: List<Status> = [];
        more: Bool = false;
    }

    query list(after: agentic-sdk::RunId?) -> RunPage {
        require after == null || validName(after) else invalid-cursor;
        let rows: List<RunSummary> = map(params.snapshots, |s| summaryOf(s));
        RunPage {runs: rows, next: if params.more && len(rows) > 0 { last(rows).run } else { null }}
    }

    query status(run: agentic-sdk::RunId) -> RunSummary {
        require validName(run) else invalid-request;
        let found = first(filter(params.snapshots, |s| s.run == run));
        require found != null else unknown-run;
        summaryOf(found)
    }

    scenario emptyDirectory {
        step list(null) expect { result.runs == []; result.next == null; };
        step list("../run") refused(invalid-cursor);
        step status("r") refused(unknown-run);
        step status("r\n") refused(invalid-request);
    }
}

enum ReadOp { list, status }

struct ListRuns {
    op: ReadOp;
    after: agentic-sdk::RunId?;
}

struct ReadRun {
    op: ReadOp;
    run: agentic-sdk::RunId;
}

system DirectoryClient {
    port remote: requires RunDirectory;

    query list(after: agentic-sdk::RunId?) -> ListRuns {
        ListRuns {op: ReadOp.list, after: after}
    }

    query status(run: agentic-sdk::RunId) -> ReadRun {
        ReadRun {op: ReadOp.status, run: run}
    }

    scenario requests {
        step list(null) expect { result == ListRuns {op: ReadOp.list, after: null}; };
        step list("a") expect { result == ListRuns {op: ReadOp.list, after: "a"}; };
        step status("b") expect { result == ReadRun {op: ReadOp.status, run: "b"}; };
    }
}

extend system RecordedRun {
    scenario overviewFollowsCommittedProgress {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", true);
        step snapshot(7) expect {
            summaryOf(result) == RunSummary {
                run: "r", backend: Backend.recorded, revision: 1, state: RunState.paused, stage: Stage.ready,
                action: Action.baseline, modelTurns: 1, toolReplies: 0, verified: false, unresolved: false,
            };
        };
        step resume(7, "continue", 1, false);
        step advance();
        step snapshot(7) expect { summaryOf(result).state == RunState.running; summaryOf(result).stage == Stage.dispatched; };
        step lost(ticketFor("r", 1, Action.baseline).call);
        step snapshot(7) expect { summaryOf(result).state == RunState.blocked; summaryOf(result).unresolved; };
        step cancel(7, "end", 4);
        step snapshot(7) expect { summaryOf(result).state == RunState.cancelled; summaryOf(result).unresolved; summaryOf(result).action == null; };
    }
}
