systems 2


instance imported {
    system: ImportedIssue;
}

instance disconnected {
    system: ImportedIssue;
    params: {channel: agentic-sdk::McpTransport.stdio, version: agentic-sdk::McpProtocolVersion.initialize};
}

instance unavailable {
    system: ImportedIssue;
}
