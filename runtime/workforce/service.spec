systems 2

package workforce;

use agentic-sdk;
use worker-orders;

/// The program around `Crew`. It has one entry for the caller and one for the supervisor.
/// It keeps the records of `Crew`, reads what a worker wrote about its run, and starts no process. With `places` it orders each worker through
/// files and learns its end from files. Without, a supervisor outside starts the workers and reports at its entry.
/// Each entry is a stream. A request is one line of JSON, and its answer is one line of JSON.
///
/// A tick is one second of the program's own clock, counted from 1970. No request carries a time.
/// An answer is what `to_json_nulls` writes. An enum member without content is its name as text, as `"unknown"`.
/// One with content is an object with one member, as `{"text":"Two files changed."}`. An absent value is `null`.
/// A request is read in the same form, with one exception: the ends `exited` and `stopped` are sent as `{"exited":true}` and `{"stopped":true}`. The order of members has no meaning.
///
/// An answer leaves in a later round than its change, so the store has the change before the caller has the answer.
/// A caller that got no answer sends the same request again. The same key starts nothing twice.

/// These records are what stands in a request. In each record one member is given.
struct AnswerForm { text: String?; number: Int?; flag: Bool?; texts: List<String>?; }
struct EntryForm { name: worker-orders::Name; value: AnswerForm; }
struct ResultForm { fields: List<EntryForm>; change: worker-orders::TaskChange?; }
struct ReplyForm { answered: ResultForm?; failed: worker-orders::WorkerFailure?; exited: Bool?; stopped: Bool?; limited: agentic-sdk::Bound?; lost: worker-orders::LossProof?; }

struct Begin { key: worker-orders::Key; task: worker-orders::Task; }
struct Named { key: worker-orders::Key; }
struct Nothing {}
struct Following { key: worker-orders::Key; from: Int; }
struct Routing { key: worker-orders::Key; model: worker-orders::Name; }
struct Spending { key: worker-orders::Key; used: worker-orders::Cost; }
struct Confining { key: worker-orders::Key; confinement: worker-orders::Confinement; }
struct Closing { key: worker-orders::Key; reply: ReplyForm; used: worker-orders::Cost?; }

/// Both entries read every request, so each can refuse by name what belongs to the other one.
struct Form {
    start: Begin?; stop: Named?; running: Nothing?; result: Named?; release: Named?; record: Following?; broken: Nothing?;
    confined: Confining?; routed: Routing?; spent: Spending?; finished: Closing?; lost: Named?; open: Nothing?; order: Named?;
}

/// An open worker without its order, because a supervisor asks for the list again and again. `goal` is the digest that `result` has too.
struct Brief {
    key: worker-orders::Key; role: worker-orders::WorkerRole; workspace: agentic-sdk::Workspace; goal: worker-orders::HexDigest; writes: Bool; model: worker-orders::Name?; due: agentic-sdk::WorkforceTick; used: worker-orders::Cost; stop: worker-orders::Cause?; lost: Bool;
    hazards: List<agentic-sdk::Hazard>; bounds: List<agentic-sdk::Bound>; confined: Bool;
}

enum Told { done, refused(String), running(List<worker-orders::Key>), status(worker-orders::Status), record(worker-orders::Page), broken(List<Station>), open(List<Brief>), order(worker-orders::Task) }

fn given(flags: List<Bool>) -> Bool {
    len(filter(flags, |flag| flag)) == 1
}

/// A text in pieces of 16384 characters. Sending unpacks one piece at a time, so a long answer needs little memory.
fn pieces(text: String) -> List<String> {
    map(range(floor((len(text) + 16383) / 16384)), |i| slice(text, i * 16384, min([(i + 1) * 16384, len(text)])))
}

fn formOf(text: String) -> Form? {
    let read = parse_json_result(text);
    if read.ok { read.value } else { null }
}

fn planned(form: Form) -> List<Bool> {
    [form.start != null, form.stop != null, form.running != null, form.result != null, form.release != null, form.record != null, form.broken != null]
}

