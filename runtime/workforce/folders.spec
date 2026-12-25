systems 2

package workforce;

use worker-orders;

/// The files of the places. The program reads all of them and writes only below `may` and `ask`, and only where nothing stands.
/// The bindings give the folder and hold the program to the same rule.

/// What a worker leaves about its run in `workers/<key>/left.json`. It replaces the file as a whole. `used` is the measured cost so far,
/// null when nobody knows it. Once the worker has ended by itself it has one of the last two: `reply`, or `reason` as the last line of its record names it.
struct LeftForm { model: worker-orders::Name?; used: worker-orders::Cost?; reply: ReplyForm?; reason: String?; }

/// The files of one place in the order in which they are read. A unit writes the later one before it takes the earlier one away.
fn placeFiles() -> List<String> {
    ["done/ready-", "done/stop-", "done/start-", "done/gone-", "done/ended-", "may/start-", "ask/start-", "ask/stop-"]
}

/// `texts` holds one entry for each of `placeFiles`, null where no file stands.
fn filesIn(texts: List<String?>) -> Files {
    Files {
        ready: texts[0], halted: valueIn(texts[1], "KEY"), begun: valueIn(texts[2], "KEY"), gone: valueIn(texts[3], "KEY"), ended: endedIn(texts[4]),
        waiting: texts[5] != null || texts[6] != null || texts[7] != null,
    }
}

/// A worker says that it has an answer or that it failed. How its unit ended is for the units to say, so any other reply counts as none.
/// An answer without a cost is none either: nobody could hold it to its ceiling.
fn leftIn(text: String) -> Left? {
    let read = parse_json_result(text);
    let form: LeftForm? = if read.ok { read.value } else { null };
    if form == null { null } else {
        let reply = if form.reply != null { replyOf(form.reply) } else if form.reason != null { endFor(form.reason) } else { null };
        let counts = match reply { worker-orders::Reply.answered(result) => form.used != null, worker-orders::Reply.failed(failure) => true, _ => false };
        Left {model: form.model, used: form.used, reply: if counts { reply } else { null }}
    }
}

/// No file. A worker leaves its cost 0 before it asks a model, so no model was asked. When nothing else ended the unit, the order could not begin.
fn neverBegun(ended: Ended?) -> Left {
    let alone = ended != null && replyFor(ended, null, true) == worker-orders::Reply.exited;
    Left {model: null, used: 0, reply: if alone { worker-orders::Reply.failed(worker-orders::WorkerFailure.unavailable) } else { null }}
}

/// How a write ended. `foreign`: another text stands there, so nothing was written.
struct Written { foreign: Bool; failed: Bool; }

/// Reads one place after the other and writes one file after the other. A look at a place is one step, so a kill leaves no half of it.
/// A write is saved before it starts. After a kill it starts again, finds its own text and is through.
system Folders {
    effects fs, clock;
    confine { roots: ["ask", "done", "may", "workers"]; }

    event Part { place: Place; key: worker-orders::Key?; texts: List<String?>; }
    event Whole { place: Place; key: worker-orders::Key?; texts: List<String?>; }
    event Looked { place: Place; files: Files; left: Left?; }
    /// A file of the place could not be read.
    event Unread { place: Place; }
    event Wrote { path: String; foreign: Bool; failed: Bool; }

    state {
        path: String = "";
        text: String = "";
        putAt: Time? = null;
        readAt: Time? = null;
        written: Written? = null;
    }

    let writing: Bool = state.putAt != null || state.readAt != null || state.written != null;

    /// `key` is the run that has the place, null when none has it.
    #[on([{system: Service, event: Visit, with: {place: event.place, key: event.key, texts: []}}, {system: Folders, event: Part, with: {place: event.place, key: event.key, texts: event.texts}}])]
    operation read(place: Place, key: worker-orders::Key?, texts: List<String?>) answers { content: String, version: String, failure: String }
        via boundary::fs_get { path: placeFiles()[len(input.texts)] + str(input.place) }
    {
        let text = if answer.version == "" { null } else if utf8_valid(answer.content) { octets_text(answer.content, "utf8") } else { "" };
        let all = input.texts + [text];
        emit Unread {place: input.place} when answer.failure != "";
        emit Part {place: input.place, key: input.key, texts: all} when answer.failure == "" && len(all) < len(placeFiles());
        emit Whole {place: input.place, key: input.key, texts: all} when answer.failure == "" && len(all) == len(placeFiles());
        emit Looked {place: input.place, files: filesIn(all), left: null} when answer.failure == "" && len(all) == len(placeFiles()) && input.key == null;
    }

    /// What the worker left is read after its end, so an answer that stands beside an end is the last one.
    #[on([{system: Folders, event: Whole, when: event.key != null, with: {place: event.place, key: event.key, texts: event.texts}}])]
    operation leave(place: Place, key: worker-orders::Key, texts: List<String?>) answers { content: String, version: String, failure: String }
        via boundary::fs_get { path: "workers/" + input.key + "/left.json" }
    {
        let left = if answer.failure == "" && answer.version == "" { neverBegun(filesIn(input.texts).ended) } else if answer.failure == "" && utf8_valid(answer.content) { leftIn(octets_text(answer.content, "utf8")) } else { null };
        emit Looked {place: input.place, files: filesIn(input.texts), left: left};
    }

    #[on([{system: Service, event: Put, with: {path: event.path, text: event.text}}])]
    operation order(path: String, text: String) {
        require !let.writing else writing;
        update { path: path, text: text, putAt: now };
    }

    /// The empty version stands for no file. So nothing that stands is written over.
    #[internal(true)]
    #[at(state.putAt)]
    operation put() answers { version: String, conflict: Bool, failure: String }
        via boundary::fs_put { path: state.path, content: state.text, expected: "" }
    {
        update {
            putAt: null,
            readAt: if answer.conflict { now } else { null },
            written: if answer.conflict { null } else { Written {foreign: false, failed: answer.failure != ""} },
        };
    }

    /// Whose text stands there. A file that is gone again was taken by its unit, and the write starts anew: without a permit a second request begins nothing.
    #[internal(true)]
    #[at(state.readAt)]
    operation compare() answers { content: String, version: String, failure: String }
        via boundary::fs_get { path: state.path }
    {
        let gone = answer.failure == "" && answer.version == "";
        let own = utf8_valid(answer.content) && octets_text(answer.content, "utf8") == state.text;
        update {
            readAt: null,
            putAt: if gone { now } else { null },
            written: if gone { null } else { Written {foreign: answer.failure == "" && !own, failed: answer.failure != ""} },
        };
    }

    /// A step of its own, because nothing else may depend on the step that writes.
    #[auto(true)]
    operation report() {
        require state.written != null;
        emit Wrote {path: state.path, foreign: state.written.foreign, failed: state.written.failed};
        update { written: null };
    }
}
