systems 2

package workforce;

use harness;

/// The program around `Crew`. It has one entry for the caller and one for the supervisor.
/// It keeps the records of `Crew`, reads what a worker wrote about its run, and starts no process.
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
struct EntryForm { name: FieldName; value: AnswerForm; }
struct ResultForm { fields: List<EntryForm>; change: Change?; }
struct ReplyForm { answered: ResultForm?; failed: harness::Failure?; exited: Bool?; stopped: Bool?; limited: Bound?; lost: Proof?; }

struct Begin { key: Key; task: Task; }
struct Named { key: Key; }
struct Nothing {}
struct Following { key: Key; from: Int; }
struct Routing { key: Key; model: RouteName; }
struct Spending { key: Key; used: Cost; }
struct Confining { key: Key; confinement: Confinement; }
struct Closing { key: Key; reply: ReplyForm; used: Cost?; }

/// Both entries read every request, so each can refuse by name what belongs to the other one.
struct Form {
    start: Begin?; stop: Named?; running: Nothing?; result: Named?; release: Named?; record: Following?;
    confined: Confining?; routed: Routing?; spent: Spending?; finished: Closing?; lost: Named?; open: Nothing?;
}

enum Told { done, refused(String), running(List<Key>), status(Status), record(Page), open(List<Open>) }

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
    [form.start != null, form.stop != null, form.running != null, form.result != null, form.release != null, form.record != null]
}

fn supervised(form: Form) -> List<Bool> {
    [form.confined != null, form.routed != null, form.spent != null, form.finished != null, form.lost != null, form.open != null]
}

fn answerOf(form: AnswerForm) -> Answer? {
    if !given([form.text != null, form.number != null, form.flag != null, form.texts != null]) { null }
    else if form.text != null { Answer.text(form.text) }
    else if form.number != null { Answer.number(form.number) }
    else if form.flag != null { Answer.flag(form.flag) }
    else { Answer.texts(form.texts) }
}

fn replyOf(form: ReplyForm) -> Reply? {
    if !given([form.answered != null, form.failed != null, form.exited != null, form.stopped != null, form.limited != null, form.lost != null]) { null }
    else if form.failed != null { Reply.failed(form.failed) }
    else if form.limited != null { Reply.limited(form.limited) }
    else if form.lost != null { Reply.lost(form.lost) }
    else if form.exited != null { if form.exited { Reply.exited } else { null } }
    else if form.stopped != null { if form.stopped { Reply.stopped } else { null } }
    else if any(form.answered.fields, |entry| answerOf(entry.value) == null) { null }
    else {
        Reply.answered(Result {
            fields: map(form.answered.fields, |entry| Entry {name: entry.name, value: answerOf(entry.value)}),
            change: form.answered.change,
        })
    }
}

/// `Crew` with an answer to every operation. It changes no rule of the contract.
#[extends(Crew)]
system AnsweringCrew {
    event Planned { told: Told; }
    event Supervised { told: Told; }
    /// An operation that a request asked for was refused. `reason` is the name of the refusal.
    event PlanRefused { event: String; reason: String; }
    event ReportRefused { event: String; reason: String; }

    #[override]
    #[on([{system: Service, event: Start, with: {key: event.key, task: event.task, at: event.at}, failure: PlanRefused}])]
    operation start(key: Key, task: Task, at: Tick) {
        /// More results of the longest line are not proven to fit in the default memory of the host.
        require held <= 40 else invalid-limit;
        emit Planned {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Stop, with: {key: event.key}, failure: PlanRefused}])]
    operation stop(key: Key) {
        emit Planned {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Release, with: {key: event.key}, failure: PlanRefused}])]
    operation release(key: Key) {
        emit Planned {told: Told.done};
    }

    /// `Records` has the answer.
    #[override]
    #[on([{system: Service, event: Follow, with: {key: event.key, from: event.from}, failure: PlanRefused}])]
    operation record(key: Key, from: Int) {}

    #[on([{system: Service, event: Running}])]
    operation list() {
        emit Planned {told: Told.running(map(active, |worker| worker.key))};
    }

    #[on([{system: Service, event: Look, with: {key: event.key}, failure: PlanRefused}])]
    operation look(key: Key) {
        let status = lookup(state.workers, state.past, key);
        require status != null else unknown-key;
        emit Planned {told: Told.status(status)};
    }

    #[on([{system: Service, event: Listed}])]
    operation unfinished() {
        emit Supervised {told: Told.open(openOf(state.workers, if supervised { params.hazards } else { [] }, if supervised { params.bounds } else { [] }))};
    }

    #[override]
    #[on([{system: Service, event: Confined, with: {key: event.key, confinement: event.confinement}, failure: ReportRefused}])]
    operation confined(key: Key, confinement: Confinement) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Routed, with: {key: event.key, model: event.model}, failure: ReportRefused}])]
    operation routed(key: Key, model: RouteName) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Spent, with: {key: event.key, used: event.used, at: event.at}, failure: ReportRefused}])]
    operation spent(key: Key, used: Cost, at: Tick) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Finished, with: {key: event.key, reply: event.reply, used: event.used, at: event.at}, failure: ReportRefused}])]
    operation finished(key: Key, reply: Reply, used: Cost?, at: Tick) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Lost, with: {key: event.key}, failure: ReportRefused}])]
    operation lost(key: Key) {
        emit Supervised {told: Told.done};
    }

    #[override]
    #[on([{system: Service, event: Passed, with: {at: event.at}}])]
    operation tick(at: Tick) {}
}

