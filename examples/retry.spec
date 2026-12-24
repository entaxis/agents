systems 2

/// Deliver the typed observations of a recorded host to the regular SDK.
system RetryExample {
    part verifier: agentic-sdk::ConversationSession { model: "verify", tools: [agentic-sdk::Tool.retryMatrix], max_turns: 3 };

    event Asked { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; patch: agentic-sdk::PatchRef; rule: agentic-sdk::RetryRule; }
    event Checked { receipt: agentic-sdk::CheckReceipt; }

    deliver {
        Asked: [verifier.requestChecks];
        Checked: [verifier.reportChecks];
    }

    operation ask(turn: agentic-sdk::Turn, patch: String, rule: agentic-sdk::RetryRule) {
        emit Asked {run: "r", turn: turn, patch: agentic-sdk::PatchRef {id: patch}, rule: rule};
        update {};
    }

    operation check(turn: agentic-sdk::Turn, patch: String, rule: agentic-sdk::RetryRule) {
        emit Checked {receipt: agentic-sdk::run_checks(agentic-sdk::retry_invocation("r", turn, agentic-sdk::PatchRef {id: patch}, rule))};
        update {};
    }
}

instance demo {
    system: RetryExample;
}
