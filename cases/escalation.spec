systems 2

struct DeskResult {
    issue: agentic-sdk::TicketStage;
    reply: agentic-sdk::TicketStage;
    creates: Int;
    posts: Int;
    distinct: Bool;
    created: agentic-sdk::IssueNumber?;
    sent: agentic-sdk::Timestamp?;
}

/// A durable mention authorizes one worker. The two proposals use separate bindings.
/// Decisions, receipts and readbacks are recorded fixtures from the trusted owner.
system EscalationCase {
    part inbox: agentic-sdk::MentionInbox { notify: true };
    part worker: agentic-sdk::DeskClient {};
    part escalation: agentic-sdk::Desk {};
    part conversation: agentic-sdk::Desk {};
    part successor: agentic-sdk::Desk {};
    part outbox: agentic-sdk::Outbox { subscription: inbound::support() };

    #[atomic(true)]
    link escalationReservations: escalation.journal -> outbox.reservations {
        deliver escalation.Approved => outbox.reserve;
        deliver escalation.Restricted => outbox.restrict;
        deliver escalation.Recorded => outbox.record;
        deliver escalation.Returned => outbox.returned;
        deliver escalation.Confirmed => outbox.confirm;
    };

    #[atomic(true)]
    link conversationReservations: conversation.journal -> outbox.reservations {
        deliver conversation.Approved => outbox.reserve;
        deliver conversation.Restricted => outbox.restrict;
        deliver conversation.Recorded => outbox.record;
        deliver conversation.Returned => outbox.returned;
        deliver conversation.Confirmed => outbox.confirm;
    };

    #[atomic(true)]
    link successorReservations: successor.journal -> outbox.reservations {
        deliver successor.Approved => outbox.reserve;
        deliver successor.Restricted => outbox.restrict;
        deliver successor.Recorded => outbox.record;
        deliver successor.Returned => outbox.returned;
        deliver successor.Confirmed => outbox.confirm;
    };

    #[atomic(true), affects([conversation, successor, outbox])]
    link authorities: inbox.changes -> escalation.leases {
        deliver inbox.Changed => escalation.invalidate, conversation.invalidate, successor.invalidate, outbox.invalidate;
    };

    #[atomic(true)]
    link issues: worker.escalation -> escalation.drafts {
        deliver worker.Drafted => escalation.create_issue;
    };

    #[atomic(true)]
    link replies: worker.conversation -> conversation.replies {
        deliver worker.Answered => conversation.reply;
    };

    let issueRights: agentic-sdk::TicketBinding = desk::policy([agentic-sdk::Right.ticketRead, agentic-sdk::Right.issueDraft, agentic-sdk::Right.issueReconcile]);
    let replyRights: agentic-sdk::TicketBinding = desk::policy([agentic-sdk::Right.issueRead, agentic-sdk::Right.replyDraft, agentic-sdk::Right.replyReconcile]);
    let create: agentic-sdk::Action = desk::creation("OPS", agentic-sdk::IssueKind.bug);
    let response: agentic-sdk::Action = desk::replyTo("10.100", agentic-sdk::IssueStatus.open);

    event Installed { subscription: agentic-sdk::Subscription; }
    event Delivered { tenant: agentic-sdk::InboundTenant; app: String; installation: String; revision: agentic-sdk::InboundRevision; message: agentic-sdk::Mention; }
    event Claimed { event: agentic-sdk::EventId; root: agentic-sdk::Timestamp; revision: agentic-sdk::InboundRevision; worker: agentic-sdk::InboundWorker; at: agentic-sdk::InboundInstant; }
    event IssueBound { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event ReplyBound { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event TicketRead { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; ticket: agentic-sdk::Ticket; }
    event IssueRead { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; issue: agentic-sdk::Issue; }
    event Escalate { source: agentic-sdk::Ticket; kind: agentic-sdk::IssueKind; }
    event Answer { issue: agentic-sdk::Issue; }
    event IssueReview { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event ReplyReview { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Issuing { id: agentic-sdk::EffectId; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event IssueLost { receipt: agentic-sdk::TicketReceipt; }
    event ReplyLost { receipt: agentic-sdk::TicketReceipt; }
    event JiraReturned { receipt: agentic-sdk::TicketReceipt; }
    event ReplyReturned { receipt: agentic-sdk::TicketReceipt; }
    event ClaimedAgain { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Reread { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; ticket: agentic-sdk::Ticket; }
    event Resubmit { draft: agentic-sdk::Draft; }
    event ApprovedAgain { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event IssueFound { receipt: agentic-sdk::TicketReceipt; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event ReplyFound { receipt: agentic-sdk::TicketReceipt; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }

    deliver {
        Installed: [inbox.install];
        Delivered: [inbox.receive];
        Claimed: [inbox.claim];
        IssueBound: [escalation.bind];
        ReplyBound: [conversation.bind];
        TicketRead: [escalation.ticketRead];
        IssueRead: [conversation.issueRead];
        Escalate: [worker.escalate];
        Answer: [worker.answer];
        IssueReview: [escalation.reviewed];
        ReplyReview: [conversation.reviewed];
        Issuing: [outbox.issue];
        IssueLost: [escalation.observed];
        ReplyLost: [conversation.observed];
        JiraReturned: [escalation.returned];
        ReplyReturned: [conversation.returned];
        ClaimedAgain: [successor.bind];
        Reread: [successor.ticketRead];
        Resubmit: [successor.create_issue];
        ApprovedAgain: [successor.reviewed];
        IssueFound: [escalation.reconciled];
        ReplyFound: [conversation.reconciled];
    }

    operation receive() {
        emit Installed {subscription: inbound::support()};
        emit Delivered {tenant: 8, app: "A1", installation: "I1", revision: 7, message: desk::incoming()};
        emit Claimed {event: "E1", root: "10.100", revision: 7, worker: "triage", at: 1};
        update {};
    }

    operation bind() {
        emit IssueBound {snapshot: parts.inbox.let.snapshot, event: "E1", worker: "triage", revision: 7, binding: issueRights, at: 1};
        emit ReplyBound {snapshot: parts.inbox.let.snapshot, event: "E1", worker: "triage", revision: 7, binding: replyRights, at: 1};
        emit TicketRead {tenant: 8, revision: 9, ticket: desk::ticket(7)};
        emit IssueRead {tenant: 8, revision: 9, issue: desk::projection(agentic-sdk::IssueStatus.open)};
        update {};
    }

    operation propose() {
        emit Escalate {source: desk::ticket(7), kind: agentic-sdk::IssueKind.bug};
        emit Answer {issue: desk::projection(agentic-sdk::IssueStatus.open)};
        update {};
    }

    operation review(allowed: Bool) {
        emit IssueReview {review: desk::gate(issueRights, create, allowed), snapshot: parts.inbox.let.snapshot, binding: issueRights, at: 2};
        emit ReplyReview {review: desk::gate(replyRights, response, allowed), snapshot: parts.inbox.let.snapshot, binding: replyRights, at: 2};
        update {};
    }

    operation issue() {
        let issue: agentic-sdk::Intent? = parts.escalation.request;
        let reply: agentic-sdk::Intent? = parts.conversation.request;
        require issue != null && reply != null else missing;
        emit Issuing {id: issue.id, snapshot: parts.inbox.let.snapshot, binding: issueRights, at: 2};
        emit Issuing {id: reply.id, snapshot: parts.inbox.let.snapshot, binding: replyRights, at: 2};
        update {};
    }

    operation loseReceipts() {
        emit IssueLost {receipt: desk::result(issueRights, create, agentic-sdk::TicketOutcome.unknown)};
        emit ReplyLost {receipt: desk::result(replyRights, response, agentic-sdk::TicketOutcome.unknown)};
        update {};
    }

    operation reconcile() {
        emit IssueFound {receipt: desk::result(issueRights, create, agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.created(desk::issue("OPS", 43)))), binding: issueRights, at: 3};
        emit ReplyFound {receipt: desk::result(replyRights, response, agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.posted("10.300"))), binding: replyRights, at: 3};
        update {};
    }

    operation lateReturns() {
        emit JiraReturned {receipt: desk::result(issueRights, create, agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.created(desk::issue("OPS", 43))))};
        emit ReplyReturned {receipt: desk::result(replyRights, response, agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.posted("10.300")))};
        update {};
    }

    operation reassign() {
        emit ClaimedAgain {snapshot: parts.inbox.let.snapshot, event: "E1", worker: "other", revision: 7, binding: issueRights, at: 6};
        emit Reread {tenant: 8, revision: 9, ticket: desk::ticket(7)};
        emit Resubmit {draft: desk::draft(agentic-sdk::IssueKind.bug)};
        update {};
    }

    operation approveAgain() {
        let request: agentic-sdk::Intent? = parts.successor.request;
        require request != null && request.scope.generation == 2 && request.scope.expires == 11 else missing;
        emit ApprovedAgain {
            review: agentic-sdk::TicketReview {intent: request, allowed: true, expires: 10},
            snapshot: parts.inbox.let.snapshot, binding: issueRights, at: 7,
        };
        update {};
    }

    query reassignment() -> Bool {
        parts.escalation.revoked && parts.conversation.revoked && !parts.successor.revoked
            && parts.successor.stage == agentic-sdk::TicketStage.proposed && parts.successor.handoffs == 0
            && parts.successor.request.id == parts.escalation.request.id
            && parts.successor.request.scope.generation == 2
            && parts.escalation.arrival != null && parts.conversation.arrival != null
            && parts.escalation.reconciliation == null && parts.conversation.reconciliation == null
    }

    query withdrawal() -> Bool {
        parts.escalation.revoked && parts.conversation.revoked && !parts.escalation.let.ticketAccess && !parts.conversation.let.issueAccess
            && parts.escalation.handoffs == 0
            && parts.conversation.handoffs == 0 && parts.escalation.request == null && parts.conversation.request == null
    }

    query report() -> DeskResult {
        require parts.escalation.request != null && parts.conversation.request != null else missing;
        DeskResult {
            issue: parts.escalation.stage, reply: parts.conversation.stage,
            creates: parts.escalation.handoffs, posts: parts.conversation.handoffs,
            distinct: parts.escalation.request.scope.run == parts.conversation.request.scope.run
                && parts.escalation.request.id != parts.conversation.request.id,
            created: if parts.escalation.let.newIssue != null { parts.escalation.let.newIssue.number } else { null },
            sent: parts.conversation.let.sent,
        }
    }
}

instance escalation {
    system: EscalationCase;
}

instance declined {
    system: EscalationCase;
}

instance withdrawn {
    system: EscalationCase;
}

instance finished {
    system: EscalationCase;
}

instance taken {
    system: EscalationCase;
}

instance reclaimed {
    system: EscalationCase;
}
