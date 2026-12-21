systems 2

package mcp;

use agents;

/// One capability per binding. Public frames carry no identity or grant.
enum Version { initialize, discover, unsupported }
enum Transport { stdio, streamable }
enum Origin { local, peer }
enum Signature { issueStatus, retryMatrix, changed }
enum Stage { fresh, opening, handshake, ready, listing, listed, pending, closed }
enum End { returned, toolError, interrupted, disconnected, invalid }

type RequestId = Int;

struct Principal {
    name: String;
    revision: Int;
    channel: Transport;
}

/// Trusted transport metadata. Allocate a new epoch for every binding within a run.
/// Neither field is part of an MCP request or response body.
struct Binding {
    run: agents::RunId;
    epoch: Int;
}

struct Grant {
    binding: Binding;
    peer: Principal;
    version: Version;
    origin: Origin;
    call: agents::Call;
}

struct MatrixInput {
    patch: agents::PatchRef;
    digest: agents::PatchDigest;
}

enum Arguments { issue(agents::IssueNumber), matrix(MatrixInput) }

struct IssueValue {
    issue: agents::IssueNumber;
    status: agents::IssueStatus;
}

struct MatrixValue {
    target: MatrixInput;
    results: agents::RetryResults;
}

enum Request { initialize, initialized, discover, list, call(Arguments), cancel(RequestId) }
enum Reply { ready, tools(Signature), issue(IssueValue), matrix(MatrixValue), toolError }

struct Message {
    id: RequestId?;
    version: Version;
    request: Request;
}

struct Response {
    id: RequestId;
    version: Version;
    reply: Reply;
}

struct Receipt {
    id: RequestId;
    outcome: End;
    answer: agents::ToolReply?;
    evidence: agents::CheckReceipt?;
}

fn denied(id: RequestId, reason: End) -> Receipt {
    Receipt {id: id, outcome: reason, answer: null, evidence: null}
}

fn signature(call: agents::Call) -> Signature {
    match call {
        agents::Call.issueStatus(issue) => Signature.issueStatus,
        agents::Call.retryMatrix(check) => Signature.retryMatrix,
        _ => Signature.changed,
    }
}

fn permitted(g: Grant) -> Bool {
    let scoped = match g.call {
        agents::Call.issueStatus(issue) => issue > 0,
        agents::Call.retryMatrix(check) => check.turn > 0 && check.run == g.binding.run
            && matches_regex(check.target.patch.id, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
            && check == agents::retryInvocation(check.run, check.turn, check.target.patch, check.target.rule),
        _ => false,
    };
    scoped && g.binding.epoch > 0 && matches_regex(g.binding.run, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
        && g.peer.revision > 0 && g.version != Version.unsupported && matches_regex(g.peer.name, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

fn target(check: agents::CheckInvocation) -> MatrixInput {
    MatrixInput {patch: check.target.patch, digest: check.target.content}
}

fn arguments(call: agents::Call) -> Arguments? {
    match call {
        agents::Call.issueStatus(issue) => Arguments.issue(issue),
        agents::Call.retryMatrix(check) => Arguments.matrix(target(check)),
        _ => null,
    }
}

fn issueResult(call: agents::Call, value: IssueValue) -> agents::ToolReply? {
    if call == agents::Call.issueStatus(value.issue) { agents::ToolReply.issueStatus(value.status) } else { null }
}

fn proof(call: agents::Call, value: MatrixValue) -> agents::CheckReceipt? {
    match call {
        agents::Call.retryMatrix(check) => if target(check) == value.target && value.results == agents::retryResults(check.target.rule) {
            agents::CheckReceipt {invocation: check, results: value.results}
        } else { null },
        _ => null,
    }
}

fn receive(call: agents::Call, response: Response) -> Receipt {
    let evidence = match response.reply { Reply.matrix(value) => proof(call, value), _ => null };
    let answer = match response.reply {
        Reply.issue(value) => issueResult(call, value),
        Reply.matrix(value) => if evidence != null { agents::ToolReply.retryMatrix(agents::grade(value.results)) } else { null },
        _ => null,
    };
    let outcome = if answer != null { End.returned } else { if response.reply == Reply.toolError { End.toolError } else { End.invalid } };
    Receipt {id: response.id, outcome: outcome, answer: answer, evidence: evidence}
}

/// The requester and responder share the same two typed signatures.
/// The binding supplies the authenticated counterparty, independently of message contents.
#[operations([receive])]
#[signatures({
    receive: {input: {binding: Binding, source: Principal, message: Message}, refuses: [denied, wrong-version, unexpected, stale, scope]},
})]
contract Requests {
    guarantee state.stage != Stage.pending || state.grant != null && state.last > 0;
    guarantee state.grant == null || state.grant.origin == Origin.local;
}

#[operations([accept])]
#[signatures({
    accept: {input: {binding: Binding, source: Principal, response: Response}, refuses: [denied, unexpected, stale]},
})]
contract Responses {
    guarantee state.receipt == null || (state.receipt.answer != null) == (state.receipt.outcome == End.returned);
    guarantee state.grant == null || state.grant.origin == Origin.peer;
}

