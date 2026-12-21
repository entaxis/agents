systems 2

use agents;
use mcp;
use native;

fn permitIssue(before: native::Instant) -> native::Grant {
    let source = native::issueGrant(7);
    native::Grant {
        actor: source.actor, revision: source.revision, resource: source.resource, destination: source.destination, expires: before,
    }
}

/// MCP tools/list and tools/call, with the caller identity supplied by its transport.
/// The only issue value supplied to the model comes from the authenticated Server.
system ImportedIssue {
    params {
        before: native::Instant = 49;
        channel: mcp::Transport = mcp::Transport.streamable;
        version: mcp::Version = mcp::Version.discover;
    }

    part app: mcp::IssueLoop {
        needs: native::testPolicy(), instructions: "Check the issue, then answer.", grants: [permitIssue(params.before)],
        server: mcp::principal("provider", params.channel), version: params.version,
    };
    part server: mcp::Server {};

    #[atomic(true)]
    link requests: app.caller.remote -> server.incoming {
        deliver app.caller.Sent => server.receive { source: mcp::principal("caller", params.channel) };
    };

    #[atomic(true)]
    link responses: server.remote -> app.caller.incoming {
        deliver server.Answered => app.caller.accept { source: mcp::principal("provider", params.channel) };
    };

    event Published { grant: mcp::Grant; }
    event Attached { access: mcp::IssueAccess; at: native::Instant; }
    event Listing { access: mcp::IssueAccess; at: native::Instant; }
    event Cancel { access: mcp::IssueAccess; at: native::Instant; }
    event Sent { access: mcp::IssueAccess; at: native::Instant; }
    event Picked { access: mcp::IssueAccess; at: native::Instant; }
    event Completed { binding: mcp::Binding; token: mcp::RequestId; reply: mcp::Reply; }

    deliver {
        Published: [server.publish];
        Attached: [app.attach];
        Listing: [app.list];
        Cancel: [app.cancel];
        Sent: [app.send];
        Picked: [app.collect];
        Completed: [server.complete];
    }

    let access: mcp::IssueAccess = mcp::IssueAccess {
        server: mcp::principal("provider", params.channel), binding: native::toolAccess(permitIssue(params.before), 23),
    };

    operation publish() {
        emit Published {grant: mcp::Grant {
            binding: mcp::stream("r", 23), peer: mcp::principal("caller", params.channel),
            version: params.version, origin: mcp::Origin.local, call: agents::Call.issueStatus(42),
        }};
        update {};
    }

    operation attach(server: String, at: native::Instant) {
        emit Attached {access: mcp::IssueAccess {server: mcp::principal(server, params.channel), binding: access.binding}, at: at};
        update {};
    }

    operation wrongGrant() {
        emit Attached {access: mcp::IssueAccess {server: access.server, binding: native::toolAccess(native::orderGrant(), 23)}, at: 4};
        update {};
    }

    operation changed() {
        emit Sent {access: mcp::IssueAccess {server: access.server, binding: native::toolAccess(permitIssue(params.before), 24)}, at: 5};
        update {};
    }

    operation list(at: native::Instant) {
        emit Listing {access: access, at: at};
        update {};
    }

    operation cancel(at: native::Instant) {
        emit Cancel {access: access, at: at};
        update {};
    }

    operation send(at: native::Instant) {
        emit Sent {access: access, at: at};
        update {};
    }

    operation returnIssue(epoch: Int, number: agents::IssueNumber) {
        emit Completed {binding: mcp::stream("r", epoch), token: 3,
            reply: mcp::Reply.issue(mcp::IssueValue {issue: number, status: agents::IssueStatus.open})};
        update {};
    }

    operation fail() {
        emit Completed {binding: mcp::stream("r", 23), token: 3, reply: mcp::Reply.toolError};
        update {};
    }

    operation collect(epoch: Int, at: native::Instant) {
        emit Picked {access: mcp::IssueAccess {server: access.server, binding: native::toolAccess(permitIssue(params.before), epoch)}, at: at};
        update {};
    }

    query calls() -> Int {
        parts.server.calls
    }
}
