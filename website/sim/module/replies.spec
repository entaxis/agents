systems 2

package native;

use agents;

extend system NativeLoop {
    /// The recorded proposal with a different issue. The grant covers issue 42 only.
    operation requestOther(at: Instant) {
        let reservation: Reservation? = parts.router.pending;
        let binding: Binding? = parts.router.binding;
        require reservation != null && binding != null else missing;
        emit Reply {
            binding: binding, at: at,
            reply: proposal(reservation.id, "c1", Read.issue(43)),
        };
        update {};
    }

    /// One recorded offer. The second provider is the one with a price of 4 units.
    operation offerPrice(turn: agents::Turn, price: Units?, at: Instant) {
        require identity != null else unclaimed;
        let route = if price == 4 { Route.secondary } else { Route.primary };
        let ceiling = if price == null { Ceiling.unknown } else { Ceiling.guaranteed(price) };
        emit Reserved {run: identity, forTurn: turn, offers: [offer(route, ceiling, true)], at: at};
        update {};
    }

    /// The provider answers without a charge.
    operation chargeMissing() {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null else closed;
        emit Absent {id: reservation.id};
        update {};
    }
}
