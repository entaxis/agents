systems 2

part agents;

/// Evaluation-only sampling over the same session and typed SDK metrics.
extend system AgentSession {
    scenario sample-replies {
        given { params: {tools: [Tool.lookup], maxTurns: 2} }
        step expect { measures.turnsStarted == 0; measures.resultsRecorded == 0; };
        step start("r", "Check my order.");
        step requestLookup("r", 1, 42);
        step reportLookup("r", 2, OrderStatus.pending) refused(wrong-turn);
        step expect { measures.turnsStarted == 1; measures.lookupRepliesRefused == 1; };
        step reportLookup("r", 1, OrderStatus.shipped);
        step reportLookup("r", 1, OrderStatus.shipped) refused(not-waiting-tool);
        step finish("r", 2, "Shipped.");
        step measurements() expect {
            result.phase == Phase.completed; result.waitingTools == 0;
            result.modelTurns == measures.turnsStarted; result.toolReplies == measures.resultsRecorded;
        };
        expect {
            measures.turnsStarted == 2;
            measures.resultsRecorded == 1;
            measures.lookupRepliesRefused == 2;
        }
    }
}

Measure turnsStarted {
    of: AgentSession.let.metrics.modelTurns;
    unit: "logical model turns";
}

Measure resultsRecorded {
    of: AgentSession.let.metrics.toolReplies;
    unit: "accepted tool results";
}

Measure lookupRepliesRefused {
    of: AgentSession.counts.reportLookup.refused;
    unit: "refused lookup results";
}
