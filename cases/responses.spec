systems 2

package native;

use agentic-sdk;
use openrouter;

extend system NativeLoop {
    operation firstBill(run: agentic-sdk::RunId) {
        let id = agentic-sdk::AttemptId {run: run, turn: 1, number: 1};
        emit Usage {
            binding: modelFor(id, agentic-sdk::RouteTier.primary, 11), provider: providerName(agentic-sdk::RouteTier.primary),
            charge: charge(id, agentic-sdk::RouteTier.primary, 3),
        };
        update {};
    }

    operation reserveFor(turn: agentic-sdk::Turn, at: agentic-sdk::TimePoint) {
        require identity != null else unclaimed;
        emit Reserved {run: identity, forTurn: turn, offers: routes(), at: at};
        update {};
    }

    operation prepareFor(at: agentic-sdk::TimePoint) {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Prepared {binding: modelFor(reservation.id, reservation.route, 11), at: at};
        update {};
    }

    operation sendAt(at: agentic-sdk::TimePoint) {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Sent {id: reservation.id, revision: 7, at: at};
        update {};
    }

    /// Deliver the original peer response even after the session has given up its local reservation.
    operation requestIssue(at: agentic-sdk::TimePoint) {
        let reservation: agentic-sdk::BudgetReservation? = parts.router.pending;
        let binding: agentic-sdk::EndpointBinding? = parts.router.binding;
        require reservation != null && binding != null else missing;
        emit Reply {
            binding: binding, at: at,
            reply: proposal(reservation.id, "c1", agentic-sdk::Read.issue(42)),
        };
        update {};
    }

    operation inspectIssue(at: agentic-sdk::TimePoint) {
        let pending: agentic-sdk::ToolIntent? = parts.session.pending;
        require pending != null else closed;
        let binding = agentic-sdk::EndpointBinding {id: pending.id, generation: 23, usable: true, expires: 30, purpose: agentic-sdk::BindingPurpose.read(issueGrant(7))};
        emit Checked {binding: binding, at: at};
        emit ReadRequested {id: pending.id, call: "c1", current: issueGrant(7), at: at};
        update {};
    }

    operation statusReceived(at: agentic-sdk::TimePoint) {
        let pending: agentic-sdk::ToolIntent? = parts.broker.pending;
        let binding: agentic-sdk::EndpointBinding? = parts.broker.binding;
        require pending != null && binding != null else missing;
        emit Answered {
            binding: binding, at: at,
            receipt: observed(pending.id, "c1", issueGrant(7), agentic-sdk::Projection.accepted, agentic-sdk::LookupResult.issue(agentic-sdk::IssueStatus.open)),
        };
        update {};
    }

    operation answerAt(at: agentic-sdk::TimePoint) {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Reply {
            binding: modelFor(reservation.id, reservation.route, 11), at: at,
            reply: answer(reservation.id, "Issue 42 is open."),
        };
        update {};
    }
}
