systems 2

package native;

use agents;

enum ToolChoice { auto, none }
enum Function { issue_status, lookup }
enum DataCollection { deny }

/// A single allowed provider endpoint per attempt. The model service also
/// needs an independent host check of the actual provider and retention policy.
struct Routing {
    order: List<String>;
    only: List<String>;
    allowFallbacks: Bool;
    requireParameters: Bool;
    dataCollection: DataCollection;
    zdr: Bool;
}

struct Exchange {
    call: FunctionCall;
    reply: ToolMessage;
}

/// Public projection for a generated chat client. No run, account, actor,
/// reservation, private binding, tool grant or execution result outside the dialogue.
struct Chat {
    model: String;
    provider: Routing;
    instructions: agents::Instructions;
    prompt: agents::Prompt;
    history: List<Exchange>;
    tools: List<Function>;
    toolChoice: ToolChoice;
    parallelToolCalls: Bool;
    maxTokens: Tokens;
}

fn endpoint(status: Binding) -> Endpoint? {
    match status.purpose { Purpose.inference(target) => target, _ => null }
}

fn pinnedEndpoint(target: Endpoint) -> Bool {
    matches_regex(target.model, "^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,62}/[a-zA-Z0-9][a-zA-Z0-9_.-]{0,126}$")
        && matches_regex(target.provider, "^[a-z0-9][a-z0-9_-]{0,62}/[a-z0-9][a-z0-9_.-]{0,126}$")
}

fn transcript(entry: Exchange) -> agents::Exchange {
    let call = match entry.call.read {
        Read.issue(issue) => agents::Call.issueStatus(issue),
        Read.order(order) => agents::Call.lookup(order),
    };
    let reply = match entry.reply.value {
        Result.issue(status) => agents::ToolReply.issueStatus(status),
        Result.order(status) => agents::ToolReply.lookup(status),
    };
    agents::Exchange {call: call, reply: reply}
}

fn publicTools(tools: agents::ToolGrants) -> List<Function> {
    filter([Function.lookup, Function.issue_status], |f| match f {
        Function.issue_status => contains(tools, agents::Tool.issueStatus),
        Function.lookup => contains(tools, agents::Tool.lookup),
    })
}

fn project(target: Endpoint, request: agents::ModelRequest, history: List<Exchange>, limit: Tokens) -> Chat {
    let tools = publicTools(request.tools);
    Chat {
        model: target.model,
        provider: Routing {
            order: [target.provider], only: [target.provider], allowFallbacks: false, requireParameters: true,
            dataCollection: DataCollection.deny, zdr: true,
        },
        instructions: request.instructions, prompt: request.prompt, history: history,
        tools: tools, toolChoice: if len(tools) == 0 { ToolChoice.none } else { ToolChoice.auto },
        parallelToolCalls: false, maxTokens: limit,
    }
}

