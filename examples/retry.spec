systems 2

use agents;

/// Deliver the typed observations of a recorded host to the regular SDK.
system RetryExample {
    part verifier: agents::AgentSession { model: "verify", tools: [agents::Tool.retryMatrix], maxTurns: 3 };

    event Asked { run: agents::RunId; turn: agents::Turn; patch: agents::PatchRef; rule: agents::RetryRule; }
    event Checked { receipt: agents::CheckReceipt; }

    deliver {
        Asked: [verifier.requestChecks];
        Checked: [verifier.reportChecks];
    }

    operation ask(turn: agents::Turn, patch: String, rule: agents::RetryRule) {
        emit Asked {run: "r", turn: turn, patch: agents::PatchRef {id: patch}, rule: rule};
        update {};
    }

    operation check(turn: agents::Turn, patch: String, rule: agents::RetryRule) {
        emit Checked {receipt: agents::runChecks(agents::retryInvocation("r", turn, agents::PatchRef {id: patch}, rule))};
        update {};
    }
}

instance demo {
    system: RetryExample;
}
