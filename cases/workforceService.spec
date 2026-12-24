systems 2

package workforce;

use agentic-sdk;
use worker-orders;

fn line(text: String) -> String {
    octets(text + "\n", "utf8")
}

fn told(used: worker-orders::Cost, measured: Bool, end: worker-orders::End?) -> String {
    line(to_json_nulls(Told.status(worker-orders::Status {key: "k1", goal: "7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d", model: null, used: used, measured: measured, stopping: false, end: end, late: null})))
}

fn begin(key: String, workspace: String) -> String {
    line("{\"start\":{\"key\":\"" + key + "\",\"task\":{\"role\":\"implementer\",\"goal\":\"Fix the retry rule.\",\"workspace\":\"" + workspace
        + "\",\"tools\":[],\"fields\":[{\"name\":\"summary\",\"kind\":\"text\",\"required\":true}],\"ceiling\":500,\"duration\":99}}}")
}

fn listed(stop: worker-orders::Cause?) -> String {
    line(to_json_nulls(Told.open([Brief {
        key: "k1", role: "implementer", workspace: "copy-1", goal: "7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d",
        writes: true, due: 99, used: 0, stop: stop, lost: false, hazards: [], bounds: [], confined: false, model: null,
    }])))
}

fn ordered() -> String {
    line(to_json_nulls(Told.order(worker-orders::Task {role: "implementer", goal: "Fix the retry rule.", workspace: "copy-1", tools: [], fields: [worker-orders::TaskField {name: "summary", kind: worker-orders::FieldType.text, required: true}], ceiling: 500, duration: 99})))
}

fn answered(value: String) -> String {
    line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"answered\":{\"fields\":[{\"name\":\"summary\",\"value\":" + value + "}],\"change\":null}},\"used\":300}}")
}

fn reported(stops: String, sets: String) -> String {
    line("{\"confined\":{\"key\":\"k1\",\"confinement\":{\"stops\":[" + stops + "],\"sets\":[" + sets + "]}}}")
}

fn reviewing(key: String, tools: String) -> String {
    line("{\"start\":{\"key\":\"" + key + "\",\"task\":{\"role\":\"reviewer\",\"goal\":\"Prüfe den Vorschlag „Wiederholen“.\",\"workspace\":\"copy-1\",\"tools\":[" + tools
        + "],\"fields\":[{\"name\":\"passed\",\"kind\":\"flag\",\"required\":true},{\"name\":\"note\",\"kind\":\"text\",\"required\":true}],\"ceiling\":500,\"duration\":99}}}")
}

/// `goal` is what `sha256sum` says of the bytes of the goal in UTF-8.
fn reviewed(model: worker-orders::Name?, used: worker-orders::Cost, measured: Bool, end: worker-orders::End?) -> String {
    line(to_json_nulls(Told.status(worker-orders::Status {
        key: "k1", goal: "30d83b245146c971ed91830bc8859cc2f248a664313d027c9dbe4e8d2104260d", model: model, used: used, measured: measured, stopping: false, end: end, late: null,
    })))
}

/// The same line with a goal of 20000 characters.
fn long(value: String) -> String {
    replace(octets_text(value, "utf8"), "Fix the retry rule.", join_with(map(range(2000), |i| "0123456789"), ""))
}

