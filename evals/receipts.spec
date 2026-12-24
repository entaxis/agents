systems 2

part agents;

enum ChangedField { call, attempt, base, content, suite }

fn altered(id: agentic-sdk::CheckInvocation, field: ChangedField) -> agentic-sdk::CheckInvocation {
    agentic-sdk::CheckInvocation {
        run: id.run,
        turn: id.turn,
        call: if field == ChangedField.call { sha256("another call") } else { id.call },
        attempt: if field == ChangedField.attempt { id.attempt + 1 } else { id.attempt },
        target: agentic-sdk::CheckTarget {
            patch: id.target.patch,
            rule: id.target.rule,
            base: if field == ChangedField.base { agentic-sdk::BaseDigest {sha256: sha256("another base")} } else { id.target.base },
            content: if field == ChangedField.content { agentic-sdk::PatchDigest {sha256: sha256("another patch")} } else { id.target.content },
            suite: if field == ChangedField.suite { id.target.suite + 1 } else { id.target.suite },
        },
    }
}

#[extends(agentic-sdk::ConversationSession)]
system ConversationSession {
    #[cases([
        {name: "call", field: ChangedField.call},
        {name: "attempt", field: ChangedField.attempt},
        {name: "base", field: ChangedField.base},
        {name: "content", field: ChangedField.content},
        {name: "suite", field: ChangedField.suite},
    ])]
    scenario mismatched-proof {
        given { params: {tools: [agentic-sdk::Tool.retryMatrix]} }
        step start("r", "Check p");
        step requestChecks("r", 1, agentic-sdk::PatchRef {id: "p"}, agentic-sdk::RetryRule.first503);
        step reportChecks(agentic-sdk::run_checks(altered(agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p"}, agentic-sdk::RetryRule.first503), case.field))) refused(wrong-invocation);
        step receipt(1) refused(no-receipt);
        step expect { state.phase == agentic-sdk::AgentRunPhase.waitingTool; len(state.history) == 0; };
        step reportChecks(agentic-sdk::run_checks(agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p"}, agentic-sdk::RetryRule.first503)));
        step reportChecks(agentic-sdk::CheckReceipt {
            invocation: agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p"}, agentic-sdk::RetryRule.first503),
            results: agentic-sdk::retry_results(agentic-sdk::RetryRule.httpError),
        }) refused(not-waiting-tool);
        step receipt(1) expect { result == agentic-sdk::run_checks(agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p"}, agentic-sdk::RetryRule.first503)); };
        expect { len(state.history) == 1; len(state.checks) == 1; }
    }
}