system Client {
    port remote: requires Requests;
    port incoming: offers Responses;
    event Sent { binding: Binding; message: Message; }

    state {
        grant: Grant? = null;
        stage: Stage = Stage.fresh;
        last: RequestId = 0;
        receipt: Receipt? = null;
    }

    let route: Grant? = state.grant;
    let stage: Stage = state.stage;
    let id: RequestId = state.last;
    let nextId: RequestId = id + 1;
    let receipt: Receipt? = state.receipt;
    let waiting: Bool = stage == Stage.opening || stage == Stage.listing || stage == Stage.pending;

    invariant route == null || permitted(route);
    invariant receipt == null || receipt.id <= id && (receipt.evidence == null || agents::validReceipt(receipt.evidence));
    invariant stage != Stage.pending || receipt == null;

    operation connect(grant: Grant) {
        require stage == Stage.fresh && permitted(grant) && grant.origin == Origin.peer else denied;
        let hello = if grant.version == Version.initialize { Request.initialize } else { Request.discover };
        emit Sent {binding: grant.binding, message: Message {id: 1, version: grant.version, request: hello}};
        update { grant: grant, last: 1, stage: Stage.opening };
    }

    operation list() {
        require route != null && (stage == Stage.ready || stage == Stage.listed) else unexpected;
        emit Sent {binding: route.binding, message: Message {id: nextId, version: route.version, request: Request.list}};
        update { last: nextId, stage: Stage.listing };
    }

    operation call(peer: Principal, paramsIn: Arguments) {
        require route != null && stage == Stage.listed && peer == route.peer else denied;
        require arguments(route.call) == paramsIn else scope;
        emit Sent {binding: route.binding, message: Message {id: nextId, version: route.version, request: Request.call(paramsIn)}};
        update { last: nextId, stage: Stage.pending, receipt: null };
    }

    /// A mismatch closes the binding. No negotiation retry or resubmission follows a failed call.
    operation accept(binding: Binding, source: Principal, response: Response) {
        require waiting && route != null else unexpected;
        require source == route.peer else denied;
        require binding == route.binding && response.id == id else stale;
        let matched = response.version == route.version;
        let opened = matched && stage == Stage.opening && response.reply == Reply.ready;
        let listed = matched && stage == Stage.listing && response.reply == Reply.tools(signature(route.call));
        let result = if matched && stage == Stage.pending { receive(route.call, response) } else { denied(id, End.invalid) };
        let finished = stage == Stage.pending && (result.outcome == End.returned || result.outcome == End.toolError);
        emit Sent {binding: route.binding, message: Message {id: null, version: route.version, request: Request.initialized}} when opened && route.version == Version.initialize;
        update {
            stage: if opened { Stage.ready } else { if listed || finished { Stage.listed } else { Stage.closed } },
            receipt: if stage == Stage.pending { result } else { receipt },
        };
    }

    operation cancel(token: RequestId) {
        require route != null && stage == Stage.pending && token == id else stale;
        emit Sent {binding: route.binding, message: Message {id: null, version: route.version, request: Request.cancel(token)}};
        update { stage: Stage.listed, receipt: denied(id, End.interrupted) };
    }

    operation close(binding: Binding) {
        require route != null && binding == route.binding else stale;
        update { stage: Stage.closed, receipt: if stage == Stage.pending { denied(id, End.disconnected) } else { receipt } };
    }

    query result() -> Receipt {
        require receipt != null else unfinished;
        receipt
    }
}

