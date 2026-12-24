systems 2

package harness;

use agents;

enum Kind { native, codex, claudeCode, other(String) }
enum Mode { recorded, supervised }
enum Control { isolated, privateInputs, pinnedModel, scopedTools, boundedUsage, structuredOutput, interrupt, reconnect }
enum Progress { started, preparing, reviewing }
/// `outputLimit` is an answer that was cut off because it used all the output tokens of the route. Any other unreadable answer is `invalidOutput`.
enum Failure { invalidOutput, outputLimit, timeout, rateLimited, unavailable, toolDenied, overBudget }
enum Outcome { completed, failed(Failure), canceled }
enum Signal { progress(Progress), check(agents::CheckInvocation), completed(agents::CheckReceipt), failed(Failure), canceled }

struct Adapter {
    kind: Kind;
    revision: Int;
    controls: List<Control>;
}

struct Admission {
    mode: Mode;
    adapter: Adapter;
    model: String;
    ceiling: Int;
    deadline: Int;
}

struct Lease {
    run: agents::RunId;
    handle: String;
    revision: Int;
}

struct Work {
    goal: agents::Prompt;
    target: agents::CheckTarget;
}

struct Report {
    lease: Lease;
    sequence: Int;
    used: Int;
    signal: Signal;
}

struct Status {
    run: agents::RunId;
    cursor: Int;
    used: Int;
    pending: agents::CheckInvocation?;
    receipt: agents::CheckReceipt?;
    stopping: Bool;
    outcome: Outcome?;
}

fn identifier(value: String) -> Bool {
    matches_regex(value, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

fn required() -> List<Control> {
    [Control.isolated, Control.privateInputs, Control.pinnedModel, Control.scopedTools, Control.boundedUsage,
        Control.structuredOutput, Control.interrupt, Control.reconnect]
}

fn eligible(plan: Admission) -> Bool {
    let kind = match plan.adapter.kind { Kind.other(name) => identifier(name), _ => true };
    let controls = plan.adapter.controls;
    kind && plan.adapter.revision > 0 && identifier(plan.model) && plan.ceiling > 0 && plan.deadline > 0
        && len(set(controls)) == len(controls) && all(required(), |c| contains(controls, c))
}

fn outcome(signal: Signal) -> Outcome? {
    match signal {
        Signal.completed(receipt) => Outcome.completed,
        Signal.failed(reason) => Outcome.failed(reason),
        Signal.canceled => Outcome.canceled,
        _ => null,
    }
}

#[operations([attach, report, disconnected, recover])]
#[signatures({
    attach: {input: {lease: Lease, attachment: Int, cursor: Int}, refuses: [closed, foreign, stale]},
    report: {input: {attachment: Int, report: Report, at: Int}, refuses: [foreign, closed, conflict, stale, over-budget, out-of-order, stopped, expired, wrong-call, invalid-evidence]},
    disconnected: {input: {lease: Lease, attachment: Int}, refuses: [foreign, closed, stale]},
    recover: {kind: query, input: {lease: Lease, attachment: Int, sequence: Int}, returns: agents::CheckReceipt, refuses: [foreign, stale, closed, missing]},
})]
contract Observations {
    guarantee state.cursor >= 0;
    guarantee state.outcome == null || state.cursor > 0;
    guarantee state.outcome != Outcome.completed || state.receipt != null;
}

#[operations([send, interrupt, inspect])]
#[signatures({
    send: {input: {run: agents::RunId, work: Work, at: Int}, refuses: [closed, foreign, expired, invalid]},
    interrupt: {input: {run: agents::RunId}, refuses: [foreign, closed]},
    inspect: {kind: query, input: {run: agents::RunId}, returns: Status, refuses: [foreign]},
})]
contract SessionControl {
    guarantee state.outcome == null || !state.stopping;
    guarantee state.pending == null || state.work != null && state.outcome == null;
}

