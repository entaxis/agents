systems 2

package native;

use agents;

extend system NativeLoop {
    operation firstBill(run: agents::RunId) {
        let id = AttemptId {run: run, turn: 1, number: 1};
        emit Usage {
            binding: modelFor(id, Route.primary, 11), provider: providerName(Route.primary),
            charge: charge(id, Route.primary, 3),
        };
        update {};
    }

    operation reserveFor(turn: agents::Turn, at: Instant) {
        require identity != null else unclaimed;
        emit Reserved {run: identity, forTurn: turn, offers: routes(), at: at};
        update {};
    }

    operation prepareFor(at: Instant) {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Prepared {binding: modelFor(reservation.id, reservation.route, 11), at: at};
        update {};
    }

    operation sendAt(at: Instant) {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Sent {id: reservation.id, revision: 7, at: at};
        update {};
    }

    /// Deliver the original peer response even after the session has given up its local reservation.
    operation requestIssue(at: Instant) {
        let reservation: Reservation? = parts.router.pending;
        let binding: Binding? = parts.router.binding;
        require reservation != null && binding != null else missing;
        emit Reply {
            binding: binding, at: at,
            reply: proposal(reservation.id, "c1", Read.issue(42)),
        };
        update {};
    }

    operation inspectIssue(at: Instant) {
        let pending: ToolIntent? = parts.session.pending;
        require pending != null else closed;
        let binding = Binding {id: pending.id, generation: 23, usable: true, expires: 30, purpose: Purpose.read(issueGrant(7))};
        emit Checked {binding: binding, at: at};
        emit ReadRequested {id: pending.id, call: "c1", current: issueGrant(7), at: at};
        update {};
    }

    operation statusReceived(at: Instant) {
        let pending: ToolIntent? = parts.broker.pending;
        let binding: Binding? = parts.broker.binding;
        require pending != null && binding != null else missing;
        emit Answered {
            binding: binding, at: at,
            receipt: observed(pending.id, "c1", issueGrant(7), Projection.accepted, Result.issue(agents::IssueStatus.open)),
        };
        update {};
    }

    operation answerAt(at: Instant) {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Reply {
            binding: modelFor(reservation.id, reservation.route, 11), at: at,
            reply: answer(reservation.id, "Issue 42 is open."),
        };
        update {};
    }
}
