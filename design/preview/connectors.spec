systems 2

package preview;

use agentic-sdk;

struct TicketRef {
    number: Int;
}

enum TicketStatus { newTicket, open, pending, onHold, solved, closed }

struct TicketSummary {
    ticket: TicketRef;
    status: TicketStatus;
    subject: String;
}

struct ProjectKey {
    key: String;
}

struct IssueRef {
    project: ProjectKey;
    number: Int;
}

struct IssueSummary {
    issue: IssueRef;
    status: agentic-sdk::IssueStatus;
}

enum IssueKind { bug, task }
enum DeskGrant { readTicket, readIssue, proposeIssue }

struct IssueDraft {
    source: TicketRef;
    kind: IssueKind;
    title: String;
}

/// A role can receive the read contracts independently of the write contract.
#[operations([read_ticket])]
#[signatures({
    read_ticket: {kind: query, input: {ticket: TicketRef}, returns: TicketSummary, refuses: [denied, unavailable]},
})]
contract TicketReader {}

#[operations([read_issue])]
#[signatures({
    read_issue: {kind: query, input: {issue: IssueRef}, returns: IssueSummary, refuses: [denied, unavailable]},
})]
contract IssueReader {}

#[operations([create_issue, created_issue])]
#[signatures({
    create_issue: {input: {draft: IssueDraft}, refuses: [denied, wrong-source, already-proposed, invalid-title]},
    created_issue: {kind: query, input: {}, returns: IssueRef, refuses: [denied, unresolved]},
})]
contract IssueWriter {}

struct CreateIntent {
    project: ProjectKey;
    draft: IssueDraft;
}

enum CreateOutcome { created(IssueRef), refused, unknown }

