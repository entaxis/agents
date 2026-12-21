systems 2

package preview;

use agents;

#[operations([issue_status])]
#[signatures({
    issue_status: {kind: query, input: {issue: agents::IssueNumber}, returns: agents::IssueStatus, refuses: [denied, unavailable]},
})]
contract IssueLookup {}

/// One native turn with one tool. These are normalized inputs after wire and schema validation.
/// The gateway and connector supply observations. Neither binding's private settings enter this model.
system NativeLoop {
    params { allowedIssue: agents::IssueNumber = 42; }

    part worker: agents::AgentSession { model: "code", tools: [agents::Tool.issueStatus], maxTurns: 2 };
    port lookup: offers IssueLookup;

    state {
        callId: String? = null;
        response: agents::IssueStatus? = null;
    }

    let authorized = state.callId != null && parts.worker.pending == agents::Call.issueStatus(params.allowedIssue);
    let received = state.response != null && len(parts.worker.history) == 1
        && parts.worker.history[0].call == agents::Call.issueStatus(params.allowedIssue)
        && parts.worker.history[0].reply == agents::ToolReply.issueStatus(state.response);
    event Requested { run: agents::RunId; turn: agents::Turn; issue: agents::IssueNumber; }
    event Answered { run: agents::RunId; turn: agents::Turn; status: agents::IssueStatus; }

    deliver {
        Requested: [worker.requestIssue];
        Answered: [worker.reportIssue];
    }

    // Only the trusted gateway decoder can submit the model's normalized function call.
    operation proposed(run: agents::RunId, turn: agents::Turn, id: String, name: String, issue: agents::IssueNumber) {
        require parts.worker.phase == agents::Phase.waitingModel else not-waiting;
        require run == parts.worker.run, turn == 1, len(parts.worker.history) == 0, state.callId == null else wrong-request;
        require trim(id) != "" else invalid-id;
        require name == "issue_status" else tool-denied;
        require issue > 0, issue == params.allowedIssue else outside-grant;
        emit Requested {run: run, turn: turn, issue: issue};
        update { callId: id };
    }

    // The connector projects the response to an enum. No free-form response enters tool history.
    operation observed(run: agents::RunId, id: String, status: agents::IssueStatus) {
        require parts.worker.phase == agents::Phase.waitingTool else not-waiting;
        require authorized else untrusted-call;
        require run == parts.worker.run, id == state.callId else wrong-request;
        emit Answered {run: run, turn: 1, status: status};
        update { response: status };
    }

    // A replay of the bounded tool contract. Only recorded results for the granted issue are visible.
    query issue_status(issue: agents::IssueNumber) -> agents::IssueStatus {
        require issue > 0, issue == params.allowedIssue else denied;
        require received else unavailable;
        state.response
    }

    query handoff() -> String {
        require parts.worker.phase != agents::Phase.waitingTool || authorized else untrusted-call;
        require len(parts.worker.history) == 0 || received else untrusted-result;
        if parts.worker.phase == agents::Phase.idle {
            "Idle\n"
        } else if parts.worker.phase == agents::Phase.cancelled {
            "Cancelled\n"
        } else if parts.worker.phase == agents::Phase.failed {
            "Failed\n"
        } else if parts.worker.phase == agents::Phase.waitingTool {
            match parts.worker.pending {
                agents::Call.issueStatus(issue) => "Tool  /  issue_status(" + str(issue) + ")\n"
                    + "Connector input    issue number only\n",
                _ => "Unavailable\n",
            }
        } else if parts.worker.phase == agents::Phase.waitingModel && received {
            "Model  /  " + parts.worker.params.model + "  /  turn 2\n"
                + "Tool reply    " + (if state.response == agents::IssueStatus.open { "open" } else { "closed" }) + "\n"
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
        step issue_status(42) refused(unavailable);
        step observed("r", "c1", agents::IssueStatus.open);
        step issue_status(43) refused(denied);
        step issue_status(42) expect { result == agents::IssueStatus.open; };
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

    scenario foreign-call {
        step handoff() expect { result == "Idle\n"; };
        step worker.start(run: "r", prompt: "Check issue 42.");
        step worker.requestIssue(run: "r", turn: 1, issue: 43);
        step handoff() refused(untrusted-call);
        step observed("r", "c1", agents::IssueStatus.open) refused(untrusted-call);
        step worker.reportIssue(run: "r", turn: 1, status: agents::IssueStatus.open);
        step handoff() refused(untrusted-result);
        expect { state.callId == null; state.response == null; }
    }

    scenario stopped {
        step worker.start(run: "r", prompt: "Check issue 42.");
        step worker.cancel(run: "r");
        step handoff() expect { result == "Cancelled\n"; };
        expect { parts.worker.phase == agents::Phase.cancelled; }
    }

    scenario failed {
        step worker.start(run: "r", prompt: "Check issue 42.");
        step worker.fail(run: "r", turn: 1, phase: agents::Phase.waitingModel, reason: agents::Failure.denied);
        step handoff() expect { result == "Failed\n"; };
        expect { parts.worker.phase == agents::Phase.failed; }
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
