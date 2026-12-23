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
        toolReplies: sum(map(state.history, |entry| match entry.reply { ToolReply.reads(items) => len(items), _ => 1 })),
        waitingTools: if state.pending == null { 0 } else { match state.pending { Call.reads(items) => len(items), _ => 1 } },
    };

    query measurements() -> RunMetrics { metrics }

    scenario measured {
        given { params: {tools: [Tool.lookup], maxTurns: 2} }
        step measurements() expect { result.modelTurns == 0; result.waitingTools == 0; };
        step start("r", "Check my order.");
        step requestLookup("r", 1, 42);
        step measurements() expect { result.modelTurns == 1; result.waitingTools == 1; };
        step reportLookup("r", 1, OrderStatus.shipped);
        step reportLookup("r", 1, OrderStatus.shipped) refused(not-waiting-tool);
        step finish("r", 2, "Shipped.");
        step measurements() expect {
            result == RunMetrics {phase: Phase.completed, modelTurns: 2, toolReplies: 1, waitingTools: 0};
        };
        expect { metrics.toolReplies == 1; }
    }
}