fn supervised(form: Form) -> List<Bool> {
    [form.confined != null, form.routed != null, form.spent != null, form.finished != null, form.lost != null, form.open != null, form.order != null]
}

fn briefOf(one: worker-orders::Open) -> Brief {
    Brief {
        key: one.key, role: one.task.role, workspace: one.task.workspace, goal: agentic-sdk::goal_digest(one.task.goal), writes: one.writes, model: one.model, due: one.due,
        used: one.used, stop: one.stop, lost: one.unseen, hazards: one.hazards, bounds: one.bounds, confined: one.confined,
    }
}

fn answerOf(form: AnswerForm) -> worker-orders::FieldAnswer? {
    if !given([form.text != null, form.number != null, form.flag != null, form.texts != null]) { null }
    else if form.text != null { worker-orders::FieldAnswer.text(form.text) }
    else if form.number != null { worker-orders::FieldAnswer.number(form.number) }
    else if form.flag != null { worker-orders::FieldAnswer.flag(form.flag) }
    else { worker-orders::FieldAnswer.texts(form.texts) }
}

fn replyOf(form: ReplyForm) -> worker-orders::Reply? {
    if !given([form.answered != null, form.failed != null, form.exited != null, form.stopped != null, form.limited != null, form.lost != null]) { null }
    else if form.failed != null { worker-orders::Reply.failed(form.failed) }
    else if form.limited != null { worker-orders::Reply.limited(form.limited) }
    else if form.lost != null { worker-orders::Reply.lost(form.lost) }
    else if form.exited != null { if form.exited { worker-orders::Reply.exited } else { null } }
    else if form.stopped != null { if form.stopped { worker-orders::Reply.stopped } else { null } }
    else if any(form.answered.fields, |entry| answerOf(entry.value) == null) { null }
    else {
        worker-orders::Reply.answered(worker-orders::TaskResult {
            fields: map(form.answered.fields, |entry| worker-orders::FieldEntry {name: entry.name, value: answerOf(entry.value)}),
            change: form.answered.change,
        })
    }
}

/// `Crew` with an answer to every operation. It changes no rule of the contract.
#[extends(agentic-sdk::Crew)]
system AnsweringCrew {
    event Planned { told: Told; }
    event Supervised { told: Told; }
    /// An operation that a request asked for was refused. `reason` is the name of the refusal.
    event PlanRefused { event: String; reason: String; }
    event ReportRefused { event: String; reason: String; }

    #[override]
    #[on([{system: Service, event: Start, with: {key: event.key, task: event.task, at: event.at}, failure: PlanRefused}])]
    operation start(key: worker-orders::Key, task: worker-orders::Task, at: agentic-sdk::WorkforceTick) {
        /// So many workers with the longest order and the longest result fit in the default memory of the host, 256 MiB.
        require held <= 16 else invalid-limit;
        emit Planned {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Stop, with: {key: event.key}, failure: PlanRefused}])]
    operation stop(key: worker-orders::Key) {
        emit Planned {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Release, with: {key: event.key}, failure: PlanRefused}])]
    operation release(key: worker-orders::Key) {
        emit Planned {told: Told.done};
    }

    /// `Records` has the answer.
    #[override]
    #[on([{system: Service, event: Follow, with: {key: event.key, from: event.from}, failure: PlanRefused}])]
    operation record(key: worker-orders::Key, from: Int) {}

    #[on([{system: Service, event: Running}])]
    operation list() {
        emit Planned {told: Told.running(map(active, |worker| worker.key))};
    }

    #[on([{system: Service, event: Look, with: {key: event.key}, failure: PlanRefused}])]
    operation look(key: worker-orders::Key) {
        let status = agentic-sdk::worker_lookup(state.workers, state.past, key);
        require status != null else unknown-key;
        emit Planned {told: Told.status(status)};
    }

    #[on([{system: Service, event: Listed}])]
    operation unfinished() {
        emit Supervised {told: Told.open(map(agentic-sdk::open_work(state.workers, if supervised { params.hazards } else { [] }, if supervised { params.bounds } else { [] }), |one| briefOf(one)))};
    }

    /// The whole order of one worker, for the supervisor that is about to start it.
    #[on([{system: Service, event: Ordered, with: {key: event.key}, failure: ReportRefused}])]
    operation show(key: worker-orders::Key) {
        let worker = first(filter(state.workers, |worker| worker.key == key));
        require worker != null else unknown-key;
        emit Supervised {told: Told.order(worker.task)};
    }

    #[override]
    #[on([{system: Service, event: Confined, with: {key: event.key, confinement: event.confinement}, failure: ReportRefused}])]
    operation confined(key: worker-orders::Key, confinement: worker-orders::Confinement) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Routed, with: {key: event.key, model: event.model}, failure: ReportRefused}])]
    operation routed(key: worker-orders::Key, model: worker-orders::Name) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Spent, with: {key: event.key, used: event.used, at: event.at}, failure: ReportRefused}])]
    operation spent(key: worker-orders::Key, used: worker-orders::Cost, at: agentic-sdk::WorkforceTick) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Finished, with: {key: event.key, reply: event.reply, used: event.used, at: event.at}, failure: ReportRefused}])]
    operation finished(key: worker-orders::Key, reply: worker-orders::Reply, used: worker-orders::Cost?, at: agentic-sdk::WorkforceTick) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Lost, with: {key: event.key}, failure: ReportRefused}])]
    operation lost(key: worker-orders::Key) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Passed, with: {at: event.at}}])]
    operation tick(at: agentic-sdk::WorkforceTick) {}
}

