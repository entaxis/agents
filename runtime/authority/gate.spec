systems 2

package native;

use agents;

/// Only the private owner loads these references. The connector keeps credential bytes.
/// A mounted reference is a protected file in the connector, never a worker path.
enum Store { osKeychain, mountedFile }
enum Connection { configured, connected, stale, disabled, revoked }

struct Source {
    store: Store;
    generation: Int;
    expires: Instant;
}

/// A fresh response from the trusted owner of one named attempt and purpose.
struct Attestation {
    id: AttemptId;
    purpose: Purpose;
    source: Source;
    status: Connection;
    at: Instant;
}

fn forAttempt(fact: Attestation) -> Binding {
    Binding {
        id: fact.id, generation: fact.source.generation, expires: fact.source.expires,
        usable: fact.status == Connection.connected, purpose: fact.purpose,
    }
}

fn liveSource(source: Source, at: Instant) -> Bool {
    source.generation > 0 && at >= 0 && at < source.expires
}

fn matchesSource(fact: Attestation, target: Purpose, source: Source, path: Secret, expected: Secret) -> Bool {
    fact.purpose == target && fact.source == source && current(forAttempt(fact), fact.at)
        && same_secret(path, expected)
}

/// Also reject an exact reference echoed in the free-text fields of a projected reply.
/// This is a private check. The connector must filter credentials before projection.
fn cleanText(text: String, modelPath: Secret, toolPath: Secret) -> Bool {
    !secret_within(text, modelPath) && !secret_within(text, toolPath)
}

fn cleanReply(reply: Completion, modelPath: Secret, toolPath: Secret) -> Bool {
    (reply.answer == null || cleanText(reply.answer, modelPath, toolPath))
        && all(reply.calls, |c| cleanText(c.id, modelPath, toolPath))
}

#[operations([bind])]
#[signatures({
    bind: {input: {model: Source, modelPath: Secret, tool: Source, toolPath: Secret, at: Instant},
        refuses: [closed, unavailable, invalid, unsafe]},
})]
contract PrivateBinding {
    guarantee state.model == null || state.model.generation > 0;
    guarantee state.tool == null || state.tool.generation > 0;
}

#[operations([release])]
#[signatures({release: {input: {}, refuses: []}})]
contract Release {
    guarantee !state.closed || state.model == null && state.tool == null;
}

/// The two inputs are scalar secrets. Lifetime notifications carry no private material.
system References {
    params {
        needs: Requirements = disabled();
        instructions: agents::Instructions = "";
        destination: Endpoint? = null;
        read: Grant? = null;
    }
    port registration: offers PrivateBinding;
    port terminal: offers Release;

    state {
        model: Source? = null;
        tool: Source? = null;
        modelPath: Secret? = null;
        toolPath: Secret? = null;
        clock: Instant = 0;
        closed: Bool = false;
    }

    let ready: Bool = !state.closed && state.model != null && state.tool != null;

    invariant !state.closed || state.model == null && state.tool == null;

    operation bind(model: Source, modelPath: Secret, tool: Source, toolPath: Secret, at: Instant) {
        require !state.closed && !ready else closed;
        require liveSource(model, at) && liveSource(tool, at) && octets_len(modelPath) > 0 && octets_len(toolPath) > 0
            && !same_secret(modelPath, toolPath) else unavailable;
        require params.destination != null && pinnedEndpoint(params.destination)
            && configured(params.needs, at) && eligible(params.needs, params.destination.offer, true, params.needs.budget, at)
            && params.read != null && validGrant(params.read, params.needs, at) else invalid;
        require cleanText(params.destination.model, modelPath, toolPath)
            && cleanText(params.destination.provider, modelPath, toolPath)
            && cleanText(params.instructions, modelPath, toolPath) else unsafe;
        update {
            model: model, tool: tool, modelPath: modelPath, toolPath: toolPath, clock: at,
        };
    }

    operation release() {
        update { closed: true, model: null, tool: null, modelPath: null, toolPath: null };
    }
}

extend system NativeSession {
    port lifetime: requires Release;
}

