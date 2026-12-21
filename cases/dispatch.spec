systems 2

use desk;
use inbound;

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
        emit Receive when state.phase == 0;
        emit Grant when state.phase == 1;
        emit Draft when state.phase == 2;
        emit Decide {allowed: true} when state.phase == 3;
        emit Issue when state.phase == 4;
        emit Timeout when state.phase == 5;
        emit Withdraw when state.phase == 6;
        emit Return when state.phase == 7;
        emit Audit when state.phase == 8;
        update { phase: if state.phase < 9 { state.phase + 1 } else { state.phase } };
    }
}

extend system EscalationCase {
    event Withdrawn { revision: inbound::Revision; }
    event Accounted { issue: desk::EffectId; reply: desk::EffectId; }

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
        require parts.escalation.stage == desk::Stage.confirmed && parts.conversation.stage == desk::Stage.confirmed
            && parts.escalation.let.newIssue == desk::issue("OPS", 43) && parts.conversation.let.sent == "10.300" else mismatch;
        emit Accounted {issue: parts.escalation.request.id, reply: parts.conversation.request.id};
        update {};
    }
}

instance delivery {
    system: DispatchExample;
}
