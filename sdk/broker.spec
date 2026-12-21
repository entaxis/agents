systems 2

package native;

use agents;

fn resourceCheck(binding: Binding) -> Grant? {
    match binding.purpose { Purpose.read(grant) => grant, _ => null }
}

/// A distinct private client from the model provider. A tool cannot choose
/// the endpoint, set headers, request another purpose or return provider data.
system ReadBroker {
    params { policy: Requirements = disabled(); }
    port input: offers ReadTools;
    port client: requires ReadResults;
    port issues: requires IssueLookup;
    port orders: requires OrderLookup;

    state {
        binding: Binding? = null;
        pending: ToolIntent? = null;
        latest: AttemptId? = null;
        calls: List<FunctionId> = [];
        clock: Instant = 0;
        stopped: Bool = false;
    }

    invariant len(set(state.calls)) == len(state.calls);
    invariant state.pending == null || state.latest == state.pending.id && contains(state.calls, state.pending.call.id);
    invariant state.pending == null || state.pending.grant.resource == state.pending.call.read;

    event IssueLookup { issue: agents::IssueNumber; }
    event OrderLookup { order: agents::OrderNumber; }
    event Observed { receipt: ToolReceipt; at: Instant; }
    event Missing { id: AttemptId; call: FunctionId; }

    operation prepare(binding: Binding, at: Instant) {
        require !state.stopped && state.pending == null else closed;
        require current(binding, at) && at >= state.clock && configured(params.policy, at) else unavailable;
        let grant = resourceCheck(binding);
        require grant != null && validGrant(grant, params.policy, at) && later(binding.id, state.latest) else denied;
        require supersedes(binding, state.binding) else denied;
        update { binding: binding, clock: at };
    }

    operation invoke(id: AttemptId, call: FunctionCall, grant: Grant, at: Instant) {
        require !state.stopped && state.pending == null else closed;
        require state.binding != null && current(state.binding, at) && at >= state.clock else unavailable;
        require state.binding.id == id && later(id, state.latest) && grant == resourceCheck(state.binding)
            && !contains(state.calls, call.id) && matches_regex(call.id, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,127}$") else mismatch;
        require grant.resource == call.read && validGrant(grant, params.policy, at) else denied;
        let issue = match call.read { Read.issue(n) => n, _ => null };
        let order = match call.read { Read.order(n) => n, _ => null };
        emit IssueLookup {issue: issue} when issue != null;
        emit OrderLookup {order: order} when order != null;
        update {
            pending: ToolIntent {id: id, call: call, grant: grant, stage: ToolStage.sent},
            latest: id, clock: at, calls: append(state.calls, call.id),
        };
    }

    operation missing(id: AttemptId, call: FunctionId) {
        let task = state.pending;
        require !state.stopped && task != null && task.stage == ToolStage.sent else closed;
        require task.id == id && task.call.id == call else mismatch;
        emit Missing {id: id, call: call};
        update { pending: ToolIntent {id: task.id, call: task.call, grant: task.grant, stage: ToolStage.uncertain} };
    }

    operation complete(binding: Binding, at: Instant, receipt: ToolReceipt) {
        let task = state.pending;
        require !state.stopped && task != null else closed;
        require at >= state.clock && current(binding, at) && binding == state.binding && validGrant(task.grant, params.policy, at) else revoked;
        require receipt.id == task.id && receipt.call == task.call.id && receipt.grant == task.grant else mismatch;
        require receipt.projection == Projection.accepted && matchesResult(task.grant, receipt.value) else unsafe;
        emit Observed {receipt: receipt, at: at};
        update { binding: null, pending: null, clock: at };
    }

    operation revoke() {
        update { stopped: true };
    }

    operation stop(run: agents::RunId) {
        update { stopped: state.stopped || ownsStop(run, state.binding, state.latest) };
    }
}
