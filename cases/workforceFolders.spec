systems 2

package workforce;

use worker-orders;

/// The program with one place. Each entry of `folders.read` is one file, and eight of them are one look in the order of `placeFiles`.
/// The last entry of a list answers every later call.
extend system Service {
    /// A worker from the order to its answer. The permit is saved as written before the request goes out, and nobody reports at an entry.
    /// The place is free only after the look that follows the end.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "S0VZPWsxClRSRUU9Y29weS0xCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "S0VZPWsxClJFU1VMVD1zdWNjZXNzCkNPREU9ZXhpdGVkCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
    ], "folders.leave": [{content: "", version: "", failure: ""}, {content: "eyJtb2RlbCI6ImNvZGUiLCJ1c2VkIjoyMDB9", version: "v", failure: ""}, {content: "eyJtb2RlbCI6ImNvZGUiLCJ1c2VkIjozMDAsInJlcGx5Ijp7ImFuc3dlcmVkIjp7ImZpZWxkcyI6W3sibmFtZSI6InN1bW1hcnkiLCJ2YWx1ZSI6eyJ0ZXh0IjoiVHdvIGZpbGVzIGNoYW5nZWQuIn19XSwiY2hhbmdlIjpudWxsfX19", version: "v", failure: ""}], "folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario throughFiles {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.caller.output == line("\"done\""); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 1.5 expect { parts.folders.path == "ask/start-1"; parts.folders.text == "KEY=k1\n"; parts.places.orders[0].step == Step.asked; };
        step crew.running() at 2.5 expect { parts.crew.workers[0].model == null; };
        step crew.running() at 3.5 expect { parts.crew.workers[0].model == "code"; parts.crew.workers[0].used == 200; parts.crew.workers[0].end == null; };
        step caller.receive(data: line("{\"result\":{\"key\":\"k1\"}}"), closed: false, failure: "") at 4.5 expect { parts.caller.output == line(to_json_nulls(Told.status(worker-orders::Status {key: "k1", goal: "7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d", model: "code", used: 300, measured: true, stopping: false, end: worker-orders::End.completed(worker-orders::TaskResult {fields: [worker-orders::FieldEntry {name: "summary", value: worker-orders::FieldAnswer.text("Two files changed.")}], change: null}), late: null}))); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 5.5 expect { parts.places.orders[0].closed; };
        step crew.running() at 6.5 expect { parts.places.orders == []; };
    }

    /// The program was killed after a write and before its save. It writes again, reads its own text and goes on, for the order and for the permit. The third write finds the file gone and writes anew.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
    ], "folders.leave": [{content: "", version: "", failure: ""}], "folders.put": [{version: "", conflict: true, failure: ""}, {version: "", conflict: true, failure: ""}, {version: "", conflict: true, failure: ""}, {version: "v", conflict: false, failure: ""}], "folders.compare": [{content: "eyJrZXkiOiJrMSIsInRhc2siOnsiY2VpbGluZyI6NTAwLCJkdXJhdGlvbiI6OTksImZpZWxkcyI6W3sia2luZCI6InRleHQiLCJuYW1lIjoic3VtbWFyeSIsInJlcXVpcmVkIjp0cnVlfV0sImdvYWwiOiJGaXggdGhlIHJldHJ5IHJ1bGUuIiwicm9sZSI6ImltcGxlbWVudGVyIiwidG9vbHMiOltdLCJ3b3Jrc3BhY2UiOiJjb3B5LTEifX0", version: "v", failure: ""}, {content: "S0VZPWsxClRSRUU9Y29weS0xCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}]})]
    scenario writtenTwice {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 1.5 expect { parts.places.orders[0].step == Step.asked; !parts.folders.let.writing; parts.places.let.broken == []; };
    }

    /// Somebody else's permit stands there. It is not written over. The place is reported, and without another place the run ends without a cost.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "S0VZPWs3ClRSRUU9Y29weS03Cg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
    ], "folders.leave": [{content: "", version: "", failure: ""}], "folders.put": [{version: "v", conflict: false, failure: ""}, {version: "", conflict: true, failure: ""}], "folders.compare": [{content: "S0VZPWs3ClRSRUU9Y29weS03Cg", version: "v", failure: ""}]})]
    scenario foreignFile {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"broken\":{}}"), closed: false, failure: "") at 1.5 expect { parts.caller.output == line(to_json_nulls(Told.broken([Station {place: 1, ready: "start 1\n", fault: Fault.foreign}]))); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 2.5 expect { parts.places.orders == []; parts.crew.workers[0].end == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); parts.crew.workers[0].used == 0; };
    }

    /// The folder cannot be written, so not even the order gets there. The same rule holds.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
    ], "folders.leave": [{content: "", version: "", failure: ""}], "folders.put": [{version: "", conflict: false, failure: "io: the folder cannot be written"}]})]
    scenario lockedFolder {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"broken\":{}}"), closed: false, failure: "") at 1.5 expect { parts.caller.output == line(to_json_nulls(Told.broken([Station {place: 1, ready: "start 1\n", fault: Fault.unwritable}]))); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 2.5 expect { parts.folders.path == "may/order-k1"; parts.folders.text == "{\"key\":\"k1\",\"task\":{\"ceiling\":500,\"duration\":99,\"fields\":[{\"kind\":\"text\",\"name\":\"summary\",\"required\":true}],\"goal\":\"Fix the retry rule.\",\"role\":\"implementer\",\"tools\":[],\"workspace\":\"copy-1\"}}"; parts.crew.workers[0].end == worker-orders::End.failed(worker-orders::WorkerFailure.unavailable); parts.crew.workers[0].used == 0; parts.crew.workers[0].measured; };
    }

    /// A file of the place cannot be read. Nobody guesses what it says: the place takes no run, and the start ends as `unavailable`.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: "io: the file cannot be read"},
    ], "folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario unreadFile {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"broken\":{}}"), closed: false, failure: "") at 1.5 expect { parts.caller.output == line(to_json_nulls(Told.broken([Station {place: 1, ready: null, fault: Fault.unreadable}]))); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 3.5 expect { parts.places.orders == []; };
    }

    /// No place is installed. It is reported by its number, also when nobody orders a worker.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
    ], "folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario emptyPlace {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: line("{\"broken\":{}}"), closed: false, failure: "") at 10.5 expect { parts.caller.output == line(to_json_nulls(Told.broken([Station {place: 1, ready: null, fault: null}]))); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
    }

    /// The caller stops a worker that runs. The stop goes out as a file, and the end is the one that the units wrote. The cost is not known.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "S0VZPWsxClRSRUU9Y29weS0xCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "S0VZPWsxClRSRUU9Y29weS0xCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
        {content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "S0VZPWsxCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "S0VZPWsxClJFU1VMVD1zdWNjZXNzCkNPREU9a2lsbGVkCg", version: "v", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""}, {content: "", version: "", failure: ""},
    ], "folders.leave": [{content: "eyJtb2RlbCI6ImNvZGUiLCJ1c2VkIjoyMDB9", version: "v", failure: ""}], "folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario stoppedThroughFiles {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step caller.receive(data: line("{\"stop\":{\"key\":\"k1\"}}"), closed: false, failure: "") at 2.5 expect { parts.caller.output == line("\"done\""); };
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 3.5 expect { parts.folders.path == "ask/stop-1"; parts.places.orders[0].halting == Halting.asked; parts.crew.workers[0].end == null; };
        step crew.running() at 4.5 expect { parts.crew.workers[0].end == worker-orders::End.stopped; !parts.crew.workers[0].measured; };
    }

    /// The units took the request and say nothing more. The time counts from the first connection, and after 30 seconds the run is unknown.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [{content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}], "folders.leave": [{content: "", version: "", failure: ""}], "folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario silentUnits {
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "") expect { parts.caller.met == null; };
        step caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "") expect { parts.caller.met != null; };
        step caller.identify(secure: true, peer_fingerprint: "c1");
        step caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "");
        step caller.send(sent: octets_len(parts.caller.output), failure: "", pending: false);
        step crew.running() at 29.5 expect { parts.crew.workers[0].end == null; map(parts.places.let.broken, |station| station.fault) == [null]; };
        step crew.running() at 33.5 expect { parts.crew.workers[0].end == worker-orders::End.unknown; map(parts.places.let.broken, |station| station.fault) == [Fault.silent]; };
    }

    /// With places nobody else says how a worker ended: the entry of the supervisor stays shut.
    #[cases([{name: "placed", params: {total: 100000, places: 1}}])]
    #[host({"folders.read": [{content: "", version: "", failure: ""}]})]
    scenario ownPlaces {
        step supervisor.listen(listener: 8, bound: "127.0.0.1:2", failure: "") refused(own-places);
        step caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
    }
}

