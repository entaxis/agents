systems 2

package live;

use agentic-sdk;

/// What a worker did in one run, for a reader outside it. A line never holds
/// the task, a reply, the content of a file or an argument that is no path.
struct Line {
    at: Int;
    event: Event;
}

enum Event {
    run_begun(Setup), turn_begun(Asked), remarked(Asked), turn_ended(Answered), tool_begun(Named), tool_ended(Observed), tool_denied(Denied), full, run_ended(End)
}

/// `cents` is the ceiling of the run and `deadline` a number of seconds.
struct Limits {
    turns: Int;
    cents: Int;
    deadline: Int;
}

struct Setup {
    model: String;
    limits: Limits;
}

struct Asked {
    turn: Int;
}

/// Null is what nobody measured.
struct Answered {
    turn: Int;
    input: Int?;
    output: Int?;
    /// The part of `output` that went into thinking.
    thinking: Int?;
    cents: Number?;
}

/// `outside` leaves the project or enters `.git`. `unprintable` is too long
/// for a line or holds a control character, a line break or a format character,
/// which can turn the direction of the text.
enum Target { path(String), outside, unprintable, check(agentic-sdk::CheckTask) }

struct Named {
    turn: Int;
    call: Int;
    tool: agentic-sdk::Tool;
    target: Target;
}

/// `ok` is null when the run ended before the worker saw the result. `exit`
/// is the exit code of a check.
struct Observed {
    turn: Int;
    call: Int;
    tool: agentic-sdk::Tool;
    target: Target;
    ok: Bool?;
    exit: Int?;
}

/// What is wrong with the arguments of a refused call. The name is all that a
/// record tells about them. `project_folder` and `same_place` belong to tools
/// that ask a person and `tasks` to `delegate`, so no worker has them. `other`
/// has no name of its own.
enum Fault {
    empty_path, absolute_path, parent_folder, protected_folder, extra_slash, line_range, empty_query, empty_text, same_text,
    project_folder, same_place, tasks, other
}

/// A reply without a single call names no tool. `reason` tells a limit of the
/// role, `tool-denied`, from a wrong call of the model. `fault` is null unless
/// the arguments are the reason.
struct Denied {
    turn: Int;
    call: Int?;
    tool: agentic-sdk::Tool?;
    target: Target?;
    fault: Fault?;
    reason: String;
}

struct End {
    reason: String;
}

/// The engine counts over the whole run. A unit is a millionth of a dollar.
/// `thinking` alone is of the last reply, and null when the provider does not
/// count it.
struct Used {
    turns: Int;
    units: Int;
    input: Int;
    output: Int;
    thinking: Int?;
}

fn printable(path: String) -> Bool {
    len(path) <= 512 && matches_regex(path, "[^\\p{Cc}\\p{Cf}\\p{Zl}\\p{Zp}]*")
}

/// A reason is a name. A record holds no other text of one.
fn nameOr(reason: String, other: String) -> String {
    if matches_regex(reason, "[a-z][a-z0-9-]{0,63}") { reason } else { other }
}

fn pathOf(action: agentic-sdk::WorkspaceAction) -> String? {
    match action {
        agentic-sdk::WorkspaceAction.list_files(v) => v.path,
        agentic-sdk::WorkspaceAction.read_file(v) => v.path,
        agentic-sdk::WorkspaceAction.search(v) => v.path,
        agentic-sdk::WorkspaceAction.edit_file(v) => v.path,
        agentic-sdk::WorkspaceAction.write_file(v) => v.path,
        agentic-sdk::WorkspaceAction.delete_file(v) => v.path,
        agentic-sdk::WorkspaceAction.outline(v) => v.path,
        agentic-sdk::WorkspaceAction.create_folder(v) => v.path,
        agentic-sdk::WorkspaceAction.delete_folder(v) => v.path,
        agentic-sdk::WorkspaceAction.move_file(v) => v.path,
        agentic-sdk::WorkspaceAction.run_check(v) => null,
        agentic-sdk::WorkspaceAction.delegate(v) => null,
        agentic-sdk::WorkspaceAction.run_shell(v) => null,
    }
}