/// Host endpoint for a normalized, non-streaming OpenRouter request.
/// Provisioning, authentication, bytes, provider identity and filtering belong to the connector.
system OpenRouter {
    params { policy: Requirements = disabled(); }
    port input: offers Inference;
    port client: requires InferenceResults;
    port chat: requires ChatCompletions;

    state {
        binding: Binding? = null;
        pending: Reservation? = null;
        latest: AttemptId? = null;
        stage: ModelStage = ModelStage.idle;
        clock: Instant = 0;
        history: List<Exchange> = [];
        proposed: FunctionCall? = null;
        sent: Int = 0;
        billed: Int = 0;
        stopped: Bool = false;
    }

    let target: Endpoint? = if state.binding == null { null } else { endpoint(state.binding) };
    let awaiting: Bool = state.stage == ModelStage.sent || state.stage == ModelStage.uncertain;

    invariant (state.pending == null) == (state.stage == ModelStage.idle);
    invariant state.sent == state.billed || awaiting && state.sent == state.billed + 1;
    invariant state.pending == null || state.pending.id == state.latest && target != null;
    invariant all(state.history, |e| e.call.id == e.reply.id);
    invariant len(set(map(state.history, |e| e.call.id))) == len(state.history);

    event ChatRequested { chat: Chat; }
    event Uncertain { id: AttemptId; }
    event Billed { charge: Charge; }
    event Returned { reply: Completion; revision: Revision; at: Instant; }

    /// The private binding owner supplies this observation over the host interface only.
    operation prepare(binding: Binding, at: Instant) {
        require state.pending == null && !state.stopped else closed;
        require current(binding, at) && at >= state.clock && configured(params.policy, at) else unavailable;
        let destination = endpoint(binding);
        require destination != null && pinnedEndpoint(destination) else denied;
        require later(binding.id, state.latest) && eligible(params.policy, destination.offer, false, params.policy.budget, at) else denied;
        require supersedes(binding, state.binding) else denied;
        update { binding: binding, clock: at };
    }

    operation infer(needs: Requirements, at: Instant, reservation: Reservation, request: agents::ModelRequest, messages: List<ToolMessage>) {
        require !state.stopped && state.pending == null else closed;
        require state.binding != null && target != null && at >= state.clock && current(state.binding, at) else unavailable;
        let id = reservation.id;
        require needs == params.policy && state.binding.id == id && later(id, state.latest)
            && request.run == id.run && request.turn == id.turn && request.model == needs.alias else mismatch;
        let offer = target.offer;
        require eligible(needs, offer, len(request.tools) > 0, needs.budget, at) && offer.route == reservation.route
            && offer.expires == reservation.expires && bound(offer.ceiling) == reservation.ceiling
            && len(publicTools(request.tools)) == len(request.tools) else denied;
        let expected = state.proposed;
        require len(messages) == id.turn - 1 && len(request.history) == len(messages)
            && len(messages) == len(state.history) + if expected == null { 0 } else { 1 } else transcript;
        let history = if expected == null { state.history } else {
            append(state.history, Exchange {call: expected, reply: messages[len(state.history)]})
        };
        require map(history, |e| e.reply) == messages && map(history, |e| transcript(e)) == request.history
            && all(history, |e| e.call.id == e.reply.id && agents::requested(transcript(e).call) == agents::answered(transcript(e).reply)) else transcript;
        emit ChatRequested {chat: project(target, request, history, needs.maxOutput)};
        update {
            stage: ModelStage.sent, clock: at, pending: reservation, latest: id,
            sent: state.sent + 1, proposed: null, history: history,
        };
    }

    operation missing(id: AttemptId) {
        require state.stage == ModelStage.sent && state.latest == id && !state.stopped else closed;
        emit Uncertain {id: id};
        update { stage: ModelStage.uncertain };
    }

    /// The original provider can settle a send after access loss. This operation
    /// releases no content. The controller checks the charge and its reservation.
    operation bill(binding: Binding, provider: String, charge: Charge) {
        require awaiting && state.binding != null else closed;
        require binding == state.binding && provider == target.provider
            && charge.id == state.pending.id && charge.route == state.pending.route else mismatch;
        emit Billed {charge: charge};
        update { billed: state.billed + 1, stage: ModelStage.settled };
    }

    operation complete(binding: Binding, at: Instant, reply: Completion) {
        require !state.stopped && state.stage == ModelStage.settled else closed;
        require state.binding == binding && current(binding, at) && at >= state.clock
            && at < state.pending.expires && at < params.policy.expires else revoked;
        require reply.id == state.pending.id && reply.projection == Projection.accepted else mismatch;
        require reply.complete && len(reply.calls) <= 1 && (len(reply.calls) == 1) == (reply.answer == null) else malformed;
        emit Returned {reply: reply, revision: params.policy.revision, at: at};
        update {
            pending: null, binding: null, clock: at, stage: ModelStage.idle,
            proposed: if len(reply.calls) == 1 { reply.calls[0] } else { null }, stopped: reply.answer != null,
        };
    }

    operation revoke() {
        update { stopped: true };
    }

    operation stop(run: agents::RunId) {
        update { stopped: state.stopped || ownsStop(run, state.binding, state.latest) };
    }
}
