systems 2

/// Two independent desks can propose the same logical effect.
/// The host must commit a single reservation across both lifetimes.
system Replacement {
    part first: agentic-sdk::Desk {};
    part later: agentic-sdk::Desk {};
    part outbox: agentic-sdk::Outbox { subscription: inbound::support() };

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
        snapshot: agentic-sdk::Snapshot;
        event: agentic-sdk::EventId;
        worker: agentic-sdk::InboundWorker;
        revision: agentic-sdk::InboundRevision;
        binding: agentic-sdk::TicketBinding;
        at: agentic-sdk::InboundInstant;
    }
    event Loaded { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; ticket: agentic-sdk::Ticket; }
    event Proposed { draft: agentic-sdk::Draft; }
    event Approved { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Repeated { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }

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
        emit Proposed {draft: desk::draft(agentic-sdk::IssueKind.bug)};
        update {};
    }

    operation approve() {
        emit Approved {
            review: desk::gate(desk::support(), desk::creation("OPS", agentic-sdk::IssueKind.bug), true),
            snapshot: desk::snapshot(1), binding: desk::support(), at: 2,
        };
        update {};
    }

    operation retry() {
        emit Repeated {
            review: desk::gate(desk::support(), desk::creation("OPS", agentic-sdk::IssueKind.bug), true),
            snapshot: desk::snapshot(1), binding: desk::support(), at: 3,
        };
        update {};
    }

    event ForDelivery { id: agentic-sdk::EffectId; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Revoke {}
    event Clock { at: agentic-sdk::InboundInstant; }

    operation issue(at: agentic-sdk::InboundInstant) {
        let request: agentic-sdk::Intent? = parts.first.request;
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
            parts.later.stage == agentic-sdk::TicketStage.proposed;
        }
    }
}

instance replacement {
    system: Replacement;
}
