systems 2

package preview;

use agentic-sdk;

#[operations([issue_status])]
#[signatures({
    issue_status: {kind: query, input: {issue: agentic-sdk::IssueNumber}, returns: agentic-sdk::IssueStatus, refuses: [denied, unavailable]},
})]
contract IssueLookup {}

/// One native turn with one tool. These are normalized inputs after wire and schema validation.
/// The gateway and connector supply observations. Neither binding's private settings enter this model.
system NativeLoop {
    params { allowedIssue: agentic-sdk::IssueNumber = 42; }

    part worker: agentic-sdk::ConversationSession { model: "code", tools: [agentic-sdk::Tool.issueStatus], max_turns: 2 };
    port lookup: offers IssueLookup;

    state {
        callId: String? = null;
        response: agentic-sdk::IssueStatus? = null;
    }

    let authorized = state.callId != null && parts.worker.pending == agentic-sdk::Call.issueStatus(params.allowedIssue);
    let received = state.response != null && len(parts.worker.history) == 1
        && parts.worker.history[0].call == agentic-sdk::Call.issueStatus(params.allowedIssue)
        && parts.worker.history[0].reply == agentic-sdk::ToolReply.issueStatus(state.response);
    event Requested { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; issue: agentic-sdk::IssueNumber; }
    event Answered { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; status: agentic-sdk::IssueStatus; }

    deliver {
        Requested: [worker.requestIssue];
        Answered: [worker.reportIssue];
    }

    // Only the trusted gateway decoder can submit the model's normalized function call.
    operation proposed(run: agentic-sdk::RunId, turn: agentic-sdk::Turn, id: String, name: String, issue: agentic-sdk::IssueNumber) {
        require parts.worker.phase == agentic-sdk::AgentRunPhase.waitingModel else not-waiting;
        require run == parts.worker.run, turn == 1, len(parts.worker.history) == 0, state.callId == null else wrong-request;
        require trim(id) != "" else invalid-id;
        require name == "issue_status" else tool-denied;
        require issue > 0, issue == params.allowedIssue else outside-grant;
        emit Requested {run: run, turn: turn, issue: issue};
        update { callId: id };
    }

    // The connector projects the response to an enum. No free-form response enters tool history.
    operation observed(run: agentic-sdk::RunId, id: String, status: agentic-sdk::IssueStatus) {
        require parts.worker.phase == agentic-sdk::AgentRunPhase.waitingTool else not-waiting;
        require authorized else untrusted-call;
        require run == parts.worker.run, id == state.callId else wrong-request;
        emit Answered {run: run, turn: 1, status: status};
        update { response: status };
    }

    // A replay of the bounded tool contract. Only recorded results for the granted issue are visible.
    query issue_status(issue: agentic-sdk::IssueNumber) -> agentic-sdk::IssueStatus {
        require issue > 0, issue == params.allowedIssue else denied;
        require received else unavailable;
        state.response
    }

    query handoff() -> String {
        require parts.worker.phase != agentic-sdk::AgentRunPhase.waitingTool || authorized else untrusted-call;
        require len(parts.worker.history) == 0 || received else untrusted-result;
        if parts.worker.phase == agentic-sdk::AgentRunPhase.idle {
            "Idle\n"
        } else if parts.worker.phase == agentic-sdk::AgentRunPhase.cancelled {
            "Cancelled\n"
        } else if parts.worker.phase == agentic-sdk::AgentRunPhase.failed {
            "Failed\n"
        } else if parts.worker.phase == agentic-sdk::AgentRunPhase.waitingTool {
            match parts.worker.pending {
                agentic-sdk::Call.issueStatus(issue) => "Tool  /  issue_status(" + str(issue) + ")\n"
                    + "Connector input    issue number only\n",
                _ => "Unavailable\n",
            }
        } else if parts.worker.phase == agentic-sdk::AgentRunPhase.waitingModel && received {
            "Model  /  " + parts.worker.params.model + "  /  turn 2\n"
                + "Tool reply    " + (if state.response == agentic-sdk::IssueStatus.open { "open" } else { "closed" }) + "\n"
        } else if parts.worker.phase == agentic-sdk::AgentRunPhase.completed {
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
        step issue_status(42) refused(unavailable);
        step observed("r", "c1", agentic-sdk::IssueStatus.open);
        step issue_status(43) refused(denied);
        step issue_status(42) expect { result == agentic-sdk::IssueStatus.open; };
        step handoff();
        step expect {
            state.callId == "c1";
            parts.worker.history[0].call == agentic-sdk::Call.issueStatus(42);
            parts.worker.history[0].reply == agentic-sdk::ToolReply.issueStatus(agentic-sdk::IssueStatus.open);
            parts.worker.phase == agentic-sdk::AgentRunPhase.waitingModel;
        };
        step worker.finish(run: "r", turn: 2, text: "Issue 42 is open.");
        step handoff();
        expect { parts.worker.phase == agentic-sdk::AgentRunPhase.completed; }
    }

    scenario foreign-call {
        step handoff() expect { result == "Idle\n"; };
        step worker.start(run: "r", prompt: "Check issue 42.");
        step worker.requestIssue(run: "r", turn: 1, issue: 43);
        step handoff() refused(untrusted-call);
        step observed("r", "c1", agentic-sdk::IssueStatus.open) refused(untrusted-call);
        step worker.reportIssue(run: "r", turn: 1, status: agentic-sdk::IssueStatus.open);
        step handoff() refused(untrusted-result);
        expect { state.callId == null; state.response == null; }
    }

    scenario stopped {
        step worker.start(run: "r", prompt: "Check issue 42.");
        step worker.cancel(run: "r");
        step handoff() expect { result == "Cancelled\n"; };
        expect { parts.worker.phase == agentic-sdk::AgentRunPhase.cancelled; }
    }

    scenario failed {
        step worker.start(run: "r", prompt: "Check issue 42.");
        step worker.fail(run: "r", turn: 1, phase: agentic-sdk::AgentRunPhase.waitingModel, reason: agentic-sdk::SessionFailure.denied);
        step handoff() expect { result == "Failed\n"; };
        expect { parts.worker.phase == agentic-sdk::AgentRunPhase.failed; }
    }

    scenario denied {
        step worker.start(run: "r", prompt: "Check issue 42.");
        step proposed("r", 1, "c1", "read_env", 42) refused(tool-denied);
        step proposed("r", 1, "c1", "read_secret", 42) refused(tool-denied);
        step proposed("r", 1, "c1", "issue_status", 43) refused(outside-grant);
        step expect { state.callId == null; parts.worker.pending == null; };
        step proposed("r", 1, "c1", "issue_status", 42);
        step observed("r", "wrong", agentic-sdk::IssueStatus.open) refused(wrong-request);
        step observed("other", "c1", agentic-sdk::IssueStatus.open) refused(wrong-request);
        step observed("r", "c1", agentic-sdk::IssueStatus.closed);
        step observed("r", "c1", agentic-sdk::IssueStatus.open) refused(not-waiting);
        expect { len(parts.worker.history) == 1; parts.worker.history[0].reply == agentic-sdk::ToolReply.issueStatus(agentic-sdk::IssueStatus.closed); }
    }
}