fn pathFault(path: String) -> Fault? {
    let segments = split(path, "/");
    if trim(path) == "" { Fault.empty_path }
    else if segments[0] == "" { Fault.absolute_path }
    else if contains(segments, "..") { Fault.parent_folder }
    else if contains(segments, ".git") { Fault.protected_folder }
    else if contains(segments, "") { Fault.extra_slash }
    else { null }
}

fn innerFault(path: String) -> Fault {
    if agentic-sdk::valid_inner_path(path) { Fault.other } else { Fault.project_folder }
}

/// The path that a move starts from has no fault of its own here.
fn moveFault(move: agentic-sdk::MoveFile) -> Fault {
    let wrong = pathFault(move.to);
    if wrong != null { wrong }
    else if !agentic-sdk::valid_inner_path(move.path) || !agentic-sdk::valid_inner_path(move.to) { Fault.project_folder }
    else if agentic-sdk::within_folder(move.to, move.path) { Fault.same_place }
    else { Fault.other }
}

/// `agents::validWorkspaceCall` decides whether a call is refused. This only
/// names the first fault.
fn fault(action: agentic-sdk::WorkspaceAction) -> Fault {
    let path = pathOf(action);
    let wrong = if path != null { pathFault(path) } else { null };
    if wrong != null { wrong }
    else {
        match action {
            agentic-sdk::WorkspaceAction.read_file(v) => if v.offset < 0 || v.limit < 1 || v.limit > 1000 { Fault.line_range } else { Fault.other },
            agentic-sdk::WorkspaceAction.search(v) => if trim(v.query) == "" { Fault.empty_query } else { Fault.other },
            agentic-sdk::WorkspaceAction.edit_file(v) => if v.before == "" { Fault.empty_text } else if v.before == v.after { Fault.same_text } else { Fault.other },
            agentic-sdk::WorkspaceAction.create_folder(v) => innerFault(v.path),
            agentic-sdk::WorkspaceAction.delete_file(v) => innerFault(v.path),
            agentic-sdk::WorkspaceAction.delete_folder(v) => innerFault(v.path),
            agentic-sdk::WorkspaceAction.move_file(v) => moveFault(v),
            agentic-sdk::WorkspaceAction.delegate(v) => Fault.tasks,
            _ => Fault.other,
        }
    }
}

/// The words for the model.
fn faultText(fault: Fault) -> String {
    match fault {
        Fault.empty_path => "the path is empty. The project itself is `.`",
        Fault.extra_slash => "the path has a slash at its end or two in a row",
        Fault.line_range => "a read takes 1 to 1000 lines from line 0 on",
        Fault.empty_query => "the search text is empty",
        Fault.empty_text => "the text to replace is empty",
        Fault.same_text => "the old and the new text are the same",
        Fault.project_folder => "the path names the project folder itself",
        Fault.same_place => "nothing can move to its own path or into itself",
        Fault.tasks => "a call takes 1 to " + str(agentic-sdk::delegated_work_cap()) + " tasks, each with a full instruction and a title of its own with at most 80 characters",
        Fault.other => "its arguments are not valid",
        _ => "the path must be relative to the project, without `..`, `.git` or a slash at its start",
    }
}

fn target(tool: agentic-sdk::Tool, text: String) -> Target {
    if tool == agentic-sdk::Tool.run_check {
        if text == "check" { Target.check(agentic-sdk::CheckTask.check) }
        else if text == "test" { Target.check(agentic-sdk::CheckTask.test) }
        else if text == "build" { Target.check(agentic-sdk::CheckTask.build) }
        else if text == "validate" { Target.check(agentic-sdk::CheckTask.validate) }
        else { Target.unprintable }
    }
    else if !agentic-sdk::valid_workspace_path(text) { Target.outside }
    else if printable(text) { Target.path(text) }
    else { Target.unprintable }
}

