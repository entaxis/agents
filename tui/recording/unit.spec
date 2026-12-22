systems 2

package recording;

use coding;

/// The page reads stored records only. This writes a computed screen as the Spec 0.1
/// records of tui/screen/model.spec, whose types check them again.
fn member(name: String) -> String {
    let parts = split(name, ".");
    parts[len(parts) - 1]
}

fn ids(id: String, part: String, n: Int) -> String {
    "[" + join_with(map(range(n), |i| id + "_" + part + str(i)), ", ") + "]"
}

fn record(id: String, kind: String, fields: List<String>) -> String {
    id + " : " + kind + " {\n" + join_with(map(fields, |field| "    " + field + "\n"), "") + "}\n"
}

fn text(name: String, value: String) -> String {
    name + " = " + to_json(value)
}

fn records(id: String, screen: Screen) -> List<String> {
    [record(id, "Screen", [
        text("name", screen.name), text("run", screen.run), "revision = " + str(screen.revision), text("task", screen.task),
        text("status", screen.status), text("detail", screen.detail), "tone = " + member(str(screen.tone)),
        text("question", screen.question), text("refusal", screen.refusal),
        "participants = " + ids(id, "participant", len(screen.participants)),
        text("file", screen.file), text("before", screen.before), text("after", screen.after), text("note", screen.note),
        "checks = " + ids(id, "check", len(screen.checks)), "receipts = " + ids(id, "receipt", len(screen.receipts)),
        "messages = " + ids(id, "message", len(screen.messages)),
        "editing = " + str(screen.editing), text("draft", screen.draft), "offers = " + ids(id, "offer", len(screen.offers)),
    ])]
        + map(range(len(screen.participants)), |i| record(id + "_participant" + str(i), "Participant", [
            text("name", screen.participants[i].name), text("doing", screen.participants[i].doing), "tone = " + member(str(screen.participants[i].tone)),
        ]))
        + map(range(len(screen.checks)), |i| record(id + "_check" + str(i), "Check", [
            text("name", screen.checks[i].name), text("base", screen.checks[i].base), text("patch", screen.checks[i].patch),
            text("result", screen.checks[i].result), "tone = " + member(str(screen.checks[i].tone)),
        ]))
        + map(range(len(screen.receipts)), |i| record(id + "_receipt" + str(i), "Receipt", [
            text("revision", screen.receipts[i].revision), text("digest", screen.receipts[i].digest),
            text("result", screen.receipts[i].result), "tone = " + member(str(screen.receipts[i].tone)),
        ]))
        + map(range(len(screen.messages)), |i| record(id + "_message" + str(i), "Message", [
            text("from", screen.messages[i].from), text("text", screen.messages[i].text),
        ]))
        + map(range(len(screen.offers)), |i| record(id + "_offer" + str(i), "Offer", [
            "key = " + member(str(screen.offers[i].key)), text("stroke", screen.offers[i].stroke),
            text("label", screen.offers[i].label), "intent = " + member(str(screen.offers[i].intent)),
        ]))
}

fn unit(id: String, screen: Screen) -> String {
    "spec 0.1\n\npackage screen\n\n" + join_with(records(id, screen), "\n")
}
