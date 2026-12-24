systems 2

package preview;

use agentic-sdk;

/// The application contract. The binding owns its wire schema and implementation.
#[operations([retry_matrix])]
#[signatures({
    retry_matrix: {kind: query, input: {patch: agentic-sdk::PatchRef}, returns: agentic-sdk::CheckResult, refuses: [unknown-patch, unavailable]},
})]
contract RetryChecks {}

/// Bind an existing tool to a local name. The host resolves the server and checks its schema.
struct McpTool {
    name: String;
    server: String;
    operation: String;
}

enum Verdict { pass, changes }
enum Handoff { pinned, latest }
enum DeskState { cancelled, failed, ready, changes, blocked, waiting }

fn describe(status: DeskState) -> String {
    match status {
        DeskState.cancelled => "Cancelled",
        DeskState.failed => "Session failed",
        DeskState.ready => "Ready for review",
        DeskState.changes => "Revision requested",
        DeskState.blocked => "Blocked",
        DeskState.waiting => "Waiting for evidence",
    }
}

struct ReviewTask {
    id: String;
}

#[operations([assigned, reviewed])]
#[signatures({
    assigned: {input: {task: ReviewTask, target: agentic-sdk::PatchRef}, refuses: [no-patch, wrong-patch, already-assigned, invalid-task]},
    reviewed: {input: {task: ReviewTask, target: agentic-sdk::PatchRef, verdict: Verdict}, refuses: [wrong-task, wrong-patch, already-reviewed]},
})]
contract ReviewEvents {
    guarantee state.verdict == null || state.task != null;
}

fn created(reply: agentic-sdk::ToolReply) -> agentic-sdk::PatchRef? {
    match reply { agentic-sdk::ToolReply.proposePatch(patch) => patch, _ => null }
}

fn targetOf(call: agentic-sdk::Call) -> agentic-sdk::PatchRef? {
    match call { agentic-sdk::Call.retryMatrix(id) => id.target.patch, _ => null }
}

fn checkedResult(reply: agentic-sdk::ToolReply) -> agentic-sdk::CheckResult? {
    match reply { agentic-sdk::ToolReply.retryMatrix(result) => result, _ => null }
}

fn render(call: agentic-sdk::Call) -> String {
    match call {
        agentic-sdk::Call.proposePatch(change) => "  " + change.file + "\n- " + change.before + "\n+ " + change.after,
        _ => "",
    }
}

