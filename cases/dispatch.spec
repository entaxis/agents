systems 2

/// One operation per tick. The first process ends with both approved
/// attempts on disk and no returned evidence. Neither process sends a request.
system DispatchExample {
    params { period: Duration = 0.25; }
    part support: EscalationCase {};
    state {
        #[persistent(true)]
        phase: Int = 0;
    }

    invariant state.phase >= 0 && state.phase <= 9;

    event Receive {}
    event Grant {}
    event Draft {}
    event Decide { allowed: Bool; }
    event Issue {}
    event Timeout {}
    event Withdraw {}
    event Return {}
    event Audit {}

    deliver {
        Receive: [support.receive];
        Grant: [support.bind];
        Draft: [support.propose];
        Decide: [support.review];
        Issue: [support.issue];
        Timeout: [support.loseReceipts];
        Withdraw: [support.withdraw];
        Return: [support.lateReturns];
        Audit: [support.audit];
    }

    #[every(params.period)]
    operation advance() {
        require state.phase < 9 else done;
        emit Receive when state.phase == 0;
        emit Grant when state.phase == 1;
        emit Draft when state.phase == 2;
        emit Decide {allowed: true} when state.phase == 3;
        emit Issue when state.phase == 4;
        emit Timeout when state.phase == 5;
        emit Withdraw when state.phase == 6;
        emit Return when state.phase == 7;
        emit Audit when state.phase == 8;
        update { phase: state.phase + 1 };
    }

    scenario delayedEvidence {
        step support.outbox.totals() at 0.75 expect { result.reserved == 0; result.issued == 0; };
        step support.outbox.totals() at 1 expect { result.reserved == 2; result.issued == 0; };
        step support.outbox.totals() at 1.25 expect { result.issued == 2; result.unresolved == 2; result.withdrawn == 0; };
        step support.outbox.totals() at 1.5 expect { result.issued == 2; result.unresolved == 2; result.confirmed == 0; };
        step support.outbox.totals() at 1.75 expect { result.issued == 2; result.unresolved == 2; result.withdrawn == 2; };
        step support.outbox.totals() at 2 expect { result.unresolved == 0; result.confirmed == 2; result.withdrawn == 2; };
        step support.outbox.totals() at 2.25 expect {
            result.reserved == 2; result.issued == 2; result.unresolved == 0; result.confirmed == 2; result.withdrawn == 2;
        };
        step support.outbox.totals() at 2.5 expect { result.issued == 2; result.confirmed == 2; };
        expect { state.phase == 9; len(filter(events, |e| e.event == "Audit")) == 1; }
    }
}

extend system EscalationCase {
    event Withdrawn { revision: agentic-sdk::InboundRevision; }
    event Accounted { issue: agentic-sdk::EffectId; reply: agentic-sdk::EffectId; }

    deliver { Withdrawn: [inbox.revoke]; }

    operation withdraw() {
        emit Withdrawn {revision: 7};
        update {};
    }

    operation audit() {
        require parts.escalation.revoked && parts.conversation.revoked && !parts.escalation.let.ticketAccess
            && !parts.conversation.let.issueAccess && parts.outbox.disabled else active;
        require len(parts.outbox.issued) == 2 && len(parts.outbox.withdrawn) == 2
            && len(parts.outbox.observations) == 2 && len(parts.outbox.arrivals) == 2
            && len(parts.outbox.reconciled) == 0 && parts.outbox.let.verified == 2 else unresolved;
        require parts.escalation.stage == agentic-sdk::TicketStage.confirmed && parts.conversation.stage == agentic-sdk::TicketStage.confirmed
            && parts.escalation.let.newIssue == desk::issue("OPS", 43) && parts.conversation.let.sent == "10.300" else mismatch;
        emit Accounted {issue: parts.escalation.request.id, reply: parts.conversation.request.id};
        update {};
    }
}

instance delivery {
    system: DispatchExample;
}