#[operations([open, reserve, send, completion, result, revoke])]
#[signatures({
    reserve: {input: {forTurn: agents::Turn, at: Instant},
        refuses: [closed, stale, revoked, not-waiting, wrong-turn, outstanding, expired, conflicting-offer, no-route]},
    open: {input: {run: agents::RunId, prompt: agents::Prompt, at: Instant},
        refuses: [closed, stale, revoked, unsafe, already-started, no-policy, invalid-limit, invalid-grant, duplicate-grant,
            invalid-start, invalid-profile, invalid-model, invalid-tools]},
    send: {input: {fact: Attestation, path: Secret},
        refuses: [closed, stale, mismatch, unavailable, denied, not-reserved, wrong-attempt, revoked,
            expired, not-waiting, transcript, unsupported, not-prepared, wrong-call, inactive,
            wrong-run]},
    completion: {input: {fact: Attestation, path: Secret, reply: Completion},
        refuses: [closed, stale, mismatch, revoked, malformed, not-settled, wrong-attempt, expired,
            unsafe-reply, partial, multiple-calls, ambiguous, invalid-answer, tool-denied, invalid-id,
            reused-id, not-waiting-model, wrong-run, wrong-turn, turn-limit, invalid-call, empty-answer, inactive]},
    result: {input: {fact: Attestation, path: Secret, receipt: ToolReceipt},
        refuses: [closed, stale, mismatch, revoked, unsafe, not-sent, wrong-call, unsafe-reply,
            wrong-result, not-waiting-tool, wrong-run, wrong-turn, wrong-tool, inactive]},
    revoke: {input: {},
        refuses: [closed, inactive, wrong-run]},
})]
contract PrivateAccess {
    guarantee state.denials >= 0 && state.denials <= 1;
    guarantee state.denials == 0 || parts.refs.closed;
}

extend system NativeLoop {
    let modelIntent: Reservation? = parts.session.reservation;
}