/// What counts of the file that a worker leaves.
system Leaving {
    query leaves(text: String) -> Left? { leftIn(text) }

    /// An answer without a cost is no answer. A worker cannot say that it was stopped, limited or lost. A file that nobody can read says nothing.
    /// A reason is read as the last line of the record is.
    scenario leaves {
        step leaves("{\"model\":\"code\",\"used\":3}") expect { result == Left {model: "code", used: 3, reply: null}; };
        step leaves("{\"used\":3,\"reply\":{\"answered\":{\"fields\":[]}}}") expect { result == Left {model: null, used: 3, reply: worker-orders::Reply.answered(worker-orders::TaskResult {fields: [], change: null})}; };
        step leaves("{\"model\":\"code\",\"reply\":{\"answered\":{\"fields\":[]}}}") expect { result == Left {model: "code", used: null, reply: null}; };
        step leaves("{\"reply\":{\"failed\":\"outputLimit\"}}") expect { result == Left {model: null, used: null, reply: worker-orders::Reply.failed(worker-orders::WorkerFailure.outputLimit)}; };
        step leaves("{\"used\":3,\"reply\":{\"stopped\":true}}") expect { result == Left {model: null, used: 3, reply: null}; };
        step leaves("{\"used\":3,\"reply\":{\"limited\":\"memory\"}}") expect { result == Left {model: null, used: 3, reply: null}; };
        step leaves("{\"used\":3,\"reply\":{\"lost\":{\"run\":\"k1\",\"restarted\":true}}}") expect { result == Left {model: null, used: 3, reply: null}; };
        step leaves("{\"model\":\"code\",\"used\":3,\"reply\":null,\"reason\":\"deadline\"}") expect { result == Left {model: "code", used: 3, reply: worker-orders::Reply.failed(worker-orders::WorkerFailure.timeout)}; };
        step leaves("{\"used\":3,\"reason\":\"turn-limit\"}") expect { result == Left {model: null, used: 3, reply: null}; };
        step leaves("{\"used\":") expect { result == null; };
        step leaves("") expect { result == null; };
    }
}

