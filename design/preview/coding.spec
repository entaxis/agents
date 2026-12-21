systems 2

package preview;

use agents;

enum CheckResult { pass, fail }

/// The application-level contract of a tool. Wire schemas and implementation belong to the binding.
#[operations([retry_matrix])]
#[signatures({
    retry_matrix: {input: {patchId: String}, returns: CheckResult, refuses: [unknown-patch, unavailable]},
})]
contract RetryChecks {}

/// Bind an existing tool to a local name. The host resolves the server and checks its schema.
struct McpTool {
    name: String;
    server: String;
    operation: String;
}

enum Verdict { pass, changes }

#[operations([assigned, reviewed])]
#[signatures({
    assigned: {input: {task: String, patchId: String}, refuses: [no-patch, wrong-patch, already-assigned, invalid-task]},
    reviewed: {input: {task: String, patchId: String, verdict: Verdict}, refuses: [wrong-task, wrong-patch, already-reviewed]},
})]
contract ReviewEvents {
    guarantee state.verdict == null || state.task != null;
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
    }

    part coder: agents::AgentSession { model: "code", tools: ["patch.propose"], maxTurns: 2 };
    part tester: agents::AgentSession { model: "verify", tools: [params.check.name], maxTurns: 2 };

    state {
        task: String? = null;
        verdict: Verdict? = null;
    }

    // Only the recorded tool reply identifies a patch. An assistant's answer is just text.
    let proposed = parts.coder.phase == agents::Phase.completed && len(parts.coder.history) == 1;
    let patch = if proposed { trim(parts.coder.history[0].output) } else { "" };
    let checked = parts.tester.phase == agents::Phase.completed && len(parts.tester.history) == 1;
    let passed = if checked {
        patch != "" && parts.tester.history[0].call.input == patch && parts.tester.history[0].output == "pass"
    } else { false };
    let ready = patch != "" && passed && state.verdict == Verdict.pass;

    port reviews: offers ReviewEvents;
    invariant state.task == null || patch != "";
    invariant !ready || checked && proposed;

    // Facts from an A2A client. Recording a peer's task and verdict grants no write permission.
    operation assigned(task: String, patchId: String) {
        require patch != "" else no-patch;
        require patchId == patch else wrong-patch;
        require state.task == null else already-assigned;
        require trim(task) != "" else invalid-task;
        update { task: task };
    }

    operation reviewed(task: String, patchId: String, verdict: Verdict) {
        require state.task != null, task == state.task else wrong-task;
        require patchId == patch else wrong-patch;
        require state.verdict == null else already-reviewed;
        update { verdict: verdict };
    }

    let stopped = parts.coder.phase == agents::Phase.cancelled || parts.tester.phase == agents::Phase.cancelled;
    let failed = parts.coder.phase == agents::Phase.failed || parts.tester.phase == agents::Phase.failed;
    let missing = parts.coder.phase == agents::Phase.completed && patch == ""
        || parts.tester.phase == agents::Phase.completed && !passed;
    let codeLine = if patch != "" { "proposed " + patch } else { "no patch" };
    let testLine = if passed { "passed for " + patch } else if checked {
        "no matching pass"
    } else if parts.tester.pending != null { parts.tester.pending.tool } else { "no result" };
    let peerLine = if state.verdict == Verdict.pass { "passed for " + patch } else if state.verdict == Verdict.changes {
        "changes requested"
    } else if state.task != null { "waiting for " + state.task } else { "no task" };
    let status = if stopped { "Cancelled" } else if failed { "Session failed" } else if ready {
        "Ready for review"
    } else if state.verdict == Verdict.changes {
        "Revision requested"
    } else if missing { "Blocked" } else { "Waiting for evidence" };
    let actions = if patch == "" { "" } else if parts.tester.pending != null {
        "    [d] Diff    [i] Inspect"
    } else { "    [d] Diff" };
    let header = "ENTAXIS  /  code  /  " + default(parts.coder.run, "-") + "\n"
        + default(parts.coder.prompt, "No request") + "\n\n";

    query team() -> String {
        header
            + "  Coder    " + parts.coder.params.model + " / " + codeLine + "\n"
            + "  Tester   " + parts.tester.params.model + " / " + testLine + "\n"
            + "  Peer     " + params.reviewer + " / " + peerLine + "\n\n"
            + status + actions + "\n"
    }

    query inspect() -> String {
        require parts.tester.pending != null else no-call;
        header + "  Tester   " + parts.tester.pending.tool + "\n"
            + "  MCP      " + params.check.server + " / " + params.check.operation + "\n"
            + "  Patch    " + parts.tester.pending.input + "\n\n"
            + "Waiting for result    [t] Team\n"
    }

    query diff() -> String {
        require patch != "" else no-patch;
        header + "  Patch " + patch + "\n" + parts.coder.history[0].call.input + "\n\n"
            + status + "    No files changed    [t] Team\n"
    }

    scenario retry {
        step coder.start(run: "r42", prompt: "Retry a 503 once. Never retry a 404.");
        step team();
        step coder.requestTool(run: "r42", turn: 1, tool: "patch.propose",
            arguments: "  retry.go\n- return n == 0 && status >= 400\n+ return n == 0 && status == 503");
        step coder.toolResult(run: "r42", turn: 1, tool: "patch.propose", output: "p7");
        step coder.finish(run: "r42", turn: 2, text: "Check p7.");
        step assigned("t9", "p7");
        step tester.start(run: "r43", prompt: "Check p7.");
        step tester.requestTool(run: "r43", turn: 1, tool: "qa.retry_matrix", arguments: "p7");
        step team();
        step inspect();
        step reviewed("t9", "p6", Verdict.pass) refused(wrong-patch);
        step tester.toolResult(run: "r43", turn: 1, tool: "qa.retry_matrix", output: "pass");
        step tester.finish(run: "r43", turn: 2, text: "Checks complete.");
        step expect { passed; !ready; };
        step reviewed("t9", "p7", Verdict.pass);
        step reviewed("t9", "p7", Verdict.changes) refused(already-reviewed);
        step team();
        step diff();
        expect { ready; patch == "p7"; }
    }

    scenario answers-are-not-evidence {
        step assigned("t9", "p7") refused(no-patch);
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestTool(run: "r42", turn: 1, tool: "patch.apply", arguments: "file") refused(tool-denied);
        step coder.finish(run: "r42", turn: 1, text: "Created p7.");
        step tester.start(run: "r43", prompt: "Check p7.");
        step tester.finish(run: "r43", turn: 1, text: "pass");
        step reviewed("t9", "p7", Verdict.pass) refused(wrong-task);
        step team();
        expect { !ready; !passed; patch == ""; }
    }

    scenario stale {
        given { params: {check: {name: "ci.retry", server: "ci", operation: "test_retry"}} }
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestTool(run: "r42", turn: 1, tool: "patch.propose", arguments: "retry.go");
        step coder.toolResult(run: "r42", turn: 1, tool: "patch.propose", output: "p7");
        step coder.finish(run: "r42", turn: 2, text: "Check p7.");
        step assigned("t9", "p7");
        step reviewed("t8", "p7", Verdict.pass) refused(wrong-task);
        step reviewed("t9", "p7", Verdict.pass);
        step tester.start(run: "r43", prompt: "Check p7.");
        step tester.requestTool(run: "r43", turn: 1, tool: "qa.retry_matrix", arguments: "p7") refused(tool-denied);
        step tester.requestTool(run: "r43", turn: 1, tool: "ci.retry", arguments: "p6");
        step inspect();
        step tester.toolResult(run: "r43", turn: 1, tool: "ci.retry", output: "pass");
        step tester.finish(run: "r43", turn: 2, text: "Checks complete.");
        step team();
        expect { patch == "p7"; !ready; !passed; status == "Blocked"; }
    }

    scenario cancelled {
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.cancel(run: "r42");
        step coder.finish(run: "r42", turn: 1, text: "Done.") refused(not-waiting-model);
        step team();
        expect { !ready; status == "Cancelled"; }
    }

    scenario changes {
        step coder.start(run: "r42", prompt: "Fix retry.");
        step coder.requestTool(run: "r42", turn: 1, tool: "patch.propose", arguments: "retry.go");
        step coder.toolResult(run: "r42", turn: 1, tool: "patch.propose", output: "p7");
        step coder.finish(run: "r42", turn: 2, text: "Check p7.");
        step assigned("t9", "p7");
        step reviewed("t9", "p7", Verdict.changes);
        step team();
        expect { !ready; status == "Revision requested"; }
    }
}
