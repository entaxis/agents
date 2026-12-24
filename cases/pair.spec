systems 2

/// Each side supplies the other's authenticated principal over the link.
/// A relayed event cannot assert its own origin or change the allowed resource.
system ToolPeers {
    params {
        tool: agentic-sdk::Signature = agentic-sdk::Signature.issueStatus;
        channel: agentic-sdk::McpTransport = agentic-sdk::McpTransport.stdio;
        version: agentic-sdk::McpProtocolVersion = agentic-sdk::McpProtocolVersion.initialize;
    }
    part caller: agentic-sdk::McpClient {};
    part provider: agentic-sdk::McpServer {};

    #[atomic(true)]
    link requests: caller.remote -> provider.incoming {
        deliver caller.Sent => provider.receive { source: mcpCases::principal("caller", params.channel) };
    };

    #[atomic(true)]
    link responses: provider.remote -> caller.incoming {
        deliver provider.Answered => caller.accept { source: mcpCases::principal("provider", params.channel) };
    };

    event Published { grant: agentic-sdk::McpGrant; }
    event Connected { grant: agentic-sdk::McpGrant; }
    event Invoked { peer: agentic-sdk::McpPrincipal; paramsIn: agentic-sdk::Arguments; }
    event Completed { binding: agentic-sdk::McpSessionBinding; token: agentic-sdk::RequestId; reply: agentic-sdk::McpRpcReply; }

    deliver {
        Published: [provider.publish];
        Connected: [caller.connect];
        Invoked: [caller.call];
        Completed: [provider.complete];
    }

    operation open() {
        emit Published {grant: mcpCases::grant("caller", agentic-sdk::McpPeerOrigin.local, params.tool, params.version, params.channel)};
        emit Connected {grant: mcpCases::grant("provider", agentic-sdk::McpPeerOrigin.peer, params.tool, params.version, params.channel)};
        update {};
    }

    operation invoke() {
        emit Invoked {peer: mcpCases::principal("provider", params.channel), paramsIn: agentic-sdk::arguments(mcpCases::subject(params.tool))};
        update {};
    }

    operation complete(token: agentic-sdk::RequestId) {
        let reply = if params.tool == agentic-sdk::Signature.issueStatus { mcpCases::issue() } else { mcpCases::verified(agentic-sdk::RetryRule.first503) };
        emit Completed {binding: mcpCases::stream("r", 1), token: token, reply: reply};
        update {};
    }

    query calls() -> Int {
        parts.provider.calls
    }

    /// MCP 2025-06-18 Lifecycle, Cancellation and Tools. MCP 2026-07-28 Basic request IDs and Tools structured results.
    #[cases([
        {name: "stdio"}, {name: "stdioChecks", params: {tool: agentic-sdk::Signature.retryMatrix}},
        {name: "http", params: {channel: agentic-sdk::McpTransport.streamable}},
        {name: "httpChecks", params: {channel: agentic-sdk::McpTransport.streamable, tool: agentic-sdk::Signature.retryMatrix}},
        {name: "discoverStdio", params: {version: agentic-sdk::McpProtocolVersion.discover}},
        {name: "discoverStdioChecks", params: {version: agentic-sdk::McpProtocolVersion.discover, tool: agentic-sdk::Signature.retryMatrix}},
        {name: "discoverHttp", params: {version: agentic-sdk::McpProtocolVersion.discover, channel: agentic-sdk::McpTransport.streamable}},
        {name: "discoverHttpChecks", params: {version: agentic-sdk::McpProtocolVersion.discover, channel: agentic-sdk::McpTransport.streamable, tool: agentic-sdk::Signature.retryMatrix}},
    ])]
    scenario cancelAndRetry {
        step open() bind { call: agentic-sdk::McpRpcRequest.call(agentic-sdk::arguments(mcpCases::subject(params.tool))) };
        step caller.list();
        step invoke();
        step caller.cancel(token: 3);
        step complete(3) refused(stale);
        step caller.result() expect { result == agentic-sdk::denied(3, agentic-sdk::RequestEnd.interrupted); };
        step invoke();
        step complete(4);
        step caller.result() expect {
            result.id == 4 && result.outcome == agentic-sdk::RequestEnd.returned;
            if params.tool == agentic-sdk::Signature.issueStatus {
                result.answer == agentic-sdk::ToolReply.issueStatus(agentic-sdk::IssueStatus.open) && result.evidence == null
            } else {
                result.answer == agentic-sdk::ToolReply.retryMatrix(agentic-sdk::CheckResult.pass)
                    && result.evidence == agentic-sdk::run_checks(agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p7"}, agentic-sdk::RetryRule.first503))
            };
        };
        step provider.revoke();
        step invoke() refused(denied);
        expect {
            parts.provider.calls == 2 && parts.caller.last == 4;
            map(filter(events, |e| e.event == "Cancelled"), |e| e.data.token) == [3];
            map(filter(events, |e| e.event == "Requested"), |e| e.data.token) == [3, 4];
            map(filter(events, |e| e.event == "Sent"), |e| e.data.message) == mcpCases::opening(params.version) + [
                agentic-sdk::McpMessage {id: 2, version: params.version, request: agentic-sdk::McpRpcRequest.list},
                agentic-sdk::McpMessage {id: 3, version: params.version, request: bound.call},
                agentic-sdk::McpMessage {id: null, version: params.version, request: agentic-sdk::McpRpcRequest.cancel(3)},
                agentic-sdk::McpMessage {id: 4, version: params.version, request: bound.call},
            ];
            map(filter(events, |e| e.event == "Answered"), |e| e.data.response) == [
                mcpCases::status(1, params.version, agentic-sdk::McpRpcReply.ready),
                mcpCases::status(2, params.version, agentic-sdk::McpRpcReply.tools(params.tool)),
                mcpCases::status(4, params.version, if params.tool == agentic-sdk::Signature.issueStatus { mcpCases::issue() } else { mcpCases::verified(agentic-sdk::RetryRule.first503) }),
            ];
        }
    }
}

instance legacy {
    system: ToolPeers;
}

instance modern {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.retryMatrix, channel: agentic-sdk::McpTransport.streamable, version: agentic-sdk::McpProtocolVersion.discover};
}

instance legacyQa {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.retryMatrix, channel: agentic-sdk::McpTransport.stdio, version: agentic-sdk::McpProtocolVersion.initialize};
}

instance legacyHttp {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.issueStatus, channel: agentic-sdk::McpTransport.streamable, version: agentic-sdk::McpProtocolVersion.initialize};
}

instance legacyHttpQa {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.retryMatrix, channel: agentic-sdk::McpTransport.streamable, version: agentic-sdk::McpProtocolVersion.initialize};
}

instance modernStdio {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.issueStatus, channel: agentic-sdk::McpTransport.stdio, version: agentic-sdk::McpProtocolVersion.discover};
}

instance modernStdioQa {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.retryMatrix, channel: agentic-sdk::McpTransport.stdio, version: agentic-sdk::McpProtocolVersion.discover};
}

instance modernHttp {
    system: ToolPeers;
    params: {tool: agentic-sdk::Signature.issueStatus, channel: agentic-sdk::McpTransport.streamable, version: agentic-sdk::McpProtocolVersion.discover};
}
