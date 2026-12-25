systems 2

package native;

use agentic-sdk;

/// The agent of a chat hands parts of its work to sub-agents. Each one is a
/// run of its own with an empty history, so what it reads never enters the
/// chat. The chat gets one text back.

/// How many work at the same time. A gateway serves 8 connections, and the
/// other chats need theirs.
fn atOnce() -> Int { 3 }

/// The characters of all answers of one call together. They stay whole in the
/// history of the chat, and a larger room would fill its context again. At
/// about four characters a token this is 6,000 tokens, less than one long file.
fn answerRoom() -> Int { 24000 }

enum DelegateLimit { calls, budget, time }

enum SubagentState { waiting, working, done, failed(String), stopped(DelegateLimit), cancelled }

/// One tool call. `to` is the new path of a move.
struct Act {
    tool: agentic-sdk::Tool;
    target: String;
    to: String?;
}

/// The same for the person. A move names both paths in `target`.
struct Doing {
    tool: agentic-sdk::Tool;
    target: String;
}

/// `open` is the most that the running call can cost. A run that ended without
/// a bill keeps it.
struct SubagentMeter {
    calls: Int;
    units: agentic-sdk::CostUnits;
    open: agentic-sdk::CostUnits?;
}

/// A change waits in `doing` until the person decides. `changed` holds those
/// that ran, and `seen` the reads that brought something back.
struct Subagent {
    task: agentic-sdk::DelegatedWork;
    state: SubagentState;
    doing: Act?;
    meter: SubagentMeter;
    changed: List<Act>;
    seen: List<Act>;
    answer: agentic-sdk::ModelAnswer;
}

/// Both clients draw one row from this. `state` and `note` are words for the
/// person. `asks` marks the one whose question is open, and `queued` one that
/// asks after it. One that `ended` does not change any more.
struct SubagentRow {
    title: String;
    state: String;
    note: String;
    doing: Doing?;
    asks: Bool;
    queued: Bool;
    ended: Bool;
    calls: Int;
    units: agentic-sdk::CostUnits;
    changed: List<String>;
}

/// `spent` counts bills, and `held` what open or unbilled calls can still cost.
struct DelegateView {
    rows: List<SubagentRow>;
    spent: agentic-sdk::CostUnits;
    held: agentic-sdk::CostUnits;
    ended: Bool;
    /// The one that the host starts now.
    next: Int?;
}

/// The numbers that the texts for the models name.
struct DelegateLimits {
    tasks: Int;
    atOnce: Int;
    characters: Int;
}

/// The room that is left for `many` answers after the shorter ones.
struct Level {
    room: Int;
    many: Int;
}

/// Every answer has an equal part of the room, and what a short one leaves
/// free goes to the longer ones.
fn answerParts(lengths: List<Int>, room: Int) -> List<Int> {
    let sizes: List<Int> = sorted(lengths);
    let rest: Level = fold(sizes, Level {room: room, many: len(sizes)}, |l, size| if size * l.many <= l.room {
        Level {room: l.room - size, many: l.many - 1}
    } else { l });
    let most: Int = if rest.many == 0 { room } else { floor(rest.room / rest.many) };
    map(lengths, |size| min(size, most))
}

fn cutAnswer(answer: String, part: Int) -> String {
    if len(answer) <= part { answer }
    else { slice(answer, 0, part) + "\n[shortened: " + str(len(answer) - part) + " more characters]" }
}

fn working(one: Subagent) -> Bool { one.state == SubagentState.working }
fn unfinished(one: Subagent) -> Bool { one.state == SubagentState.waiting || one.state == SubagentState.working }

fn stateWord(value: SubagentState) -> String {
    match value {
        SubagentState.waiting => "waiting",
        SubagentState.working => "working",
        SubagentState.done => "done",
        SubagentState.failed(reason) => "failed",
        SubagentState.stopped(limit) => "stopped",
        SubagentState.cancelled => "cancelled",
    }
}

