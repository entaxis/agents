systems 2

package coding;

use runtime;
use agentic-sdk;

/// Only the recording's prompt starts a task. Follow-ups inspect its public status.
/// Unrecognised input never leaves the terminal or enters its history.
enum Topic { run, resume, changed, step, status, change, reason, simulate(Int), checks, usage, diff, proof, cancel, quit, help, unknown }
enum Panel { conversation, patch, receipts }

/// Recognise only the canonical status code in each supported question.
/// The bounded domain keeps other input out of conversation history.
fn tryStatus(line: String) -> Topic {
    let code = find(range(100, 600), |c| line == "/try " + str(c)
        || line == "what about " + str(c) + "?" || line == "what about " + str(c));
    if code == null { Topic.unknown } else { Topic.simulate(code) }
}

fn topic(text: String) -> Topic {
    let line = lower(trim(text));
    if line == lower(runtime::codingSetup().prompt) || line == "/run" { Topic.run }
    else if line == "/resume" { Topic.resume }
    else if line == "/step" { Topic.step }
    else if line == "/status" || line == "status" || line == "status?" { Topic.status }
    else if line == "what changed?" || line == "what changed" || line == "/changes" { Topic.change }
    else if line == "why 404?" || line == "why 404" || line == "why did the 404 check fail?" { Topic.reason }
    else if startswith(line, "/try ") || startswith(line, "what about ") { tryStatus(line) }
    else if line == "what did you check?" || line == "/checks" || line == "show checks" { Topic.checks }
    else if line == "/usage" || line == "what did it cost?" { Topic.usage }
    else if line == "/diff" || line == "show diff" { Topic.diff }
    else if line == "/proof" { Topic.proof }
    else if line == "/cancel" { Topic.cancel }
    else if line == "/quit" || line == "/exit" { Topic.quit }
    else if line == "/help" || line == "help" || line == "?" { Topic.help }
    else { Topic.unknown }
}

fn actionFor(paused: Bool, movable: Bool, single: Bool) -> Intent {
    if !movable { Intent.idle }
    else if single { if paused { Intent.step } else { Intent.pauseAtStart } }
    else if paused { Intent.resume }
    else { Intent.start }
}

fn introduction(snapshot: runtime::Status?) -> List<Row> {
    if snapshot == null {
        [
            row("Agent   /   Recorded coding demo", Tone.heading),
            row("I can fix a retry rule and check the patch.", Tone.plain),
            row("Press Tab to fill this prompt, then Enter.", Tone.quiet),
            row(runtime::codingSetup().prompt, Tone.good),
            row("", Tone.plain),
            row("Or type /run. Use /step to go one action at a time.", Tone.plain),
            row("No live model, charges or file edits.", Tone.quiet),
        ]
    } else {
        [
            row("You", Tone.heading),
            row(snapshot.setup.prompt, Tone.plain),
            row("", Tone.plain),
            row("Agent   /   Recorded", Tone.heading),
            if snapshot.answer != null { row(snapshot.answer, Tone.plain) } else { banner(snapshot) },
            if snapshot.verified { row("All three retry checks passed in memory.", Tone.good) }
            else if snapshot.pending != null && snapshot.mode == runtime::Mode.paused {
                row("Type /run to resume, or /step for one action.", Tone.quiet)
            } else { row("No files changed.", Tone.quiet) },
            row("Try   What changed?   Why 404?   What about 429?   /diff", Tone.quiet),
        ]
    }
}

fn retryBehavior(rule: agentic-sdk::RetryRule, code: Int) -> String {
    if agentic-sdk::retry_decision(rule, 0, code) == agentic-sdk::RetryDecision.stop { "stops" }
    else if agentic-sdk::retry_decision(rule, 1, code) == agentic-sdk::RetryDecision.stop { "retries once" }
    else { "retries again" }
}

/// Run the same pure rules as the checker. A preview never creates a receipt.
fn simulateRetry(code: Int, snapshot: runtime::Status) -> String {
    if snapshot.change == null || len(snapshot.checks) == 0 { "Wait for a proposed patch, then ask again." }
    else {
        let before = retryBehavior(snapshot.checks[0].invocation.target.rule, code);
        let after = retryBehavior(snapshot.setup.candidate, code);
        str(code) + " preview. " + if before == after { "Each rule " + before + "." }
        else { "Base " + before + ". Patch " + after + "." }
    }
}

fn reply(question: Topic, snapshot: runtime::Status?) -> String {
    if question == Topic.changed { "Run changed. Check the revision and send the command again." }
    else if question == Topic.unknown { "This demo only knows the retry task. Type /help." }
    else if question == Topic.help {
        "/run  /step  /status  /cancel  /quit  /checks  /try 429  /diff  /proof  /usage  What changed?  Why 404?"
    } else if snapshot == null { "No run yet. Type /run to begin." }
    else if question == Topic.usage {
        str(snapshot.metrics.modelTurns) + " model turns and " + str(snapshot.metrics.toolReplies)
            + " tool replies. All recorded. No charges."
    } else if question == Topic.reason {
        if len(snapshot.checks) == 0 { "The baseline check is pending." }
        else if snapshot.checks[0].results.first404 == agentic-sdk::RetryDecision.retry {
            "The original rule retried 404. The task requires stopping on the first 404."
        } else { "The baseline stopped on 404." }
    } else if question == Topic.change {
        if snapshot.change == null { "There is no patch yet." }
        else { snapshot.change.file + " in memory. Replaced " + snapshot.change.before + " with " + snapshot.change.after + ". No files changed." }
    } else if question == Topic.checks {
        if len(snapshot.checks) < 2 { "Waiting for both check receipts. Use /proof for the current receipts." }
        else if snapshot.verified { "The patch retries the first 503 and stops on both the second 503 and the first 404. All three passed." }
        else { "The patch failed verification. Use /diff to see the results." }
    } else { match question {
        Topic.simulate(code) => simulateRetry(code, snapshot),
        _ => banner(snapshot).text,
    } }
}

fn conversation(previous: List<Row>, text: String, question: Topic, snapshot: runtime::Status?) -> List<Row> {
    let tail = if len(previous) < 16 { previous } else { slice(previous, 2, len(previous)) };
    let label = if question == Topic.unknown { "Unrecognized message" } else { trim(text) };
    append(append(tail, row("You   " + label, Tone.heading)), row("Agent   " + reply(question, snapshot), Tone.plain))
}
