systems 2

package workforce;

use agentic-sdk;
use worker-orders;

/// Workers run in places that are installed beforehand. The service has no right on the process manager and orders a worker with files alone.
/// A place has a unit that begins a worker when a request appears, one that stops it and one that notes its end.
///
/// For the run k1 in the place 1 the service writes four files, each of them only where nothing stands and after the one before is saved as written:
/// `may/order-k1` is the order with the goal and the tools. The worker reads it, and the units take it away at the end of the run.
/// `may/start-1` is the permit. It names the run and its workspace, never a credential and never a path.
/// `ask/start-1` is the request. `ask/stop-1` names the run to stop.
/// The name of an order has the key, so an old one never stands in the way of the next run.
/// The units write `done/ready-1`, `done/stop-1`, `done/start-1`, `done/gone-1` and `done/ended-1`.
///
/// The claim: the unit takes the permit away before its worker begins, and the worker itself refuses a key that was used. So a key begins at most once.
/// The lock: a place has one unit. The process manager runs it once at a time and not before the last end is noted.

type Place = Int;

/// `silent`: no answer in time. `unwritable`, `unreadable`: the service could not write or read there. `foreign`: a file stands there that belongs to no run of the service.
enum Fault { silent, unwritable, unreadable, foreign }

/// The next thing to write for a start, or `asked` when there is nothing left to write.
enum Step { order, permit, request, asked }
enum Halting { none, wanted, asked }

/// `since` is the tick of the last question to the place. `closed`: the end of the run is saved, so nothing more is written for it.
struct Order { place: Place; key: worker-orders::Key; workspace: agentic-sdk::Workspace; step: Step; halting: Halting; since: agentic-sdk::WorkforceTick; closed: Bool; }

/// `ready` is what the place wrote about itself when the process manager started, another text at each start. Null means that it is not installed.
struct Station { place: Place; ready: String?; fault: Fault?; }

/// `text` is null for the order: `Places` does not have the task, so the service adds its text.
struct Write { place: Place; key: worker-orders::Key; path: String; text: String?; }

/// The words of the process manager: the result of the service and the code of its main process.
struct Ended { key: worker-orders::Key; result: String; code: String; }

/// What stands in the folders for one place. Read `done/` in this order: a unit writes the later file before it takes the earlier one away.
/// `waiting`: a permit or a request still stands.
struct Files { ready: String?; halted: worker-orders::Key?; begun: worker-orders::Key?; gone: worker-orders::Key?; ended: Ended?; waiting: Bool; }

/// What the worker itself left. `reply` is its answer or the reason in its record.
struct Left { model: worker-orders::Name?; used: worker-orders::Cost?; reply: worker-orders::Reply?; }

/// Nothing of the run can have begun. A later step has written a permit.
fn early(step: Step) -> Bool {
    step == Step.order || step == Step.permit
}

fn permitText(key: worker-orders::Key, workspace: agentic-sdk::Workspace) -> String {
    "KEY=" + key + "\nTREE=" + workspace + "\n"
}

fn stopText(key: worker-orders::Key) -> String {
    "KEY=" + key + "\n"
}

/// The value of the one line `NAME=value`. Null when there is none or more than one.
fn valueIn(text: String?, name: String) -> String? {
    if text == null { null } else {
        let found = filter(split(text, "\n"), |line| slice(line, 0, len(name) + 1) == name + "=");
        if len(found) == 1 { slice(found[0], len(name) + 1, len(found[0])) } else { null }
    }
}

fn endedIn(text: String?) -> Ended? {
    let key = valueIn(text, "KEY");
    let result = valueIn(text, "RESULT");
    let code = valueIn(text, "CODE");
    if key == null || result == null || code == null { null } else { Ended {key: key, result: result, code: code} }
}

/// How a unit ended. An answer that the worker left counts first. The limits of the unit come before a reason of the worker.
/// A unit that somebody killed was stopped, also with `KILL`: its end is noted, so nothing of it runs.
fn replyFor(ended: Ended, left: worker-orders::Reply?, memory: Bool) -> worker-orders::Reply {
    if match left { worker-orders::Reply.answered(result) => true, _ => false } { left }
    else if ended.result == "oom-kill" && memory { worker-orders::Reply.limited("memory") }
    else if ended.result == "timeout" { worker-orders::Reply.failed(worker-orders::WorkerFailure.timeout) }
    else if left != null { left }
    else if ended.result == "signal" || ended.result == "success" && ended.code == "killed" { worker-orders::Reply.stopped }
    else { worker-orders::Reply.exited }
}

