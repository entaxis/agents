systems 2

package coding;

use agents;
use runtime;

enum Key { enter, step, inspect, cancel, confirm, escape, quit }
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
    intent: Intent;
    busy: Bool;
    prompt: agents::Prompt;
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
        row("Blocked   /   receipt missing", Tone.bad)
    } else if snapshot.metrics.phase == agents::Phase.cancelled {
        row("Cancelled", Tone.bad)
    } else if snapshot.metrics.phase == agents::Phase.failed {
        row("Failed", Tone.bad)
    } else if snapshot.metrics.phase == agents::Phase.completed {
        if snapshot.verified { row("Ready for review", Tone.good) } else { row("Checks failed", Tone.bad) }
    } else if snapshot.pending != null {
        row((if snapshot.mode == runtime::Mode.paused { "Paused" } else { "Running" })
            + "   /   " + name(snapshot.pending.action) + "   /   " + progress(snapshot.stage), Tone.pending)
    } else { row("No pending action", Tone.quiet) }
}

fn decision(value: agents::RetryDecision) -> String {
    match value {
        agents::RetryDecision.retry => "retry",
        agents::RetryDecision.stop => "stop ",
    }
}

fn comparison(label: String, before: agents::RetryDecision?, after: agents::RetryDecision?, want: agents::RetryDecision) -> Row {
    let a = if before == null { "  -  " } else { decision(before) };
    let b = if after == null { "  -  " } else { decision(after) };
    let verdict = if after == null { "wait" } else if after == want { "pass" } else { "FAIL" };
    row(label + "  " + a + "   " + b + "   " + verdict,
        if after == null { Tone.quiet } else if after == want { Tone.good } else { Tone.bad })
}

fn review(snapshot: runtime::Status?) -> List<Row> {
    let setup = runtime::codingSetup();
    let original = agents::retryPatch(setup.candidate);
    let patch = if snapshot != null { snapshot.change } else { null };
    let base = if snapshot != null && len(snapshot.checks) >= 1 { snapshot.checks[0].results } else { null };
    let fix = if snapshot != null && len(snapshot.checks) == 2 { snapshot.checks[1].results } else { null };
    [
        row(if patch != null { "PATCH    " + patch.file } else { "SOURCE   " + original.file }, Tone.heading),
        if patch != null { row("- " + patch.before, Tone.bad) } else { row("  " + original.before, Tone.plain) },
        if patch != null { row("+ " + patch.after, Tone.good) } else { row("  Waiting for a proposal", Tone.quiet) },
        row("", Tone.plain),
        row("CHECK         BASE    PATCH   RESULT", Tone.heading),
        comparison("First 503   ", if base != null { base.first503 } else { null }, if fix != null { fix.first503 } else { null }, agents::RetryDecision.retry),
        comparison("Second 503  ", if base != null { base.second503 } else { null }, if fix != null { fix.second503 } else { null }, agents::RetryDecision.stop),
        comparison("First 404   ", if base != null { base.first404 } else { null }, if fix != null { fix.first404 } else { null }, agents::RetryDecision.stop),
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
        if base == null { row("Waiting for receipt", Tone.quiet) } else if base.results.first404 == agents::RetryDecision.retry { row("Failed   /   retried 404", Tone.bad) } else { row("Passed   /   stopped on 404", Tone.good) },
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
        run: agents::RunId = "r1";
    }

    state {
        snapshot: runtime::Status? = null;
        details: Bool = false;
        confirming: Bool = false;
        intent: Intent = Intent.idle;
    }

    let current: runtime::Revision = if state.snapshot == null { 0 } else { state.snapshot.revision };
    let active: Bool = state.snapshot != null && state.snapshot.pending != null;
    let paused: Bool = active && state.snapshot.mode == runtime::Mode.paused;
    let movable: Bool = state.snapshot == null || paused && state.snapshot.unresolved == null;
    let controls: String = if state.confirming { "[y] Cancel run    [Esc] Keep run" } else {
        (if movable { "[Enter] Run  [s] Step  " } else { "" }) + (if active { "[c] Cancel  " } else { "" })
            + (if state.details { "[d] Diff" } else { "[d] Proof" }) + "  [q] Detach"
    };
    let valid: Bool = runtime::validName(params.run);
    let frame: Frame = Frame {
        title: "ENTAXIS   /   Coding agent   /   " + params.run + "   #" + str(current),
        banner: banner(state.snapshot),
        rows: if state.details { evidence(state.snapshot) } else { review(state.snapshot) },
        keys: controls,
        revision: current,
        intent: state.intent,
        busy: active && !paused && !state.confirming,
        prompt: runtime::codingSetup().prompt,
    };

    invariant valid;
    invariant state.snapshot == null || state.snapshot.run == params.run;
    invariant !state.confirming || active;
    invariant state.intent != Intent.cancel || active && paused;
    invariant state.intent != Intent.interrupt || active && !paused;

    operation attach(snapshot: runtime::Status) {
        require snapshot.run == params.run else foreign-run;
        require snapshot.setup == runtime::codingSetup() else incompatible;
        require snapshot.revision > 0, snapshot.revision >= current else stale;
        require snapshot.revision > current || state.snapshot == snapshot else conflicting;
        update {
            snapshot: snapshot, intent: Intent.idle,
            confirming: state.confirming && snapshot.revision == current && snapshot.pending != null,
        };
    }

    operation press(key: Key) {
        let next = if key == Key.quit {
            Intent.detach
        } else if state.confirming {
            if key != Key.confirm { Intent.idle } else if paused { Intent.cancel } else { Intent.interrupt }
        } else if key == Key.enter && movable {
            if state.snapshot == null { Intent.start } else { Intent.resume }
        } else if key == Key.step && movable {
            if state.snapshot == null { Intent.pauseAtStart } else { Intent.step }
        } else { Intent.idle };
        update {
            intent: next,
            details: if key == Key.inspect && !state.confirming { !state.details } else { state.details },
            confirming: !state.confirming && active && key == Key.cancel,
        };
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
