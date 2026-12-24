systems 2

instance session {
    system: agentic-sdk::ConversationSession;
    params: {
        model: "orders",
        instructions: "Use lookup to check the order status.",
        tools: [agentic-sdk::Tool.lookup],
        max_turns: 2,
    };
}
