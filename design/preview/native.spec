systems 2

package preview;

use agents;

#[operations([issue_status])]
#[signatures({
    issue_status: {input: {issue: agents::IssueNumber}, returns: agents::IssueStatus, refuses: [denied, unavailable]},
})]
contract IssueLookup {}

/// One native turn with one tool. These are normalized inputs after wire and schema validation.
/// The gateway and connector supply observations. Neither binding's private settings enter this model.
system NativeLoop {
    params { allowedIssue: agents::IssueNumber = 42; }

    part worker: agents::AgentSession { model: "code", tools: [agents::Tool.issueStatus], maxTurns: 2 };

    state { callId: String? = null; }
    event Requested { run: agents::RunId; turn: agents::Turn; issue: agents::IssueNumber; }
    event Answered { run: agents::RunId; turn: agents::Turn; status: agents::IssueStatus; }

    deliver {
        Requested: [worker.requestIssue];
        Answered: [worker.reportIssue];
    }

    // Only the trusted gateway decoder can submit the model's normalized function call.
    operation proposed(run: agents::RunId, turn: agents::Turn, id: String, name: String, issue: agents::IssueNumber) {
        require parts.worker.phase == agents::Phase.waitingModel else not-waiting;
        require run == parts.worker.run, turn == 1, state.callId == null else wrong-request;
        require trim(id) != "" else invalid-id;
        require name == "issue_status" else tool-denied;
        require issue > 0, issue == params.allowedIssue else outside-grant;
        emit Requested {run: run, turn: turn, issue: issue};
        update { callId: id };
    }

    // The connector projects the response to an enum. No free-form response enters tool history.
    operation observed(run: agents::RunId, id: String, status: agents::IssueStatus) {
        require parts.worker.phase == agents::Phase.waitingTool else not-waiting;
        require run == parts.worker.run, id == state.callId else wrong-request;
        emit Answered {run: run, turn: 1, status: status};
        update {};
    }

    query handoff() -> String {
        if parts.worker.phase == agents::Phase.waitingTool {
            "Tool  /  issue_status(" + str(params.allowedIssue) + ")\n"
                + "Connector input    issue number only\n"
        } else if parts.worker.phase == agents::Phase.waitingModel && len(parts.worker.history) == 1 {
            "Model  /  " + parts.worker.params.model + "  /  turn 2\n"
                + "Tool reply    " + (if parts.worker.history[0].reply == agents::ToolReply.issueStatus(agents::IssueStatus.open) { "open" } else { "closed" }) + "\n"
        } else if parts.worker.phase == agents::Phase.completed {
            "Answer  /  " + parts.worker.answer + "\n"
        } else {
            "OpenRouter  /  simulated\n"
                + "Model  /  " + parts.worker.params.model + "  /  turn 1\n"
                + "Offered       issue_status(issue)\n"
        }
    }

    scenario openrouter {
        step worker.start(run: "r", prompt: "Is issue 42 open?");
        step handoff();
        step proposed("r", 1, "c1", "issue_status", 42);
        step handoff();
        step observed("r", "c1", agents::IssueStatus.open);
        step handoff();
        step expect {
            state.callId == "c1";
            parts.worker.history[0].call == agents::Call.issueStatus(42);
            parts.worker.history[0].reply == agents::ToolReply.issueStatus(agents::IssueStatus.open);
            parts.worker.phase == agents::Phase.waitingModel;
        };
        step worker.finish(run: "r", turn: 2, text: "Issue 42 is open.");
        step handoff();
        expect { parts.worker.phase == agents::Phase.completed; }
    }

    scenario denied {
        step worker.start(run: "r", prompt: "Check issue 42.");
        step proposed("r", 1, "c1", "read_env", 42) refused(tool-denied);
        step proposed("r", 1, "c1", "read_secret", 42) refused(tool-denied);
        step proposed("r", 1, "c1", "issue_status", 43) refused(outside-grant);
        step expect { state.callId == null; parts.worker.pending == null; };
        step proposed("r", 1, "c1", "issue_status", 42);
        step observed("r", "wrong", agents::IssueStatus.open) refused(wrong-request);
        step observed("other", "c1", agents::IssueStatus.open) refused(wrong-request);
        step observed("r", "c1", agents::IssueStatus.closed);
        step observed("r", "c1", agents::IssueStatus.open) refused(not-waiting);
        expect { len(parts.worker.history) == 1; parts.worker.history[0].reply == agents::ToolReply.issueStatus(agents::IssueStatus.closed); }
    }
}
