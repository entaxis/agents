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