fn stateNote(value: SubagentState) -> String {
    match value {
        SubagentState.failed(reason) => reason,
        SubagentState.stopped(limit) => match limit {
            DelegateLimit.calls => "it used all its model calls",
            DelegateLimit.budget => "the budget of the chat covers no other call; raise it in /settings",
            DelegateLimit.time => "the time of the prompt was over",
        },
        _ => "",
    }
}

/// A run ends with a reason. Three of them are limits, and a run that was
/// stopped from outside ends for the reason of the whole call.
fn endOf(reason: String, halted: SubagentState?) -> SubagentState {
    if halted != null && contains(["cancelled", "approval-timeout"], reason) { halted }
    else if reason == "turn-limit" { SubagentState.stopped(DelegateLimit.calls) }
    else if reason == "over-budget" { SubagentState.stopped(DelegateLimit.budget) }
    else if contains(["expired", "approval-timeout"], reason) { SubagentState.stopped(DelegateLimit.time) }
    else { SubagentState.failed(reason) }
}

fn place(act: Act) -> String { if act.to == null { act.target } else { act.target + " → " + act.to } }

fn shown(act: Act?) -> Doing? { if act == null { null } else { Doing {tool: act.tool, target: place(act)} } }

/// Each place once, however often it changed.
fn places(acts: List<Act>) -> List<String> {
    let nothing: List<String> = [];
    fold(acts, nothing, |all, act| if contains(all, place(act)) { all } else { append(all, place(act)) })
}

/// A list of files for a person and for the model, never longer than this.
fn someFiles(files: List<String>) -> String {
    let shown = 20;
    join_with(slice(files, 0, min(shown, len(files))), ", ")
        + if len(files) > shown { " and " + str(len(files) - shown) + " more" } else { "" }
}

fn reported(one: Subagent, number: Int, part: Int) -> String {
    let note = stateNote(one.state);
    "[" + str(number) + "] " + one.task.title + ": " + stateWord(one.state) + (if note == "" { "" } else { ", " + note })
        + (if len(one.changed) == 0 { "" } else { "\nChanged files, which stay as they are: " + someFiles(places(one.changed)) })
        + (if len(one.seen) == 0 || one.state == SubagentState.done { "" }
            else { "\nRead in " + str(one.meter.calls) + (if one.meter.calls == 1 { " model call" } else { " model calls" }) + ", and not reported: " + someFiles(places(one.seen)) })
        + (if one.answer == "" { "" } else { "\n" + cutAnswer(one.answer, part) })
}

fn fresh(task: agentic-sdk::DelegatedWork) -> Subagent {
    Subagent {
        task: task, state: SubagentState.waiting, doing: null, meter: SubagentMeter {calls: 0, units: 0, open: null},
        changed: [], seen: [], answer: "",
    }
}

fn entered(one: Subagent, state: SubagentState, answer: agentic-sdk::ModelAnswer) -> Subagent {
    Subagent {task: one.task, state: state, doing: null, meter: one.meter, changed: one.changed, seen: one.seen, answer: answer}
}

fn metered(one: Subagent, meter: SubagentMeter) -> Subagent {
    Subagent {task: one.task, state: one.state, doing: one.doing, meter: meter, changed: one.changed, seen: one.seen, answer: one.answer}
}

fn acting(one: Subagent, doing: Act?, changed: List<Act>, seen: List<Act>) -> Subagent {
    Subagent {task: one.task, state: one.state, doing: doing, meter: one.meter, changed: changed, seen: seen, answer: one.answer}
}

/// The same act counts once.
fn with(acts: List<Act>, act: Act?) -> List<Act> {
    if act == null || contains(acts, act) { acts } else { append(acts, act) }
}

fn swapped(members: List<Subagent>, who: Int, one: Subagent) -> List<Subagent> {
    map(range(len(members)), |i| if i == who { one } else { members[i] })
}