fn observed(call: Named, ok: Bool?, exit: Int?) -> Event {
    Event.tool_ended(Observed {turn: call.turn, call: call.call, tool: call.tool, target: call.target, ok: ok, exit: exit})
}

/// A run has 1000 lines at most. The last one is for its end, the one before
/// it says that the record is full.
fn fitting(lines: Int, at: Int, events: List<Event>) -> List<Line> {
    let room = max(998 - lines, 0);
    let written: List<Line> = map(slice(events, 0, room), |e| Line {at: at, event: e});
    if len(events) <= room { written }
    else if lines < 999 { append(written, Line {at: at, event: Event.full}) }
    else { [] }
}

/// The worker passes each event of the engine on and appends `added` to the
/// record. `at` counts milliseconds from 1970.
system Activity {
    state {
        turn: Int = 0;
        remarked: Int = 0;
        waiting: Bool = false;
        used: Used = {turns: 0, units: 0, input: 0, output: 0, thinking: null};
        calls: Int = 0;
        open: List<Named> = [];
        lines: Int = 0;
        added: List<Line> = [];
    }

    let added = state.added;

    invariant state.lines <= 1000 && len(state.added) <= state.lines;
    invariant !state.waiting || state.open == [];
    invariant len(state.open) <= state.calls;

    operation start(model: String, limits: Limits, at: Int) {
        require state.lines == 0 else started;
        let added = fitting(0, at, [Event.run_begun(Setup {model: model, limits: limits})]);
        update { added: added, lines: len(added) };
    }

    operation ask(turn: Int, at: Int) {
        require !state.waiting, state.open == [], turn >= state.turn else wrong-turn;
        let added = fitting(state.lines, at, [Event.turn_begun(Asked {turn: turn})]);
        update { turn: turn, waiting: true, added: added, lines: state.lines + len(added) };
    }

    /// The model wrote text beside its call. A turn has one line for it, and
    /// the text itself goes nowhere.
    operation remark(at: Int) {
        let added = if state.remarked == state.turn { [] } else { fitting(state.lines, at, [Event.remarked(Asked {turn: state.turn})]) };
        update { remarked: state.turn, added: added, lines: state.lines + len(added) };
    }

    /// A request that got no reply and is not billed repeats the count before
    /// it. It costs nothing, and nobody counted its tokens.
    operation answer(used: Used, at: Int) {
        require state.waiting else not-waiting;
        require used.units >= state.used.units, used.input >= state.used.input, used.output >= state.used.output else invalid-usage;
        let replied = used != state.used;
        let event = Event.turn_ended(Answered {
            turn: state.turn,
            input: if replied { used.input - state.used.input } else { null },
            output: if replied { used.output - state.used.output } else { null },
            thinking: if replied { used.thinking } else { null },
            cents: (used.units - state.used.units) / 10000,
        });
        let added = fitting(state.lines, at, [event]);
        update { waiting: false, used: used, added: added, lines: state.lines + len(added) };
    }

    operation call(tool: agentic-sdk::Tool, text: String, at: Int) {
        require !state.waiting else waiting;
        let named = Named {turn: state.turn, call: state.calls + 1, tool: tool, target: target(tool, text)};
        let added = fitting(state.lines, at, [Event.tool_begun(named)]);
        update { calls: state.calls + 1, open: append(state.open, named), added: added, lines: state.lines + len(added) };
    }

    /// The results of grouped reads arrive in the order of their calls.
    operation observe(ok: Bool, exit: Int?, at: Int) {
        require len(state.open) > 0 else no-call;
        let added = fitting(state.lines, at, [observed(state.open[0], ok, exit)]);
        update { open: slice(state.open, 1, len(state.open)), added: added, lines: state.lines + len(added) };
    }

    /// The session refused the reply, so no tool ran and none failed.
    operation deny(tool: agentic-sdk::Tool?, text: String?, fault: Fault?, reason: String, at: Int) {
        require !state.waiting else waiting;
        require (tool == null) == (text == null), fault == null || tool != null else incomplete-call;
        let named = tool != null;
        let event = Event.tool_denied(Denied {
            turn: state.turn, call: if named { state.calls + 1 } else { null }, tool: tool,
            target: if tool != null && text != null { target(tool, text) } else { null },
            fault: fault, reason: nameOr(reason, "refused"),
        });
        let added = fitting(state.lines, at, [event]);
        update { calls: if named { state.calls + 1 } else { state.calls }, added: added, lines: state.lines + len(added) };
    }

    /// The engine returned. What it left open has ended, and nobody measured how.
    operation leave(at: Int) {
        let asked: List<Event> = if state.waiting { [Event.turn_ended(Answered {turn: state.turn})] } else { [] };
        let events: List<Event> = asked + map(state.open, |c| observed(c, null, null));
        let added = fitting(state.lines, at, events);
        update { waiting: false, open: [], added: added, lines: state.lines + len(added) };
    }

    /// The process that saw the run may be gone, so its supervisor counts the
    /// lines.
    operation finish(lines: Int, reason: String, at: Int) {
        require lines >= state.lines, lines <= 999 else invalid-count;
        update { lines: lines + 1, added: [Line {at: at, event: Event.run_ended(End {reason: nameOr(reason, "worker-failed")})}] };
    }

    scenario read-failed-edit-and-finish {
        step start("code", Limits {turns: 64, cents: 100, deadline: 1800}, 10)
            expect { added == [Line {at: 10, event: Event.run_begun(Setup {model: "code", limits: Limits {turns: 64, cents: 100, deadline: 1800}})}]; };
        step ask(1, 20) expect { added == [Line {at: 20, event: Event.turn_begun(Asked {turn: 1})}]; };
        step answer(Used {turns: 1, units: 11, input: 91, output: 9}, 30)
            expect { added == [Line {at: 30, event: Event.turn_ended(Answered {turn: 1, input: 91, output: 9, cents: 0.0011})}]; };
        step call(agentic-sdk::Tool.read_file, "src/main.rs", 40)
            expect { added == [Line {at: 40, event: Event.tool_begun(Named {turn: 1, call: 1, tool: agentic-sdk::Tool.read_file, target: Target.path("src/main.rs")})}]; };
        step observe(true, null, 50)
            expect { added == [Line {at: 50, event: Event.tool_ended(Observed {turn: 1, call: 1, tool: agentic-sdk::Tool.read_file, target: Target.path("src/main.rs"), ok: true})}]; };
        step ask(2, 60);
        step answer(Used {turns: 2, units: 36, input: 210, output: 25, thinking: 12}, 70)
            expect { added == [Line {at: 70, event: Event.turn_ended(Answered {turn: 2, input: 119, output: 16, thinking: 12, cents: 0.0025})}]; };
        step call(agentic-sdk::Tool.edit_file, "src/main.rs", 80);
        step observe(false, null, 90)
            expect { added == [Line {at: 90, event: Event.tool_ended(Observed {turn: 2, call: 2, tool: agentic-sdk::Tool.edit_file, target: Target.path("src/main.rs"), ok: false})}]; };
        step ask(3, 100);
        step answer(Used {turns: 3, units: 40, input: 300, output: 30}, 110);
        step leave(120) expect { added == []; state.lines == 11; };
        step finish(11, "completed", 130) expect { added == [Line {at: 130, event: Event.run_ended(End {reason: "completed"})}]; state.lines == 12; };
    }

    scenario text-beside-a-call {
        step ask(1, 10);
        step remark(20) expect { added == [Line {at: 20, event: Event.remarked(Asked {turn: 1})}]; state.lines == 2; };
        step remark(20) expect { added == []; state.lines == 2; };
        step answer(Used {turns: 1, units: 11, input: 91, output: 9}, 20);
        step call(agentic-sdk::Tool.edit_file, "src/main.rs", 30) expect { state.lines == 4; };
        step observe(true, null, 40);
        step ask(2, 50);
        step remark(60) expect { added == [Line {at: 60, event: Event.remarked(Asked {turn: 2})}]; };
    }

    scenario refused-replies {
        step ask(1, 10);
        step answer(Used {turns: 1, units: 11, input: 91, output: 9}, 20);
        step deny(agentic-sdk::Tool.write_file, "/etc/planted", null, "tool-denied", 30)
            expect { added == [Line {at: 30, event: Event.tool_denied(Denied {turn: 1, call: 1, tool: agentic-sdk::Tool.write_file, target: Target.outside, reason: "tool-denied"})}]; };
        step deny(null, null, null, "the path is not valid", 40)
            expect { added == [Line {at: 40, event: Event.tool_denied(Denied {turn: 1, reason: "refused"})}]; state.calls == 1; };
        step deny(agentic-sdk::Tool.write_file, null, null, "invalid-call", 50) refused(incomplete-call);
        step deny(null, null, Fault.other, "invalid-call", 50) refused(incomplete-call);
        step call(agentic-sdk::Tool.list_files, ".", 60)
            expect { added == [Line {at: 60, event: Event.tool_begun(Named {turn: 1, call: 2, tool: agentic-sdk::Tool.list_files, target: Target.path(".")})}]; };
    }

    scenario refused-argument {
        step ask(1, 10);
        step answer(Used {turns: 1, units: 11, input: 91, output: 9}, 20);
        step deny(agentic-sdk::Tool.write_file, "/etc/planted", Fault.absolute_path, "invalid-call", 30)
            expect { added == [Line {at: 30, event: Event.tool_denied(Denied {turn: 1, call: 1, tool: agentic-sdk::Tool.write_file, target: Target.outside, fault: Fault.absolute_path, reason: "invalid-call"})}]; };
        step deny(agentic-sdk::Tool.edit_file, "a", Fault.same_text, "invalid-call", 40)
            expect { added == [Line {at: 40, event: Event.tool_denied(Denied {turn: 1, call: 2, tool: agentic-sdk::Tool.edit_file, target: Target.path("a"), fault: Fault.same_text, reason: "invalid-call"})}]; };
    }

    scenario failed-check {
        step ask(1, 10);
        step answer(Used {turns: 1, units: 11, input: 91, output: 9}, 20);
        step call(agentic-sdk::Tool.run_check, "test", 30)
            expect { added == [Line {at: 30, event: Event.tool_begun(Named {turn: 1, call: 1, tool: agentic-sdk::Tool.run_check, target: Target.check(agentic-sdk::CheckTask.test)})}]; };
        step observe(false, 201, 40)
            expect { added == [Line {at: 40, event: Event.tool_ended(Observed {turn: 1, call: 1, tool: agentic-sdk::Tool.run_check, target: Target.check(agentic-sdk::CheckTask.test), ok: false, exit: 201})}]; };
    }

    /// The first request is refused before it is billed. The charge of the
    /// second one is lost, so its line holds null and no zero.
    scenario cost-nobody-measured {
        step ask(1, 10);
        step answer(Used {turns: 0, units: 0, input: 0, output: 0}, 20)
            expect { added == [Line {at: 20, event: Event.turn_ended(Answered {turn: 1, cents: 0})}]; };
        step ask(1, 30);
        step leave(40) expect { added == [Line {at: 40, event: Event.turn_ended(Answered {turn: 1})}]; !state.waiting; };
        step leave(50) expect { added == []; };
        step finish(4, "charge-unknown", 60) expect { state.lines == 5; };
    }

    scenario free-model {
        step ask(1, 10);
        step answer(Used {turns: 1, units: 0, input: 91, output: 9}, 20)
            expect { added == [Line {at: 20, event: Event.turn_ended(Answered {turn: 1, input: 91, output: 9, cents: 0})}]; };
    }

    /// The process is gone after the last line. Its supervisor starts with an
    /// empty state and the number of lines in the file.
    scenario stopped-worker {
        step finish(5, "stopped", 10) expect { added == [Line {at: 10, event: Event.run_ended(End {reason: "stopped"})}]; state.lines == 6; };
        step finish(1000, "stopped", 20) refused(invalid-count);
    }

    scenario invalid-reason-becomes-worker-failed {
        step finish(5, "planted text\n", 10) expect { added == [Line {at: 10, event: Event.run_ended(End {reason: "worker-failed"})}]; };
    }

    scenario grouped-reads {
        step ask(1, 10);
        step call(agentic-sdk::Tool.read_file, "a", 20) refused(waiting);
        step answer(Used {turns: 1, units: 11, input: 91, output: 9}, 20);
        step call(agentic-sdk::Tool.read_file, "a", 30);
        step call(agentic-sdk::Tool.search, "src", 30);
        step observe(false, null, 40) expect { state.open == [Named {turn: 1, call: 2, tool: agentic-sdk::Tool.search, target: Target.path("src")}]; };
        step ask(2, 50) refused(wrong-turn);
        step leave(60) expect { added == [Line {at: 60, event: Event.tool_ended(Observed {turn: 1, call: 2, tool: agentic-sdk::Tool.search, target: Target.path("src")})}]; };
        step observe(true, null, 70) refused(no-call);
    }

    scenario targets {
        step call(agentic-sdk::Tool.read_file, "../notes", 10) expect { state.open[0].target == Target.outside; };
        step call(agentic-sdk::Tool.read_file, "src/../../notes", 10) expect { state.open[1].target == Target.outside; };
        step call(agentic-sdk::Tool.read_file, ".git/config", 10) expect { state.open[2].target == Target.outside; };
        step call(agentic-sdk::Tool.read_file, "", 10) expect { state.open[3].target == Target.outside; };
        step call(agentic-sdk::Tool.read_file, "/a\nb", 10) expect { state.open[4].target == Target.outside; };
        step call(agentic-sdk::Tool.read_file, "a\nb", 10) expect { state.open[5].target == Target.unprintable; };
        step call(agentic-sdk::Tool.read_file, "a\u{2028}b", 10) expect { state.open[6].target == Target.unprintable; };
        step call(agentic-sdk::Tool.read_file, "a\u{1b}[2J", 10) expect { state.open[7].target == Target.unprintable; };
        step call(agentic-sdk::Tool.read_file, "docs/Überblick \"2\".md", 10) expect { state.open[8].target == Target.path("docs/Überblick \"2\".md"); };
        step call(agentic-sdk::Tool.read_file, "outside", 10) expect { state.open[9].target == Target.path("outside"); };
        step call(agentic-sdk::Tool.run_check, "planted text", 10) expect { state.open[10].target == Target.unprintable; };
        step call(agentic-sdk::Tool.read_file, "a\u{202e}txt.rs", 10) expect { state.open[11].target == Target.unprintable; };
        step call(agentic-sdk::Tool.outline, "src/main.rs", 10) expect { state.open[12].target == Target.path("src/main.rs"); };
    }

    scenario full-record {
        step start("code", Limits {turns: 64, cents: 100, deadline: 1800}, 10);
        step deny(null, null, null, "invalid-batch", 20) * 996 expect { state.lines == 997; };
        step call(agentic-sdk::Tool.read_file, "a", 30) expect { state.lines == 998; len(added) == 1; };
        step observe(true, null, 40) expect { added == [Line {at: 40, event: Event.full}]; state.lines == 999; };
        step ask(1, 50) expect { added == []; state.lines == 999; };
        step leave(60) expect { added == []; state.lines == 999; };
        step finish(999, "stopped", 70) expect { len(added) == 1; state.lines == 1000; };
    }

    scenario last-room {
        step call(agentic-sdk::Tool.read_file, "a", 10);
        step call(agentic-sdk::Tool.read_file, "b", 10);
        step deny(null, null, null, "invalid-batch", 20) * 995 expect { state.lines == 997; };
        step leave(30) expect { len(added) == 2; added[1] == Line {at: 30, event: Event.full}; state.lines == 999; };
    }
}
