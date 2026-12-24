systems 2

package coding;

use runtime;
use agentic-sdk;

enum Key { enter, step, inspect, cancel, confirm, escape, chat, quit, clear, home, end, left, right, backspace, delete, suggest }
enum Intent { idle, start, pauseAtStart, resume, step, cancel, interrupt, detach }
enum Tone { heading, plain, quiet, good, bad, pending }

struct Row {
    text: String;
    tone: Tone;
}

struct Frame {
    title: String;
    banner: Row;
    rows: List<Row>;
    keys: String;
    revision: runtime::Revision;
    asked: runtime::Revision;
    intent: Intent;
    busy: Bool;
    prompt: agentic-sdk::UserPrompt;
    chat: Bool;
    editing: Bool;
    draft: Draft;
    replies: List<Row>;
}

fn row(text: String, tone: Tone) -> Row {
    Row {text: text, tone: tone}
}

fn name(action: runtime::Action) -> String {
    match action {
        runtime::Action.baseline => "ask for baseline",
        runtime::Action.checkBaseline => "check baseline",
        runtime::Action.propose => "prepare patch",
        runtime::Action.stage => "stage in memory",
        runtime::Action.verify => "ask for checks",
        runtime::Action.checkPatch => "check p7",
        runtime::Action.finish => "report results",
    }
}

fn progress(stage: runtime::Stage) -> String {
    match stage {
        runtime::Stage.ready => "pending",
        runtime::Stage.dispatched => "dispatched",
        runtime::Stage.received => "receipt saved",
    }
}

fn banner(snapshot: runtime::Status?) -> Row {
    if snapshot == null {
        row("New task   /   recorded model", Tone.heading)
    } else if snapshot.unresolved != null {
        row((if snapshot.pending == null { "Cancelled" } else { "Blocked" }) + "   /   receipt missing", Tone.bad)
    } else if snapshot.metrics.phase == agentic-sdk::AgentRunPhase.cancelled {
        row("Cancelled", Tone.bad)
    } else if snapshot.metrics.phase == agentic-sdk::AgentRunPhase.failed {
        row("Failed", Tone.bad)
    } else if snapshot.metrics.phase == agentic-sdk::AgentRunPhase.completed {
        if snapshot.verified { row("Ready for review", Tone.good) } else { row("Checks failed", Tone.bad) }
    } else if snapshot.pending != null {
        row((if snapshot.mode == runtime::Mode.paused { "Paused" } else { "Running" })
            + "   /   " + name(snapshot.pending.action) + "   /   " + progress(snapshot.stage), Tone.pending)
    } else { row("No pending action", Tone.quiet) }
}

fn decision(value: agentic-sdk::RetryDecision) -> String {
    match value {
        agentic-sdk::RetryDecision.retry => "retry",
        agentic-sdk::RetryDecision.stop => "stop ",
    }
}

fn comparison(label: String, before: agentic-sdk::RetryDecision?, after: agentic-sdk::RetryDecision?, want: agentic-sdk::RetryDecision) -> Row {
    let a = if before == null { "  -  " } else { decision(before) };
    let b = if after == null { "  -  " } else { decision(after) };
    let verdict = if after == null { "wait" } else if after == want { "pass" } else { "FAIL" };
    row(label + "  " + a + "   " + b + "   " + verdict,
        if after == null { Tone.quiet } else if after == want { Tone.good } else { Tone.bad })
}

fn review(snapshot: runtime::Status?) -> List<Row> {
    let setup = runtime::codingSetup();
    let original = agentic-sdk::retry_patch(setup.candidate);
    let patch = if snapshot != null { snapshot.change } else { null };
    let base = if snapshot != null && len(snapshot.checks) >= 1 { snapshot.checks[0].results } else { null };
    let fix = if snapshot != null && len(snapshot.checks) == 2 { snapshot.checks[1].results } else { null };
    [
        row(if patch != null { "PATCH    " + patch.file } else { "SOURCE   " + original.file }, Tone.heading),
        if patch != null { row("- " + patch.before, Tone.bad) } else { row("  " + original.before, Tone.plain) },
        if patch != null { row("+ " + patch.after, Tone.good) } else { row("  Waiting for a proposal", Tone.quiet) },
        row("", Tone.plain),
        row("CHECK         BASE    PATCH   RESULT", Tone.heading),
        comparison("First 503   ", if base != null { base.first503 } else { null }, if fix != null { fix.first503 } else { null }, agentic-sdk::RetryDecision.retry),
        comparison("Second 503  ", if base != null { base.second503 } else { null }, if fix != null { fix.second503 } else { null }, agentic-sdk::RetryDecision.stop),
        comparison("First 404   ", if base != null { base.first404 } else { null }, if fix != null { fix.first404 } else { null }, agentic-sdk::RetryDecision.stop),
        row("", Tone.plain),
        if snapshot != null { row(str(snapshot.metrics.modelTurns) + " model turns    " + str(snapshot.metrics.toolReplies)
            + " tool replies", Tone.plain) } else { row(str(setup.profile.maxTurns) + " turns maximum    " + str(len(setup.profile.tools)) + " tools allowed", Tone.plain) },
        row("Recorded    In memory    No files changed", Tone.quiet),
    ]
}

