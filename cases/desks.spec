systems 2

package desk;

use agents;
use inbound;

fn policy(rights: List<Right>) -> Binding {
    Binding {revision: 9, project: "OPS", ticket: 7, template: 2, expires: 40, rights: rights}
}

fn support() -> Binding {
    policy([Right.ticketRead, Right.issueRead, Right.issueDraft, Right.replyDraft, Right.issueReconcile, Right.replyReconcile])
}

fn incoming() -> inbound::Mention {
    inbound::mention("E1", "U1", inbound::Origin.member, "10.200", "10.100")
}

fn snapshot(generation: inbound::Epoch) -> inbound::Snapshot {
    let entry = inbound::Entry {message: incoming(), position: 1, run: inbound::runId(inbound::support(), incoming())};
    let claim = inbound::Lease {event: "E1", worker: if generation == 1 { "triage" } else { "other" }, generation: generation, expires: 1 + generation * 5};
    inbound::Snapshot {
        subscription: inbound::support(), entries: [entry], claims: [claim], results: [], clock: 1 + (generation - 1) * 5, expired: generation - 1, revoked: false,
    }
}

fn ticket(number: TicketNumber) -> Ticket {
    Ticket {number: number, status: TicketStatus.open, subject: Subject.outage}
}

fn issue(project: ProjectKey, number: agents::IssueNumber) -> IssueRef {
    IssueRef {project: project, number: number}
}

fn projection(status: agents::IssueStatus) -> Issue {
    Issue {reference: issue("OPS", 42), status: status}
}

fn draft(kind: IssueKind) -> Draft {
    Draft {source: ticket(7), kind: kind}
}

fn creation(project: ProjectKey, kind: IssueKind) -> Action {
    Action.create(Creation {project: project, draft: draft(kind)})
}

fn replyTo(root: inbound::Timestamp, status: agents::IssueStatus) -> Action {
    let destination = Thread {workspace: "T1", channel: "C1", root: root, source: "10.200"};
    Action.post(Reply {destination: destination, issue: projection(status)})
}

fn gate(binding: Binding, action: Action, allow: Bool) -> Review {
    let scope = context(snapshot(1), "E1", "triage", 7, 1, binding);
    Review {intent: intent(scope, action), allowed: allow, expires: 5}
}

fn result(binding: Binding, action: Action, outcome: Outcome) -> Receipt {
    Receipt {intent: gate(binding, action, true).intent, outcome: outcome}
}

fn createReceipt(outcome: Outcome) -> Receipt {
    result(support(), creation("OPS", IssueKind.bug), outcome)
}

fn replyReceipt(outcome: Outcome) -> Receipt {
    result(support(), replyTo("10.100", agents::IssueStatus.open), outcome)
}

fn readOnly() -> Binding {
    policy([Right.ticketRead, Right.issueRead])
}

fn noReadback() -> Binding {
    policy([Right.issueRead, Right.replyDraft])
}