/// A single escalation. The accepted grant and provider observations come from trusted bindings.
/// No provider, credential, destination or approval field is available in the agent's draft.
system TicketDesk {
    params {
        grants: List<DeskGrant> = [];
        allowed: TicketRef = TicketRef {number: 7};
        project: ProjectKey = ProjectKey {key: "OPS"};
        existing: IssueRef? = null;
    }

    port tickets: offers TicketReader;
    port issues: offers IssueReader;
    port writer: offers IssueWriter;

    state {
        ticket: TicketSummary? = null;
        intent: CreateIntent? = null;
        reservation: String? = null;
        outcome: CreateOutcome? = null;
        observed: IssueSummary? = null;
    }

    let configured = trim(params.project.key) != "" && trim(params.project.key) == params.project.key;
    let canReadTicket = contains(params.grants, DeskGrant.readTicket) && params.allowed.number > 0;
    let canReadIssue = contains(params.grants, DeskGrant.readIssue) && configured;
    let canPropose = contains(params.grants, DeskGrant.proposeIssue) && configured;
    let issued = match state.outcome { CreateOutcome.created(issue) => issue, _ => null };
    invariant state.intent == null || state.intent.project == params.project && state.intent.draft.source == params.allowed;
    invariant state.outcome == null || state.reservation != null;
    invariant state.observed == null || state.observed.issue == params.existing || state.observed.issue == issued;

    operation ticketRead(summary: TicketSummary) {
        require canReadTicket else denied;
        require state.ticket == null else already-read;
        require summary.ticket == params.allowed, summary.ticket.number > 0 else outside-grant;
        require trim(summary.subject) != "" else invalid-reply;
        update { ticket: summary };
    }

    query read_ticket(ticket: TicketRef) -> TicketSummary {
        require canReadTicket, ticket == params.allowed else denied;
        require state.ticket != null else unavailable;
        state.ticket
    }

    // This starts a proposal. Reading the created reference requires an independent settlement.
    operation create_issue(draft: IssueDraft) {
        require canPropose else denied;
        require state.ticket != null, draft.source == state.ticket.ticket else wrong-source;
        require state.intent == null else already-proposed;
        require trim(draft.title) != "", len(draft.title) <= 120 else invalid-title;
        update { intent: CreateIntent {project: params.project, draft: draft} };
    }

    // Only the gate can attest to the approved intent. Reserve once before the outbound call.
    operation authorized(key: String, approved: CreateIntent) {
        require state.intent != null, state.intent == approved else different-intent;
        require state.reservation == null else already-reserved;
        require trim(key) != "" else invalid-key;
        update { reservation: key };
    }

    operation settled(key: String, outcome: CreateOutcome) {
        require state.reservation != null, key == state.reservation else no-reservation;
        require state.outcome == null else already-settled;
        require match outcome {
            CreateOutcome.created(issue) => issue.project == params.project && issue.number > 0,
            _ => true,
        } else wrong-project;
        update { outcome: outcome };
    }

    operation issueRead(summary: IssueSummary) {
        require canReadIssue else denied;
        require summary.issue.project == params.project, summary.issue.number > 0,
            summary.issue == issued || summary.issue == params.existing else wrong-issue;
        update { observed: summary };
    }

    query read_issue(issue: IssueRef) -> IssueSummary {
        require canReadIssue, issue.project == params.project, issue.number > 0,
            issue == issued || issue == params.existing else denied;
        require state.observed != null, state.observed.issue == issue else unavailable;
        state.observed
    }

    query created_issue() -> IssueRef {
        require canPropose, state.outcome != CreateOutcome.refused else denied;
        require issued != null else unresolved;
        issued
    }

    query receipt() -> String {
        require state.ticket != null, state.outcome != null || state.intent == null && state.observed != null else pending;
        "Zendesk  /  ticket " + str(state.ticket.ticket.number) + "\n"
            + "Jira     /  " + (if state.outcome == null {
                state.observed.issue.project.key + "-" + str(state.observed.issue.number) + " read without creating an issue"
            } else { match state.outcome {
                CreateOutcome.created(issue) => issue.project.key + "-" + str(issue.number)
                    + (if state.observed != null && state.observed.issue == issue { " read back" } else { " created" }),
                CreateOutcome.unknown => "unknown outcome, reconcile before retry",
                _ => "refused",
            } }) + "\n"
    }

    scenario escalate {
        given { params: {grants: [DeskGrant.readTicket, DeskGrant.readIssue, DeskGrant.proposeIssue]} }
        step read_ticket(TicketRef {number: 8}) refused(denied);
        step read_ticket(params.allowed) refused(unavailable);
        step ticketRead(TicketSummary {ticket: TicketRef {number: 8}, status: TicketStatus.open, subject: "Unrelated"}) refused(outside-grant);
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step read_ticket(params.allowed) expect { result.subject == "Retry failed"; result.status == TicketStatus.open; };
        step create_issue(IssueDraft {source: TicketRef {number: 8}, kind: IssueKind.bug, title: "Check retry behavior"}) refused(wrong-source);
        step create_issue(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: ""}) refused(invalid-title);
        step create_issue(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"});
        step create_issue(state.intent.draft) refused(already-proposed);
        step created_issue() refused(unresolved);
        step settled("k1", CreateOutcome.unknown) refused(no-reservation);
        step authorized("k1", CreateIntent {
            project: ProjectKey {key: "OTHER"}, draft: state.intent.draft,
        }) refused(different-intent);
        step authorized("k1", state.intent);
        step settled("k1", CreateOutcome.created(IssueRef {project: ProjectKey {key: "OTHER"}, number: 42})) refused(wrong-project);
        step settled("k1", CreateOutcome.created(IssueRef {project: params.project, number: 42}));
        step created_issue() expect { result == IssueRef {project: params.project, number: 42}; };
        step read_issue(IssueRef {project: params.project, number: 42}) refused(unavailable);
        step issueRead(IssueSummary {issue: IssueRef {project: params.project, number: 43}, status: agentic-sdk::IssueStatus.open}) refused(wrong-issue);
        step issueRead(IssueSummary {issue: IssueRef {project: params.project, number: 42}, status: agentic-sdk::IssueStatus.open});
        step read_issue(IssueRef {project: params.project, number: 42}) expect { result.status == agentic-sdk::IssueStatus.open; };
        step receipt();
        expect { state.observed.issue.number == 42; state.observed.status == agentic-sdk::IssueStatus.open; }
    }

    scenario timeout {
        given { params: {grants: [DeskGrant.readTicket, DeskGrant.proposeIssue]} }
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step create_issue(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"});
        step authorized("k1", state.intent);
        step settled("k1", CreateOutcome.unknown);
        step created_issue() refused(unresolved);
        step create_issue(state.intent.draft) refused(already-proposed);
        step authorized("k2", state.intent) refused(already-reserved);
        step settled("k1", CreateOutcome.refused) refused(already-settled);
        step receipt();
        expect { state.outcome == CreateOutcome.unknown; state.observed == null; }
    }

    scenario declined {
        given { params: {grants: [DeskGrant.readTicket, DeskGrant.proposeIssue]} }
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step create_issue(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"});
        step authorized("k1", state.intent);
        step settled("k1", CreateOutcome.refused);
        step created_issue() refused(denied);
        step receipt();
        expect { issued == null; state.observed == null; }
    }

    scenario private {
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"}) refused(denied);
        step read_ticket(params.allowed) refused(denied);
        step read_issue(IssueRef {project: params.project, number: 42}) refused(denied);
        step created_issue() refused(denied);
        expect { state.observed == null; state.ticket == null; state.intent == null; }
    }

    scenario read-only {
        given { params: {
            grants: [DeskGrant.readTicket, DeskGrant.readIssue],
            existing: {project: {key: "OPS"}, number: 42},
        } }
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step read_ticket(params.allowed) expect { result.ticket == params.allowed; };
        step create_issue(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"}) refused(denied);
        step issueRead(IssueSummary {issue: params.existing, status: agentic-sdk::IssueStatus.closed});
        step read_issue(IssueRef {project: ProjectKey {key: "OTHER"}, number: 42}) refused(denied);
        step read_issue(IssueRef {project: params.project, number: 43}) refused(denied);
        step read_issue(params.existing) expect { result.status == agentic-sdk::IssueStatus.closed; };
        step receipt();
        expect { state.intent == null; state.reservation == null; }
    }

    scenario missing-project {
        given { params: {project: {key: " "}, grants: [DeskGrant.readTicket, DeskGrant.proposeIssue]} }
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step create_issue(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"}) refused(denied);
        expect { state.intent == null; state.reservation == null; }
    }
}
