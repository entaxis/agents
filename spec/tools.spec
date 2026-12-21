systems 2

package agents;

/// The closed set of operations in this SDK build. A deployment can bind or omit each one.
enum Tool { lookup, proposePatch, retryMatrix, issueStatus }

type OrderNumber = Int;
type IssueNumber = Int;

enum OrderStatus { pending, shipped }
enum IssueStatus { open, closed }

struct Patch {
    file: String;
    before: String;
    after: String;
}

struct PatchRef {
    id: String;
}

/// A lookup takes an order number. An issue query takes an issue number.
enum Call { lookup(OrderNumber), proposePatch(Patch), retryMatrix(CheckInvocation), issueStatus(IssueNumber) }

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

    operation requestChecks(run: RunId, turn: Turn, patch: PatchRef, rule: RetryRule) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.retryMatrix) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require trim(patch.id) != "", trim(patch.id) == patch.id else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.retryMatrix(retryInvocation(run, turn, patch, rule)) };
    }

    operation reportChecks(receipt: CheckReceipt) {
        require type_problems(receipt, CheckReceipt) == [] else invalid-reply;
        require receipt.invocation.run == state.run else wrong-run;
        require contains(state.checks, receipt) || state.phase == Phase.waitingTool else not-waiting-tool;
        require contains(state.checks, receipt) || receipt.invocation.turn == currentTurn else wrong-turn;
        require contains(state.checks, receipt) || state.pending == Call.retryMatrix(receipt.invocation) else wrong-invocation;
        require validReceipt(receipt) else invalid-evidence;
        update {
            phase: if contains(state.checks, receipt) { state.phase } else { Phase.waitingModel },
            history: if contains(state.checks, receipt) { state.history } else {
                append(state.history, Exchange {call: state.pending, reply: ToolReply.retryMatrix(grade(receipt.results))})
            },
            pending: if contains(state.checks, receipt) { state.pending } else { null },
            checks: if contains(state.checks, receipt) { state.checks } else { append(state.checks, receipt) },
        };
    }

    query receipt(turn: Turn) -> CheckReceipt {
        let saved = filter(state.checks, |item| item.invocation.turn == turn);
        require len(saved) == 1 else no-receipt;
        saved[0]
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
    scenario retry-proof {
        given { params: {tools: [Tool.retryMatrix], maxTurns: 3} }
        step start("r", "Retry a 503 once. Never retry a 404.");
        step requestChecks("r", 1, PatchRef {id: " "}, RetryRule.httpError) refused(invalid-call);
        step requestChecks("r", 1, PatchRef {id: "base"}, RetryRule.httpError);
        step reportChecks(CheckReceipt {
            invocation: retryInvocation("r", 1, PatchRef {id: "base"}, RetryRule.httpError),
            results: retryResults(RetryRule.first503),
        }) refused(invalid-evidence);
        step receipt(1) refused(no-receipt);
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "base"}, RetryRule.httpError)));
        step receipt(1) expect {
            result.results.first503 == RetryDecision.retry;
            result.results.second503 == RetryDecision.stop;
            result.results.first404 == RetryDecision.retry;
            grade(result.results) == CheckResult.fail;
        };
        step requestChecks("r", 2, PatchRef {id: "p"}, RetryRule.first503);
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "base"}, RetryRule.httpError)));
        step expect { len(state.history) == 1; state.phase == Phase.waitingTool; };
        step reportChecks(runChecks(retryInvocation("other", 2, PatchRef {id: "p"}, RetryRule.first503))) refused(wrong-run);
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503))) refused(wrong-turn);
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "old"}, RetryRule.first503))) refused(wrong-invocation);
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "p"}, RetryRule.every503))) refused(wrong-invocation);
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "p"}, RetryRule.first503)));
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "p"}, RetryRule.first503)));
        step receipt(2) expect {
            result.results == RetryResults {first503: RetryDecision.retry, second503: RetryDecision.stop, first404: RetryDecision.stop};
            grade(result.results) == CheckResult.pass;
        };
        step finish("r", 3, "Checked.");
        expect {
            len(state.checks) == 2;
            len(state.history) == 2;
            state.history[0].reply == ToolReply.retryMatrix(CheckResult.fail);
            state.history[1].reply == ToolReply.retryMatrix(CheckResult.pass);
            grade(retryResults(RetryRule.every503)) == CheckResult.fail;
            grade(retryResults(RetryRule.never)) == CheckResult.fail;
        }
    }

    scenario late-proof {
        given { params: {tools: [Tool.retryMatrix]} }
        step start("r", "Check p");
        step requestChecks("r", 1, PatchRef {id: "p"}, RetryRule.first503);
        step cancel("r");
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503))) refused(not-waiting-tool);
        expect { len(state.checks) == 0; state.phase == Phase.cancelled; }
    }
}
