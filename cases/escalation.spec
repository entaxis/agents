systems 2

use agents;
use desk;
use inbound;

struct DeskResult {
    issue: desk::Stage;
    reply: desk::Stage;
    creates: Int;
    posts: Int;
    distinct: Bool;
    created: agents::IssueNumber?;
    sent: inbound::Timestamp?;
}

/// A durable mention authorizes one worker. The two proposals use separate bindings.
/// Decisions, receipts and readbacks are recorded fixtures from the trusted owner.
system EscalationCase {
    part inbox: inbound::MentionInbox { notify: true };
    part worker: desk::Client {};
    part escalation: desk::Desk {};
    part conversation: desk::Desk {};
    part successor: desk::Desk {};
    part outbox: desk::Outbox { subscription: inbound::support() };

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

    let issueRights: desk::Binding = desk::policy([desk::Right.ticketRead, desk::Right.issueDraft, desk::Right.issueReconcile]);
    let replyRights: desk::Binding = desk::policy([desk::Right.issueRead, desk::Right.replyDraft, desk::Right.replyReconcile]);
    let create: desk::Action = desk::creation("OPS", desk::IssueKind.bug);
    let response: desk::Action = desk::replyTo("10.100", agents::IssueStatus.open);

    event Installed { subscription: inbound::Subscription; }
    event Delivered { tenant: inbound::Tenant; app: String; installation: String; revision: inbound::Revision; message: inbound::Mention; }
    event Claimed { event: inbound::EventId; root: inbound::Timestamp; revision: inbound::Revision; worker: inbound::Worker; at: inbound::Instant; }
    event IssueBound { snapshot: inbound::Snapshot; event: inbound::EventId; worker: inbound::Worker; revision: inbound::Revision; binding: desk::Binding; at: inbound::Instant; }
    event ReplyBound { snapshot: inbound::Snapshot; event: inbound::EventId; worker: inbound::Worker; revision: inbound::Revision; binding: desk::Binding; at: inbound::Instant; }
    event TicketRead { tenant: inbound::Tenant; revision: inbound::Revision; ticket: desk::Ticket; }
    event IssueRead { tenant: inbound::Tenant; revision: inbound::Revision; issue: desk::Issue; }
    event Escalate { source: desk::Ticket; kind: desk::IssueKind; }
    event Answer { issue: desk::Issue; }
    event IssueReview { review: desk::Review; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }
    event ReplyReview { review: desk::Review; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }
    event Issuing { id: desk::EffectId; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }
    event IssueLost { receipt: desk::Receipt; }
    event ReplyLost { receipt: desk::Receipt; }
    event JiraReturned { receipt: desk::Receipt; }
    event ReplyReturned { receipt: desk::Receipt; }
    event ClaimedAgain { snapshot: inbound::Snapshot; event: inbound::EventId; worker: inbound::Worker; revision: inbound::Revision; binding: desk::Binding; at: inbound::Instant; }
    event Reread { tenant: inbound::Tenant; revision: inbound::Revision; ticket: desk::Ticket; }
    event Resubmit { draft: desk::Draft; }
    event ApprovedAgain { review: desk::Review; snapshot: inbound::Snapshot; binding: desk::Binding; at: inbound::Instant; }
    event IssueFound { receipt: desk::Receipt; binding: desk::Binding; at: inbound::Instant; }
    event ReplyFound { receipt: desk::Receipt; binding: desk::Binding; at: inbound::Instant; }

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
        emit IssueRead {tenant: 8, revision: 9, issue: desk::projection(agents::IssueStatus.open)};
        update {};
    }

    operation propose() {
        emit Escalate {source: desk::ticket(7), kind: desk::IssueKind.bug};
        emit Answer {issue: desk::projection(agents::IssueStatus.open)};
        update {};
    }

    operation review(allowed: Bool) {
        emit IssueReview {review: desk::gate(issueRights, create, allowed), snapshot: parts.inbox.let.snapshot, binding: issueRights, at: 2};
        emit ReplyReview {review: desk::gate(replyRights, response, allowed), snapshot: parts.inbox.let.snapshot, binding: replyRights, at: 2};
        update {};
    }

    operation issue() {
        let issue: desk::Intent? = parts.escalation.request;
        let reply: desk::Intent? = parts.conversation.request;
        require issue != null && reply != null else missing;
        emit Issuing {id: issue.id, snapshot: parts.inbox.let.snapshot, binding: issueRights, at: 2};
        emit Issuing {id: reply.id, snapshot: parts.inbox.let.snapshot, binding: replyRights, at: 2};
        update {};
    }

    operation loseReceipts() {
        emit IssueLost {receipt: desk::result(issueRights, create, desk::Outcome.unknown)};
        emit ReplyLost {receipt: desk::result(replyRights, response, desk::Outcome.unknown)};
        update {};
    }

    operation reconcile() {
        emit IssueFound {receipt: desk::result(issueRights, create, desk::Outcome.success(desk::Proof.created(desk::issue("OPS", 43)))), binding: issueRights, at: 3};
        emit ReplyFound {receipt: desk::result(replyRights, response, desk::Outcome.success(desk::Proof.posted("10.300"))), binding: replyRights, at: 3};
        update {};
    }

    operation lateReturns() {
        emit JiraReturned {receipt: desk::result(issueRights, create, desk::Outcome.success(desk::Proof.created(desk::issue("OPS", 43))))};
        emit ReplyReturned {receipt: desk::result(replyRights, response, desk::Outcome.success(desk::Proof.posted("10.300")))};
        update {};
    }

    operation reassign() {
        emit ClaimedAgain {snapshot: parts.inbox.let.snapshot, event: "E1", worker: "other", revision: 7, binding: issueRights, at: 6};
        emit Reread {tenant: 8, revision: 9, ticket: desk::ticket(7)};
        emit Resubmit {draft: desk::draft(desk::IssueKind.bug)};
        update {};
    }

    operation approveAgain() {
        let request: desk::Intent? = parts.successor.request;
        require request != null && request.scope.generation == 2 && request.scope.expires == 11 else missing;
        emit ApprovedAgain {
            review: desk::Review {intent: request, allowed: true, expires: 10},
            snapshot: parts.inbox.let.snapshot, binding: issueRights, at: 7,
        };
        update {};
    }

    query reassignment() -> Bool {
        parts.escalation.revoked && parts.conversation.revoked && !parts.successor.revoked
            && parts.successor.stage == desk::Stage.proposed && parts.successor.handoffs == 0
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
