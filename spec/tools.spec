systems 2

package agents;

/// The closed set of operations in this SDK build. A deployment can bind or omit each one.
enum Tool { lookup, proposePatch, retryMatrix, issueStatus }

type OrderNumber = Int;
type IssueNumber = Int;

enum OrderStatus { pending, shipped }
enum IssueStatus { open, closed }
enum CheckResult { pass, fail }

struct Patch {
    file: String;
    before: String;
    after: String;
}

struct PatchRef {
    id: String;
}

/// A lookup takes an order number. An issue query takes an issue number.
enum Call { lookup(OrderNumber), proposePatch(Patch), retryMatrix(PatchRef), issueStatus(IssueNumber) }

enum ToolReply { lookup(OrderStatus), proposePatch(PatchRef), retryMatrix(CheckResult), issueStatus(IssueStatus) }

fn requested(call: Call) -> Tool {
    match call {
        Call.lookup(order) => Tool.lookup,
        Call.proposePatch(change) => Tool.proposePatch,
        Call.retryMatrix(patch) => Tool.retryMatrix,
        Call.issueStatus(issue) => Tool.issueStatus,
    }
}

fn answered(reply: ToolReply) -> Tool {
    match reply {
        ToolReply.lookup(status) => Tool.lookup,
        ToolReply.proposePatch(patch) => Tool.proposePatch,
        ToolReply.retryMatrix(result) => Tool.retryMatrix,
        ToolReply.issueStatus(status) => Tool.issueStatus,
    }
}

/// Each operation accepts its own input and reply type. The session owns ordering and grants.
extend system AgentSession {
    operation requestLookup(run: RunId, turn: Turn, order: OrderNumber) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.lookup) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require order > 0 else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.lookup(order) };
    }

    operation reportLookup(run: RunId, turn: Turn, status: OrderStatus) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.lookup else wrong-tool;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.lookup(status)}),
            pending: null,
        };
    }

    operation requestPatch(run: RunId, turn: Turn, change: Patch) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.proposePatch) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require trim(change.file) != "", change.before != change.after else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.proposePatch(change) };
    }

    operation reportPatch(run: RunId, turn: Turn, patch: PatchRef) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.proposePatch else wrong-tool;
        require trim(patch.id) != "", trim(patch.id) == patch.id else invalid-reply;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.proposePatch(patch)}),
            pending: null,
        };
    }

    operation requestChecks(run: RunId, turn: Turn, patch: PatchRef) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.retryMatrix) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require trim(patch.id) != "", trim(patch.id) == patch.id else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.retryMatrix(patch) };
    }

    operation reportChecks(run: RunId, turn: Turn, result: CheckResult) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.retryMatrix else wrong-tool;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.retryMatrix(result)}),
            pending: null,
        };
    }

    operation requestIssue(run: RunId, turn: Turn, issue: IssueNumber) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.issueStatus) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require issue > 0 else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.issueStatus(issue) };
    }

    operation reportIssue(run: RunId, turn: Turn, status: IssueStatus) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.issueStatus else wrong-tool;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.issueStatus(status)}),
            pending: null,
        };
    }
}
