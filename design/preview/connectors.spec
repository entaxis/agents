systems 2

package preview;

use agents;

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
    status: agents::IssueStatus;
}

enum IssueKind { bug, task }

struct IssueDraft {
    source: TicketRef;
    kind: IssueKind;
    title: String;
}

/// A role can receive the read contracts independently of the write contract.
#[operations([read_ticket])]
#[signatures({
    read_ticket: {input: {ticket: TicketRef}, returns: TicketSummary, refuses: [denied, unavailable]},
})]
contract TicketReader {}

#[operations([read_issue])]
#[signatures({
    read_issue: {input: {issue: IssueRef}, returns: IssueSummary, refuses: [denied, unavailable]},
})]
contract IssueReader {}

#[operations([create_issue])]
#[signatures({
    create_issue: {input: {draft: IssueDraft}, returns: IssueRef, refuses: [denied, unavailable, unresolved]},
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
        allowed: TicketRef = TicketRef {number: 7};
        project: ProjectKey = ProjectKey {key: "OPS"};
    }

    state {
        ticket: TicketSummary? = null;
        intent: CreateIntent? = null;
        reservation: String? = null;
        outcome: CreateOutcome? = null;
        observed: IssueSummary? = null;
    }

    invariant state.intent == null || state.intent.project == params.project && state.intent.draft.source == params.allowed;
    invariant state.outcome == null || state.reservation != null;
    invariant state.observed == null || state.outcome == CreateOutcome.created(state.observed.issue);

    operation ticketRead(summary: TicketSummary) {
        require state.ticket == null else already-read;
        require summary.ticket == params.allowed, summary.ticket.number > 0 else outside-grant;
        require trim(summary.subject) != "" else invalid-reply;
        update { ticket: summary };
    }

    operation propose(draft: IssueDraft) {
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
        require state.outcome == CreateOutcome.created(summary.issue) else wrong-issue;
        update { observed: summary };
    }

    query receipt() -> String {
        require state.outcome != null else pending;
        "Zendesk  /  ticket " + str(state.ticket.ticket.number) + "\n"
            + "Jira     /  " + (match state.outcome {
                CreateOutcome.created(issue) => issue.project.key + "-" + str(issue.number)
                    + (if state.observed != null { " read back" } else { " created" }),
                CreateOutcome.unknown => "unknown outcome, reconcile before retry",
                _ => "refused",
            }) + "\n"
    }

    scenario escalate {
        step ticketRead(TicketSummary {ticket: TicketRef {number: 8}, status: TicketStatus.open, subject: "Unrelated"}) refused(outside-grant);
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step propose(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"});
        step settled("k1", CreateOutcome.unknown) refused(no-reservation);
        step authorized("k1", CreateIntent {
            project: ProjectKey {key: "OTHER"}, draft: state.intent.draft,
        }) refused(different-intent);
        step authorized("k1", state.intent);
        step settled("k1", CreateOutcome.created(IssueRef {project: ProjectKey {key: "OTHER"}, number: 42})) refused(wrong-project);
        step settled("k1", CreateOutcome.created(IssueRef {project: params.project, number: 42}));
        step issueRead(IssueSummary {issue: IssueRef {project: params.project, number: 43}, status: agents::IssueStatus.open}) refused(wrong-issue);
        step issueRead(IssueSummary {issue: IssueRef {project: params.project, number: 42}, status: agents::IssueStatus.open});
        step receipt();
        expect { state.observed.issue.number == 42; state.observed.status == agents::IssueStatus.open; }
    }

    scenario timeout {
        step ticketRead(TicketSummary {ticket: params.allowed, status: TicketStatus.open, subject: "Retry failed"});
        step propose(IssueDraft {source: params.allowed, kind: IssueKind.bug, title: "Check retry behavior"});
        step authorized("k1", state.intent);
        step settled("k1", CreateOutcome.unknown);
        step authorized("k2", state.intent) refused(already-reserved);
        step settled("k1", CreateOutcome.refused) refused(already-settled);
        step receipt();
        expect { state.outcome == CreateOutcome.unknown; state.observed == null; }
    }
}
