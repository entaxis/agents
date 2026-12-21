systems 2

package native;

use agents;

/// Observations supplied by an authenticated host. They convey no credential,
/// lookup key or reusable authority. Each is valid for one named attempt.
struct Endpoint {
    offer: Offer;
    model: String;
    provider: String;
}

enum Purpose { inference(Endpoint), read(Grant) }

struct Binding {
    id: AttemptId;
    generation: Int;
    usable: Bool;
    expires: Instant;
    purpose: Purpose;
}

fn current(binding: Binding, at: Instant) -> Bool {
    binding.usable && binding.generation > 0 && at >= 0 && at < binding.expires
        && binding.id.turn > 0 && binding.id.number > 0
        && matches_regex(binding.id.run, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

fn later(next: AttemptId, prior: AttemptId?) -> Bool {
    prior == null || next.run == prior.run && next.number > prior.number && next.turn > prior.turn
}

/// A host may repeat a preparation or rotate the same authority forward.
/// A different target needs a new attempt after a proven unsent reservation.
fn supersedes(next: Binding, prior: Binding?) -> Bool {
    prior == null || next == prior
        || next.id == prior.id && next.purpose == prior.purpose && next.generation > prior.generation
        || next.id.run == prior.id.run && next.id.turn == prior.id.turn && next.id.number > prior.id.number
}

fn ownsStop(run: agents::RunId, binding: Binding?, latest: AttemptId?) -> Bool {
    if binding != null { binding.id.run == run } else { latest == null || latest.run == run }
}

/// Only these requests may cross the outbound provider boundary.
/// Results are correlated separately on the private host side.
#[operations([request])]
#[signatures({
    request: {input: {chat: Chat}, refuses: [unsupported]},
})]
contract ChatCompletions {}

#[operations([issue_status])]
#[signatures({
    issue_status: {input: {issue: agents::IssueNumber}, refuses: [unavailable]},
})]
contract IssueLookup {}

#[operations([lookup])]
#[signatures({
    lookup: {input: {order: agents::OrderNumber}, refuses: [unavailable]},
})]
contract OrderLookup {}

#[operations([infer, stop])]
#[signatures({
    infer: {input: {needs: Requirements, at: Instant, reservation: Reservation, request: agents::ModelRequest, messages: List<ToolMessage>},
        refuses: [closed, unavailable, mismatch, denied, transcript]},
    stop: {input: {run: agents::RunId}},
})]
contract Inference {
    guarantee state.pending == null || state.binding != null && state.binding.id == state.pending.id;
    guarantee state.sent >= state.billed;
}

#[operations([settle, missingCharge, receive])]
#[signatures({
    settle: {input: {charge: Charge}, refuses: [not-sent, wrong-attempt, invalid-charge, invalid-usage]},
    missingCharge: {input: {id: AttemptId}, refuses: [not-sent]},
    receive: {input: {reply: Completion, revision: Revision, at: Instant},
        refuses: [not-settled, wrong-attempt, revoked, expired, unsafe-reply, partial, multiple-calls, ambiguous, invalid-answer, tool-denied, invalid-id, reused-id]},
})]
contract InferenceResults {
    guarantee state.spent == sum(map(state.charges, |c| c.units));
}

#[operations([invoke, stop])]
#[signatures({
    invoke: {input: {id: AttemptId, call: FunctionCall, grant: Grant, at: Instant},
        refuses: [closed, unavailable, mismatch, denied]},
    stop: {input: {run: agents::RunId}},
})]
contract ReadTools {
    guarantee state.pending == null || state.binding != null && state.binding.id == state.pending.id;
}

#[operations([observe, missingRead])]
#[signatures({
    observe: {input: {receipt: ToolReceipt, at: Instant}, refuses: [not-sent, wrong-call, revoked, unsafe-reply, wrong-result]},
    missingRead: {input: {id: AttemptId, call: FunctionId}, refuses: [not-sent, wrong-call]},
})]
contract ReadResults {
    guarantee len(set(map(state.messages, |m| m.id))) == len(state.messages);
}

extend system NativeSession {
    port inference: requires Inference;
    port tools: requires ReadTools;
    port completions: offers InferenceResults;
    port observations: offers ReadResults;
}

/// One private host per run. Only the two outbound provider projections
/// can leave the host. Caller identity, policy, approvals and receipts stay here.
system NativeLoop {
    params {
        needs: Requirements = disabled();
        instructions: agents::Instructions = "";
        maxTurns: agents::Turn = 1;
        grants: List<Grant> = [];
    }
    part session: NativeSession {
        needs: params.needs, instructions: params.instructions, maxTurns: params.maxTurns, grants: params.grants,
    };
    part router: OpenRouter { policy: params.needs };
    part broker: ReadBroker { policy: params.needs };

    #[atomic(true)]
    link requests: session.inference -> router.input {
        deliver session.ModelSent => router.infer;
        deliver session.Stopped => router.stop;
    };

    #[atomic(true)]
    link results: router.client -> session.completions {
        deliver router.Billed => session.settle;
        deliver router.Uncertain => session.missingCharge;
        deliver router.Returned => session.receive;
    };

    #[atomic(true)]
    link reads: session.tools -> broker.input {
        deliver session.ReadSent => broker.invoke;
        deliver session.Stopped => broker.stop;
    };

    #[atomic(true)]
    link replies: broker.client -> session.observations {
        deliver broker.Observed => session.observe;
        deliver broker.Missing => session.missingRead;
    };

    /// Keep ownership commands and status separate from the provider ports.
    let identity: agents::RunId? = parts.session.run;
    let active: Bool = parts.session.let.active;
    let phase: agents::Phase = parts.session.let.phase;
    let observedAt: Instant = parts.session.clock;
    let readIntent: ToolIntent? = parts.session.pending;
    let toolReplies: Int = len(parts.session.messages);
    let charges: Accounting = parts.session.let.accounting;
    let result: Result? = if phase == agents::Phase.completed && len(parts.session.messages) == 1 {
        parts.session.messages[0].value
    } else { null };

    event Launch { run: agents::RunId; prompt: agents::Prompt; at: Instant; }
    event CancelRun { run: agents::RunId; }
    deliver {
        Launch: [session.start];
        CancelRun: [session.cancel];
    }

    operation launch(run: agents::RunId, prompt: agents::Prompt, at: Instant) {
        emit Launch {run: run, prompt: prompt, at: at};
        update {};
    }

    operation cancelRun(run: agents::RunId) {
        emit CancelRun {run: run};
        update {};
    }

    query usage() -> Accounting { parts.session.let.accounting }
}