/// One entry. It holds one connection and one request at a time; other callers wait in the listener's queue.
system Door {
    effects network, clock;

    params { longest: Int = 262144; }

    event Line { text: String; }

    state {
        listener: ListenerHandle? = null;
        bound: String = "";
        /// When the first connection arrived since the program started. The first look after a start comes before it, so a place had no time to answer that one.
        met: Time? = null;
        stream: StreamHandle? = null;
        /// The host has checked a certificate of the other side. Nothing is read before.
        known: Bool = false;
        input: String = "";
        output: String = "";
        /// The pieces of the answer after `output`. A long answer leaves piece by piece.
        rest: List<String> = [];
        open: Bool = false;
        /// The other side sends no more, or the connection failed. It closes after the last answer has left.
        ending: Bool = false;
        /// The line is too long. Its octets are dropped until its line feed.
        skipping: Bool = false;
    }

    /// The place of the first line feed in the octets received so far.
    let end: Int = octets_index_of(state.input, "Cg");
    let long: Bool = state.skipping || (if end >= 0 { end } else { octets_len(state.input) }) > params.longest;

    operation accept() answers { stream: StreamHandle?, peer: String, failure: String }
        via boundary::tcp_try_accept { listener: if state.stream == null { state.listener } else { null } }
    {
        require answer.failure == "" else failed;
        update { stream: answer.stream, known: false, input: "", output: "", rest: [], open: false, ending: false, skipping: false, met: if state.met == null { now } else { state.met } };
    }

    /// The host names a fingerprint only for a certificate whose issuer it has checked. Without one the connection closes unread.
    #[auto(true)]
    operation identify() answers { secure: Bool, peer_fingerprint: String }
        via boundary::tcp_info { stream: state.stream }
    {
        require state.stream != null && !state.known && !state.ending;
        let known = answer.secure && answer.peer_fingerprint != "";
        update { known: known, ending: !known };
    }

    operation receive() answers { data: String, closed: Bool, failure: String }
        via boundary::tcp_try_recv { stream: if end >= 0 || state.ending || !state.known { null } else { state.stream }, size: 0 }
    {
        update {
            ending: answer.closed || answer.failure != "",
            input: if octets_len(state.input) == 0 { answer.data } else { bytes_octets(flatten([octets_bytes(state.input), octets_bytes(answer.data)])) },
        };
    }

    /// The next request waits until the answer to the one before has left.
    #[auto(true)]
    operation take() {
        require state.stream != null && !state.open && octets_len(state.output) == 0 && end >= 0 && !long;
        let bytes = octets_bytes(state.input);
        let line = bytes_octets(slice(bytes, 0, end));
        emit Line {text: octets_text(line, "utf8")} when utf8_valid(line);
        update { open: true, input: bytes_octets(slice(bytes, end + 1, len(bytes))) };
    }

    /// Nothing of a line that is too long is kept.
    #[auto(true)]
    operation skip() {
        require long && end < 0 && octets_len(state.input) > 0;
        update { skipping: true, input: "" };
    }

    /// The answer comes after the whole line has arrived. The entry stays usable.
    #[auto(true)]
    operation refuseLong() {
        require long && end >= 0 && !state.open && octets_len(state.output) == 0;
        let bytes = octets_bytes(state.input);
        update { skipping: false, input: bytes_octets(slice(bytes, end + 1, len(bytes))), output: octets(to_json_nulls(Told.refused("too-long")) + "\n", "utf8") };
    }

    /// Nothing answered in the step of the request, so the request was not readable. It changed nothing.
    #[auto(true)]
    operation unanswered() {
        require state.open;
        update { open: false, output: octets(to_json_nulls(Told.refused("unreadable")) + "\n", "utf8") };
    }

    /// Runs while `output` is not empty, so first in the round after the commit.
    operation send() answers { sent: Int, failure: String, pending: Bool }
        via boundary::tcp_try_send { stream: state.stream, data: state.output }
    {
        let bytes = octets_bytes(state.output);
        update {
            ending: state.ending || answer.failure != "",
            input: if answer.failure != "" { "" } else { state.input },
            output: if answer.failure != "" { "" } else if answer.sent < len(bytes) { bytes_octets(slice(bytes, answer.sent, len(bytes))) } else if len(state.rest) == 0 { "" } else { octets(state.rest[0], "utf8") },
            rest: if answer.failure != "" { [] } else if answer.sent < len(bytes) || len(state.rest) == 0 { state.rest } else { slice(state.rest, 1, len(state.rest)) }
        };
    }

    /// Every answer leaves before the connection closes.
    #[auto(true)]
    operation close() answers { ok: Bool }
        via boundary::tcp_close { stream: state.stream }
    {
        require state.ending && !state.open && end < 0 && octets_len(state.output) == 0;
        update { stream: null, known: false, input: "", output: "", rest: [], open: false, ending: false, skipping: false };
    }
}