/// `overdue`: the last question is older than the service waits. Without an answer nobody knows whether the run began.
/// A stop that was answered means that the unit is gone, also when nobody noted its end.
fn sightAt(order: Order, files: Files, left: worker-orders::Reply?, memory: Bool, overdue: Bool) -> Sight {
    if files.ended != null && files.ended.key == order.key { Sight.ended(replyFor(files.ended, left, memory)) }
    else if files.gone == order.key { Sight.ended(worker-orders::Reply.lost(worker-orders::LossProof {run: order.key, restarted: true, boots: null})) }
    else if files.halted == order.key && (files.begun != order.key || overdue) { Sight.ended(worker-orders::Reply.stopped) }
    else if files.begun == order.key { Sight.runs }
    else if overdue && (!early(order.step) || order.halting != Halting.none) { Sight.unknown }
    else { Sight.absent }
}

/// Nothing more is written for a start once a stop is wanted, and nothing at all for a closed run.
fn writesFor(order: Order) -> List<Write> {
    let place = str(order.place);
    if order.closed || order.halting == Halting.asked { [] }
    else if order.halting == Halting.wanted { [Write {place: order.place, key: order.key, path: "ask/stop-" + place, text: stopText(order.key)}] }
    else if order.step == Step.order { [Write {place: order.place, key: order.key, path: "may/order-" + order.key, text: null}] }
    else if order.step == Step.permit { [Write {place: order.place, key: order.key, path: "may/start-" + place, text: permitText(order.key, order.workspace)}] }
    else if order.step == Step.request { [Write {place: order.place, key: order.key, path: "ask/start-" + place, text: stopText(order.key)}] }
    else { [] }
}