/// One entry. It holds one connection and one request at a time; other callers wait in the listener's queue.
system Door {
    effects network;

    params { longest: Int = 65536; }

    event Line { text: String; }

    state {
        listener: ListenerHandle? = null;
        bound: String = "";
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
        update { stream: answer.stream, known: false, input: "", output: "", rest: [], open: false, ending: false, skipping: false };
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
    params { total: Cost? = null; }

    #[auto(true)]
    operation listen() answers { listener: ListenerHandle?, bound: String, failure: String }
        via boundary::tcp_listen { name: "caller" }
    {
        require params.total != null else no-total;
        require state.listener == null;
        require answer.failure == "";
        update { listener: answer.listener, bound: answer.bound };
    }

    #[on([{system: AnsweringCrew, event: Planned, with: {told: event.told}}, {system: AnsweringCrew, event: PlanRefused, with: {told: Told.refused(event.reason)}}, {system: Records, event: Followed, with: {told: event.told}}, {system: Service, event: SupervisorOnly, with: {told: Told.refused("supervisor-only")}}])]
    operation reply(told: Told) {
        require state.open;
        let all = pieces(to_json_nulls(told) + "\n");
        update { open: false, output: octets(all[0], "utf8"), rest: slice(all, 1, len(all)) };
    }
}

#[extends(Door)]
system SupervisorDoor {
    #[auto(true)]
    operation listen() answers { listener: ListenerHandle?, bound: String, failure: String }
        via boundary::tcp_listen { name: "supervisor" }
    {
        require state.listener == null;
        require answer.failure == "";
        update { listener: answer.listener, bound: answer.bound };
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
    confine { roots: ["workers"]; }

    event Followed { told: Told; }

    /// A run without a file has not begun, so its page is empty.
    #[on([{system: AnsweringCrew, event: Wanted, with: {key: event.key, from: event.from}}])]
    operation follow(key: Key, from: Int) answers { content: String, version: String, failure: String }
        via boundary::fs_get { path: "workers/" + input.key + "/activity.jsonl" }
    {
        let readable = answer.failure == "" && utf8_valid(answer.content);
        emit Followed {told: if readable { Told.record(page(octets_text(answer.content, "utf8"), input.from)) } else { Told.refused("unavailable") }};
    }
}

system Service {
    effects clock;

    /// The user of the program sets these in the instance. The defaults are those of `Crew`.
    params {
        /// The most that all runs of the caller may cost together. Null means that nobody has set it. Then the entry `caller` stays closed.
        total: Cost? = null;
        limits: List<Limit> = [Limit {role: "implementer", tools: [], ceiling: 1000000, duration: 3000, writes: true}];
        longestTask: Tick = 3000;
        capacity: Int = 1; held: Int? = null;
        mode: harness::Mode = harness::Mode.recorded;
        hazards: List<Hazard> = [];
        bounds: List<Bound> = [];
    }

    part crew: AnsweringCrew { total: params.total, limits: params.limits, longestTask: params.longestTask, capacity: params.capacity, held: params.held, mode: params.mode, hazards: params.hazards, bounds: params.bounds };
    part records: Records;
    part caller: CallerDoor { total: params.total };
    part supervisor: SupervisorDoor { longest: 262144 };

    event Asked { form: Form; }
    event Reported { form: Form; }
    event Start { key: Key; task: Task; at: Tick; }
    event Stop { key: Key; }
    event Running {}
    event Look { key: Key; }
    event Release { key: Key; }
    event Follow { key: Key; from: Int; }
    event Confined { key: Key; confinement: Confinement; }
    event Routed { key: Key; model: RouteName; }
    event Spent { key: Key; used: Cost; at: Tick; }
    event Finished { key: Key; reply: Reply; used: Cost?; at: Tick; }
    event Lost { key: Key; }
    event Listed {}
    event SupervisorOnly {}
    event CallerOnly {}
    event Passed { at: Tick; }

    let second: Tick = floor(now);
    let dues: List<Tick> = map(filter(parts.crew.workers, |worker| worker.end == null && worker.cause == null), |worker| worker.due);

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
        emit CallerOnly {} when given(planned(form));
    }

    /// The deadline is kept by the program. No entry has to ask for it.
    #[at(if len(dues) == 0 { null } else { min(dues) })]
    operation expire() {
        emit Passed {at: second};
    }
}
