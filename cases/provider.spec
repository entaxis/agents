systems 2

use agents;
use native;

/// Exercise the generated controller with typed observations. The driver has no transport.
system ProviderCase {
    part host: native::NativeSession {
        needs: native::testPolicy(), maxTurns: 3, grants: [native::issueGrant(7), native::orderGrant()],
    };

    event Offers { run: agents::RunId; forTurn: agents::Turn; offers: List<native::Offer>; at: native::Instant; }
    event Send { id: native::AttemptId; revision: native::Revision; at: native::Instant; }
    event Missing { id: native::AttemptId; }
    event Billed { charge: native::Charge; }
    event Reply { reply: native::Completion; revision: native::Revision; at: native::Instant; }
    event Read { id: native::AttemptId; call: native::FunctionId; current: native::Grant; at: native::Instant; }
    event Observed { receipt: native::ToolReceipt; at: native::Instant; }

    deliver {
        Offers: [host.reserve];
        Send: [host.sendModel];
        Missing: [host.missingCharge];
        Billed: [host.settle];
        Reply: [host.receive];
        Read: [host.sendRead];
        Observed: [host.observe];
    }

    operation offer(turn: agents::Turn, at: native::Instant) {
        emit Offers {run: "r", forTurn: turn, offers: native::routes(), at: at};
        update {};
    }

    operation send(turn: agents::Turn, at: native::Instant) {
        emit Send {id: native::attempt(turn, turn), revision: 7, at: at};
        update {};
    }

    operation missing() {
        emit Missing {id: native::attempt(1, 1)};
        update {};
    }

    operation billed(turn: agents::Turn, route: native::Route, units: native::Units) {
        emit Billed {charge: native::charge(native::attempt(turn, turn), route, units)};
        update {};
    }

    operation propose(issue: agents::IssueNumber) {
        emit Reply {reply: native::proposal(native::attempt(1, 1), "c1", native::Read.issue(issue)), revision: 7, at: 4};
        update {};
    }

    operation issue() {
        emit Read {id: native::attempt(1, 1), call: "c1", current: native::issueGrant(7), at: 5};
        update {};
    }

    operation receive(call: native::FunctionId, revision: native::Revision, status: agents::IssueStatus) {
        emit Observed {
            receipt: native::observed(native::attempt(1, 1), call, native::issueGrant(revision),
                native::Projection.accepted, native::Result.issue(status)),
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
