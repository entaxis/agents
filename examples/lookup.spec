systems 2

use agents;

instance session {
    system: agents::AgentSession;
    params: {
        model: "orders",
        instructions: "Use lookup to check the order status.",
        tools: [agents::Tool.lookup],
        maxTurns: 2,
    };
}