/// How often the program looks at its places.
system Night {
    part service: Service { total: 100000, places: 1 };

    state { looks: Int = 0; }

    #[on([{system: Service, event: Visit}])]
    operation count() {
        update { looks: state.looks + 1 };
    }

    /// Ten hours in one step. The looks get rarer with the time, so there are only a few.
    #[host({"service.folders.read": [{content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}], "service.folders.leave": [{content: "", version: "", failure: ""}], "service.folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario withoutWorker {
        step service.crew.running() at 36000 expect { state.looks <= 600; };
    }

    #[host({"service.folders.read": [{content: "c3RhcnQgMQo", version: "v", failure: ""}, {content: "", version: "", failure: ""}], "service.folders.leave": [{content: "", version: "", failure: ""}], "service.folders.put": [{version: "v", conflict: false, failure: ""}]})]
    scenario withWorker {
        step service.caller.listen(listener: 7, bound: "127.0.0.1:1", failure: "");
        step service.caller.accept(stream: 11, peer: "127.0.0.1:3", failure: "");
        step service.caller.identify(secure: true, peer_fingerprint: "c1");
        step service.caller.receive(data: begin("k1", "copy-1"), closed: false, failure: "") expect { parts.service.parts.caller.output == line("\"done\""); };
        step service.caller.send(sent: octets_len(parts.service.parts.caller.output), failure: "", pending: false);
        step service.crew.running() at 36000 expect { state.looks <= 600; };
    }
}
