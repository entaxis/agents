systems 2

part agents;

enum ChangedField { call, attempt, base, content, suite }

fn altered(id: CheckInvocation, field: ChangedField) -> CheckInvocation {
    CheckInvocation {
        run: id.run,
        turn: id.turn,
        call: if field == ChangedField.call { sha256("another call") } else { id.call },
        attempt: if field == ChangedField.attempt { id.attempt + 1 } else { id.attempt },
        target: CheckTarget {
            patch: id.target.patch,
            rule: id.target.rule,
            base: if field == ChangedField.base { BaseDigest {sha256: sha256("another base")} } else { id.target.base },
            content: if field == ChangedField.content { PatchDigest {sha256: sha256("another patch")} } else { id.target.content },
            suite: if field == ChangedField.suite { id.target.suite + 1 } else { id.target.suite },
        },
    }
}

extend system AgentSession {
    #[cases([
        {name: "call", field: ChangedField.call},
        {name: "attempt", field: ChangedField.attempt},
        {name: "base", field: ChangedField.base},
        {name: "content", field: ChangedField.content},
        {name: "suite", field: ChangedField.suite},
    ])]
    scenario mismatched-proof {
        given { params: {tools: [Tool.retryMatrix]} }
        step start("r", "Check p");
        step requestChecks("r", 1, PatchRef {id: "p"}, RetryRule.first503);
        step reportChecks(runChecks(altered(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503), case.field))) refused(wrong-invocation);
        step receipt(1) refused(no-receipt);
        step expect { state.phase == Phase.waitingTool; len(state.history) == 0; };
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503)));
        step reportChecks(CheckReceipt {
            invocation: retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503),
            results: retryResults(RetryRule.httpError),
        }) refused(not-waiting-tool);
        step receipt(1) expect { result == runChecks(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503)); };
        expect { len(state.history) == 1; len(state.checks) == 1; }
    }
}