fn evidence(snapshot: runtime::Status?) -> List<Row> {
    let pending = if snapshot != null { snapshot.pending } else { null };
    let base = if snapshot != null && len(snapshot.checks) >= 1 { snapshot.checks[0] } else { null };
    let fix = if snapshot != null && len(snapshot.checks) == 2 { snapshot.checks[1].invocation } else { null };
    [
        row("DISPATCH", Tone.heading),
        row(if pending != null { name(pending.action) + "   /   turn " + str(pending.turn) } else { "No pending action" }, Tone.plain),
        row(if pending != null { pending.call } else { "" }, Tone.quiet),
        row("BASE   /   first 404", Tone.heading),
        if base == null { row("Waiting for receipt", Tone.quiet) } else if base.results.first404 == agentic-sdk::RetryDecision.retry { row("Failed   /   retried 404", Tone.bad) } else { row("Passed   /   stopped on 404", Tone.good) },
        row(if base != null { base.invocation.target.base.sha256 } else { "" }, Tone.quiet),
        row("PATCH   /   retry matrix", Tone.heading),
        if fix != null {
            if snapshot.verified { row("Verified " + fix.target.patch.id + "   /   suite " + str(fix.target.suite), Tone.good) } else { row("Unverified", Tone.bad) }
        } else { row("Waiting for receipt", Tone.quiet) },
        row(if fix != null { fix.target.content.sha256 } else { "" }, Tone.quiet),
        row("MODEL   /   " + runtime::codingSetup().profile.model, Tone.heading),
        row("No provider calls or charges", Tone.quiet),
    ]
}