#[extends(Door)]
system CallerDoor {
    params { total: worker-orders::Cost? = null; }

    #[auto(true)]
    operation listen() answers { listener: ListenerHandle?, bound: String, failure: String }
        via boundary::tcp_listen { name: "caller" }
    {
        require params.total != null else no-total;
        require state.listener == null;
        require answer.failure == "";
        update { listener: answer.listener, bound: answer.bound, met: null };
    }

    #[on([{system: AnsweringCrew, event: Planned, with: {told: event.told}}, {system: AnsweringCrew, event: PlanRefused, with: {told: Told.refused(event.reason)}}, {system: Records, event: Followed, with: {told: event.told}}, {system: Service, event: Listing, with: {told: event.told}}, {system: Service, event: SupervisorOnly, with: {told: Told.refused("supervisor-only")}}])]
    operation reply(told: Told) {
        require state.open;
        let all = pieces(to_json_nulls(told) + "\n");
        update { open: false, output: octets(all[0], "utf8"), rest: slice(all, 1, len(all)) };
    }
}

#[extends(Door)]
system SupervisorDoor {
    /// The program has places of its own, and nobody else may say how a worker in them ended.
    params { shut: Bool = false; }

    #[auto(true)]
    operation listen() answers { listener: ListenerHandle?, bound: String, failure: String }
        via boundary::tcp_listen { name: "supervisor" }
    {
        require !params.shut else own-places;
        require state.listener == null;
        require answer.failure == "";
        update { listener: answer.listener, bound: answer.bound, met: null };
    }

    #[on([{system: AnsweringCrew, event: Supervised, with: {told: event.told}}, {system: AnsweringCrew, event: ReportRefused, with: {told: Told.refused(event.reason)}}, {system: Service, event: CallerOnly, with: {told: Told.refused("caller-only")}}])]
    operation reply(told: Told) {
        require state.open;
        let all = pieces(to_json_nulls(told) + "\n");
        update { open: false, output: octets(all[0], "utf8"), rest: slice(all, 1, len(all)) };
    }
}

