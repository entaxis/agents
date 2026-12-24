systems 2

package workforce;

use harness;

/// What can be learned about the unit of a key. `absent`: nothing has used the key. `runs`: a process of it runs.
/// `unknown`: the key is used, nothing of it runs and no end is on record.
enum Sight { absent, runs, ended(Reply), unknown }

/// The next step for one open worker.
enum Move { wait, confine, send, halt, miss, close(Reply) }

/// A stop is also sent for a key that nothing has used: a start that was sent before can still arrive.
/// A worker that was reported as lost never starts again, also when nothing of it is left. Its stop is still asked: the answer can settle the end.
fn moveFor(one: Open, sight: Sight, sandbox: Confinement) -> Move {
    match sight {
        Sight.absent => if one.stop != null { Move.halt } else if one.lost { Move.wait } else { opening(one, sandbox) },
        Sight.runs => if one.stop == null { Move.wait } else { Move.halt },
        Sight.ended(reply) => Move.close(reply),
        Sight.unknown => if !one.lost { Move.miss } else if one.stop == null { Move.wait } else { Move.halt },
    }
}

/// The sandbox is reported before the start. One that does less than the list asks for starts nothing.
fn opening(one: Open, sandbox: Confinement) -> Move {
    if one.confined || len(one.hazards) == 0 && len(one.bounds) == 0 { Move.send }
    else if covers(sandbox, one.hazards, one.bounds) { Move.confine }
    else { Move.close(Reply.failed(harness::Failure.unavailable)) }
}

/// What the supervisor reports for a run that ended without an answer. `reason` is the name in the last line of its record.
/// An answer that nobody could read, and a reason that is not known here, is the end of a worker without an answer.
fn endFor(reason: String) -> Reply {
    if reason == "output-limit" { Reply.failed(harness::Failure.outputLimit) }
    else if reason == "deadline" { Reply.failed(harness::Failure.timeout) }
    else if reason == "tool-denied" { Reply.failed(harness::Failure.toolDenied) }
    else if reason == "stopped" { Reply.stopped }
    else { Reply.exited }
}

/// Compares one open worker with its unit and takes the next step. It keeps nothing, so a restart loses nothing.
/// Whoever starts units answers `Send` and `Halt`. It has to keep three rules: a key begins at most once, a stop also uses a key
/// that has not begun, and an end is on record only after every process is gone.
system Supervisor {
    port work: requires Supervision;

    /// What the sandbox of a unit stops and which limits it sets.
    params { stops: List<Hazard> = []; sets: List<Bound> = []; }

    event Send { key: Key; task: Task; at: Tick; }
    event Halt { key: Key; task: Task; at: Tick; }
    event Confined { key: Key; confinement: Confinement; }
    event Routed { key: Key; model: RouteName; }
    event Spent { key: Key; used: Cost; at: Tick; }
    event Finished { key: Key; reply: Reply; used: Cost?; at: Tick; }
    event Lost { key: Key; }

    /// `model` is the route that the record names at the start of the run, null while there is none.
    /// `used` is the cost on record. Null means that nobody knows it. A worker that never began has cost nothing.
    #[on([{system: Places, event: Shown}])]
    operation compare(one: Open, sight: Sight, model: RouteName?, used: Cost?, at: Tick) {
        let sandbox = Confinement {stops: params.stops, sets: params.sets};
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