/// A terminal consumes the same public status as inspect. It cannot deliver worker facts.
system Terminal {
    params {
        run: agentic-sdk::RunId = "r1";
    }

    state {
        snapshot: runtime::Status? = null;
        details: Bool = false;
        confirming: Bool = false;
        asked: runtime::Revision = 0;
        chat: Bool = false;
        draft: Draft = emptyDraft();
        draftAt: runtime::Revision = 0;
        panel: Panel = Panel.conversation;
        replies: List<Row> = [];
        intent: Intent = Intent.idle;
    }

    let current: runtime::Revision = if state.snapshot == null { 0 } else { state.snapshot.revision };
    let active: Bool = state.snapshot != null && state.snapshot.pending != null;
    let paused: Bool = active && state.snapshot.mode == runtime::Mode.paused;
    let running: Bool = active && state.snapshot.mode == runtime::Mode.continuous;
    let movable: Bool = state.snapshot == null || paused && state.snapshot.unresolved == null;
    let controls: String = if state.confirming { "[y] Cancel run    [Esc] Keep run" } else if state.chat {
        "[Enter] Send  /help  [Esc] Review  [Ctrl+C] Quit"
    } else {
        (if movable { "[Enter] Run  [s] Step  " } else { "" }) + (if active { "[c] Cancel  " } else { "" })
            + (if state.details { "[d] Diff" } else { "[d] Proof" }) + "  [i] Chat  [q] Detach"
    };
    let editing: Bool = state.chat && !state.confirming;
    let valid: Bool = runtime::validName(params.run);
    let frame: Frame = Frame {
        title: "ENTAXIS   /   Coding agent   /   " + params.run + "   #" + str(current),
        banner: banner(state.snapshot),
        rows: if state.chat {
            match state.panel {
                Panel.conversation => introduction(state.snapshot),
                Panel.patch => review(state.snapshot),
                Panel.receipts => evidence(state.snapshot),
            }
        } else if state.details { evidence(state.snapshot) } else { review(state.snapshot) },
        chat: state.chat,
        editing: editing,
        draft: state.draft,
        replies: if state.chat && state.panel == Panel.conversation { state.replies } else { [] },
        keys: controls,
        revision: current,
        asked: state.asked,
        intent: state.intent,
        busy: active && !paused,
        prompt: runtime::codingSetup().prompt,
    };

    invariant valid;
    invariant state.draft.cursor >= 0 && state.draft.cursor <= len(state.draft.text) && len(state.draft.text) <= 256;
    invariant state.draftAt <= current;
    invariant editing || state.draft == emptyDraft();
    invariant len(state.replies) <= 16;
    invariant state.snapshot == null || state.snapshot.run == params.run;
    invariant !state.confirming || active && state.asked > 0;
    invariant state.asked <= current;
    invariant state.intent != Intent.cancel || active && !running;
    invariant state.intent != Intent.interrupt || running;

    /// Automatic progress keeps an open cancel prompt. The host refuses the interrupt if
    /// another operator acted after the revision at which the prompt was opened.
    operation attach(snapshot: runtime::Status) {
        require snapshot.run == params.run else foreign-run;
        require snapshot.setup == runtime::codingSetup() else incompatible;
        require snapshot.revision > 0, snapshot.revision >= current else stale;
        require snapshot.revision > current || state.snapshot == snapshot else conflicting;
        update {
            snapshot: snapshot, intent: Intent.idle,
            confirming: state.confirming && snapshot.pending != null
                && (snapshot.revision == current || running && snapshot.mode == runtime::Mode.continuous),
        };
    }

    operation press(key: Key) {
        let submit = editing && key == Key.enter && !state.draft.invalid && trim(state.draft.text) != "";
        let asked = if submit { topic(state.draft.text) } else { Topic.unknown };
        let command = asked == Topic.run || asked == Topic.step || asked == Topic.resume || asked == Topic.cancel;
        let outdated = state.draftAt != current && !(asked == Topic.cancel && running);
        let question = if command && outdated { Topic.changed } else { asked };
        let move = question == Topic.run || question == Topic.step || question == Topic.resume && paused;
        let panel = if question == Topic.diff { Panel.patch } else if question == Topic.proof { Panel.receipts } else { Panel.conversation };
        let confirmation = !state.confirming && active && (question == Topic.cancel || !state.chat && key == Key.cancel);
        let respond = submit && panel == Panel.conversation && !confirmation && (!move || !movable) && question != Topic.quit;
        let next = if key == Key.quit || question == Topic.quit {
            Intent.detach
        } else if state.confirming {
            if key != Key.confirm { Intent.idle } else if running { Intent.interrupt } else { Intent.cancel }
        } else if move || !state.chat && (key == Key.enter || key == Key.step) {
            actionFor(paused, movable, question == Topic.step || key == Key.step)
        } else { Intent.idle };
        update {
            intent: next,
            chat: if state.confirming { state.chat } else if key == Key.chat { true } else { state.chat && key != Key.escape },
            panel: if submit || key == Key.escape { panel } else { state.panel },
            draftAt: if state.draft.text == "" { current } else { state.draftAt },
            draft: if submit || !editing { emptyDraft() } else { editLine(state.draft, key) },
            replies: if respond { conversation(state.replies, state.draft.text, question, state.snapshot) } else { state.replies },
            details: if key == Key.inspect && !state.confirming { !state.details } else { state.details },
            confirming: confirmation,
            asked: if confirmation { current } else { state.asked },
        };
    }

    scenario statusQuestions {
        step press(Key.chat);
        step insert("What about 429?");
        step press(Key.enter);
        step expect {
            topic("What about 429?") == Topic.simulate(429);
            topic("/try 100") == Topic.simulate(100);
            topic("/try 599") == Topic.simulate(599);
            topic("/try 099") == Topic.unknown;
            topic("/try 600") == Topic.unknown;
            topic("/try 42") == Topic.unknown;
            topic("/try 500 private") == Topic.unknown;
            retryBehavior(agentic-sdk::RetryRule.httpError, 429) == "retries once";
            retryBehavior(agentic-sdk::RetryRule.first503, 429) == "stops";
            retryBehavior(agentic-sdk::RetryRule.first503, 503) == "retries once";
            retryBehavior(agentic-sdk::RetryRule.every503, 503) == "retries again";
            state.intent == Intent.idle;
            state.replies[1].text == "Agent   No run yet. Type /run to begin.";
        };
        step insert("/try 503 extra");
        step press(Key.enter);
        expect {
            state.intent == Intent.idle;
            state.replies[2].text == "You   Unrecognized message";
        }
    }

    scenario recordedConversation {
        step insert("/run") refused(inactive);
        step press(Key.chat);
        step insert("Is this a live model?");
        step press(Key.enter);
        step expect { state.intent == Intent.idle; len(state.replies) == 2; state.replies[0].text == "You   Unrecognized message"; };
        step insert("/help");
        step press(Key.enter);
        step insert("Why 404?");
        step press(Key.enter);
        step expect { len(frame.replies) == 6; state.intent == Intent.idle; };
        step insert("Retry a 503 once. Never retry a 404.");
        step press(Key.enter);
        step expect { state.intent == Intent.start; frame.editing; };
        step insert("/step");
        step press(Key.enter);
        step expect { state.intent == Intent.pauseAtStart; };
        step insert("/diff");
        step press(Key.enter);
        step expect { state.panel == Panel.patch; len(frame.replies) == 0; };
        step insert("/quit");
        step press(Key.enter);
        expect { state.intent == Intent.detach; }
    }

    scenario open {
        step press(Key.confirm);
        step expect { state.intent == Intent.idle; !active; current == 0; };
        step press(Key.inspect);
        step expect { state.details; len(frame.rows) > 0; };
        step press(Key.step);
        step expect { state.intent == Intent.pauseAtStart; };
        step press(Key.enter);
        step expect { state.intent == Intent.start; };
        step press(Key.quit);
        expect { state.intent == Intent.detach; }
    }
}
