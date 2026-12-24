systems 2

package runtime;

use agentic-sdk;

/// Principal is supplied by the local host after authentication. It is absent from every request.
#[operations([start, resume, cancel, interrupt, inspect, watch, snapshot])]
#[signatures({
    start: {input: {owner: Principal, request: RequestId, expected: Revision, run: agentic-sdk::RunId, prompt: agentic-sdk::UserPrompt, paused: Bool},
        refuses: [already-started, stale, invalid-request, unsupported-setup, unsupported-prompt]},
    resume: {input: {owner: Principal, request: RequestId, expected: Revision, single: Bool},
        refuses: [denied, invalid-request, used-request, stale, needs-reconciliation, not-paused]},
    cancel: {input: {owner: Principal, request: RequestId, expected: Revision},
        refuses: [denied, invalid-request, used-request, stale, inactive]},
    interrupt: {input: {owner: Principal, request: RequestId, since: Revision},
        refuses: [denied, invalid-request, used-request, stale, not-running]},
    inspect: {kind: query, input: {owner: Principal}, returns: Status, refuses: [denied]},
    watch: {kind: query, input: {owner: Principal, after: Revision}, returns: List<RunEvent>, refuses: [denied, invalid-cursor]},
    snapshot: {kind: query, input: {owner: Principal}, returns: Status, refuses: [denied]},
})]
contract Control {}

extend system RecordedRun {
    port control: offers Control;

    query snapshot(owner: Principal) -> Status {
        require state.owner == owner else denied;
        status
    }
}

enum Verb { start, resume, cancel, interrupt, inspect, watch, snapshot }

struct Request<C> {
    run: agentic-sdk::RunId;
    command: C;
}

struct Begin {
    op: Verb;
    request: RequestId;
    expected: Revision;
    prompt: agentic-sdk::UserPrompt;
    paused: Bool;
}

struct Continue {
    op: Verb;
    request: RequestId;
    expected: Revision;
    single: Bool;
}

struct Interrupt {
    op: Verb;
    request: RequestId;
    since: Revision;
}

struct Cancel {
    op: Verb;
    request: RequestId;
    expected: Revision;
}

struct Read {
    op: Verb;
}

struct Watch {
    op: Verb;
    after: Revision;
}

/// Generate a closed request with the shape associated with each command.
system RunClient {
    port remote: requires Control;

    query start(run: agentic-sdk::RunId, request: RequestId, expected: Revision, prompt: agentic-sdk::UserPrompt, paused: Bool) -> Request<Begin> {
        Request {run: run, command: Begin {op: Verb.start, request: request, expected: expected, prompt: prompt, paused: paused}}
    }

    query resume(run: agentic-sdk::RunId, request: RequestId, expected: Revision, single: Bool) -> Request<Continue> {
        Request {run: run, command: Continue {op: Verb.resume, request: request, expected: expected, single: single}}
    }

    query interrupt(run: agentic-sdk::RunId, request: RequestId, since: Revision) -> Request<Interrupt> {
        Request {run: run, command: Interrupt {op: Verb.interrupt, request: request, since: since}}
    }

    query cancel(run: agentic-sdk::RunId, request: RequestId, expected: Revision) -> Request<Cancel> {
        Request {run: run, command: Cancel {op: Verb.cancel, request: request, expected: expected}}
    }

    query inspect(run: agentic-sdk::RunId) -> Request<Read> {
        Request {run: run, command: Read {op: Verb.inspect}}
    }

    query watch(run: agentic-sdk::RunId, after: Revision) -> Request<Watch> {
        Request {run: run, command: Watch {op: Verb.watch, after: after}}
    }

    query snapshot(run: agentic-sdk::RunId) -> Request<Read> {
        Request {run: run, command: Read {op: Verb.snapshot}}
    }
}

extend system RunClient {
    scenario shapes {
        step start("r", "q1", 0, "Retry", true) expect {
            result.run == "r"; result.command.op == Verb.start; result.command.request == "q1"; result.command.paused;
        };
        step inspect("r") expect { result.command.op == Verb.inspect; };
        step watch("r", 1) expect { result.command.op == Verb.watch; result.command.after == 1; };
        step resume("r", "q2", 1, true) expect { result.command.single; result.command.expected == 1; };
        step interrupt("r", "q3", 3) expect { result.command.op == Verb.interrupt; result.command.since == 3; };
        step cancel("r", "q4", 5) expect { result.command.op == Verb.cancel; result.command.expected == 5; };
        step snapshot("r") expect { result.command.op == Verb.snapshot; };
    }
}

extend system RecordedRun {
    scenario privateSnapshot {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", true);
        step snapshot(8) refused(denied);
        step snapshot(7) expect { result == status; result.run == "r"; };
    }
}