/// Both entries of the program with recorded lines. The scenario gives what the network would give.
extend system Service {
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario callerAndSupervisor {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); len(parts.crew.workers) == 1; };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"running\":{}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"running\":[\"k1\"]}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"spent\":{\"key\":\"k1\",\"used\":200}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == told(200, false, null); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: answered("{\"text\":\"Two files changed.\"}"), closed: false, failure: "");
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == told(300, true, worker-orders::End.completed(worker-orders::TaskResult {fields: [worker-orders::FieldEntry {name: "summary", value: worker-orders::FieldAnswer.text("Two files changed.")}], change: null})); };
    }

    /// The caller reads the result, then releases it. The answer after that has the cost and the kind of the end.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario releaseAfterReading {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"release\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"unfinished\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: answered("{\"text\":\"Two files changed.\"}"), closed: false, failure: "");
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step caller.receive(data: line("{\"release\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); len(parts.crew.workers) == 0; };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == told(300, true, worker-orders::End.released(worker-orders::Ending.completed)); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); len(parts.crew.workers) == 0; };
    }

    /// The supervisor names the sandbox before it starts the worker. The caller reads which limit ended the worker.
    #[cases([{name: "supervised", params: {total: 100000, mode: agentic-sdk::HarnessMode.supervised, hazards: ["write-outside-root"], bounds: ["memory"]}}])]
    scenario sandboxOfAWorker {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: answered("{\"text\":\"Two files changed.\"}"), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"unconfined\"}"); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: reported("", "\"memory\""), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"open-hazard\"}"); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: reported("\"write-outside-root\"", "\"memory\""), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"limited\":\"memory\"},\"used\":300}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == told(300, true, worker-orders::End.limited("memory")); };
    }

    /// Somebody stopped the unit from outside. The caller asked for no stop and reads `stopped`, never a wrong answer of the worker.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario stoppedFromOutside {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"stopped\":false},\"used\":null}}"), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"unreadable\"}"); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"stopped\":true},\"used\":null}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == told(0, false, worker-orders::End.stopped); };
    }

    /// The supervisor reads what to start and what to stop from its own entry, and the order of the worker that it is about to start. The caller has no use for either.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario openWorkers {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step supervisor.receive(data: line("{\"open\":{}}"), closed: false, failure: "") expect { parts.supervisor.output == line("{\"open\":[]}"); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"open\":{}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"supervisor-only\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"open\":{}}"), closed: false, failure: "") expect { parts.supervisor.output == listed(null); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"order\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.supervisor.output == ordered(); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"order\":{\"key\":\"k2\"}}"), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"unknown-key\"}"); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step caller.receive(data: line("{\"stop\":{\"key\":\"k1\"}}"), closed: false, failure: "");
        step supervisor.receive(data: line("{\"open\":{}}"), closed: false, failure: "") expect { parts.supervisor.output == listed(worker-orders::Cause.caller); };
    }

    /// An answer longer than one piece leaves in order, also when the network takes only a part of a piece.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario longAnswer {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: octets(long(begin("k1", "copy-1")), "utf8"), closed: false, failure: "");
        step supervisor.receive(data: line("{\"order\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.supervisor.output == octets(slice(long(ordered()), 0, 16384), "utf8"); };
        step supervisor.send(sent: 16000, failure: "", pending: false) expect { parts.supervisor.output == octets(slice(long(ordered()), 16000, 16384), "utf8"); };
        step supervisor.send(sent: 384, failure: "", pending: false) expect { parts.supervisor.output == octets(slice(long(ordered()), 16384, len(long(ordered()))), "utf8"); };
        step supervisor.send(sent: len(long(ordered())) - 16384, failure: "", pending: false) expect { parts.supervisor.output == ""; len(parts.supervisor.rest) == 0; };
    }

    /// A line of 262144 octets is read. One over the limit arrives in three parts, the last one with the next request. Only the long one is refused.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario tooLong {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: octets(join_with(map(range(16000), |i| "0123456789"), ""), "utf8"), closed: false, failure: "") expect { parts.caller.output == ""; !parts.caller.skipping; };
        step caller.receive(data: octets(join_with(map(range(16000), |i| "0123456789"), ""), "utf8"), closed: false, failure: "") expect { parts.caller.output == ""; parts.caller.skipping; octets_len(parts.caller.input) == 0; };
        step caller.receive(data: octets("0\n{\"running\":{}}\n", "utf8"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"too-long\"}"); !parts.caller.skipping; };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false) expect { parts.caller.output == line("{\"running\":[]}"); };
    }

    /// A request that arrives in parts, cut inside a character, is read as one line.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario inParts {
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step supervisor.receive(data: bytes_octets(slice(octets_bytes(line("{\"lost\":{\"key\":\"ü\"}}")), 0, 17)), closed: false, failure: "") expect { parts.supervisor.output == ""; };
        step supervisor.receive(data: bytes_octets(slice(octets_bytes(line("{\"lost\":{\"key\":\"ü\"}}")), 17, 22)), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"unknown-key\"}"); };
    }

    /// A refusal of the contract comes back by its name.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario refusalsComeBack {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: begin("k2", "copy-2"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"busy\"}"); len(parts.crew.workers) == 1; };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"lost\":{\"key\":\"k1\"}}"), closed: false, failure: "");
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step caller.receive(data: begin("k2", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"occupied\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"result\":{\"key\":\"k9\"}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"unknown-key\"}"); };
        step supervisor.receive(data: line("{\"spent\":{\"key\":\"k9\",\"used\":1}}"), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"unknown-key\"}"); };
    }

    /// The program reads the file of a worker that it knows, and no other. The last line of the first answer is still being written.
    #[cases([{name: "paid", params: {total: 100000}}])]
    #[host({"records.follow": [
        {content: "", version: "", failure: ""},
        {content: "eyJhdCI6MX0KeyJhdCI6Mn0KeyJhdCI", version: "v1", failure: ""},
        {content: "_w", version: "v2", failure: ""},
        {content: "", version: "", failure: "io: the folder cannot be read"},
    ]})]
    scenario recordOfAKnownWorker {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: line("{\"record\":{\"key\":\"k1\",\"from\":0}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"unknown-key\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"record\":{\"key\":\"k1\",\"from\":0}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"record\":{\"ended\":false,\"lines\":[],\"next\":0}}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"record\":{\"key\":\"k1\",\"from\":1}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"record\":{\"ended\":false,\"lines\":[\"{\\\"at\\\":2}\"],\"next\":2}}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"record\":{\"key\":\"k1\",\"from\":0}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"unavailable\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"record\":{\"key\":\"k1\",\"from\":0}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"unavailable\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"record\":{\"key\":\"k1\",\"from\":-1}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"invalid\"}"); };
    }

    /// Two requests in three pieces. The second waits until the first answer has left, also when it leaves in two pieces.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario pieces {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: octets("{\"runn", "utf8"), closed: false, failure: "") expect { octets_len(parts.caller.output) == 0; };
        step caller.receive(data: octets("ing\":{}}\n{\"stop\":", "utf8"), closed: false, failure: "") expect { parts.caller.output == line("{\"running\":[]}"); };
        step caller.receive(data: line("{\"key\":\"k1\"}}"), closed: false, failure: "");
        step caller.send(sent: 5, failure: "", pending: false) expect { octets_len(parts.caller.output) == 10; };
        step caller.send(sent: 10, failure: "", pending: false) expect { parts.caller.output == line("{\"refused\":\"unknown-key\"}"); };
    }

    /// The caller leaves before its answer. The change stays, and the next connection starts empty.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario callerLeaves {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.receive(data: "", closed: true, failure: "") expect { parts.caller.stream == 11; parts.caller.output == line("\"done\""); };
        step caller.send(sent: 7, failure: "", pending: false);
        step caller.close(ok: true) expect { parts.caller.stream == null; len(parts.crew.workers) == 1; };
        step caller.accept(stream: 13, peer: "127.0.0.1:5", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); len(parts.crew.workers) == 1; };
    }

    /// The connection breaks before the answer has left. The worker stays, and the next caller is served.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario callerBreaks {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.receive(data: "", closed: false, failure: "reset");
        step caller.send(sent: 0, failure: "reset", pending: false);
        step caller.close(ok: true) expect { parts.caller.stream == null; octets_len(parts.caller.output) == 0; len(parts.crew.workers) == 1; };
        step caller.accept(stream: 13, peer: "127.0.0.1:5", failure: "") expect { parts.caller.stream == 13; !parts.caller.ending; };
        step caller.identify(secure: true, peer_fingerprint: "c1");
    }

    /// The user of the program sets the roles, their limits and the number of workers.
    #[cases([{name: "two", params: {total: 100000, capacity: 2, limits: [worker-orders::Limit {role: "implementer", tools: [], ceiling: 500, duration: 99, writes: true}, worker-orders::Limit {role: "reviewer", tools: [], ceiling: 10, duration: 99, writes: false}]}}])]
    scenario ownLimits {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: begin("k2", "copy-2"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); len(parts.crew.workers) == 2; };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: begin("k3", "copy-3"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"busy\"}"); };
    }

    /// A review is a task like every other: a flag, a note and no tool that writes. Its verdict exists only with `completed`.
    /// The caller compares `goal` with the digest of the text that it sent.
    #[cases([{name: "reviewer", params: {total: 100000, limits: [worker-orders::Limit {role: "reviewer", tools: ["read_file", "search"], ceiling: 500, duration: 99, writes: false}]}}])]
    scenario review {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: reviewing("k1", "\"edit_file\""), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"tool-not-allowed\"}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: reviewing("k1", "\"read_file\",\"search\""), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == reviewed(null, 0, false, null); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"routed\":{\"key\":\"k1\",\"model\":\"code\"}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"answered\":{\"fields\":[{\"name\":\"passed\",\"value\":{\"flag\":false}},{\"name\":\"note\",\"value\":{\"text\":\"One case is missing.\"}}],\"change\":null}},\"used\":300}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == reviewed("code", 300, true, worker-orders::End.completed(worker-orders::TaskResult {fields: [worker-orders::FieldEntry {name: "passed", value: worker-orders::FieldAnswer.flag(false)}, worker-orders::FieldEntry {name: "note", value: worker-orders::FieldAnswer.text("One case is missing.")}], change: null})); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"release\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == reviewed("code", 300, true, worker-orders::End.released(worker-orders::Ending.completed)); };
    }

    /// A review whose reply was cut off has no verdict. The caller reads why.
    #[cases([{name: "reviewer", params: {total: 100000, limits: [worker-orders::Limit {role: "reviewer", tools: ["read_file", "search"], ceiling: 500, duration: 99, writes: false}]}}])]
    scenario reviewWithoutAVerdict {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: reviewing("k1", ""), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"failed\":\"outputLimit\"},\"used\":300}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == reviewed(null, 300, true, worker-orders::End.failed(worker-orders::WorkerFailure.outputLimit)); };
    }

    /// The supervisor reports the proof in a request, and the caller reads `lost`.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario provenGoneInARequest {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: true, peer_fingerprint: "5e");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"lost\":{\"run\":\"k2\",\"restarted\":true}}}}"), closed: false, failure: "") expect { parts.supervisor.output == line("{\"refused\":\"no-proof\"}"); };
        step supervisor.send(sent: octets_len(parts.supervisor.output), failure: "", pending: false);
        step supervisor.receive(data: line("{\"finished\":{\"key\":\"k1\",\"reply\":{\"lost\":{\"run\":\"k1\",\"boots\":{\"before\":\"b1\",\"now\":\"b2\"}}}}}"), closed: false, failure: "") expect { parts.supervisor.output == line("\"done\""); };
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") expect { parts.caller.output == told(0, false, worker-orders::End.lost); };
    }

    /// Who shows no certificate that the host has checked gets nothing. Its line stays unread, and the next caller is served.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario callerWithoutACertificate {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "") expect { !parts.caller.known; parts.caller.ending; };
        step caller.close(ok: true) expect { parts.caller.stream == null; octets_len(parts.caller.output) == 0; };
        step caller.accept(stream: 13, peer: "127.0.0.1:5", failure: "") expect { !parts.caller.known; };
        step caller.identify(secure: true, peer_fingerprint: "c1") expect { parts.caller.known; };
        step caller.receive(data: line("{\"running\":{}}"), closed: false, failure: "") expect { parts.caller.output == line("{\"running\":[]}"); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: "", closed: true, failure: "");
        step caller.close(ok: true) expect { !parts.caller.known; };
    }

    /// Without TLS there is no certificate. The entry of the supervisor has the same rule.
    scenario supervisorWithoutTls {
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step supervisor.identify(secure: false, peer_fingerprint: "") expect { !parts.supervisor.known; parts.supervisor.ending; };
        step supervisor.close(ok: true) expect { parts.supervisor.stream == null; };
    }

    /// The program opens no entry for the caller before somebody has set the limit of all its runs. The supervisor can still report.
    scenario noLimitNoEntry {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "") refused(no-total);
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "") expect { parts.supervisor.listener == 8; parts.caller.listener == null; };
    }

    #[cases([{name: "low", params: {total: 499}}])]
    scenario limitOfAllRunsInTheProgram {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"over-total\"}"); parts.crew.workers == []; };
    }

    /// The default of the program gives a role no tool. An order without the list is no order.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario toolsInTheRequest {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: octets(replace(octets_text(begin("k1", "copy-1"), "utf8"), "\"tools\":[]", "\"tools\":[\"run_check\"]"), "utf8"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"tool-not-allowed\"}"); parts.crew.workers == []; };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: octets(replace(octets_text(begin("k1", "copy-1"), "utf8"), "\"tools\":[],", ""), "utf8"), closed: false, failure: "") expect { parts.caller.output == line("{\"refused\":\"unreadable\"}"); parts.crew.workers == []; };
    }

    /// Nobody asks for the deadline. The clock of the program reaches it.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario deadline {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step crew.running() at 98 expect { parts.crew.workers[0].cause == null; };
        step crew.running() at 100 expect { parts.crew.workers[0].cause == worker-orders::Cause.deadline; };
    }
}

