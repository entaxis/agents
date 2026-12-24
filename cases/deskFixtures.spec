systems 2

package desk;

use agentic-sdk;
use inbound;

fn createReceipt(outcome: agentic-sdk::TicketOutcome) -> agentic-sdk::TicketReceipt {
    result(support(), creation("OPS", agentic-sdk::IssueKind.bug), outcome)
}

fn creation(project: agentic-sdk::ProjectKey, kind: agentic-sdk::IssueKind) -> agentic-sdk::Action {
    agentic-sdk::Action.create(agentic-sdk::Creation {project: project, draft: draft(kind)})
}

fn draft(kind: agentic-sdk::IssueKind) -> agentic-sdk::Draft {
    agentic-sdk::Draft {source: ticket(7), kind: kind}
}

fn gate(binding: agentic-sdk::TicketBinding, action: agentic-sdk::Action, allow: Bool) -> agentic-sdk::TicketReview {
    let scope = agentic-sdk::context(snapshot(1), "E1", "triage", 7, 1, binding);
    agentic-sdk::TicketReview {intent: agentic-sdk::intent(scope, action), allowed: allow, expires: 5}
}

fn incoming() -> agentic-sdk::Mention {
    inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", "10.100")
}

fn issue(project: agentic-sdk::ProjectKey, number: agentic-sdk::IssueNumber) -> agentic-sdk::IssueRef {
    agentic-sdk::IssueRef {project: project, number: number}
}

fn policy(rights: List<agentic-sdk::Right>) -> agentic-sdk::TicketBinding {
    agentic-sdk::TicketBinding {revision: 9, project: "OPS", ticket: 7, template: 2, expires: 40, rights: rights}
}

fn projection(status: agentic-sdk::IssueStatus) -> agentic-sdk::Issue {
    agentic-sdk::Issue {reference: issue("OPS", 42), status: status}
}

fn readOnly() -> agentic-sdk::TicketBinding {
    policy([agentic-sdk::Right.ticketRead, agentic-sdk::Right.issueRead])
}

fn replyTo(root: agentic-sdk::Timestamp, status: agentic-sdk::IssueStatus) -> agentic-sdk::Action {
    let destination = agentic-sdk::Thread {workspace: "T1", channel: "C1", root: root, source: "10.200"};
    agentic-sdk::Action.post(agentic-sdk::TicketReply {destination: destination, issue: projection(status)})
}

fn result(binding: agentic-sdk::TicketBinding, action: agentic-sdk::Action, outcome: agentic-sdk::TicketOutcome) -> agentic-sdk::TicketReceipt {
    agentic-sdk::TicketReceipt {intent: gate(binding, action, true).intent, outcome: outcome}
}

fn snapshot(generation: agentic-sdk::Epoch) -> agentic-sdk::Snapshot {
    let entry = agentic-sdk::InboundEntry {message: incoming(), position: 1, run: agentic-sdk::route_run_id(inbound::support(), incoming())};
    let claim = agentic-sdk::InboundLease {event: "E1", worker: if generation == 1 { "triage" } else { "other" }, generation: generation, expires: 1 + generation * 5};
    agentic-sdk::Snapshot {
        subscription: inbound::support(), entries: [entry], claims: [claim], results: [], clock: 1 + (generation - 1) * 5, expired: generation - 1, revoked: false,
    }
}

fn support() -> agentic-sdk::TicketBinding {
    policy([agentic-sdk::Right.ticketRead, agentic-sdk::Right.issueRead, agentic-sdk::Right.issueDraft, agentic-sdk::Right.replyDraft, agentic-sdk::Right.issueReconcile, agentic-sdk::Right.replyReconcile])
}

fn ticket(number: agentic-sdk::TicketNumber) -> agentic-sdk::Ticket {
    agentic-sdk::Ticket {number: number, status: agentic-sdk::TicketStatus.open, subject: agentic-sdk::Subject.outage}
}

fn approval() -> agentic-sdk::TicketReview {
    gate(support(), creation("OPS", agentic-sdk::IssueKind.bug), true)
}

fn receiptFor(number: agentic-sdk::IssueNumber) -> agentic-sdk::TicketReceipt {
    createReceipt(agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.created(issue("OPS", number))))
}
