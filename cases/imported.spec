systems 2

use agents;
use mcp;
use native;

enum AdmissionFault { attach, catalog, invoke, binding, clock, revoked }
enum InterruptedRead { disconnect, cancel, unreachable, error, expiredBinding, expiredResult, expiredCancel }

fn permitIssue(before: native::Instant) -> native::Grant {
    let source = native::issueGrant(7);
    native::Grant {
        actor: source.actor, revision: source.revision, resource: source.resource, destination: source.destination, expires: before,
    }
}

fn throughCall(version: mcp::Version) -> List<mcp::Message> {
    mcp::opening(version) + [
        mcp::Message {id: 2, version: version, request: mcp::Request.list},
        mcp::Message {id: 3, version: version, request: mcp::Request.call(mcp::Arguments.issue(42))},
    ]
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

    /// MCP 2026-07-28 Basic request IDs and Tools structured results. Only the matching receipt enters turn two.
    scenario importedResult {
        step publish();
        step app.bot.begin();
        step app.bot.offerRoutes();
        step app.bot.allowModel(turn: 1);
        step app.bot.send(turn: 1);
        step app.bot.bill(turn: 1, units: 4);
        step app.bot.call(issue: 42);
        step attach("other", 4) refused(denied);
        step wrongGrant() refused(stale);
        step attach("provider", 4);
        step send(5) refused(unavailable);
        step list(4);
        step changed() refused(stale);
        step send(5);
        step send(5) refused(closed);
        step collect(23, 6) refused(pending);
        step returnIssue(22, 42) refused(stale);
        step returnIssue(23, 43) refused(mismatch);
        step returnIssue(23, 42);
        step collect(24, 6) refused(stale);
        step collect(23, 6);
        step collect(23, 6) refused(closed);
        step app.bot.resume();
        step app.bot.allowModel(turn: 2);
        step app.bot.send(turn: 2);
        step app.bot.bill(turn: 2, units: 2);
        step app.bot.finish();
        step app.bot.usage() expect { result.spent == 6 && result.reserved == 0; };
        step app.bot.transmitted() expect {
            result.requests == 2 && result.issues == 1 && result.orders == 0 && result.matched && result.finalOnly;
        };
        expect {
            parts.app.returned && parts.app.token == 3 && parts.server.calls == 1;
            map(filter(events, |e| e.from == "app.caller"), |e| e.data.message) == throughCall(params.version);
            map(filter(events, |e| e.event == "Observed"), |e| e.data.receipt.call) == ["c1"];
        }
    }

    /// MCP 2026-07-28 Tools, Listing and Calling. IssueImport rechecks binding time and resource authority at each boundary.
    #[cases([
        {fault: AdmissionFault.attach, params: {before: 5}}, {fault: AdmissionFault.catalog, params: {before: 5}},
        {fault: AdmissionFault.invoke, params: {before: 5}}, {fault: AdmissionFault.binding},
        {fault: AdmissionFault.clock}, {fault: AdmissionFault.revoked},
    ])]
    scenario deniedBeforeCall {
        step publish();
        step app.bot.begin();
        step app.bot.offerRoutes();
        step app.bot.allowModel(turn: 1);
        step app.bot.send(turn: 1);
        step app.bot.bill(turn: 1, units: 4);
        step app.bot.call(issue: 42);
        step attach("provider", 5) when case.fault == AdmissionFault.attach refused(revoked);
        step attach("provider", 4) when case.fault != AdmissionFault.attach;
        step list(5) when case.fault == AdmissionFault.catalog refused(revoked);
        step list(30) when case.fault == AdmissionFault.binding refused(stale);
        step list(3) when case.fault == AdmissionFault.clock refused(stale);
        step list(6) when case.fault == AdmissionFault.clock;
        step send(5) when case.fault == AdmissionFault.clock refused(stale);
        step list(4) when case.fault == AdmissionFault.invoke || case.fault == AdmissionFault.revoked;
        step send(5) when case.fault == AdmissionFault.invoke refused(revoked);
        step server.revoke() when case.fault == AdmissionFault.revoked;
        step send(5) when case.fault == AdmissionFault.revoked refused(denied);
        step app.withdraw();
        step app.bot.usage() expect { result.spent == 4 && result.reserved == 0; };
        step app.bot.transmitted() expect { result.requests == 1 && result.issues == 0 && result.orders == 0; };
        expect {
            parts.server.calls == 0 && parts.app.withdrawn && !parts.app.let.issued && !parts.app.let.active;
            parts.app.let.stage == if case.fault == AdmissionFault.attach { mcp::Stage.fresh } else { mcp::Stage.closed };
            map(filter(events, |e| e.from == "app.caller"), |e| e.data.message) ==
                if case.fault == AdmissionFault.attach { [] } else { mcp::opening(params.version) +
                    if case.fault == AdmissionFault.catalog || case.fault == AdmissionFault.binding { [] }
                    else { [mcp::Message {id: 2, version: params.version, request: mcp::Request.list}] }
                };
        }
    }

    /// MCP 2025-06-18 Transports, Disconnection. MCP 2026-07-28 Cancellation and Tools execution errors.
    #[cases([
        {ending: InterruptedRead.disconnect, params: {version: mcp::Version.initialize, channel: mcp::Transport.stdio}},
        {ending: InterruptedRead.cancel}, {ending: InterruptedRead.unreachable}, {ending: InterruptedRead.error},
        {ending: InterruptedRead.expiredBinding}, {ending: InterruptedRead.expiredResult, params: {before: 6}},
        {ending: InterruptedRead.expiredCancel, params: {before: 6}},
    ])]
    scenario stoppedAfterCall {
        step publish();
        step app.bot.begin();
        step app.bot.offerRoutes();
        step app.bot.allowModel(turn: 1);
        step app.bot.send(turn: 1);
        step app.bot.bill(turn: 1, units: 4);
        step app.bot.call(issue: 42);
        step attach("provider", 4);
        step list(4);
        step send(5);
        step cancel(6) when case.ending == InterruptedRead.cancel;
        step returnIssue(23, 42) when case.ending == InterruptedRead.cancel refused(stale);
        step app.withdraw() when case.ending == InterruptedRead.cancel refused(closed);
        step server.revoke() when case.ending == InterruptedRead.unreachable;
        step cancel(6) when case.ending == InterruptedRead.unreachable refused(denied);
        step cancel(6) when case.ending == InterruptedRead.expiredCancel refused(revoked);
        step fail() when case.ending == InterruptedRead.error;
        step collect(23, 6) when case.ending == InterruptedRead.error refused(invalid);
        step returnIssue(23, 42) when case.ending == InterruptedRead.expiredBinding || case.ending == InterruptedRead.expiredResult;
        step collect(23, 30) when case.ending == InterruptedRead.expiredBinding refused(stale);
        step collect(23, 6) when case.ending == InterruptedRead.expiredResult refused(revoked);
        step app.withdraw() when case.ending != InterruptedRead.cancel;
        step returnIssue(23, 42) when case.ending == InterruptedRead.disconnect refused(unexpected);
        step collect(23, 6) refused(closed);
        step app.bot.usage() expect { result.spent == 4 && result.reserved == 0; };
        step app.bot.transmitted() expect { result.requests == 1 && result.issues == 1 && result.orders == 0; };
        expect {
            parts.server.calls == 1 && parts.app.withdrawn && !parts.app.returned && parts.app.let.stage == mcp::Stage.closed;
            !any(events, |e| e.event == "Observed");
            map(filter(events, |e| e.event == "Cancelled"), |e| e.data.token) ==
                if case.ending == InterruptedRead.cancel || case.ending == InterruptedRead.unreachable { [3] } else { [] };
            map(filter(events, |e| e.from == "app.caller"), |e| e.data.message) == throughCall(params.version) + if case.ending == InterruptedRead.cancel {
                [mcp::Message {id: null, version: params.version, request: mcp::Request.cancel(3)}]
            } else { [] };
        }
    }
}