/// Companion to the bounded harness call. A private supervisor binds reports and the handle.
/// Only the recorded binding is admitted until supervised execution has an enforcing provider.
system Session {
    port supervisor: offers Observations;
    port operator: offers SessionControl;
    event Sent { attachment: Int; work: Work; }
    event Requested { check: agents::CheckInvocation; }
    event Returned { attachment: Int; receipt: agents::CheckReceipt; }
    event Interrupted { attachment: Int; lease: Lease; }

    state {
        plan: Admission? = null;
        lease: Lease? = null;
        attachment: Int = 0;
        checkSequence: Int? = null;
        connected: Bool = false;
        clock: Int = 0;
        cursor: Int = 0;
        last: Report? = null;
        work: Work? = null;
        pending: agents::CheckInvocation? = null;
        receipt: agents::CheckReceipt? = null;
        stopping: Bool = false;
        outcome: Outcome? = null;
    }

    let lease: Lease? = state.lease;
    let plan: Admission? = state.plan;
    let active: Bool = lease != null && state.outcome == null;
    let used: Int = if state.last == null { 0 } else { state.last.used };
    let finished: Bool = state.outcome != null;

    invariant !state.connected || state.attachment > 0;
    invariant state.receipt == null || state.checkSequence != null && state.checkSequence <= state.cursor;
    invariant (plan == null) == (lease == null);
    invariant plan == null || plan.mode == Mode.recorded && eligible(plan) && used <= plan.ceiling && lease.revision == plan.adapter.revision;
    invariant state.last == null || state.last.lease == lease && state.cursor == state.last.sequence;
    invariant state.receipt == null || state.pending == null;
    invariant state.receipt == null || agents::validReceipt(state.receipt) && state.receipt.invocation.run == lease.run;
    invariant !finished || !state.connected && state.pending == null && !state.stopping;

    operation select(plan: Admission, lease: Lease) {
        require state.plan == null else closed;
        require plan.mode == Mode.recorded else unavailable;
        require eligible(plan) else missing-controls;
        require identifier(lease.run) && identifier(lease.handle) && lease.revision == plan.adapter.revision else foreign;
        update { plan: plan, lease: lease };
    }

    operation attach(lease: Lease, attachment: Int, cursor: Int) {
        require active && !state.connected else closed;
        require lease == state.lease else foreign;
        require attachment == state.attachment + 1 && cursor == state.cursor else stale;
        emit Interrupted {attachment: attachment, lease: lease} when state.stopping;
        emit Returned {attachment: attachment, receipt: state.receipt}
            when !state.stopping && state.receipt != null && state.checkSequence == cursor;
        update { connected: true, attachment: attachment };
    }

    operation disconnected(lease: Lease, attachment: Int) {
        require lease == state.lease else foreign;
        require attachment == state.attachment else stale;
        require active && state.connected else closed;
        update { connected: false };
    }

    operation send(run: agents::RunId, work: Work, at: Int) {
        require active && state.connected && state.work == null && !state.stopping else closed;
        require run == lease.run else foreign;
        require at >= state.clock && at < plan.deadline else expired;
        require trim(work.goal) != "" && identifier(work.target.patch.id)
            && work.target == agents::retryTarget(work.target.patch, work.target.rule) else invalid;
        emit Sent {attachment: state.attachment, work: work};
        update { work: work, clock: at };
    }

    operation interrupt(run: agents::RunId) {
        require active && !state.stopping else closed;
        require run == lease.run else foreign;
        emit Interrupted {attachment: state.attachment, lease: lease} when state.connected;
        update { stopping: true };
    }

    operation report(attachment: Int, report: Report, at: Int) {
        require lease != null && report.lease == lease else foreign;
        require attachment == state.attachment else stale;
        let repeat = report == state.last;
        require repeat || active && state.connected && (state.work != null || state.stopping) else closed;
        require repeat || report.sequence != state.cursor else conflict;
        require repeat || at >= state.clock else stale;
        require repeat || report.used >= used && report.used <= plan.ceiling else over-budget;
        require repeat || report.sequence == state.cursor + 1 else out-of-order;
        let end = outcome(report.signal);
        let check = match report.signal { Signal.check(value) => value, _ => null };
        let proof = match report.signal { Signal.completed(value) => value, _ => null };
        let failed = match report.signal { Signal.failed(reason) => true, _ => false };
        require repeat || !state.stopping || end != null else stopped;
        require repeat || at < plan.deadline || failed || end == Outcome.canceled else expired;
        require repeat || check == null || state.work != null && state.pending == null && state.receipt == null
            && check == agents::retryInvocation(lease.run, 1, state.work.target.patch, state.work.target.rule) else wrong-call;
        require repeat || proof == null || proof == state.receipt && agents::validReceipt(proof)
            && agents::grade(proof.results) == agents::CheckResult.pass else invalid-evidence;
        emit Requested {check: check} when !repeat && check != null;
        update {
            checkSequence: if !repeat && check != null { report.sequence } else { state.checkSequence },
            last: report, cursor: report.sequence, clock: if repeat { state.clock } else { at },
            outcome: end, connected: state.connected && end == null, stopping: state.stopping && end == null,
            pending: if end != null { null } else { if repeat || check == null { state.pending } else { check } },
        };
    }

    /// The harness can propose a tool. Only the trusted checker supplies its receipt.
    operation checked(lease: Lease, receipt: agents::CheckReceipt, at: Int) {
        require lease == state.lease else foreign;
        require active && state.connected && !state.stopping else closed;
        require at >= state.clock && at < plan.deadline else expired;
        require state.pending != null && state.pending == receipt.invocation && agents::validReceipt(receipt) else wrong-call;
        emit Returned {attachment: state.attachment, receipt: receipt};
        update { receipt: receipt, pending: null, clock: at };
    }

    /// A reconnect can recover a lost return without rerunning the check.
    query recover(lease: Lease, attachment: Int, sequence: Int) -> agents::CheckReceipt {
        require lease == state.lease else foreign;
        require attachment == state.attachment else stale;
        require active && state.connected && !state.stopping else closed;
        require state.receipt != null && sequence == state.checkSequence else missing;
        state.receipt
    }

    query inspect(run: agents::RunId) -> Status {
        require lease != null && run == lease.run else foreign;
        Status {run: run, cursor: state.cursor, used: used, pending: state.pending, receipt: state.receipt,
            stopping: state.stopping, outcome: state.outcome}
    }
}