/// A terminal view over two sessions and one external review. All inputs are recorded examples.
system CodingDesk {
    params {
        check: McpTool = McpTool {
            name: "qa.retry_matrix",
            server: "qa",
            operation: "retry_matrix",
        };
        reviewer: String = "policy.review";
        handoff: Handoff = Handoff.pinned;
    }

    part coder: agentic-sdk::ConversationSession { model: "code", tools: [agentic-sdk::Tool.proposePatch], max_turns: 2 };
    part tester: agentic-sdk::ConversationSession { model: "verify", tools: [agentic-sdk::Tool.retryMatrix], max_turns: 2 };

    state {
        task: ReviewTask? = null;
        verdict: Verdict? = null;
    }

    // Only the recorded tool reply identifies a patch. An assistant's answer is just text.
    let proposed = parts.coder.phase == agentic-sdk::AgentRunPhase.completed && len(parts.coder.history) == 1;
    let patch = if proposed { created(parts.coder.history[0].reply) } else { null };
    let checked = parts.tester.phase == agentic-sdk::AgentRunPhase.completed && len(parts.tester.history) == 1;
    let testedPatch = if checked { targetOf(parts.tester.history[0].call) } else { null };
    let testResult = if checked { checkedResult(parts.tester.history[0].reply) } else { null };
    let exact = checked && proposed && patch != null && parts.coder.history[0].call == agentic-sdk::Call.proposePatch(agentic-sdk::retry_patch(agentic-sdk::RetryRule.first503))
        && parts.tester.history[0].call == agentic-sdk::Call.retryMatrix(agentic-sdk::retry_invocation(parts.tester.run, 1, patch, agentic-sdk::RetryRule.first503));
    let passed = exact && testResult == agentic-sdk::CheckResult.pass;
    let ready = passed && state.verdict == Verdict.pass;

    port reviews: offers ReviewEvents;
    port matrix: offers RetryChecks;
    invariant state.task == null || patch != null;
    invariant !ready || checked && proposed;

    // The local binding can only return recorded test evidence for the requested patch.
    query retry_matrix(patch: agentic-sdk::PatchRef) -> agentic-sdk::CheckResult {
        require testResult != null else unavailable;
        require patch == testedPatch else unknown-patch;
        testResult
    }

    // Facts from an A2A client. Recording a peer's task and verdict grants no write permission.
    operation assigned(task: ReviewTask, target: agentic-sdk::PatchRef) {
        require patch != null else no-patch;
        require target == patch else wrong-patch;
        require state.task == null else already-assigned;
        require trim(task.id) != "" else invalid-task;
        update { task: task };
    }

    operation reviewed(task: ReviewTask, target: agentic-sdk::PatchRef, verdict: Verdict) {
        require state.task != null, task == state.task else wrong-task;
        require target == patch else wrong-patch;
        require state.verdict == null else already-reviewed;
        update { verdict: verdict };
    }

    event CheckRequested { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; patch: agentic-sdk::PatchRef; rule: agentic-sdk::RetryRule; }
    deliver { CheckRequested: [tester.requestChecks]; }

    operation checkPatch(run: agentic-sdk::RunId, name: String, visible: agentic-sdk::PatchRef) {
        require parts.tester.phase == agentic-sdk::AgentRunPhase.waitingModel, len(parts.tester.history) == 0 else not-waiting;
        require run == parts.tester.run else wrong-run;
        require trim(name) != "", name == params.check.name else tool-denied;
        require trim(params.check.server) != "", trim(params.check.operation) != "" else invalid-binding;
        require patch != null else no-patch;
        let target = if params.handoff == Handoff.pinned { patch } else { visible };
        require trim(target.id) != "", trim(target.id) == target.id else invalid-call;
        emit CheckRequested {run: run, turn: 1, patch: target, rule: agentic-sdk::RetryRule.first503};
        update {};
    }

    let stopped = parts.coder.phase == agentic-sdk::AgentRunPhase.cancelled || parts.tester.phase == agentic-sdk::AgentRunPhase.cancelled;
    let failed = parts.coder.phase == agentic-sdk::AgentRunPhase.failed || parts.tester.phase == agentic-sdk::AgentRunPhase.failed;
    let missing = parts.coder.phase == agentic-sdk::AgentRunPhase.completed && patch == null
        || parts.tester.phase == agentic-sdk::AgentRunPhase.completed && !passed;
    let codeLine = if patch != null { "proposed " + patch.id } else { "no patch" };
    let testLine = if passed { "passed for " + patch.id } else if checked {
        "no matching pass"
    } else if parts.tester.pending != null { params.check.name } else { "no result" };
    let peerLine = if state.verdict == Verdict.pass { "passed for " + patch.id } else if state.verdict == Verdict.changes {
        "changes requested"
    } else if state.task != null { "waiting for " + state.task.id } else { "no task" };
    let status = if stopped { DeskState.cancelled } else if failed { DeskState.failed } else if ready {
        DeskState.ready
    } else if state.verdict == Verdict.changes {
        DeskState.changes
    } else if missing { DeskState.blocked } else { DeskState.waiting };
    let actions = if patch == null { "" } else if parts.tester.pending != null {
        "    [d] Diff    [i] Inspect"
    } else { "    [d] Diff" };
    let header = "ENTAXIS  /  code  /  " + default(parts.coder.run, "-") + "\n"
        + default(parts.coder.prompt, "No request") + "\n\n";

    query team() -> String {
        header
            + "  Coder    " + parts.coder.params.model + " / " + codeLine + "\n"
            + "  Tester   " + parts.tester.params.model + " / " + testLine + "\n"
            + "  Peer     " + params.reviewer + " / " + peerLine + "\n\n"
            + describe(status) + actions + "\n"
    }

    query inspect() -> String {
        require parts.tester.pending != null else no-call;
        header + "  Tester   " + params.check.name + "\n"
            + "  MCP      " + params.check.server + " / " + params.check.operation + "\n"
            + "  Patch    " + targetOf(parts.tester.pending).id + "\n\n"
            + "Waiting for result    [t] Team\n"
    }

    query diff() -> String {
        require patch != null else no-patch;
        header + "  Patch " + patch.id + "\n" + render(parts.coder.history[0].call) + "\n\n"
            + describe(status) + "    No files changed    [t] Team\n"
    }

    scenario retry {
        step coder.start(run: "r42", prompt: "Retry a 503 once. Never retry a 404.");
        step team();
        step coder.requestPatch(run: "r42", turn: 1, change: agentic-sdk::Patch {
            file: "retry.go", before: "return n == 0 && status >= 400", after: "return n == 0 && status == 503",
        });
        step coder.reportPatch(run: "r42", turn: 1, patch: agentic-sdk::PatchRef {id: "p7"});
        step coder.finish(run: "r42", turn: 2, text: "Check p7.");
        step assigned(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"});
        step tester.start(run: "r43", prompt: "Check p7.");
        step checkPatch("r43", "qa.retry_matrix", agentic-sdk::PatchRef {id: "p7"});
        step retry_matrix(agentic-sdk::PatchRef {id: "p7"}) refused(unavailable);
        step team();
        step inspect();
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p6"}, Verdict.pass) refused(wrong-patch);
        step tester.reportChecks(receipt: agentic-sdk::run_checks(agentic-sdk::retry_invocation("r43", 1, agentic-sdk::PatchRef {id: "p7"}, agentic-sdk::RetryRule.first503)));
        step tester.finish(run: "r43", turn: 2, text: "Checks complete.");
        step retry_matrix(agentic-sdk::PatchRef {id: "p6"}) refused(unknown-patch);
        step retry_matrix(agentic-sdk::PatchRef {id: "p7"}) expect { result == agentic-sdk::CheckResult.pass; };
        step expect { passed; !ready; };
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.pass);
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.changes) refused(already-reviewed);
        step team();
        step diff();
        expect { ready; patch == agentic-sdk::PatchRef {id: "p7"}; }
    }

    scenario answers-are-not-evidence {
        step assigned(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}) refused(no-patch);
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestLookup(run: "r42", turn: 1, order: 42) refused(tool-denied);
        step coder.finish(run: "r42", turn: 1, text: "Created p7.");
        step tester.start(run: "r43", prompt: "Check p7.");
        step tester.finish(run: "r43", turn: 1, text: "pass");
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.pass) refused(wrong-task);
        step team();
        expect { !ready; !passed; patch == null; }
    }

    scenario stale {
        given { params: {handoff: Handoff.latest, check: {name: "ci.retry", server: "ci", operation: "test_retry"}} }
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestPatch(run: "r42", turn: 1, change: agentic-sdk::Patch {
            file: "retry.go", before: "return n == 0 && status >= 400", after: "return n == 0 && status == 503",
        });
        step coder.reportPatch(run: "r42", turn: 1, patch: agentic-sdk::PatchRef {id: "p7"});
        step coder.finish(run: "r42", turn: 2, text: "Check p7.");
        step assigned(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"});
        step reviewed(ReviewTask {id: "t8"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.pass) refused(wrong-task);
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.pass);
        step tester.start(run: "r43", prompt: "Check p7.");
        step checkPatch("r43", "qa.retry_matrix", agentic-sdk::PatchRef {id: "p7"}) refused(tool-denied);
        step checkPatch("r43", "ci.retry", agentic-sdk::PatchRef {id: "p6"});
        step inspect();
        step tester.reportChecks(receipt: agentic-sdk::run_checks(agentic-sdk::retry_invocation("r43", 1, agentic-sdk::PatchRef {id: "p6"}, agentic-sdk::RetryRule.first503)));
        step tester.finish(run: "r43", turn: 2, text: "Checks complete.");
        step team();
        expect { patch == agentic-sdk::PatchRef {id: "p7"}; !ready; !passed; status == DeskState.blocked; }
    }

    scenario cancelled {
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.cancel(run: "r42");
        step coder.finish(run: "r42", turn: 1, text: "Done.") refused(not-waiting-model);
        step team();
        expect { !ready; status == DeskState.cancelled; }
    }

    scenario changes {
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestPatch(run: "r42", turn: 1, change: agentic-sdk::Patch {
            file: "retry.go", before: "return n == 0 && status >= 400", after: "return n == 0 && status == 503",
        });
        step coder.reportPatch(run: "r42", turn: 1, patch: agentic-sdk::PatchRef {id: "p7"});
        step coder.finish(run: "r42", turn: 2, text: "Check p7.");
        step assigned(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"});
        step reviewed(ReviewTask {id: "t9"}, agentic-sdk::PatchRef {id: "p7"}, Verdict.changes);
        step team();
        expect { !ready; status == DeskState.changes; }
    }
}
