systems 2

use agents;
use desk;
use inbound;

/// Two independent desks can propose the same logical effect.
/// The host must commit a single reservation across both lifetimes.
system Replacement {
    part first: desk::Desk {};
    part later: desk::Desk {};
    part outbox: desk::Outbox { subscription: inbound::support() };

    #[atomic(true)]
    link firstReservations: first.journal -> outbox.reservations {
        deliver first.Approved => outbox.reserve;
        deliver first.Restricted => outbox.restrict;
        deliver first.Recorded => outbox.record;
        deliver first.Returned => outbox.returned;
        deliver first.Confirmed => outbox.confirm;
    };

    #[atomic(true)]
    link laterReservations: later.journal -> outbox.reservations {
        deliver later.Approved => outbox.reserve;
        deliver later.Restricted => outbox.restrict;
        deliver later.Recorded => outbox.record;
        deliver later.Returned => outbox.returned;
        deliver later.Confirmed => outbox.confirm;
    };

    event Given {
        snapshot: inbound::Snapshot;
        event: inbound::EventId;
        worker: inbound::Worker;
        revision: inbound::Revision;
        binding: desk::Binding;
        at: inbound::Instant;
    }
    event Loaded { tenant: inbound::Tenant; revision: inbound::Revision; ticket: desk::Ticket; }
    event Proposed { draft: desk::Draft; }
    event Approved { review: desk::Review; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }
    event Repeated { review: desk::Review; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }

    deliver {
        Given: [first.bind, later.bind];
        Loaded: [first.ticketRead, later.ticketRead];
        Proposed: [first.create_issue, later.create_issue];
        Approved: [first.reviewed];
        Repeated: [later.reviewed];
        ForDelivery: [outbox.issue];
        Revoke: [first.revoke];
        Clock: [first.advance];
    }

    operation prepare() {
        emit Given {snapshot: desk::snapshot(1), event: "E1", worker: "triage", revision: 7, binding: desk::support(), at: 1};
        emit Loaded {tenant: 8, revision: 9, ticket: desk::ticket(7)};
        emit Proposed {draft: desk::draft(desk::IssueKind.bug)};
        update {};
    }

    operation approve() {
        emit Approved {
            review: desk::gate(desk::support(), desk::creation("OPS", desk::IssueKind.bug), true),
            snapshot: desk::snapshot(1), binding: desk::support(), at: 2,
        };
        update {};
    }

    operation retry() {
        emit Repeated {
            review: desk::gate(desk::support(), desk::creation("OPS", desk::IssueKind.bug), true),
            snapshot: desk::snapshot(1), binding: desk::support(), at: 3,
        };
        update {};
    }

    event ForDelivery { id: desk::EffectId; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }
    event Revoke {}
    event Clock { at: inbound::Instant; }

    operation issue(at: inbound::Instant) {
        let request: desk::Intent? = parts.first.request;
        require request != null else missing;
        emit ForDelivery {id: request.id, snapshot: desk::snapshot(1), binding: desk::support(), at: at};
        update {};
    }

    operation revoke() {
        emit Revoke;
        update {};
    }

    operation advance() {
        emit Clock {at: 4};
        update {};
    }

    scenario withdrawn {
        step prepare();
        step approve();
        step revoke();
        step issue(3) refused(denied);
        expect { len(parts.outbox.issued) == 0; }
    }

    scenario oldObservation {
        step prepare();
        step approve();
        step advance();
        step issue(3) refused(denied);
        step issue(4);
        expect { len(parts.outbox.issued) == 1; }
    }

    scenario acrossDesks {
        step prepare();
        step approve();
        step retry() refused(duplicate);
        expect {
            parts.first.handoffs == 1;
            parts.later.handoffs == 0;
            parts.later.stage == desk::Stage.proposed;
        }
    }
}

instance replacement {
    system: Replacement;
}