/// The user of the program can set the longest task. The caller reads the refusal by its name.
system LongestTask {
    params { longest: Int = 99; answer: String = "\"done\""; }
    part service: Service { total: 100000, longestTask: params.longest };

    #[cases([{name: "at", params: {longest: 99}}, {name: "over", params: {longest: 98, answer: "{\"refused\":\"over-duration\"}"}}])]
    scenario longestTask {
        step service.caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step service.caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step service.caller.identify(secure: true, peer_fingerprint: "c1");
        step service.caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.service.parts.caller.output == line(params.answer); };
    }
}

/// More places than the memory has room for are refused at the first start and not by the end of the program.
system WideLimits {
    params { held: Int = 16; answer: String = "\"done\""; }
    part service: Service { total: 100000, capacity: 9, held: params.held };

    #[cases([{name: "most", params: {held: 16}}, {name: "over", params: {held: 17, answer: "{\"refused\":\"invalid-limit\"}"}}, {name: "below", params: {held: 8, answer: "{\"refused\":\"invalid-limit\"}"}}])]
    scenario heldIsBounded {
        step service.caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step service.caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step service.caller.identify(secure: true, peer_fingerprint: "c1");
        step service.caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.service.parts.caller.output == line(params.answer); };
    }
}

/// The entry of the caller cannot report an end, and the entry of the supervisor cannot start a worker. Each says so by name.
system ForeignRequests {
    params { text: String = "{}"; }
    part service: Service { total: 100000 };

    #[cases([
        {name: "spent", params: {text: "{\"spent\":{\"key\":\"k1\",\"used\":1}}"}},
        {name: "finished", params: {text: "{\"finished\":{\"key\":\"k1\",\"reply\":{\"exited\":true},\"used\":1}}"}},
        {name: "lost", params: {text: "{\"lost\":{\"key\":\"k1\"}}"}},
        {name: "confined", params: {text: "{\"confined\":{\"key\":\"k1\",\"confinement\":{\"stops\":[],\"sets\":[]}}}"}},
        {name: "open", params: {text: "{\"open\":{}}"}},
        {name: "order", params: {text: "{\"order\":{\"key\":\"k1\"}}"}},
        {name: "routed", params: {text: "{\"routed\":{\"key\":\"k1\",\"model\":\"code\"}}"}},
    ])]
    scenario supervisorOnly {
        step service.caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step service.caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step service.caller.identify(secure: true, peer_fingerprint: "c1");
        step service.caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step service.caller.send(sent: octets_len(parts.service.parts.caller.output), failure: "", pending: false);
        step service.caller.receive(data: line(params.text), closed: false, failure: "") expect { parts.service.parts.caller.output == line("{\"refused\":\"supervisor-only\"}"); parts.service.parts.crew.workers[0].end == null; !parts.service.parts.crew.workers[0].measured; };
    }

    #[cases([
        {name: "start", params: {text: octets_text(begin("k1", "copy-1"), "utf8")}},
        {name: "stop", params: {text: "{\"stop\":{\"key\":\"k1\"}}"}},
        {name: "running", params: {text: "{\"running\":{}}"}},
        {name: "result", params: {text: "{\"result\":{\"key\":\"k1\"}}"}},
        {name: "release", params: {text: "{\"release\":{\"key\":\"k1\"}}"}},
        {name: "record", params: {text: "{\"record\":{\"key\":\"k1\",\"from\":0}}"}},
    ])]
    scenario callerOnly {
        step service.supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step service.supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step service.supervisor.identify(secure: true, peer_fingerprint: "5e");
        step service.supervisor.receive(data: line(params.text), closed: false, failure: "") expect { parts.service.parts.supervisor.output == line("{\"refused\":\"caller-only\"}"); len(parts.service.parts.crew.workers) == 0; };
    }
}

