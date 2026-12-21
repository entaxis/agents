systems 2

package mcp;

use agents;
use native;

/// A host observation, never supplied by a model or exported to the server.
/// Allocate a fresh transport epoch for the generation of this read binding.
struct IssueAccess {
    server: Principal;
    binding: native::Binding;
}

fn streamFor(access: IssueAccess) -> Binding {
    Binding {run: access.binding.id.run, epoch: access.binding.generation}
}

fn project(receipt: Receipt) -> agents::IssueStatus? {
    match receipt.answer { agents::ToolReply.issueStatus(status) => status, _ => null }
}

#[operations([attach, list, send, collect, cancel, withdraw])]
#[signatures({
    attach: {input: {access: IssueAccess, at: native::Instant}, refuses: [closed, denied, stale, revoked, unavailable, wrong-version, unexpected]},
    list: {input: {access: IssueAccess, at: native::Instant}, refuses: [closed, denied, stale, revoked, wrong-version, unexpected]},
    send: {input: {access: IssueAccess, at: native::Instant}, refuses: [closed, stale, unavailable, not-prepared, wrong-call, revoked, mismatch, denied, scope, wrong-version, unexpected]},
    collect: {input: {access: IssueAccess, at: native::Instant}, refuses: [closed, stale, pending, invalid, revoked, mismatch, unsafe, not-sent, wrong-call, unsafe-reply, wrong-result, not-waiting-tool, wrong-run, wrong-turn, wrong-tool]},
    cancel: {input: {access: IssueAccess, at: native::Instant}, refuses: [closed, stale, revoked, denied, wrong-version, unexpected, inactive, wrong-run]},
    withdraw: {input: {}, refuses: [closed, stale, inactive, wrong-run]},
})]
contract IssueImport {
    guarantee state.token == null || state.access != null;
    guarantee !state.returned || state.token != null;
}

