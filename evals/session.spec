systems 2

part agents;

/// Evaluation-only sampling over the same session and typed SDK metrics.
extend system ConversationSession {
    scenario sample-replies {
        given { params: {tools: [agentic-sdk::Tool.lookup], max_turns: 2} }
        step expect { measures.turnsStarted == 0; measures.resultsRecorded == 0; };
        step start("r", "Check my order.");
        step requestLookup("r", 1, 42);
        step reportLookup("r", 2, agentic-sdk::OrderStatus.pending) refused(wrong-turn);
        step expect { measures.turnsStarted == 1; measures.lookupRepliesRefused == 1; };
        step reportLookup("r", 1, agentic-sdk::OrderStatus.shipped);
        step reportLookup("r", 1, agentic-sdk::OrderStatus.shipped) refused(not-waiting-tool);
        step finish("r", 2, "Shipped.");
        step measurements() expect {
            result.phase == agentic-sdk::AgentRunPhase.completed; result.waitingTools == 0;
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
    of: agentic-sdk::ConversationSession.let.metrics.modelTurns;
    unit: "logical model turns";
}

Measure resultsRecorded {
    of: agentic-sdk::ConversationSession.let.metrics.toolReplies;
    unit: "accepted tool results";
}

Measure lookupRepliesRefused {
    of: agentic-sdk::ConversationSession.counts.reportLookup.refused;
    unit: "refused lookup results";
}
