systems 2

part agents;

/// One snapshot of the session. A started model turn can end in failure or cancellation.
/// Provider attempts, elapsed time and spend require separate observations from the host.
struct RunMetrics {
    phase: Phase;
    modelTurns: Int;
    toolReplies: Int;
    waitingTools: Int;
}

extend system AgentSession {
    let metrics = RunMetrics {
        phase: state.phase,
        modelTurns: if state.phase == Phase.idle { 0 } else { let.currentTurn },
        toolReplies: len(state.history),
        waitingTools: if state.pending == null { 0 } else { 1 },
    };

    query measurements() -> RunMetrics { metrics }

    scenario measured {
        given { params: {tools: [Tool.lookup], maxTurns: 2} }
        step expect { measures.turnsStarted == 0; measures.resultsRecorded == 0; };
        step start("r", "Check my order.");
        step requestLookup("r", 1, 42);
        step expect { measures.turnsStarted == 1; metrics.waitingTools == 1; };
        step reportLookup("r", 1, OrderStatus.shipped);
        step reportLookup("r", 1, OrderStatus.shipped) refused(not-waiting-tool);
        step finish("r", 2, "Shipped.");
        step measurements();
        expect {
            measures.turnsStarted == 2;
            measures.resultsRecorded == 1;
            measures.lookupRepliesRefused == 1;
            metrics == RunMetrics {phase: Phase.completed, modelTurns: 2, toolReplies: 1, waitingTools: 0};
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