extend system Desk {
    scenario readOnly {
        step bind(snapshot(1), "E1", "other", 7, readOnly(), 1) refused(denied);
        step bind(snapshot(1), "E1", "triage", 8, readOnly(), 1) refused(denied);
        step bind(snapshot(1), "E1", "triage", 7, readOnly(), 6) refused(denied);
        step bind(snapshot(1), "E1", "triage", 7, readOnly(), 1);
        step read_ticket(7) refused(unavailable);
        step read_issue(issue("OPS", 42)) refused(unavailable);
        step ticketRead(9, 9, ticket(7)) refused(denied);
        step ticketRead(8, 8, ticket(7)) refused(denied);
        step ticketRead(8, 9, ticket(8)) refused(denied);
        step ticketRead(8, 9, ticket(7));
        step issueRead(8, 9, Issue {reference: issue("DEV", 42), status: agents::IssueStatus.open}) refused(denied);
        step issueRead(8, 9, projection(agents::IssueStatus.open));
        step read_ticket(8) refused(denied);
        step read_issue(issue("OPS", 41)) refused(denied);
        step read_ticket(7);
        step read_issue(issue("OPS", 42));
        step create_issue(draft(IssueKind.bug)) refused(denied);
        step reply(projection(agents::IssueStatus.open)) refused(denied);
        step advance(6);
        step read_ticket(7) refused(denied);
        step read_issue(issue("OPS", 42)) refused(denied);
        expect { state.stage == Stage.fresh; state.handoffs == 0; request == null; }
    }

    scenario issueGate {
        step bind(snapshot(1), "E1", "triage", 7, support(), 1);
        step create_issue(draft(IssueKind.bug)) refused(missing);
        step ticketRead(8, 9, ticket(7));
        step create_issue(draft(IssueKind.bug));
        step create_issue(draft(IssueKind.task)) refused(conflict);
        step observed(createReceipt(Outcome.success(Proof.created(issue("OPS", 43))))) refused(closed);
        step reviewed(gate(support(), creation("DEV", IssueKind.bug), true), snapshot(1), support(), 2) refused(mismatch);
        step reviewed(gate(support(), creation("OPS", IssueKind.task), true), snapshot(1), support(), 2) refused(mismatch);
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(1), readOnly(), 2) refused(stale);
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(2), support(), 2) refused(stale);
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(1), support(), 5) refused(stale);
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(1), support(), 2);
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(1), support(), 2) refused(closed);
        step observed(createReceipt(Outcome.success(Proof.created(issue("OPS", 42))))) refused(mismatch);
        step observed(createReceipt(Outcome.success(Proof.created(issue("DEV", 43))))) refused(mismatch);
        step observed(createReceipt(Outcome.success(Proof.posted("10.400")))) refused(mismatch);
        step observed(createReceipt(Outcome.unknown));
        step created_issue() refused(unresolved);
        step create_issue(draft(IssueKind.bug));
        step create_issue(draft(IssueKind.task)) refused(conflict);
        step observed(createReceipt(Outcome.success(Proof.created(issue("OPS", 43))))) refused(closed);
        step reconciled(createReceipt(Outcome.failed), support(), 3) refused(mismatch);
        step reconciled(createReceipt(Outcome.success(Proof.created(issue("OPS", 43)))), readOnly(), 3) refused(denied);
        step reconciled(createReceipt(Outcome.success(Proof.created(issue("OPS", 43)))), support(), 3);
        step reconciled(createReceipt(Outcome.success(Proof.created(issue("OPS", 43)))), support(), 3);
        step observed(createReceipt(Outcome.unknown));
        step created_issue();
        step read_issue(issue("OPS", 43)) refused(denied);
        expect { state.stage == Stage.confirmed; state.handoffs == 1; newIssue == issue("OPS", 43); sent == null; }
    }

    scenario threadGate {
        step bind(snapshot(1), "E1", "triage", 7, support(), 1);
        step issueRead(8, 9, projection(agents::IssueStatus.open));
        step reply(projection(agents::IssueStatus.closed)) refused(missing);
        step reply(projection(agents::IssueStatus.open));
        step reviewed(gate(support(), replyTo("10.200", agents::IssueStatus.open), true), snapshot(1), support(), 2) refused(mismatch);
        step reviewed(gate(support(), replyTo("10.100", agents::IssueStatus.closed), true), snapshot(1), support(), 2) refused(mismatch);
        step reviewed(gate(support(), replyTo("10.100", agents::IssueStatus.open), true), snapshot(1), support(), 2);
        step observed(replyReceipt(Outcome.success(Proof.posted("9.999")))) refused(mismatch);
        step observed(replyReceipt(Outcome.success(Proof.posted("10.100")))) refused(mismatch);
        step observed(replyReceipt(Outcome.success(Proof.posted("10.199999999")))) refused(mismatch);
        step observed(replyReceipt(Outcome.success(Proof.posted("10.2")))) refused(mismatch);
        step observed(replyReceipt(Outcome.success(Proof.posted("010.200000000")))) refused(mismatch);
        step observed(replyReceipt(Outcome.success(Proof.posted("10.200")))) refused(mismatch);
        step observed(replyReceipt(Outcome.unknown));
        step posted() refused(unresolved);
        step reply(projection(agents::IssueStatus.open));
        step reconciled(replyReceipt(Outcome.success(Proof.posted("10.300"))), support(), 3);
        step posted();
        expect { state.stage == Stage.confirmed; state.handoffs == 1; sent == "10.300"; newIssue == null; }
    }

    scenario unresolved {
        step bind(snapshot(1), "E1", "triage", 7, noReadback(), 1);
        step issueRead(8, 9, projection(agents::IssueStatus.open));
        step reply(projection(agents::IssueStatus.open));
        step reviewed(gate(noReadback(), replyTo("10.100", agents::IssueStatus.open), true), snapshot(1), noReadback(), 2);
        step observed(result(noReadback(), replyTo("10.100", agents::IssueStatus.open), Outcome.unknown));
        step reconciled(result(noReadback(), replyTo("10.100", agents::IssueStatus.open), Outcome.success(Proof.posted("10.300"))), noReadback(), 3) refused(denied);
        step reviewed(gate(noReadback(), replyTo("10.100", agents::IssueStatus.open), true), snapshot(1), noReadback(), 3) refused(closed);
        expect { state.stage == Stage.uncertain; state.handoffs == 1; sent == null; }
    }

    scenario revokedAfterDispatch {
        step bind(snapshot(1), "E1", "triage", 7, support(), 1);
        step ticketRead(8, 9, ticket(7));
        step create_issue(draft(IssueKind.bug));
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(1), support(), 2);
        step revoke();
        step observed(createReceipt(Outcome.success(Proof.created(issue("OPS", 43)))));
        step created_issue() refused(denied);
        step read_ticket(7) refused(denied);
        expect { state.stage == Stage.confirmed; state.handoffs == 1; newIssue == issue("OPS", 43); }
    }

    scenario declined {
        step bind(snapshot(1), "E1", "triage", 7, support(), 1);
        step ticketRead(8, 9, ticket(7));
        step create_issue(draft(IssueKind.bug));
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), false), snapshot(1), support(), 2);
        step reviewed(gate(support(), creation("OPS", IssueKind.bug), true), snapshot(1), support(), 3) refused(closed);
        step created_issue() refused(denied);
        expect { state.stage == Stage.declined; state.handoffs == 0; newIssue == null; }
    }
}