/// Lines that no entry can read. Each is answered, changes nothing and leaves the entry usable.
system UnreadLines {
    params { text: String = "{}"; value: String = "{}"; }
    part service: Service { total: 100000 };

    #[cases([
        {name: "noJson", params: {text: "{"}},
        {name: "list", params: {text: "[]"}},
        {name: "nothingAsked", params: {text: "{}"}},
        {name: "twoAsked", params: {text: "{\"running\":{},\"stop\":{\"key\":\"k1\"}}"}},
        {name: "unknownMember", params: {text: "{\"running\":{},\"other\":1}"}},
        {name: "wrongType", params: {text: "{\"stop\":{\"key\":7}}"}},
        {name: "missingMember", params: {text: "{\"start\":{\"key\":\"k1\"}}"}},
    ])]
    scenario unreadable {
        step service.caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step service.caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step service.caller.identify(secure: true, peer_fingerprint: "c1");
        step service.caller.receive(data: line(params.text), closed: false, failure: "") expect { parts.service.parts.caller.output == line("{\"refused\":\"unreadable\"}"); len(parts.service.parts.crew.workers) == 0; !parts.service.parts.caller.open; };
        step service.caller.send(sent: octets_len(parts.service.parts.caller.output), failure: "", pending: false);
        step service.caller.receive(data: line("{\"running\":{}}"), closed: false, failure: "") expect { parts.service.parts.caller.output == line("{\"running\":[]}"); };
    }

    #[cases([
        {name: "noMember", params: {value: "{}"}},
        {name: "twoMembers", params: {value: "{\"text\":\"a\",\"number\":1}"}},
        {name: "wrongType", params: {value: "{\"text\":1}"}},
    ])]
    scenario unreadableAnswer {
        step service.caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step service.supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "");
        step service.caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step service.caller.identify(secure: true, peer_fingerprint: "c1");
        step service.supervisor.accept(stream: 12, peer: "127.0.0.1:4", failure: "");
        step service.supervisor.identify(secure: true, peer_fingerprint: "5e");
        step service.caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step service.supervisor.receive(data: answered(params.value), closed: false, failure: "") expect { parts.service.parts.supervisor.output == line("{\"refused\":\"unreadable\"}"); parts.service.parts.crew.workers[0].reply == null; };
    }
}
