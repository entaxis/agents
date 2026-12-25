systems 2

package workforce;

use agentic-sdk;
use worker-orders;

/// What can be learned about the unit of a key. `absent`: nothing has used the key. `runs`: a process of it runs.
/// `unknown`: the key is used, nothing of it runs and no end is on record.
enum Sight { absent, runs, ended(worker-orders::Reply), unknown }

/// The next step for one open worker.
enum Move { wait, confine, send, halt, miss, close(worker-orders::Reply) }

/// A stop is also sent for a key that nothing has used: a start that was sent before can still arrive.
/// A worker that was reported as lost never starts again, also when nothing of it is left. Its stop is still asked: the answer can settle the end.
fn moveFor(one: worker-orders::Open, sight: Sight, sandbox: worker-orders::Confinement) -> Move {
    match sight {
        Sight.absent => if one.stop != null { Move.halt } else if one.unseen { Move.wait } else { opening(one, sandbox) },
        Sight.runs => if one.stop == null { Move.wait } else { Move.halt },
        Sight.ended(reply) => Move.close(reply),
        Sight.unknown => if !one.unseen { Move.miss } else if one.stop == null { Move.wait } else { Move.halt },
    }
}

/// The sandbox is reported before the start. One that does less than the list asks for starts nothing.
fn opening(one: worker-orders::Open, sandbox: worker-orders::Confinement) -> Move {
    if one.confined || len(one.hazards) == 0 && len(one.bounds) == 0 { Move.send }
    else if agentic-sdk::confinement_covers(sandbox, one.hazards, one.bounds) { Move.confine }
    else { Move.close(worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable)) }
}

/// The request itself is too large, so the next try would meet the same.
fn tooLarge() -> List<String> { ["context-full", "gateway-frame-too-large", "provider-http-413"] }

/// The starts of the reasons that come from the machine, the gateway or the provider and not from the task. The cost says whether a model was paid.
/// The first five are orders that never began. `no-route` stands for a run without a call: with one the worker says `over-budget`.
fn unavailable() -> List<String> {
    [
        "limits-not-held", "over-ceiling", "over-deadline", "install-agents-tool", "no-route",
        "gateway-", "provider-", "model-unknown", "stale-quote", "sandbox-", "state-", "invalid-activity",
        "charge-unknown", "missing-usage", "interrupted-stream", "incomplete-stream", "silent-stream", "long-stream", "oversized-stream",
    ]
}

/// What the supervisor reports for a run that ended without an answer. `reason` is the name in the last line of its record.
/// A reason that is not known here is the end of a worker without an answer. That is a used try, so a new name never leads to runs without an end.
fn endFor(reason: String) -> worker-orders::Reply {
    if any(tooLarge(), |start| startswith(reason, start)) { worker-orders::Reply.exited }
    else if startswith(reason, "provider-busy") { worker-orders::Reply.failed(worker-orders::WorkerFailure.rateLimited) }
    else if any(unavailable(), |start| startswith(reason, start)) { worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable) }
    else if reason == "output-limit" { worker-orders::Reply.failed(worker-orders::WorkerFailure.outputLimit) }
    else if reason == "deadline" { worker-orders::Reply.failed(worker-orders::WorkerFailure.timeout) }
    else if reason == "tool-denied" { worker-orders::Reply.failed(worker-orders::WorkerFailure.toolDenied) }
    else if reason == "over-budget" { worker-orders::Reply.failed(worker-orders::WorkerFailure.overBudget) }
    else if reason == "stopped" { worker-orders::Reply.stopped }
    else { worker-orders::Reply.exited }
}

/// Compares one open worker with its unit and takes the next step. It keeps nothing, so a restart loses nothing.
/// Whoever starts units answers `Send` and `Halt`. It has to keep three rules: a key begins at most once, a stop also uses a key
/// that has not begun, and an end is on record only after every process is gone.
system Supervisor {
    port work: requires agentic-sdk::supervision-contract;

    /// What the sandbox of a unit stops and which limits it sets.
    params { stops: List<agentic-sdk::Hazard> = []; sets: List<agentic-sdk::Bound> = []; }

    event Send { key: worker-orders::Key; task: worker-orders::Task; at: agentic-sdk::WorkforceTick; }
    event Halt { key: worker-orders::Key; task: worker-orders::Task; at: agentic-sdk::WorkforceTick; }
    event Confined { key: worker-orders::Key; confinement: worker-orders::Confinement; }
    event Routed { key: worker-orders::Key; model: worker-orders::Name; }
    event Spent { key: worker-orders::Key; used: worker-orders::Cost; at: agentic-sdk::WorkforceTick; }
    event Finished { key: worker-orders::Key; reply: worker-orders::Reply; used: worker-orders::Cost?; at: agentic-sdk::WorkforceTick; }
    event Lost { key: worker-orders::Key; }

    /// `model` is the route that the record names at the start of the run, null while there is none.
    /// `used` is the cost on record. Null means that nobody knows it. A worker that never began has cost nothing.
    #[on([{system: Places, event: Shown}])]
    operation compare(one: worker-orders::Open, sight: Sight, model: worker-orders::Name?, used: worker-orders::Cost?, at: agentic-sdk::WorkforceTick) {
        let sandbox = worker-orders::Confinement {stops: params.stops, sets: params.sets};
        let move = moveFor(one, sight, sandbox);
        let reply = match move { Move.close(reply) => reply, _ => null };
        emit Routed {key: one.key, model: model} when one.model == null && model != null;
        emit Spent {key: one.key, used: used, at: at} when sight == Sight.runs && used != null && used > one.used;
        emit Confined {key: one.key, confinement: sandbox} when move == Move.confine;
        emit Send {key: one.key, task: one.task, at: at} when move == Move.send;
        emit Halt {key: one.key, task: one.task, at: at} when move == Move.halt;
        emit Lost {key: one.key} when move == Move.miss;
        emit Finished {key: one.key, reply: reply, used: if sight == Sight.absent { 0 } else { used }, at: at} when reply != null;
        update {};
    }
}