/// Reads the file that a worker writes about its run, below the folder that the bindings give. It writes nothing.
/// A key is a name without a slash, so no key leads to the file of another run.
system Records {
    effects fs;
    confine { roots: ["ask", "done", "may", "workers"]; }

    event Followed { told: Told; }

    /// A run without a file has not begun, so its page is empty.
    #[on([{system: AnsweringCrew, event: Wanted, with: {key: event.key, from: event.from}}])]
    operation follow(key: worker-orders::Key, from: Int) answers { content: String, version: String, failure: String }
        via boundary::fs_get { path: "workers/" + input.key + "/activity.jsonl" }
    {
        let readable = answer.failure == "" && utf8_valid(answer.content);
        emit Followed {told: if readable { Told.record(agentic-sdk::record_page(octets_text(answer.content, "utf8"), input.from)) } else { Told.refused("unavailable") }};
    }
}

system Service {
    effects clock;

    /// The user of the program sets these in the instance. The defaults are those of `Crew`.
    params {
        /// The most that all runs of the caller may cost together. Null means that nobody has set it. Then the entry `caller` stays closed.
        total: worker-orders::Cost? = null;
        limits: List<worker-orders::Limit> = [worker-orders::Limit {role: "implementer", tools: [], ceiling: 1000000, duration: 3000, writes: true}];
        longestTask: agentic-sdk::WorkforceTick = 3000;
        capacity: Int = 1; held: Int? = null;
        mode: agentic-sdk::HarnessMode = agentic-sdk::HarnessMode.recorded;
        hazards: List<agentic-sdk::Hazard> = [];
        bounds: List<agentic-sdk::Bound> = [];
        /// How many places are installed for workers. Null means none. Then a supervisor outside starts them.
        /// With places `capacity` does not count: a worker has a place or the start is refused as `busy`.
        places: Int? = null;
        /// How long a place may take to answer, in seconds.
        patience: agentic-sdk::WorkforceTick = 30;
        /// What the units of the places stop and which limits they set. Empty as long as nobody has shown it, and then no worker starts under `supervised`.
        stops: List<agentic-sdk::Hazard> = [];
        sets: List<agentic-sdk::Bound> = [];
    }

    part crew: AnsweringCrew { total: params.total, limits: params.limits, longest_task: params.longestTask, capacity: if params.places == null { params.capacity } else { params.places }, held: params.held, mode: params.mode, hazards: params.hazards, bounds: params.bounds };
    part records: Records;
    part caller: CallerDoor { total: params.total };
    part supervisor: SupervisorDoor { shut: params.places != null };
    part keeper: Supervisor { stops: params.stops, sets: params.sets };
    part places: Places { count: params.places, patience: params.patience };
    part folders: Folders;

    /// A report that `Crew` refuses changes nothing. The next look compares again.
    link reports: keeper.work -> crew.supervisor {
        deliver keeper.Confined => crew.confined;
        deliver keeper.Routed => crew.routed;
        deliver keeper.Spent => crew.spent;
        deliver keeper.Finished => crew.finished;
        deliver keeper.Lost => crew.lost;
    };

    link ends: places.work -> crew.supervisor {
        deliver places.Closed => crew.finished;
    };

    deliver {
        Compared: [places.look];
        Waits: [places.unplaced];
        Blind: [places.unread];
        Noted: [places.wrote];
    }

    event Asked { form: Form; }
    event Reported { form: Form; }
    event Start { key: worker-orders::Key; task: worker-orders::Task; at: agentic-sdk::WorkforceTick; }
    event Stop { key: worker-orders::Key; }
    event Running {}
    event Look { key: worker-orders::Key; }
    event Release { key: worker-orders::Key; }
    event Follow { key: worker-orders::Key; from: Int; }
    event Confined { key: worker-orders::Key; confinement: worker-orders::Confinement; }
    event Routed { key: worker-orders::Key; model: worker-orders::Name; }
    event Spent { key: worker-orders::Key; used: worker-orders::Cost; at: agentic-sdk::WorkforceTick; }
    event Finished { key: worker-orders::Key; reply: worker-orders::Reply; used: worker-orders::Cost?; at: agentic-sdk::WorkforceTick; }
    event Lost { key: worker-orders::Key; }
    event Listed {}
    event Ordered { key: worker-orders::Key; }
    event SupervisorOnly {}
    event CallerOnly {}
    event Passed { at: agentic-sdk::WorkforceTick; }
    event Listing { told: Told; }
    event Visit { place: Place; key: worker-orders::Key?; }
    event Compared { place: Place; files: Files; left: Left?; open: List<worker-orders::Open>; at: agentic-sdk::WorkforceTick; met: agentic-sdk::WorkforceTick?; }
    event Waits { one: worker-orders::Open; at: agentic-sdk::WorkforceTick; }
    event Blind { place: Place; }
    event Put { path: String; text: String; }
    event Noted { path: String; foreign: Bool; failed: Bool; at: agentic-sdk::WorkforceTick; }

    /// The place that was looked at last, and when.
    state { turn: Place = 0; looked: Time = 0; }

    let second: agentic-sdk::WorkforceTick = floor(now);
    let open: List<worker-orders::Open> = agentic-sdk::open_work(parts.crew.workers, if params.mode == agentic-sdk::HarnessMode.supervised { params.hazards } else { [] }, if params.mode == agentic-sdk::HarnessMode.supervised { params.bounds } else { [] });
    let installed: List<Place> = map(range(if params.places == null { 0 } else { params.places }), |i| i + 1);
    /// The places with a run and those that nobody has looked at. When there are none, each place has its turn, so a fault shows without a run.
    let urgent: List<Place> = filter(let.installed, |place| any(parts.places.orders, |order| order.place == place) || all(parts.places.stations, |station| station.place != place));
    let due: List<Place> = if len(let.urgent) == 0 { let.installed } else { let.urgent };
    /// When something was last asked of a place, or a worker was ordered. A stop that no place has heard of is new at each look.
    let asked: List<agentic-sdk::WorkforceTick> = flatten([
        map(parts.places.orders, |order| order.since),
        map(let.open, |one| one.due - one.task.duration),
        map(filter(let.open, |one| one.stop != null && any(parts.places.orders, |order| order.key == one.key && order.halting == Halting.none && !order.closed)), |one| floor(state.looked)),
    ]);
    /// Seconds to the next look: one in the first two minutes after a question. Later each place has its turn within a sixtieth of the time since.
    /// After a night in which nobody ran it, the program looks once at the start and then after this many seconds.
    let pause: Int = if len(let.asked) > 0 { max([1, floor((floor(state.looked) - max(let.asked)) / (60 * max([1, len(let.due)])))]) } else if len(let.urgent) > 0 { 1 } else { 60 };
    let dues: List<agentic-sdk::WorkforceTick> = map(filter(parts.crew.workers, |worker| worker.end == null && worker.cause == null), |worker| worker.due);

    #[on([{system: CallerDoor, event: Line, with: {text: event.text}}])]
    operation ask(text: String) {
        let form = formOf(text);
        require form != null;
        emit Asked {form: form};
    }

    #[on([{system: Service, event: Asked, with: {form: event.form}}])]
    operation decide(form: Form) {
        require given(flatten([planned(form), supervised(form)]));
        emit Start {key: form.start.key, task: form.start.task, at: second} when form.start != null;
        emit Stop {key: form.stop.key} when form.stop != null;
        emit Running {} when form.running != null;
        emit Look {key: form.result.key} when form.result != null;
        emit Release {key: form.release.key} when form.release != null;
        emit Follow {key: form.record.key, from: form.record.from} when form.record != null;
        emit Listing {told: Told.broken(parts.places.let.broken)} when form.broken != null;
        emit SupervisorOnly {} when given(supervised(form));
    }

    #[on([{system: SupervisorDoor, event: Line, with: {text: event.text}}])]
    operation report(text: String) {
        let form = formOf(text);
        require form != null;
        emit Reported {form: form};
    }

    #[on([{system: Service, event: Reported, with: {form: event.form}}])]
    operation observe(form: Form) {
        require given(flatten([planned(form), supervised(form)]));
        let reply = if form.finished == null { null } else { replyOf(form.finished.reply) };
        require form.finished == null || reply != null;
        emit Confined {key: form.confined.key, confinement: form.confined.confinement} when form.confined != null;
        emit Routed {key: form.routed.key, model: form.routed.model} when form.routed != null;
        emit Spent {key: form.spent.key, used: form.spent.used, at: second} when form.spent != null;
        emit Finished {key: form.finished.key, reply: reply, used: form.finished.used, at: second} when form.finished != null;
        emit Lost {key: form.lost.key} when form.lost != null;
        emit Listed {} when form.open != null;
        emit Ordered {key: form.order.key} when form.order != null;
        emit CallerOnly {} when given(planned(form));
    }

    /// The deadline is kept by the program. No entry has to ask for it.
    #[at(if len(dues) == 0 { null } else { min(dues) })]
    operation expire() {
        emit Passed {at: second};
    }

    /// One place at a time.
    #[at(if len(let.installed) == 0 { null } else { state.looked + let.pause })]
    operation round() {
        let later = filter(let.due, |place| place > state.turn);
        let place: Place = min(if len(later) == 0 { let.due } else { later });
        let order: Order? = first(filter(parts.places.orders, |order| order.place == place));
        emit Visit {place: place, key: if order == null { null } else { order.key }};
        update { turn: place, looked: now };
    }

    #[on([{system: Folders, event: Looked}])]
    operation compare(place: Place, files: Files, left: Left?) {
        let waits = first(filter(let.open, |one| all(parts.places.orders, |order| order.key != one.key)));
        emit Compared {place: place, files: files, left: left, open: let.open, at: second, met: if parts.caller.listener == null || parts.caller.met == null { null } else { floor(parts.caller.met) }};
        emit Waits {one: waits, at: second} when waits != null;
    }

    #[on([{system: Folders, event: Unread}])]
    operation blind(place: Place) {
        emit Blind {place: place};
    }

    /// The next file goes out as soon as the one before is saved as written. The order has the form of the content of `start`.
    #[auto(true)]
    operation write() {
        require parts.places.let.next != null && !parts.folders.let.writing;
        let next: Write = parts.places.let.next;
        let one: agentic-sdk::CrewWorker? = first(filter(parts.crew.workers, |worker| worker.key == next.key));
        require next.text != null || one != null;
        emit Put {path: next.path, text: if next.text != null { next.text } else { to_json(Begin {key: one.key, task: one.task}) }};
    }

    /// When a stop came in between, another file is the next one, and `Places` refuses the report.
    #[on([{system: Folders, event: Wrote}])]
    operation note(path: String, foreign: Bool, failed: Bool) {
        emit Noted {path: path, foreign: foreign, failed: failed, at: second};
    }
}
