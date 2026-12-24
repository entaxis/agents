systems 2

package recording;

use runtime;
use coding;
use agentic-sdk;

/// The records of tui/screen/model.spec, computed from the public run status and the terminal.
struct Participant {
    name: String;
    doing: String;
    tone: coding::Tone;
}

struct Check {
    name: String;
    base: String;
    patch: String;
    result: String;
    tone: coding::Tone;
}

struct Receipt {
    revision: String;
    digest: String;
    result: String;
    tone: coding::Tone;
}

struct Message {
    from: String;
    text: String;
}

struct Screen {
    name: String;
    run: String;
    revision: runtime::Revision;
    task: agentic-sdk::UserPrompt;
    status: String;
    detail: String;
    tone: coding::Tone;
    question: String;
    refusal: String;
    participants: List<Participant>;
    file: String;
    before: String;
    after: String;
    note: String;
    checks: List<Check>;
    receipts: List<Receipt>;
    messages: List<Message>;
    editing: Bool;
    draft: String;
    offers: List<Offer>;
}

fn working(status: runtime::Status, by: List<runtime::Action>) -> Bool {
    status.pending != null && status.unresolved == null && any(by, |action| action == status.pending.action)
}

fn participants(status: runtime::Status?) -> List<Participant> {
    if status == null {
        [
            Participant {name: "You", doing: "Choose when to start", tone: coding::Tone.pending},
            Participant {name: "Coder", doing: "Ready", tone: coding::Tone.quiet},
            Participant {name: "Tests", doing: "Ready", tone: coding::Tone.quiet},
        ]
    } else {
        let ended = status.pending == null;
        let coding = working(status, [runtime::Action.baseline, runtime::Action.propose, runtime::Action.stage, runtime::Action.verify, runtime::Action.finish]);
        let testing = working(status, [runtime::Action.checkBaseline, runtime::Action.checkPatch]);
        let coder = if coding { Participant {name: "Coder", doing: coding::name(status.pending.action), tone: coding::Tone.pending} }
            else if ended { Participant {name: "Coder", doing: if status.verified { "Finished" } else { "Stopped" }, tone: coding::Tone.quiet} }
            else { Participant {name: "Coder", doing: "Waiting for tests", tone: coding::Tone.quiet} };
        let tests = if testing { Participant {name: "Tests", doing: coding::name(status.pending.action), tone: coding::Tone.pending} }
            else if status.unresolved != null { Participant {name: "Tests", doing: "Result missing", tone: coding::Tone.bad} }
            else if status.verified { Participant {name: "Tests", doing: "Passed", tone: coding::Tone.good} }
            else if len(status.checks) == 0 { Participant {name: "Tests", doing: "Not asked yet", tone: coding::Tone.quiet} }
            else { Participant {name: "Tests", doing: "Base checked", tone: coding::Tone.quiet} };
        let you = if status.unresolved != null { Participant {name: "You", doing: "Decide what to do", tone: coding::Tone.pending} }
            else if status.verified { Participant {name: "You", doing: "Review the patch", tone: coding::Tone.pending} }
            else { Participant {name: "You", doing: "Watching", tone: coding::Tone.quiet} };
        [you, coder, tests]
    }
}

fn decided(value: agentic-sdk::RetryDecision?) -> String {
    if value == null { "-" } else if value == agentic-sdk::RetryDecision.retry { "retry" } else { "stop" }
}

fn check(name: String, before: agentic-sdk::RetryDecision?, after: agentic-sdk::RetryDecision?, want: agentic-sdk::RetryDecision) -> Check {
    Check {
        name: name, base: decided(before), patch: decided(after),
        result: if after == null { "waiting" } else if after == want { "pass" } else { "FAIL" },
        tone: coding::comparison(name, before, after, want).tone,
    }
}

fn checks(status: runtime::Status?) -> List<Check> {
    let base = if status != null && len(status.checks) >= 1 { status.checks[0].results } else { null };
    let fix = if status != null && len(status.checks) == 2 { status.checks[1].results } else { null };
    [
        check("First 503", if base != null { base.first503 } else { null }, if fix != null { fix.first503 } else { null }, agentic-sdk::RetryDecision.retry),
        check("Second 503", if base != null { base.second503 } else { null }, if fix != null { fix.second503 } else { null }, agentic-sdk::RetryDecision.stop),
        check("First 404", if base != null { base.first404 } else { null }, if fix != null { fix.first404 } else { null }, agentic-sdk::RetryDecision.stop),
    ]
}

fn receipt(value: agentic-sdk::CheckReceipt) -> Receipt {
    let passed = agentic-sdk::grade(value.results) == agentic-sdk::CheckResult.pass;
    Receipt {
        revision: value.invocation.target.patch.id,
        digest: slice(replace(value.invocation.target.content.sha256, "sha256:", ""), 0, 12),
        result: if passed { "Passed" } else { "Failed" },
        tone: if passed { coding::Tone.good } else { coding::Tone.bad },
    }
}

/// The terminal writes the speaker into each line. The screen keeps the two apart.
fn message(line: coding::Row) -> Message {
    if startswith(line.text, "You   ") { Message {from: "You", text: slice(line.text, 6, len(line.text))} }
    else { Message {from: "Agent", text: replace(line.text, "Agent   ", "")} }
}

fn opening(status: runtime::Status?) -> List<Message> {
    if status == null { [Message {from: "Agent", text: coding::introduction(null)[1].text}] }
    else if status.answer == null { [Message {from: "You", text: status.setup.prompt}] }
    else { [Message {from: "You", text: status.setup.prompt}, Message {from: "Agent", text: status.answer}] }
}

fn note(status: runtime::Status?) -> String {
    if status == null || status.change == null { "Waiting for a proposal." }
    else if status.verified { "Checked. In memory only, no files changed." }
    else { "Not checked yet. In memory only, no files changed." }
}

/// The run refuses to go on while the receipt of a sent action is missing.
fn refusal(status: runtime::Status?) -> String {
    if status == null || status.unresolved == null { "" }
    else if status.pending == null { "The run was cancelled. One result is missing." }
    else { "No result for " + coding::name(status.pending.action) + ". The run cannot go on." }
}