/// The sub-agents of one `delegate` call. The host runs each one and reports
/// what it does before it does it: a call of the model waits for `reserve`, and
/// a change waits until its sub-agent is the first in `asking`.
system Delegation {
    state {
        members: List<Subagent> = [];
        /// What all of them can spend together.
        budget: agentic-sdk::CostUnits = 0;
        /// Those that want to change a file, in the order of their wish. The
        /// first one holds the only question until its change has run.
        asking: List<Int> = [];
        /// How all that did not end yet will end.
        halted: SubagentState? = null;
    }

    let spent: agentic-sdk::CostUnits = sum(map(state.members, |m| m.meter.units));
    let held: agentic-sdk::CostUnits = sum(map(state.members, |m| default(m.meter.open, 0)));
    /// Held for good: the run ended and no bill came.
    let lost: agentic-sdk::CostUnits = sum(map(filter(state.members, |m| !unfinished(m)), |m| default(m.meter.open, 0)));
    let busy: Int = len(filter(state.members, |m| working(m)));
    let ended: Bool = len(state.members) > 0 && !any(state.members, |m| unfinished(m));
    /// The one that starts next. Null while all places are taken.
    let next: Int? = if state.halted != null || busy >= atOnce() { null }
        else { let free = filter(range(len(state.members)), |i| state.members[i].state == SubagentState.waiting);
            if len(free) == 0 { null } else { free[0] } };
    let holder: Int? = if len(state.asking) == 0 { null } else { state.asking[0] };

    invariant spent + held <= state.budget;
    invariant busy <= atOnce();
    invariant len(state.members) <= agentic-sdk::delegated_work_cap();
    invariant len(set(state.asking)) == len(state.asking);
    invariant all(state.asking, |i| working(state.members[i]));
    invariant all(state.members, |m| m.meter.units >= 0 && default(m.meter.open, 0) >= 0);
    invariant all(state.members, |m| m.state != SubagentState.waiting || m.meter.calls == 0);
    invariant state.halted == null || !any(state.members, |m| m.state == SubagentState.waiting);

    /// `rest` is what the chat has left. One call that costs `kept` stays with
    /// the chat, or nobody could use the answers.
    operation begin(tasks: List<agentic-sdk::DelegatedWork>, rest: agentic-sdk::CostUnits, kept: agentic-sdk::CostUnits) {
        require len(state.members) == 0 else already-started;
        require agentic-sdk::valid_delegated_work(tasks) else invalid-tasks;
        require rest >= 0, kept >= 0 else invalid-budget;
        update { members: map(tasks, |t| fresh(t)), budget: max(rest - kept, 0) };
    }

    operation start(who: Int) {
        require next != null, who == next else no-place;
        update { members: swapped(state.members, who, entered(state.members[who], SubagentState.working, "")) };
    }

    /// Hold the most that a call can cost before it leaves. `no-room-yet` waits
    /// for the bill of another one. Nothing that is still to come can cover a
    /// call that is `over-budget`.
    operation reserve(who: Int, ceiling: agentic-sdk::CostUnits) {
        require who >= 0, who < len(state.members), working(state.members[who]) else not-working;
        require state.halted == null else cancelled;
        let meter = state.members[who].meter;
        require meter.open == null else outstanding;
        require ceiling >= 0 else invalid-ceiling;
        require spent + lost + ceiling <= state.budget else over-budget;
        require spent + held + ceiling <= state.budget else no-room-yet;
        update { members: swapped(state.members, who, metered(state.members[who],
            SubagentMeter {calls: meter.calls + 1, units: meter.units, open: ceiling})) };
    }

    operation settle(who: Int, units: agentic-sdk::CostUnits) {
        require who >= 0, who < len(state.members), working(state.members[who]) else not-working;
        let meter = state.members[who].meter;
        require meter.open != null else not-reserved;
        require units >= 0, units <= meter.open else invalid-charge;
        update { members: swapped(state.members, who, metered(state.members[who],
            SubagentMeter {calls: meter.calls, units: meter.units + units, open: null})) };
    }

    /// Every tool that is not a read changes something, also one that comes
    /// later. A read goes on while another one waits for the person.
    operation act(who: Int, what: Act) {
        require who >= 0, who < len(state.members), working(state.members[who]) else not-working;
        require !contains(state.asking, who) else outstanding;
        require what.tool != agentic-sdk::Tool.delegate else tool-denied;
        update {
            members: swapped(state.members, who, acting(state.members[who], what, state.members[who].changed, state.members[who].seen)),
            asking: if contains(agentic-sdk::read_tools(), what.tool) { state.asking } else { append(state.asking, who) },
        };
    }

    /// The tool has run. Only the holder can have made a change, and all others
    /// have read.
    operation acted(who: Int, ok: Bool) {
        require who >= 0, who < len(state.members), working(state.members[who]) else not-working;
        require !contains(state.asking, who) || holder == who else not-asked;
        let one = state.members[who];
        let ran: Act? = if ok { one.doing } else { null };
        update {
            members: swapped(state.members, who, if holder == who { acting(one, null, with(one.changed, ran), one.seen) }
                else { acting(one, null, one.changed, with(one.seen, ran)) }),
            asking: filter(state.asking, |i| i != who),
        };
    }

    operation finish(who: Int, text: agentic-sdk::ModelAnswer) {
        require who >= 0, who < len(state.members), working(state.members[who]) else not-working;
        require state.members[who].meter.open == null, !contains(state.asking, who) else outstanding;
        require trim(text) != "" else invalid-answer;
        update { members: swapped(state.members, who, entered(state.members[who], SubagentState.done, text)) };
    }

    operation fail(who: Int, reason: String) {
        require who >= 0, who < len(state.members), working(state.members[who]) else not-working;
        require trim(reason) != "" else invalid-reason;
        update {
            members: swapped(state.members, who, entered(state.members[who], endOf(reason, state.halted), "")),
            asking: filter(state.asking, |i| i != who),
        };
    }

    /// The person cancelled the prompt, or its time is over. Nobody starts any
    /// more, and each run that works ends before its next call.
    operation cancel() {
        require len(state.members) > 0, !ended else ended;
        require state.halted == null else halted;
        update {
            halted: SubagentState.cancelled,
            members: map(state.members, |m| if m.state == SubagentState.waiting { entered(m, SubagentState.cancelled, "") } else { m }),
        };
    }

    operation expire() {
        require len(state.members) > 0, !ended else ended;
        require state.halted == null else halted;
        update {
            halted: SubagentState.stopped(DelegateLimit.time),
            members: map(state.members, |m| if m.state == SubagentState.waiting {
                entered(m, SubagentState.stopped(DelegateLimit.time), "")
            } else { m }),
        };
    }

    query view() -> DelegateView {
        DelegateView {
            rows: map(range(len(state.members)), |i| SubagentRow {
                title: state.members[i].task.title,
                state: if contains(state.asking, i) { if holder == i { "asks you" } else { "waits to ask you" } }
                    else { stateWord(state.members[i].state) },
                note: stateNote(state.members[i].state),
                doing: shown(state.members[i].doing), asks: holder == i,
                queued: contains(state.asking, i) && holder != i, ended: !unfinished(state.members[i]),
                calls: state.members[i].meter.calls,
                units: state.members[i].meter.units + default(state.members[i].meter.open, 0),
                changed: places(state.members[i].changed),
            }),
            spent: spent, held: held, ended: ended, next: next,
        }
    }

    query limits() -> DelegateLimits {
        DelegateLimits {tasks: agentic-sdk::delegated_work_cap(), atOnce: atOnce(), characters: answerRoom()}
    }

    /// The characters that every answer has for sure.
    query part() -> Int {
        require len(state.members) > 0 else not-started;
        floor(answerRoom() / len(state.members))
    }

    /// All that ran, also in a sub-agent that failed or was stopped. What the
    /// chat read of these files before is old.
    query changes() -> List<Act> {
        require ended else not-ended;
        flatten(map(state.members, |m| m.changed))
    }

    /// What the agent of the chat reads. It went well when one answer came.
    query report() -> agentic-sdk::WorkspaceResult {
        require ended else not-ended;
        let parts = answerParts(map(state.members, |m| len(m.answer)), answerRoom());
        agentic-sdk::WorkspaceResult {
            ok: any(state.members, |m| m.state == SubagentState.done),
            output: join_with(map(range(len(state.members)), |i| reported(state.members[i], i + 1, parts[i])), "\n\n"),
        }
    }
}
