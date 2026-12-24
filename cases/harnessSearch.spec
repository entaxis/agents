systems 2

package harness;

use agentic-sdk;
use worker-orders;

enum Said { progress, check, otherCheck, completed, failed, canceled }
enum Wrong { oldAttachment, foreignLease, skippedSequence, replacedReport, lessUsage, overCeiling, earlier }

fn said(what: Said, rule: agentic-sdk::RetryRule) -> agentic-sdk::Signal {
    let call = agentic-sdk::retry_invocation("r1", 1, agentic-sdk::PatchRef {id: "p7"}, rule);
    match what {
        Said.progress => agentic-sdk::Signal.progress(agentic-sdk::HarnessProgress.reviewing),
        Said.check => agentic-sdk::Signal.check(call),
        Said.otherCheck => agentic-sdk::Signal.check(agentic-sdk::retry_invocation("r1", 2, agentic-sdk::PatchRef {id: "p7"}, rule)),
        Said.completed => agentic-sdk::Signal.completed(agentic-sdk::run_checks(call)),
        Said.failed => agentic-sdk::Signal.failed(worker-orders::WorkerFailure.timeout),
        Said.canceled => agentic-sdk::Signal.canceled,
    }
}

/// Every order of two attachments, two reports before the last one, one check, a stop and a deadline.
/// The search cannot write a signal with a value as an input. So this owner builds the messages of the session.
/// It also notes what the session accepted. A refusal of the session refuses the whole step.
/// It reads the saved state only. It does not see which messages the session sends after a reconnect.
system SessionSearch {
    part session: agentic-sdk::Session {};

    event Selected { plan: agentic-sdk::Admission; lease: agentic-sdk::HarnessLease; }
    event Attached { lease: agentic-sdk::HarnessLease; attachment: Int; cursor: Int; }
    event Lost { lease: agentic-sdk::HarnessLease; attachment: Int; }
    event Sent { run: agentic-sdk::RunId; work: agentic-sdk::HarnessWork; at: Int; }
    event Stopped { run: agentic-sdk::RunId; }
    event Reported { attachment: Int; report: agentic-sdk::HarnessReport; at: Int; }
    event Checked { lease: agentic-sdk::HarnessLease; receipt: agentic-sdk::CheckReceipt; at: Int; }

    deliver {
        Selected: [session.select];
        Attached: [session.attach];
        Lost: [session.disconnected];
        Sent: [session.send];
        Stopped: [session.interrupt];
        Reported: [session.report];
        Checked: [session.checked];
    }

    state {
        rule: agentic-sdk::RetryRule = agentic-sdk::RetryRule.first503;
        unsafe: Bool = false;
        slipped: Wrong? = null;
        afterEnd: Bool = false;
        afterStop: Bool = false;
        afterDeadline: Bool = false;
        rechecked: Bool = false;
        kept: agentic-sdk::SessionStatus? = null;
    }

    let used: Int = if parts.session.last == null { 0 } else { parts.session.last.used };
    let ended: Bool = parts.session.outcome != null;
    let now: agentic-sdk::SessionStatus? = if parts.session.lease == null { null } else {
        agentic-sdk::SessionStatus {run: parts.session.lease.run, cursor: parts.session.cursor, used: used, pending: parts.session.pending,
            receipt: parts.session.receipt, stopping: parts.session.stopping, outcome: parts.session.outcome}
    };

    operation select(mode: agentic-sdk::HarnessMode, complete: Bool) {
        emit Selected {lease: key("session"), plan: agentic-sdk::Admission {mode: mode, model: "code", ceiling: 2, deadline: 3,
            adapter: agentic-sdk::Adapter {kind: agentic-sdk::HarnessKind.codex, revision: 1, controls: if complete { agentic-sdk::required_controls() } else { [agentic-sdk::Control.isolated, agentic-sdk::Control.interrupt] }}}};
        update { unsafe: mode != agentic-sdk::HarnessMode.recorded || !complete };
    }

    operation attach(attachment: Int, cursor: Int) {
        emit Attached {lease: key("session"), attachment: attachment, cursor: cursor};
        update { kept: now };
    }

    operation disconnected(attachment: Int) {
        emit Lost {lease: key("session"), attachment: attachment};
        update { kept: now, slipped: if attachment == parts.session.attachment { state.slipped } else { Wrong.oldAttachment } };
    }

    operation send(rule: agentic-sdk::RetryRule, at: Int) {
        emit Sent {run: "r1", at: at, work: agentic-sdk::HarnessWork {goal: "Review the retry rule.", target: agentic-sdk::retry_target(agentic-sdk::PatchRef {id: "p7"}, rule)}};
        update { rule: rule, kept: null, afterStop: state.afterStop || parts.session.stopping };
    }

    operation interrupt() {
        emit Stopped {run: "r1"};
        update { kept: null };
    }

    /// The next report of the current attachment. At most two reports come before the last one. Each of the two uses one unit.
    operation report(what: Said, at: Int) {
        let last = what == Said.completed || what == Said.failed || what == Said.canceled;
        require last || parts.session.cursor < 2 else enough;
        emit Reported {attachment: parts.session.attachment, at: at,
            report: agentic-sdk::HarnessReport {lease: key("session"), sequence: parts.session.cursor + 1, used: if last { used } else { used + 1 }, signal: said(what, state.rule)}};
        update {
            kept: null,
            afterEnd: state.afterEnd || ended,
            afterStop: state.afterStop || parts.session.stopping && !last,
            afterDeadline: state.afterDeadline || at >= 3 && (!last || what == Said.completed),
        };
    }

    operation repeat(at: Int) {
        require parts.session.last != null else nothing;
        emit Reported {attachment: parts.session.attachment, report: parts.session.last, at: at};
        update { kept: now };
    }

    /// No session may accept one of these in any state.
    operation misreport(wrong: Wrong, what: Said) {
        let sent = agentic-sdk::HarnessReport {
            lease: key(if wrong == Wrong.foreignLease { "other" } else { "session" }),
            sequence: parts.session.cursor + (if wrong == Wrong.skippedSequence { 2 } else if wrong == Wrong.replacedReport { 0 } else { 1 }),
            used: if wrong == Wrong.lessUsage { used - 1 } else if wrong == Wrong.overCeiling { 3 } else { used },
            signal: said(what, state.rule),
        };
        require sent != parts.session.last else repeated;
        emit Reported {attachment: parts.session.attachment - (if wrong == Wrong.oldAttachment { 1 } else { 0 }), report: sent,
            at: parts.session.clock - (if wrong == Wrong.earlier { 1 } else { 0 })};
        update { slipped: wrong, kept: null };
    }

    operation checked(turn: Int, changed: Bool, at: Int) {
        let call = agentic-sdk::retry_invocation("r1", turn, agentic-sdk::PatchRef {id: "p7"}, state.rule);
        emit Checked {lease: key("session"), at: at, receipt: agentic-sdk::CheckReceipt {invocation: call,
            results: agentic-sdk::retry_results(if changed { agentic-sdk::RetryRule.never } else { state.rule })}};
        update {
            kept: null,
            rechecked: state.rechecked || parts.session.receipt != null || turn != 1 || changed,
            afterStop: state.afterStop || parts.session.stopping,
            afterEnd: state.afterEnd || ended,
            afterDeadline: state.afterDeadline || at >= 3,
        };
    }

    explore {
        actions: ["select", "attach", "disconnected", "send", "interrupt", "report", "repeat", "misreport", "checked"];
        inputs: {
            select: {mode: ["recorded", "supervised"], complete: [true, false]},
            attach: {attachment: [1, 2], cursor: [0, 1, 2]},
            disconnected: {attachment: [1]},
            send: {rule: ["first503", "every503"], at: [1, 3]},
            report: {what: ["progress", "check", "otherCheck", "completed", "failed", "canceled"], at: [1, 3]},
            repeat: {at: [1]},
            misreport: {wrong: ["oldAttachment", "foreignLease", "skippedSequence", "replacedReport", "lessUsage", "overCeiling", "earlier"],
                what: ["progress", "canceled"]},
            checked: {turn: [1, 2], changed: [true, false], at: [1, 3]},
        };
    }

    property session-stays-valid {
        formula: "AG invariants";
    }

    property no-unsafe-plan-starts {
        formula: "AG {!state.unsafe}";
    }

    property no-wrong-report-counts {
        formula: "AG {state.slipped == null}";
    }

    property nothing-counts-after-the-end {
        formula: "AG {!state.afterEnd}";
    }

    property a-stop-ends-the-work {
        formula: "AG {!state.afterStop}";
    }

    property the-deadline-ends-the-work {
        formula: "AG {!state.afterDeadline}";
    }

    property only-the-requested-check-returns-once {
        formula: "AG {!state.rechecked}";
    }

    property a-receipt-is-never-lost {
        formula: "AG ({parts.session.receipt != null} -> AG {parts.session.receipt != null && parts.session.pending == null})";
    }

    property a-reconnect-or-a-repeat-changes-nothing {
        formula: "AG {state.kept == null || state.kept == let.now}";
    }

    property usage-stays-under-the-ceiling {
        formula: "AG {let.used >= 0 && let.used <= 2}";
    }

    property usage-never-falls {
        formula: "AG ({let.used == 1} -> AG {let.used >= 1}) && AG ({let.used == 2} -> AG {let.used == 2})";
    }

    property completed-means-checked {
        formula: "AG {parts.session.outcome != \"completed\" || parts.session.receipt != null && state.rule == \"first503\"}";
    }

    property an-end-stays {
        formula: "AG ({parts.session.outcome == \"completed\"} -> AG {parts.session.outcome == \"completed\"}) && AG ({parts.session.outcome == \"canceled\"} -> AG {parts.session.outcome == \"canceled\"}) && AG ({let.ended} -> AG {let.ended && !parts.session.connected})";
    }

    property every-session-can-end {
        formula: "AG ({parts.session.lease != null} -> EF {let.ended})";
    }

    property a-lost-connection-can-still-complete {
        formula: "AG ({parts.session.work != null && state.rule == \"first503\" && !parts.session.connected && !let.ended && !parts.session.stopping && parts.session.clock < 3 && (parts.session.cursor < 2 || parts.session.pending != null || parts.session.receipt != null)} -> EF {parts.session.outcome == \"completed\"})";
    }

    property a-stop-can-lose-to-the-result {
        formula: "EF ({parts.session.stopping && parts.session.receipt != null} && EX {parts.session.outcome == \"completed\"})";
    }

    property a-stop-can-cancel {
        formula: "EF ({parts.session.stopping} && EX {parts.session.outcome == \"canceled\"})";
    }

    property a-late-session-can-fail {
        formula: "EF {let.ended && parts.session.clock == 3 && parts.session.outcome != \"canceled\"}";
    }

    property a-second-attachment-can-complete {
        formula: "EF {parts.session.outcome == \"completed\" && parts.session.attachment == 2}";
    }

    property a-failed-check-can-return {
        formula: "EF {parts.session.receipt != null && state.rule == \"every503\"}";
    }
}
