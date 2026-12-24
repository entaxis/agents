systems 2

/// Exercise the generated controller with typed observations. The driver has no transport.
system ProviderCase {
    part host: agentic-sdk::NativeSession {
        needs: native::testPolicy(), max_turns: 3, grants: [native::issueGrant(7), native::orderGrant()],
    };

    event Offers { run: agentic-sdk::RunId; forTurn: agentic-sdk::Turn; offers: List<agentic-sdk::Offer>; at: agentic-sdk::TimePoint; }
    event Send { id: agentic-sdk::AttemptId; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }
    event Missing { id: agentic-sdk::AttemptId; }
    event Billed { charge: agentic-sdk::Charge; }
    event Reply { reply: agentic-sdk::ModelCompletion; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }
    event Read { id: agentic-sdk::AttemptId; call: agentic-sdk::FunctionId; current: agentic-sdk::AccessGrant; at: agentic-sdk::TimePoint; }
    event Observed { receipt: agentic-sdk::ToolReceipt; at: agentic-sdk::TimePoint; }

    deliver {
        Offers: [host.reserve];
        Send: [host.sendModel];
        Missing: [host.missingCharge];
        Billed: [host.settle];
        Reply: [host.receive];
        Read: [host.sendRead];
        Observed: [host.observe];
    }

    operation offer(turn: agentic-sdk::Turn, at: agentic-sdk::TimePoint) {
        emit Offers {run: "r", forTurn: turn, offers: native::routes(), at: at};
        update {};
    }

    operation send(turn: agentic-sdk::Turn, at: agentic-sdk::TimePoint) {
        emit Send {id: native::attempt(turn, turn), revision: 7, at: at};
        update {};
    }

    operation missing() {
        emit Missing {id: native::attempt(1, 1)};
        update {};
    }

    operation billed(turn: agentic-sdk::Turn, route: agentic-sdk::RouteTier, units: agentic-sdk::CostUnits) {
        emit Billed {charge: native::charge(native::attempt(turn, turn), route, units)};
        update {};
    }

    operation propose(issue: agentic-sdk::IssueNumber) {
        emit Reply {reply: native::proposal(native::attempt(1, 1), "c1", agentic-sdk::Read.issue(issue)), revision: 7, at: 4};
        update {};
    }

    operation issue() {
        emit Read {id: native::attempt(1, 1), call: "c1", current: native::issueGrant(7), at: 5};
        update {};
    }

    operation receive(call: agentic-sdk::FunctionId, revision: agentic-sdk::PolicyRevision, status: agentic-sdk::IssueStatus) {
        emit Observed {
            receipt: native::observed(native::attempt(1, 1), call, native::issueGrant(revision),
                agentic-sdk::Projection.accepted, agentic-sdk::LookupResult.issue(status)),
            at: 6,
        };
        update {};
    }

    operation answer() {
        emit Reply {reply: native::answer(native::attempt(2, 2), "Issue 42 is open."), revision: 7, at: 9};
        update {};
    }
}

instance gateway {
    system: ProviderCase;
}