system Server {
    port incoming: offers Requests;
    port remote: requires Responses;
    event Answered { binding: Binding; response: Response; }
    event Requested { binding: Binding; token: RequestId; paramsIn: Arguments; }
    event Cancelled { binding: Binding; token: RequestId; }

    state {
        grant: Grant? = null;
        stage: Stage = Stage.fresh;
        last: RequestId = 0;
        calls: Int = 0;
    }

    let route: Grant? = state.grant;
    let stage: Stage = state.stage;
    let id: RequestId = state.last;
    let active: Bool = stage == Stage.pending;

    invariant route == null || permitted(route);
    invariant state.calls >= 0 && state.calls <= id;

    operation publish(grant: Grant) {
        require route == null && stage == Stage.fresh && grant.origin == Origin.local && permitted(grant) else denied;
        update { grant: grant };
    }

    operation receive(binding: Binding, source: Principal, message: Message) {
        require route != null && stage != Stage.closed && source == route.peer else denied;
        require binding == route.binding else stale;
        require message.version == route.version else wrong-version;
        let req = message.request;
        let hello = stage == Stage.fresh && (req == Request.initialize && route.version == Version.initialize
            || req == Request.discover && route.version == Version.discover);
        let ready = stage == Stage.handshake && req == Request.initialized;
        let catalog = (stage == Stage.ready || stage == Stage.listed) && req == Request.list;
        let paramsIn = match req { Request.call(value) => value, _ => null };
        let invoke = (stage == Stage.ready || stage == Stage.listed) && paramsIn != null;
        let cancel = active && req == Request.cancel(id);
        require hello || ready || catalog || invoke || cancel else unexpected;
        require if ready || cancel { message.id == null } else { message.id != null && message.id > id } else stale;
        require !invoke || paramsIn == arguments(route.call) else scope;
        let next = if hello && route.version == Version.initialize { Stage.handshake } else {
            if hello || ready { Stage.ready } else { if invoke { Stage.pending } else { Stage.listed } }
        };
        emit Answered {binding: route.binding, response: Response {id: message.id, version: route.version, reply: Reply.ready}} when hello;
        emit Answered {binding: route.binding, response: Response {id: message.id, version: route.version, reply: Reply.tools(signature(route.call))}} when catalog;
        emit Requested {binding: route.binding, token: message.id, paramsIn: paramsIn} when invoke;
        emit Cancelled {binding: route.binding, token: id} when cancel;
        update { stage: next, last: if message.id == null { id } else { message.id }, calls: state.calls + if invoke { 1 } else { 0 } };
    }

    /// A tool result is accepted only from the trusted owner of this exact call.
    operation complete(binding: Binding, token: RequestId, reply: Reply) {
        require route != null && binding == route.binding && active && token == id else stale;
        let completion = Response {id: id, version: route.version, reply: reply};
        require receive(route.call, completion).outcome != End.invalid else mismatch;
        emit Answered {binding: route.binding, response: completion};
        update { stage: Stage.listed };
    }

    operation revoke() {
        emit Cancelled {binding: route.binding, token: id} when active;
        update { stage: Stage.closed };
    }
}