/// One private MCP request for one read of a two-turn native agent.
/// The only outbound tool frames are Client.Sent. Broker projections stay internal.
system IssueLoop {
    params {
        needs: native::Requirements = native::disabled();
        instructions: agents::Instructions = "";
        grants: List<native::Grant> = [];
        server: Principal? = null;
        version: Version = Version.unsupported;
    }
    port owner: offers IssueImport;
    part bot: native::NativeLoop {
        needs: params.needs, instructions: params.instructions, maxTurns: 2, grants: params.grants,
    };
    part caller: Client {};

    state {
        access: IssueAccess? = null;
        token: RequestId? = null;
        returned: Bool = false;
        withdrawn: Bool = false;
        clock: native::Instant = 0;
    }

    let intent: native::ToolIntent? = parts.bot.let.readIntent;
    let stage: Stage = parts.caller.stage;
    let route: Grant? = parts.caller.grant;
    let active: Bool = parts.bot.let.active && !state.withdrawn;
    let issued: Bool = state.token != null;

    invariant state.access == null || route != null && route.binding == streamFor(state.access) && route.peer == params.server;
    invariant !issued || state.token <= parts.caller.last;
    invariant !state.withdrawn || !parts.bot.let.active;
    invariant !state.returned || parts.bot.let.toolReplies == 1;

    event Attached { binding: native::Binding; at: native::Instant; }
    event Connected { grant: Grant; }
    event Catalog {}
    event Dispatch { id: native::AttemptId; call: native::FunctionId; current: native::Grant; at: native::Instant; }
    event Invoked { peer: Principal; paramsIn: Arguments; }
    event Returned { binding: native::Binding; at: native::Instant; receipt: native::ToolReceipt; }
    event Cancel { token: RequestId; }
    event Detached { binding: Binding; }
    event Halt { run: agents::RunId; }

    deliver {
        Attached: [bot.broker.prepare];
        Connected: [caller.connect];
        Catalog: [caller.list];
        Dispatch: [bot.session.sendRead];
        Invoked: [caller.call];
        Returned: [bot.broker.complete];
        Cancel: [caller.cancel];
        Detached: [caller.close];
        Halt: [bot.cancelRun];
    }

    operation attach(access: IssueAccess, at: native::Instant) {
        require active && state.access == null && intent != null && intent.stage == native::ToolStage.prepared else closed;
        let issue = match intent.call.read { native::Read.issue(n) => n, _ => null };
        let binding = access.binding;
        require issue != null && params.server == access.server && params.version != Version.unsupported
            && len(params.grants) == 1 && params.grants[0] == intent.grant else denied;
        require binding.id == intent.id && binding.purpose == native::Purpose.read(intent.grant)
            && native::current(binding, at) && at >= parts.bot.let.observedAt else stale;
        require native::validGrant(intent.grant, params.needs, at) else revoked;
        emit Attached {binding: binding, at: at};
        emit Connected {grant: Grant {
            binding: streamFor(access), peer: access.server, origin: Origin.peer,
            version: params.version, call: agents::Call.issueStatus(issue),
        }};
        update { access: access, clock: at };
    }

    operation list(access: IssueAccess, at: native::Instant) {
        require active && stage == Stage.ready && !issued && intent != null else closed;
        require state.access == access && native::current(access.binding, at) && intent.id == access.binding.id
            && at >= state.clock && at >= parts.bot.let.observedAt else stale;
        require native::validGrant(intent.grant, params.needs, at) else revoked;
        emit Catalog;
        update { clock: at };
    }

    /// The caller has negotiated the pinned version and checked the issued signature.
    operation send(access: IssueAccess, at: native::Instant) {
        require active && !issued && state.access != null && intent != null else closed;
        require state.access == access && native::current(access.binding, at) && intent.id == access.binding.id
            && at >= state.clock && at >= parts.bot.let.observedAt else stale;
        require native::validGrant(intent.grant, params.needs, at) else revoked;
        require stage == Stage.listed && route != null && arguments(route.call) != null else unavailable;
        emit Dispatch {id: intent.id, call: intent.call.id, current: intent.grant, at: at};
        emit Invoked {peer: access.server, paramsIn: arguments(route.call)};
        update { token: parts.caller.let.nextId, clock: at };
    }

    /// The trusted host supplies fresh authority and time. Only the authenticated
    /// result already accepted by this client can become an observation.
    operation collect(access: IssueAccess, at: native::Instant) {
        require active && issued && !state.returned && intent != null else closed;
        require state.access == access && native::current(access.binding, at) && intent.id == access.binding.id
            && at >= state.clock && at >= parts.bot.let.observedAt else stale;
        require native::validGrant(intent.grant, params.needs, at) else revoked;
        let receipt: Receipt? = parts.caller.receipt;
        require receipt != null else pending;
        let status = project(receipt);
        require stage == Stage.listed && receipt.id == state.token && receipt.outcome == End.returned && status != null else invalid;
        emit Returned {binding: access.binding, at: at, receipt: native::ToolReceipt {
            id: intent.id, call: intent.call.id, grant: intent.grant, projection: native::Projection.accepted,
            value: native::Result.issue(status),
        }};
        update { returned: true, clock: at };
    }

    /// With a usable route, notify the owner of the exact outstanding request first.
    operation cancel(access: IssueAccess, at: native::Instant) {
        require active && issued && stage == Stage.pending && route != null && intent != null else closed;
        require state.access == access && native::current(access.binding, at) && intent.id == access.binding.id
            && at >= state.clock && at >= parts.bot.let.observedAt else stale;
        require native::validGrant(intent.grant, params.needs, at) else revoked;
        emit Cancel {token: state.token};
        emit Detached {binding: route.binding};
        emit Halt {run: parts.bot.let.identity};
        update { withdrawn: true, clock: at };
    }

    /// Local withdrawal must succeed even when a server will no longer accept a message.
    operation withdraw() {
        require !state.withdrawn && parts.bot.let.identity != null else closed;
        emit Detached {binding: route.binding} when route != null;
        emit Halt {run: parts.bot.let.identity} when active;
        update { withdrawn: true };
    }
}