/// The service's side of the places. It keeps which run has which place and what it has written.
/// It touches no file itself. `Folders` writes `next`, and the service reports it with `wrote`.
system Places {
    port work: requires agentic-sdk::supervision-contract;

    params {
        /// How many places are installed. Nobody has set it: without it no worker starts.
        count: Int? = null;
        /// How long a place may take to answer, in seconds.
        patience: agentic-sdk::WorkforceTick = 30;
    }

    event Shown { one: worker-orders::Open; sight: Sight; model: worker-orders::Name?; used: worker-orders::Cost?; at: agentic-sdk::WorkforceTick; }
    /// The end of a run that never had a place.
    event Closed { key: worker-orders::Key; reply: worker-orders::Reply; used: worker-orders::Cost?; at: agentic-sdk::WorkforceTick; }

    state { orders: List<Order> = []; stations: List<Station> = []; }

    let count: Int = if params.count == null { 0 } else { params.count };
    let usable: List<Place> = map(filter(state.stations, |station| station.ready != null && station.fault == null), |station| station.place);
    let free: List<Place> = filter(let.usable, |place| all(state.orders, |order| order.place != place));
    /// A place that cannot be written or that holds the file of somebody else gets nothing more until it is installed anew.
    let barred: List<Place> = map(filter(state.stations, |station| station.fault == Fault.unwritable || station.fault == Fault.foreign), |station| station.place);
    let next: Write? = first(flatten(map(filter(state.orders, |order| !contains(let.barred, order.place)), |order| writesFor(order))));
    /// What the owner has to see: the places that take no run, each with its fault. Null means that it is not installed.
    let broken: List<Station> = filter(state.stations, |station| station.ready == null || station.fault != null);

    invariant len(set(map(state.orders, |order| order.place))) == len(state.orders);
    invariant len(set(map(state.orders, |order| order.key))) == len(state.orders);
    invariant len(set(map(state.stations, |station| station.place))) == len(state.stations);

    /// A run gets one place. While all of them are taken it waits. When every place was looked at and none can be used, it ends as `unavailable`.
    #[on([{system: Supervisor, event: Send, with: {key: event.key, workspace: event.task.workspace, at: event.at}}])]
    operation order(key: worker-orders::Key, workspace: agentic-sdk::Workspace, at: agentic-sdk::WorkforceTick) {
        let mine = any(state.orders, |order| order.key == key);
        emit Closed {key: key, reply: worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable), used: 0, at: at} when !mine && len(let.usable) == 0 && len(state.stations) == let.count;
        update {
            orders: if mine || len(let.free) == 0 { state.orders } else {
                state.orders + [Order {place: min(let.free), key: key, workspace: workspace, step: Step.order, halting: Halting.none, since: at, closed: false}]
            },
        };
    }

    #[on([{system: Supervisor, event: Halt, with: {key: event.key, at: event.at}}])]
    operation halt(key: worker-orders::Key, at: agentic-sdk::WorkforceTick) {
        emit Closed {key: key, reply: worker-orders::Reply.stopped, used: 0, at: at} when all(state.orders, |order| order.key != key);
        update {
            orders: map(state.orders, |order| if order.key == key && order.halting == Halting.none && !order.closed {
                Order {place: order.place, key: key, workspace: order.workspace, step: order.step, halting: Halting.wanted, since: at, closed: false}
            } else { order }),
        };
    }

    /// `foreign`: another text stands there. After a kill the service writes again and finds its own text, and that is none.
    /// A run whose order or permit could not be written has begun nowhere and gets another place.
    operation wrote(path: String, foreign: Bool, failed: Bool, at: agentic-sdk::WorkforceTick) {
        require let.next != null && let.next.path == path else not-asked;
        let place = let.next.place;
        let fault = if failed { Fault.unwritable } else if foreign { Fault.foreign } else { null };
        update {
            orders: map(filter(state.orders, |order| order.place != place || fault == null || !early(order.step) || order.halting != Halting.none), |order| if order.place != place { order }
                else if order.halting == Halting.wanted { Order {place: place, key: order.key, workspace: order.workspace, step: order.step, halting: if fault == null { Halting.asked } else { Halting.wanted }, since: if fault == null { at } else { order.since }, closed: false} }
                else { Order {place: place, key: order.key, workspace: order.workspace, step: if order.step == Step.order { Step.permit } else if order.step == Step.permit { Step.request } else { Step.asked }, halting: order.halting, since: at, closed: false} }),
            stations: map(state.stations, |station| if station.place == place && fault != null { Station {place: place, ready: station.ready, fault: fault} } else { station }),
        };
    }

    /// Compares a place with its run. The look after the end closes the run, and a later one that finds nothing waiting frees the place.
    /// So a file that was written between a look and its use cannot reach the next run. After `unknown` the request is not written again.
    /// A worker that left neither an answer nor a reason was cut off, so its cost is not measured.
    /// `silent` goes away with a late answer, `foreign` with the file, and every fault when the units start anew and say so in `ready`.
    /// `met` is the first time that is known to be real since the program started, null before. The first look after a start comes at once,
    /// so a place had no time to answer before it.
    operation look(place: Place, files: Files, left: Left?, open: List<worker-orders::Open>, at: agentic-sdk::WorkforceTick, met: agentic-sdk::WorkforceTick?) {
        require place >= 1 && place <= let.count else no-place;
        let order = first(filter(state.orders, |order| order.place == place));
        let one = if order == null { null } else { first(filter(open, |entry| entry.key == order.key)) };
        let station = first(filter(state.stations, |station| station.place == place));
        let overdue = if order == null || met == null { false } else { at - max([order.since, met]) > params.patience };
        let reply = if left == null { null } else { left.reply };
        let memory = if one == null { false } else { one.confined && contains(one.bounds, "memory") };
        let sight = if order == null { Sight.absent } else { sightAt(order, files, reply, memory, overdue) };
        let ended = match sight { Sight.ended(reply) => true, _ => false };
        let halted = if order == null { false } else { files.halted == order.key };
        let begun = if order == null { false } else { files.begun == order.key || files.gone == order.key || files.ended != null && files.ended.key == order.key };
        let closed = if order == null { false } else { order.closed };
        let answered = if order == null { true } else if order.closed { !files.waiting } else if order.halting == Halting.none { begun || order.step != Step.asked } else { halted };
        let before = if station == null { null } else if station.ready != files.ready || station.fault == Fault.silent { null } else { station.fault };
        let fault = if order == null && files.waiting { Fault.foreign } else if order == null && before == Fault.foreign { null }
            else if before == null && overdue && !answered { Fault.silent } else { before };
        emit Shown {one: one, sight: sight, model: if left == null { null } else { left.model }, used: if halted && !begun { 0 } else if left == null || ended && reply == null { null } else { left.used }, at: at} when one != null;
        update {
            orders: map(filter(state.orders, |order| order.place != place || !closed || files.waiting), |order| if order.place != place { order }
                else if one == null && !closed { Order {place: place, key: order.key, workspace: order.workspace, step: order.step, halting: order.halting, since: at, closed: true} }
                else if sight == Sight.unknown { Order {place: place, key: order.key, workspace: order.workspace, step: Step.asked, halting: order.halting, since: order.since, closed: closed} }
                else { order }),
            stations: filter(state.stations, |station| station.place != place) + [Station {place: place, ready: files.ready, fault: fault}],
        };
    }

    /// A file of the place could not be read. It gets no run until a look goes through, and a run that has it stays there.
    operation unread(place: Place) {
        require place >= 1 && place <= let.count else no-place;
        update { stations: filter(state.stations, |station| station.place != place) + [Station {place: place, ready: null, fault: Fault.unreadable}] };
    }

    /// A worker in the list that has no place yet.
    operation unplaced(one: worker-orders::Open, at: agentic-sdk::WorkforceTick) {
        require all(state.orders, |order| order.key != one.key) else placed;
        emit Shown {one: one, sight: Sight.absent, model: null, used: null, at: at};
        update {};
    }
}
