systems 2

use mcp;
use agents;

/// Each side supplies the other's authenticated principal over the link.
/// A relayed event cannot assert its own origin or change the allowed resource.
system ToolPeers {
    params {
        tool: mcp::Signature = mcp::Signature.issueStatus;
        channel: mcp::Transport = mcp::Transport.stdio;
        version: mcp::Version = mcp::Version.initialize;
    }
    part caller: mcp::Client {};
    part provider: mcp::Server {};

    #[atomic(true)]
    link requests: caller.remote -> provider.incoming {
        deliver caller.Sent => provider.receive { source: mcp::principal("caller", params.channel) };
    };

    #[atomic(true)]
    link responses: provider.remote -> caller.incoming {
        deliver provider.Answered => caller.accept { source: mcp::principal("provider", params.channel) };
    };

    event Published { grant: mcp::Grant; }
    event Connected { grant: mcp::Grant; }
    event Invoked { peer: mcp::Principal; paramsIn: mcp::Arguments; }
    event Completed { binding: mcp::Binding; token: mcp::RequestId; reply: mcp::Reply; }

    deliver {
        Published: [provider.publish];
        Connected: [caller.connect];
        Invoked: [caller.call];
        Completed: [provider.complete];
    }

    operation open() {
        emit Published {grant: mcp::grant("caller", mcp::Origin.local, params.tool, params.version, params.channel)};
        emit Connected {grant: mcp::grant("provider", mcp::Origin.peer, params.tool, params.version, params.channel)};
        update {};
    }

    operation invoke() {
        emit Invoked {peer: mcp::principal("provider", params.channel), paramsIn: mcp::arguments(mcp::subject(params.tool))};
        update {};
    }

    operation complete(token: mcp::RequestId) {
        let reply = if params.tool == mcp::Signature.issueStatus { mcp::issue() } else { mcp::verified(agents::RetryRule.first503) };
        emit Completed {binding: mcp::stream("r", 1), token: token, reply: reply};
        update {};
    }

    query calls() -> Int {
        parts.provider.calls
    }

    /// MCP 2025-06-18 Lifecycle, Cancellation and Tools. MCP 2026-07-28 Basic request IDs and Tools structured results.
    #[cases([
        {name: "stdio"}, {name: "stdioChecks", params: {tool: mcp::Signature.retryMatrix}},
        {name: "http", params: {channel: mcp::Transport.streamable}},
        {name: "httpChecks", params: {channel: mcp::Transport.streamable, tool: mcp::Signature.retryMatrix}},
        {name: "discoverStdio", params: {version: mcp::Version.discover}},
        {name: "discoverStdioChecks", params: {version: mcp::Version.discover, tool: mcp::Signature.retryMatrix}},
        {name: "discoverHttp", params: {version: mcp::Version.discover, channel: mcp::Transport.streamable}},
        {name: "discoverHttpChecks", params: {version: mcp::Version.discover, channel: mcp::Transport.streamable, tool: mcp::Signature.retryMatrix}},
    ])]
    scenario cancelAndRetry {
        step open() bind { call: mcp::Request.call(mcp::arguments(mcp::subject(params.tool))) };
        step caller.list();
        step invoke();
        step caller.cancel(token: 3);
        step complete(3) refused(stale);
        step caller.result() expect { result == mcp::denied(3, mcp::End.interrupted); };
        step invoke();
        step complete(4);
        step caller.result() expect {
            result.id == 4 && result.outcome == mcp::End.returned;
            if params.tool == mcp::Signature.issueStatus {
                result.answer == agents::ToolReply.issueStatus(agents::IssueStatus.open) && result.evidence == null
            } else {
                result.answer == agents::ToolReply.retryMatrix(agents::CheckResult.pass)
                    && result.evidence == agents::runChecks(agents::retryInvocation("r", 1, agents::PatchRef {id: "p7"}, agents::RetryRule.first503))
            };
        };
        step provider.revoke();
        step invoke() refused(denied);
        expect {
            parts.provider.calls == 2 && parts.caller.last == 4;
            map(filter(events, |e| e.event == "Cancelled"), |e| e.data.token) == [3];
            map(filter(events, |e| e.event == "Requested"), |e| e.data.token) == [3, 4];
            map(filter(events, |e| e.event == "Sent"), |e| e.data.message) == mcp::opening(params.version) + [
                mcp::Message {id: 2, version: params.version, request: mcp::Request.list},
                mcp::Message {id: 3, version: params.version, request: bound.call},
                mcp::Message {id: null, version: params.version, request: mcp::Request.cancel(3)},
                mcp::Message {id: 4, version: params.version, request: bound.call},
            ];
            map(filter(events, |e| e.event == "Answered"), |e| e.data.response) == [
                mcp::status(1, params.version, mcp::Reply.ready),
                mcp::status(2, params.version, mcp::Reply.tools(params.tool)),
                mcp::status(4, params.version, if params.tool == mcp::Signature.issueStatus { mcp::issue() } else { mcp::verified(agents::RetryRule.first503) }),
            ];
        }
    }
}

instance legacy {
    system: ToolPeers;
}

instance modern {
    system: ToolPeers;
    params: {tool: mcp::Signature.retryMatrix, channel: mcp::Transport.streamable, version: mcp::Version.discover};
}

instance legacyQa {
    system: ToolPeers;
    params: {tool: mcp::Signature.retryMatrix, channel: mcp::Transport.stdio, version: mcp::Version.initialize};
}

instance legacyHttp {
    system: ToolPeers;
    params: {tool: mcp::Signature.issueStatus, channel: mcp::Transport.streamable, version: mcp::Version.initialize};
}

instance legacyHttpQa {
    system: ToolPeers;
    params: {tool: mcp::Signature.retryMatrix, channel: mcp::Transport.streamable, version: mcp::Version.initialize};
}

instance modernStdio {
    system: ToolPeers;
    params: {tool: mcp::Signature.issueStatus, channel: mcp::Transport.stdio, version: mcp::Version.discover};
}

instance modernStdioQa {
    system: ToolPeers;
    params: {tool: mcp::Signature.retryMatrix, channel: mcp::Transport.stdio, version: mcp::Version.discover};
}

instance modernHttp {
    system: ToolPeers;
    params: {tool: mcp::Signature.issueStatus, channel: mcp::Transport.streamable, version: mcp::Version.discover};
}