/// One session with two private registrations. The owner calls only after
/// checking the connector again. No untrusted caller can compare paths.
system GuardedLoop {
    params {
        needs: Requirements = disabled();
        instructions: agents::Instructions = "";
        destination: Endpoint? = null;
        read: Grant? = null;
    }
    port access: offers PrivateAccess;
    part bot: NativeLoop {
        needs: params.needs, instructions: params.instructions, maxTurns: 2,
        grants: if params.read == null { [] } else { [params.read] },
    };

    part refs: References {
        needs: params.needs, instructions: params.instructions, destination: params.destination, read: params.read,
    };

    #[atomic(true)]
    link lifetime: bot.session.lifetime -> refs.terminal {
        deliver bot.session.Stopped => refs.release;
        deliver bot.session.Completed => refs.release;
    };

    state {
        clock: Instant = 0;
        denials: Int = 0;
    }

    let ready: Bool = parts.refs.let.ready;
    let released: Bool = parts.refs.closed && parts.refs.model == null && parts.refs.tool == null;
    let active: Bool = parts.bot.let.active;
    let inference: Reservation? = parts.bot.let.modelIntent;
    let lookup: ToolIntent? = parts.bot.let.readIntent;
    let observed: Instant = if state.clock > parts.bot.let.observedAt { state.clock } else { parts.bot.let.observedAt };
    let clock: Instant = if observed > parts.refs.clock { observed } else { parts.refs.clock };

    invariant !active || ready;
    invariant parts.bot.let.identity == null || active || parts.refs.closed;
    invariant inference == null || params.destination != null && inference.route == params.destination.offer.route;

    event Begin { run: agents::RunId; prompt: agents::Prompt; at: Instant; }
    event Reserve { run: agents::RunId; forTurn: agents::Turn; offers: List<Offer>; at: Instant; }
    event Discard {}
    event Prepared { binding: Binding; at: Instant; }
    event Submit { id: AttemptId; revision: Revision; at: Instant; }
    event Checked { binding: Binding; at: Instant; }
    event Request { id: AttemptId; call: FunctionId; current: Grant; at: Instant; }
    event CompletionReceived { binding: Binding; at: Instant; reply: Completion; }
    event ReadReceived { binding: Binding; at: Instant; receipt: ToolReceipt; }
    event Halt { run: agents::RunId; }
    event Denied {}
    deliver {
        Begin: [bot.launch];
        Reserve: [bot.session.reserve];
        Discard: [refs.release];
        Prepared: [bot.router.prepare];
        Submit: [bot.session.sendModel];
        Checked: [bot.broker.prepare];
        Request: [bot.session.sendRead];
        CompletionReceived: [bot.router.complete];
        ReadReceived: [bot.broker.complete];
        Halt: [bot.cancelRun];
    }

    operation open(run: agents::RunId, prompt: agents::Prompt, at: Instant) {
        require ready && parts.bot.let.identity == null else closed;
        require at >= clock else stale;
        require liveSource(parts.refs.model, at) && liveSource(parts.refs.tool, at)
            && validGrant(params.read, params.needs, at) else revoked;
        require cleanText(prompt, parts.refs.modelPath, parts.refs.toolPath) else unsafe;
        emit Begin {run: run, prompt: prompt, at: at};
        update { clock: at };
    }

    operation reserve(forTurn: agents::Turn, at: Instant) {
        require ready && active else closed;
        require at >= clock else stale;
        require liveSource(parts.refs.model, at) && liveSource(parts.refs.tool, at) else revoked;
        emit Reserve {run: parts.bot.let.identity, forTurn: forTurn, offers: [params.destination.offer], at: at};
        update { clock: at };
    }

    operation send(fact: Attestation, path: Secret) {
        require ready && active else closed;
        require fact.at >= clock else stale;
        let model = inference != null && inference.id == fact.id;
        let tool = lookup != null && lookup.id == fact.id;
        require model || tool else mismatch;
        let ok = if model {
            matchesSource(fact, Purpose.inference(params.destination), parts.refs.model, path, parts.refs.modelPath)
        } else {
            matchesSource(fact, Purpose.read(params.read), parts.refs.tool, path, parts.refs.toolPath)
        };
        emit Prepared {binding: forAttempt(fact), at: fact.at} when ok && model;
        emit Submit {id: fact.id, revision: params.needs.revision, at: fact.at} when ok && model;
        emit Checked {binding: forAttempt(fact), at: fact.at} when ok && tool;
        emit Request {id: fact.id, call: lookup.call.id, current: params.read, at: fact.at} when ok && tool;
        emit Denied when !ok;
        emit Halt {run: parts.bot.let.identity} when !ok;
        update { denials: if ok { 0 } else { 1 }, clock: fact.at };
    }

    operation completion(fact: Attestation, path: Secret, reply: Completion) {
        require ready && active else closed;
        require fact.at >= clock else stale;
        require inference != null && inference.id == fact.id && reply.id == fact.id else mismatch;
        let ok = matchesSource(fact, Purpose.inference(params.destination), parts.refs.model, path, parts.refs.modelPath)
            && cleanReply(reply, parts.refs.modelPath, parts.refs.toolPath);
        emit CompletionReceived {binding: forAttempt(fact), at: fact.at, reply: reply} when ok;
        emit Denied when !ok;
        emit Halt {run: parts.bot.let.identity} when !ok;
        update { denials: if ok { 0 } else { 1 }, clock: fact.at };
    }

    operation result(fact: Attestation, path: Secret, receipt: ToolReceipt) {
        require ready && active else closed;
        require fact.at >= clock else stale;
        require lookup != null && lookup.id == fact.id && receipt.id == fact.id && lookup.call.id == receipt.call else mismatch;
        let ok = matchesSource(fact, Purpose.read(params.read), parts.refs.tool, path, parts.refs.toolPath);
        emit ReadReceived {binding: forAttempt(fact), at: fact.at, receipt: receipt} when ok;
        emit Denied when !ok;
        emit Halt {run: parts.bot.let.identity} when !ok;
        update { denials: if ok { 0 } else { 1 }, clock: fact.at };
    }

    operation revoke() {
        require !parts.refs.closed else closed;
        emit Halt {run: parts.bot.let.identity} when active;
        emit Discard when !active;
        update {};
    }
}
