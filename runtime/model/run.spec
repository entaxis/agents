systems 2

package runtime;

use agentic-sdk;

type RequestId = String;
type Revision = Int;
type Principal = Int;

enum Workspace { memory }
enum Role { coder }
enum Backend { recorded }
enum Mode { paused, continuous, single }
enum Stage { ready, dispatched, received }
enum Action { baseline, checkBaseline, propose, stage, verify, checkPatch, finish }
enum EventKind { started, resumed, cancelled, dispatched, received, applied, uncertain, reconciled }

struct Setup {
    revision: Revision;
    role: Role;
    workspace: Workspace;
    backend: Backend;
    profile: agentic-sdk::AgentProfile;
    prompt: agentic-sdk::UserPrompt;
    suite: agentic-sdk::SuiteRevision;
    candidate: agentic-sdk::RetryRule;
}

fn codingSetup() -> Setup {
    Setup {
        revision: 1,
        role: Role.coder,
        workspace: Workspace.memory,
        backend: Backend.recorded,
        profile: agentic-sdk::AgentProfile {
            model: "recorded/retry-v1",
            instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
            tools: [agentic-sdk::Tool.proposePatch, agentic-sdk::Tool.retryMatrix],
            maxTurns: 4,
        },
        prompt: "Retry a 503 once. Never retry a 404.",
        suite: 1,
        candidate: agentic-sdk::RetryRule.first503,
    }
}

struct Ticket {
    run: agentic-sdk::RunId;
    turn: agentic-sdk::Turn;
    action: Action;
    call: agentic-sdk::CallId;
    attempt: agentic-sdk::CheckAttempt;
}

struct Observation {
    ticket: Ticket;
    receipt: agentic-sdk::CheckReceipt?;
    change: agentic-sdk::Patch?;
    patch: agentic-sdk::PatchRef?;
    answer: agentic-sdk::ModelAnswer?;
}

struct RunEvent {
    cursor: Revision;
    kind: EventKind;
    request: RequestId?;
    ticket: Ticket?;
}

struct Status {
    run: agentic-sdk::RunId;
    revision: Revision;
    setup: Setup;
    mode: Mode;
    stage: Stage;
    pending: Ticket?;
    unresolved: Ticket?;
    metrics: agentic-sdk::RunMetrics;
    change: agentic-sdk::Patch?;
    checks: List<agentic-sdk::CheckReceipt>;
    verified: Bool;
    answer: agentic-sdk::ModelAnswer?;
}

struct Checkpoint {
    owner: Principal;
    status: Status;
    events: List<RunEvent>;
    observed: Observation?;
    history: List<agentic-sdk::SessionExchange>;
    pending: agentic-sdk::Call?;
}

fn validName(name: String) -> Bool {
    matches_regex(name, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

fn checking(action: Action) -> Bool {
    action == Action.checkBaseline || action == Action.checkPatch
}

fn nextAction(phase: agentic-sdk::AgentRunPhase, turn: agentic-sdk::Turn) -> Action? {
    if phase == agentic-sdk::AgentRunPhase.waitingModel {
        if turn == 1 { Action.baseline } else if turn == 2 { Action.propose } else if turn == 3 { Action.verify } else { Action.finish }
    } else if phase == agentic-sdk::AgentRunPhase.waitingTool {
        if turn == 1 { Action.checkBaseline } else if turn == 2 { Action.stage } else { Action.checkPatch }
    } else { null }
}

fn ticketFor(run: agentic-sdk::RunId, turn: agentic-sdk::Turn, action: Action) -> Ticket {
    Ticket {
        run: run, turn: turn, action: action, attempt: 1,
        call: if checking(action) { agentic-sdk::retry_call(run, turn) } else { sha256(run + "\n" + str(turn) + "\n" + str(action)) },
    }
}

fn checked(call: agentic-sdk::Call) -> agentic-sdk::CheckReceipt? {
    match call {
        agentic-sdk::Call.retryMatrix(invocation) => agentic-sdk::run_checks(invocation),
        _ => null,
    }
}

fn staged(call: agentic-sdk::Call, setup: Setup) -> agentic-sdk::PatchRef? {
    if call == agentic-sdk::Call.proposePatch(agentic-sdk::retry_patch(setup.candidate)) { agentic-sdk::PatchRef {id: "p7"} } else { null }
}

fn observe(ticket: Ticket, setup: Setup, pending: agentic-sdk::Call?, passed: Bool) -> Observation {
    Observation {
        ticket: ticket,
        receipt: if checking(ticket.action) && pending != null { checked(pending) } else { null },
        change: if ticket.action == Action.propose { agentic-sdk::retry_patch(setup.candidate) } else { null },
        patch: if ticket.action == Action.stage && pending != null { staged(pending, setup) } else { null },
        answer: if ticket.action == Action.finish {
            if passed { "Retry the first 503. Stop on a repeated 503 or a 404. Ready for review." } else { "Checks failed." }
        } else { null },
    }
}

fn progress(stage: Stage) -> Stage {
    match stage {
        Stage.ready => Stage.dispatched,
        Stage.dispatched => Stage.received,
        Stage.received => Stage.ready,
    }
}

fn eventKind(stage: Stage) -> EventKind {
    match stage {
        Stage.ready => EventKind.dispatched,
        Stage.dispatched => EventKind.received,
        Stage.received => EventKind.applied,
    }
}

/// The owner supplies a versioned setup. All dispatch and observation data is inert.
system RecordedRun {
    params {
        setup: Setup = codingSetup();
    }

    part agent: agentic-sdk::ConversationSession {
        model: params.setup.profile.model,
        instructions: params.setup.profile.instructions,
        tools: params.setup.profile.tools,
        max_turns: params.setup.profile.maxTurns,
    };

    state {
        owner: Principal? = null;
        mode: Mode = Mode.paused;
        stage: Stage = Stage.ready;
        observed: Observation? = null;
        unresolved: Ticket? = null;
        events: List<RunEvent> = [];
    }

    let revision: Revision = len(state.events);
    let agentPhase: agentic-sdk::AgentRunPhase = parts.agent.phase;
    let turn: agentic-sdk::Turn = len(parts.agent.history) + 1;
    let action: Action? = nextAction(agentPhase, turn);
    let active: Bool = action != null;
    let runnable: Bool = active && state.unresolved == null && state.mode != Mode.paused;
    let ticket: Ticket? = if active { ticketFor(parts.agent.run, turn, action) } else { null };
    let patch: agentic-sdk::Patch? = if len(parts.agent.history) >= 2 { agentic-sdk::retry_patch(params.setup.candidate) } else { null };
    let verified: Bool = len(parts.agent.checks) == 2 && patch != null
        && parts.agent.checks[0] == agentic-sdk::run_checks(agentic-sdk::retry_invocation(parts.agent.run, 1, agentic-sdk::PatchRef {id: "base"}, agentic-sdk::RetryRule.httpError))
        && parts.agent.checks[1] == agentic-sdk::run_checks(agentic-sdk::retry_invocation(parts.agent.run, 3, agentic-sdk::PatchRef {id: "p7"}, params.setup.candidate))
        && agentic-sdk::grade(parts.agent.checks[0].results) == agentic-sdk::CheckResult.fail
        && agentic-sdk::grade(parts.agent.checks[1].results) == agentic-sdk::CheckResult.pass
        && parts.agent.history[1] == agentic-sdk::SessionExchange {
            call: agentic-sdk::Call.proposePatch(patch), reply: agentic-sdk::ToolReply.proposePatch(agentic-sdk::PatchRef {id: "p7"}),
        };
    let applying: Bool = state.stage == Stage.received;
    let outstanding: Ticket? = if state.stage == Stage.dispatched { ticket } else { null };
    let status: Status? = if state.owner == null { null } else {
        Status {
            run: parts.agent.run,
            revision: revision,
            setup: params.setup,
            mode: state.mode,
            stage: state.stage,
            pending: ticket,
            unresolved: state.unresolved,
            metrics: parts.agent.let.metrics,
            change: patch,
            checks: parts.agent.checks,
            verified: verified,
            answer: parts.agent.answer,
        }
    };
    let checkpoint: Checkpoint? = if state.owner == null { null } else {
        Checkpoint {
            owner: state.owner,
            status: status,
            events: state.events,
            observed: state.observed,
            history: parts.agent.history,
            pending: parts.agent.pending,
        }
    };

    invariant (state.owner == null) == (agentPhase == agentic-sdk::AgentRunPhase.idle);
    invariant (state.observed != null) == applying;
    invariant state.observed == null || state.observed.ticket == ticket;
    invariant state.stage == Stage.ready || active;
    invariant state.unresolved == null || state.mode == Mode.paused && (state.unresolved == ticket || agentPhase == agentic-sdk::AgentRunPhase.cancelled);
    invariant active || state.mode == Mode.paused;
    invariant revision == 0 || state.events[revision - 1].cursor == revision;
    invariant len(parts.agent.history) <= 3;

    event Started { run: agentic-sdk::RunId; prompt: agentic-sdk::UserPrompt; }
    event CheckRequested { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; patch: agentic-sdk::PatchRef; rule: agentic-sdk::RetryRule; }
    event ChecksReported { receipt: agentic-sdk::CheckReceipt; }
    event PatchRequested { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; change: agentic-sdk::Patch; }
    event PatchReported { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; patch: agentic-sdk::PatchRef; }
    event Finished { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; text: agentic-sdk::ModelAnswer; }
    event Cancelled { run: agentic-sdk::RunId; }

    deliver {
        Started: [agent.start];
        CheckRequested: [agent.requestChecks];
        ChecksReported: [agent.reportChecks];
        PatchRequested: [agent.requestPatch];
        PatchReported: [agent.reportPatch];
        Finished: [agent.finish];
        Cancelled: [agent.cancel];
    }

    operation start(owner: Principal, request: RequestId, expected: Revision, run: agentic-sdk::RunId, prompt: agentic-sdk::UserPrompt, paused: Bool) {
        require state.owner == null else already-started;
        require expected == 0 else stale;
        require owner >= 0, validName(request), validName(run) else invalid-request;
        require params.setup == codingSetup() else unsupported-setup;
        require prompt == params.setup.prompt else unsupported-prompt;
        emit Started {run: run, prompt: prompt};
        update {
            owner: owner,
            mode: if paused { Mode.paused } else { Mode.continuous },
            events: [RunEvent {cursor: 1, kind: EventKind.started, request: request, ticket: null}],
        };
    }

    operation resume(owner: Principal, request: RequestId, expected: Revision, single: Bool) {
        require state.owner == owner else denied;
        require validName(request) else invalid-request;
        require all(state.events, |entry| entry.request != request) else used-request;
        require expected == revision else stale;
        require active, state.mode == Mode.paused else not-paused;
        require state.unresolved == null else needs-reconciliation;
        update {
            mode: if single { Mode.single } else { Mode.continuous },
            events: append(state.events, RunEvent {cursor: revision + 1, kind: EventKind.resumed, request: request, ticket: ticket}),
        };
    }

    operation cancel(owner: Principal, request: RequestId, expected: Revision) {
        require state.owner == owner else denied;
        require validName(request) else invalid-request;
        require all(state.events, |entry| entry.request != request) else used-request;
        require expected == revision else stale;
        require active else inactive;
        emit Cancelled {run: parts.agent.run};
        update {
            mode: Mode.paused,
            stage: Stage.ready,
            observed: null,
            unresolved: outstanding,
            events: append(state.events, RunEvent {cursor: revision + 1, kind: EventKind.cancelled, request: request, ticket: ticket}),
        };
    }

    // The operator can interrupt autonomous progress, but never a subsequent operator decision.
    operation interrupt(owner: Principal, request: RequestId, since: Revision) {
        require state.owner == owner else denied;
        require validName(request) else invalid-request;
        require all(state.events, |entry| entry.request != request) else used-request;
        require since > 0, since <= revision else stale;
        require all(state.events, |entry| entry.cursor <= since || entry.kind == EventKind.dispatched
            || entry.kind == EventKind.received || entry.kind == EventKind.applied) else stale;
        require active, state.mode == Mode.continuous else not-running;
        emit Cancelled {run: parts.agent.run};
        update {
            mode: Mode.paused, stage: Stage.ready, observed: null, unresolved: outstanding,
            events: append(state.events, RunEvent {cursor: revision + 1, kind: EventKind.cancelled, request: request, ticket: ticket}),
        };
    }

    scenario interrupt {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", true);
        step interrupt(7, "early", 1) refused(not-running);
        step resume(7, "run", 1, false);
        step advance();
        step advance();
        step cancel(7, "strict", 2) refused(stale);
        step interrupt(7, "prior", 1) refused(stale);
        step interrupt(7, "future", 5) refused(stale);
        step interrupt(8, "wrong", 2) refused(denied);
        step interrupt(7, "end", 2);
        step advance() refused(stopped);
        expect { revision == 5; status.metrics.phase == agentic-sdk::AgentRunPhase.cancelled; state.observed == null; }
    }

    // Work that was sent may have run. Cancelling the run does not settle it.
    scenario cancelAfterDispatch {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", false);
        step advance();
        step cancel(7, "stop", 2);
        step expect { status.metrics.phase == agentic-sdk::AgentRunPhase.cancelled; status.pending == null; status.unresolved == ticketFor("r", 1, Action.baseline); };
        step lost(ticketFor("r", 1, Action.baseline).call) refused(not-dispatched);
        step readBack("other") refused(wrong-intent);
        step readBack(ticketFor("r", 1, Action.baseline).call);
        expect { status.unresolved == null; status.metrics.phase == agentic-sdk::AgentRunPhase.cancelled; revision == 4; }
    }

    scenario interruptAfterDispatch {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", false);
        step advance();
        step interrupt(7, "stop", 1);
        expect { status.unresolved == ticketFor("r", 1, Action.baseline); status.stage == Stage.ready; state.mode == Mode.paused; }
    }

    // A missing result blocks dispatch even after restart. Cancellation preserves this obligation.
    operation lost(call: agentic-sdk::CallId) {
        require active, state.stage == Stage.dispatched, state.unresolved == null else not-dispatched;
        require ticket.call == call else wrong-intent;
        update {
            unresolved: ticket,
            mode: Mode.paused,
            events: append(state.events, RunEvent {cursor: revision + 1, kind: EventKind.uncertain, request: null, ticket: ticket}),
        };
    }

    // Only the recorded binding can recover a result by recomputing the same pure observation.
    operation readBack(call: agentic-sdk::CallId) {
        require state.unresolved != null else no-outstanding;
        require state.unresolved.call == call else wrong-intent;
        require params.setup.backend == Backend.recorded else no-evidence;
        update {
            unresolved: null,
            stage: if active { Stage.received } else { Stage.ready },
            observed: if active { observe(state.unresolved, params.setup, parts.agent.pending, verified) } else { null },
            events: append(state.events, RunEvent {cursor: revision + 1, kind: EventKind.reconciled, request: null, ticket: state.unresolved}),
        };
    }

    // Only the writer can drive the private operation. Each step is a commit boundary.
    operation advance() {
        require runnable else stopped;
        require !applying || state.observed.ticket == ticket else wrong-intent;
        require !applying || !checking(action) || state.observed.receipt != null else missing-check;
        require !applying || action != Action.stage || state.observed.patch != null else invalid-patch;

        emit CheckRequested {run: ticket.run, turn: turn, patch: agentic-sdk::PatchRef {id: "base"}, rule: agentic-sdk::RetryRule.httpError}
            when applying && action == Action.baseline;
        emit CheckRequested {run: ticket.run, turn: turn, patch: agentic-sdk::PatchRef {id: "p7"}, rule: params.setup.candidate}
            when applying && action == Action.verify;
        emit ChecksReported {receipt: state.observed.receipt} when applying && checking(action);
        emit PatchRequested {run: ticket.run, turn: turn, change: state.observed.change} when applying && action == Action.propose;
        emit PatchReported {run: ticket.run, turn: turn, patch: state.observed.patch} when applying && action == Action.stage;
        emit Finished {run: ticket.run, turn: turn, text: state.observed.answer} when applying && action == Action.finish;

        update {
            mode: if state.mode == Mode.single || (applying && action == Action.finish) { Mode.paused } else { state.mode },
            stage: progress(state.stage),
            observed: if state.stage == Stage.dispatched { observe(ticket, params.setup, parts.agent.pending, verified) } else { null },
            events: append(state.events, RunEvent {cursor: revision + 1, kind: eventKind(state.stage), request: null, ticket: ticket}),
        };
    }

    query inspect(owner: Principal) -> Status {
        require state.owner == owner else denied;
        status
    }

    query watch(owner: Principal, after: Revision) -> List<RunEvent> {
        require state.owner == owner else denied;
        require after >= 0, after <= revision else invalid-cursor;
        filter(state.events, |entry| entry.cursor > after)
    }

    scenario recorded {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", false);
        step expect { revision == 1; state.stage == Stage.ready; runnable; };
        step advance();
        step expect { revision == 2; state.stage == Stage.dispatched; state.observed == null; };
        step advance();
        step expect { revision == 3; state.stage == Stage.received; state.observed.ticket == ticket; };
        step advance();
        step expect { revision == 4; action == Action.checkBaseline; };
        step advance();
        step advance();
        step advance();
        step expect { agentic-sdk::grade(status.checks[0].results) == agentic-sdk::CheckResult.fail; };
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step expect { status.change == agentic-sdk::retry_patch(agentic-sdk::RetryRule.first503); };
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step expect { verified; action == Action.finish; };
        step advance();
        step advance();
        step advance();
        step advance() refused(stopped);
        step watch(7, 19) expect { len(result) == 3; result[2].cursor == 22; };
        step inspect(7) expect { result.verified; result.metrics.toolReplies == 3; result.metrics.modelTurns == 4; };
        expect { !runnable; revision == 22; status.metrics.phase == agentic-sdk::AgentRunPhase.completed; }
    }

    scenario lost-receipt {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", false);
        step advance();
        step advance();
        step advance();
        step advance();
        step lost(agentic-sdk::retry_call("r", 1));
        step advance() refused(stopped);
        step resume(7, "again", 6, false) refused(needs-reconciliation);
        step readBack(agentic-sdk::retry_call("r", 2)) refused(wrong-intent);
        step readBack(agentic-sdk::retry_call("r", 1));
        step readBack(agentic-sdk::retry_call("r", 1)) refused(no-outstanding);
        step resume(7, "again", 7, true);
        step advance();
        expect { revision == 9; len(parts.agent.checks) == 1; state.unresolved == null; }
    }

    scenario cancel-uncertain {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", false);
        step advance();
        step lost(ticketFor("r", 1, Action.baseline).call);
        step cancel(7, "stop", 3);
        step expect { state.unresolved != null; !runnable; };
        step readBack(ticketFor("r", 1, Action.baseline).call);
        expect { state.unresolved == null; !runnable; agentPhase == agentic-sdk::AgentRunPhase.cancelled; }
    }

    scenario controls {
        step start(7, "begin", 0, "r", "Unrecorded prompt", false) refused(unsupported-prompt);
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", true);
        step advance() refused(stopped);
        step inspect(8) refused(denied);
        step resume(7, "begin", 1, true) refused(used-request);
        step resume(7, "first", 0, true) refused(stale);
        step resume(7, "first", 1, true);
        step advance();
        step advance() refused(stopped);
        step watch(7, 4) refused(invalid-cursor);
        step cancel(8, "end", 3) refused(denied);
        step cancel(7, "end", 3);
        step resume(7, "again", 4, false) refused(not-paused);
        step advance() refused(stopped);
        expect { !runnable; status.metrics.phase == agentic-sdk::AgentRunPhase.cancelled; revision == 4; status.pending == null; }
    }
}
