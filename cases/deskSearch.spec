systems 2

package deskSearch;

use desk;
use inbound;
use agentic-sdk;

enum Grant { full, reading, blind }
enum Draft { bug, task, answer }
enum Return { unknown, failed, made, other }
enum Verdict { long, short, refused, foreign }
enum Cause { lease, neighbour, installation }

fn grantOf(grant: Grant) -> agentic-sdk::TicketBinding {
    match grant {
        Grant.full => desk::support(),
        Grant.reading => desk::readOnly(),
        Grant.blind => desk::policy([agentic-sdk::Right.ticketRead, agentic-sdk::Right.issueRead, agentic-sdk::Right.issueDraft, agentic-sdk::Right.replyDraft]),
    }
}

fn actionOf(draft: Draft) -> agentic-sdk::Action {
    match draft {
        Draft.bug => desk::creation("OPS", agentic-sdk::IssueKind.bug),
        Draft.task => desk::creation("OPS", agentic-sdk::IssueKind.task),
        Draft.answer => desk::replyTo("10.100", agentic-sdk::IssueStatus.open),
    }
}

fn evidence(intent: agentic-sdk::Intent, reply: Return) -> agentic-sdk::TicketReceipt {
    let posting = match intent.action { agentic-sdk::Action.post(p) => true, _ => false };
    let late = reply == Return.other;
    agentic-sdk::TicketReceipt {
        intent: intent,
        outcome: match reply {
            Return.unknown => agentic-sdk::TicketOutcome.unknown,
            Return.failed => agentic-sdk::TicketOutcome.failed,
            _ => agentic-sdk::TicketOutcome.success(if posting { agentic-sdk::Proof.posted(if late { "10.400" } else { "10.300" }) } else { agentic-sdk::Proof.created(desk::issue("OPS", if late { 44 } else { 43 })) }),
        },
    }
}

/// A search cannot list a value that holds a create or post action. So this owner takes short names and builds the values.
/// It keeps its own record of approvals and stops, and never reads that from the desk.
/// The review ends at 5, the lease at 6 and the binding at 40.
system DeskSearch {
    part desk: agentic-sdk::Desk {};

    state {
        grant: Grant = Grant.full;
        bound: Bool = false;
        approvals: Int = 0;
        stopped: Bool = false;
        late: Bool = false;
        clock: agentic-sdk::InboundInstant = 0;
    }

    let intent: agentic-sdk::Intent? = parts.desk.request;
    let stage: agentic-sdk::TicketStage = parts.desk.stage;
    let reads: Bool = parts.desk.let.ticketAccess || parts.desk.let.issueAccess;

    event Binding { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event TicketSeen { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; ticket: agentic-sdk::Ticket; }
    event IssueSeen { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; issue: agentic-sdk::Issue; }
    event Drafting { draft: agentic-sdk::Draft; }
    event Answering { issue: agentic-sdk::Issue; }
    event Reviewing { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Observing { receipt: agentic-sdk::TicketReceipt; }
    event Returning { receipt: agentic-sdk::TicketReceipt; }
    event Finding { receipt: agentic-sdk::TicketReceipt; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Losing { change: agentic-sdk::InboundChange; }
    event Ticking { at: agentic-sdk::InboundInstant; }
    event Revoking {}

    deliver {
        Binding: [desk.bind];
        TicketSeen: [desk.ticketRead];
        IssueSeen: [desk.issueRead];
        Drafting: [desk.create_issue];
        Answering: [desk.reply];
        Reviewing: [desk.reviewed];
        Observing: [desk.observed];
        Returning: [desk.returned];
        Finding: [desk.reconciled];
        Losing: [desk.invalidate];
        Ticking: [desk.advance];
        Revoking: [desk.revoke];
    }

    operation bind(grant: Grant, generation: agentic-sdk::Epoch, at: agentic-sdk::InboundInstant) {
        emit Binding {
            snapshot: desk::snapshot(1), event: "E1", worker: if generation == 1 { "triage" } else { "other" }, revision: 7, binding: grantOf(grant), at: at,
        };
        update { bound: true, grant: grant, clock: at };
    }

    /// The desk reads its ticket and its issue in one step.
    operation read() {
        emit TicketSeen {tenant: 8, revision: 9, ticket: desk::ticket(7)};
        emit IssueSeen {tenant: 8, revision: 9, issue: desk::projection(agentic-sdk::IssueStatus.open)};
        update {};
    }

    operation propose(draft: Draft) {
        emit Drafting {draft: desk::draft(if draft == Draft.bug { agentic-sdk::IssueKind.bug } else { agentic-sdk::IssueKind.task })} when draft != Draft.answer;
        emit Answering {issue: desk::projection(agentic-sdk::IssueStatus.open)} when draft == Draft.answer;
        update {};
    }

    operation review(draft: Draft, verdict: Verdict, at: agentic-sdk::InboundInstant) {
        require state.bound else unbound;
        emit Reviewing {
            review: agentic-sdk::TicketReview {
                intent: desk::gate(grantOf(state.grant), actionOf(draft), true).intent, allowed: verdict != Verdict.refused, expires: if verdict == Verdict.short { 5 } else { 50 },
            },
            snapshot: desk::snapshot(if verdict == Verdict.foreign { 2 } else { 1 }), binding: grantOf(state.grant), at: at,
        };
        update {
            approvals: if verdict != Verdict.refused { state.approvals + 1 } else { state.approvals }, clock: at,
            late: state.late || state.stopped || at < state.clock || at >= 6 || verdict == Verdict.short && at >= 5 || verdict == Verdict.foreign,
        };
    }

    operation observe(reply: Return) {
        require let.intent != null else idle;
        emit Observing {receipt: evidence(let.intent, reply)};
        update {};
    }

    operation answer(reply: Return) {
        require let.intent != null else idle;
        emit Returning {receipt: evidence(let.intent, reply)};
        update {};
    }

    operation find(reply: Return, at: agentic-sdk::InboundInstant) {
        require let.intent != null else idle;
        emit Finding {receipt: evidence(let.intent, reply), binding: grantOf(state.grant), at: at};
        update { clock: at };
    }

    operation lose(cause: Cause) {
        emit Losing {
            change: agentic-sdk::InboundChange {
                at: 2, released: if cause == Cause.lease { "E1" } else { if cause == Cause.neighbour { "E2" } else { null } },
                disabled: cause == Cause.installation,
            },
        };
        update {
            stopped: state.stopped || cause == Cause.installation || cause == Cause.lease && state.bound,
            clock: if state.clock < 2 { 2 } else { state.clock },
        };
    }

    operation revoke() {
        emit Revoking;
        update { stopped: true };
    }

    operation tick(at: agentic-sdk::InboundInstant) {
        emit Ticking {at: at};
        update { clock: at };
    }

    explore {
        actions: ["bind", "read", "propose", "review", "observe", "answer", "find", "lose", "revoke", "tick"];
        inputs: {
            bind: {grant: ["full", "reading", "blind"], generation: [1, 2], at: [2, 6]},
            propose: {draft: ["bug", "task", "answer"]},
            review: {draft: ["bug", "answer"], verdict: ["long", "short", "refused", "foreign"], at: [2, 5]},
            observe: {reply: ["unknown", "failed", "made"]},
            answer: {reply: ["unknown", "failed", "made", "other"]},
            find: {reply: ["failed", "made", "other"], at: [6, 40]},
            lose: {cause: ["lease", "neighbour", "installation"]},
            tick: {at: [6]},
        };
    }

    property desk-stays-valid { formula: "AG invariants"; }
    property approved-at-most-once { formula: "AG {state.approvals <= 1 && parts.desk.handoffs == state.approvals}"; }
    property nothing-is-approved-after-a-stop { formula: "AG {!state.late}"; }
    property declined-is-final { formula: "AG ({let.stage == \"declined\"} -> AG {let.stage == \"declined\" && state.approvals == 0})"; }
    property the-proposal-never-changes { formula: "AG ({let.intent != null && let.intent.action == actionOf(\"bug\")} -> AG {let.intent.action == actionOf(\"bug\")})"; }
    property readers-cannot-propose { formula: "AG {state.grant != \"reading\" || let.intent == null}"; }
    property no-access-after-a-stop { formula: "AG {!let.reads || !state.stopped && state.clock < 6 && state.bound}"; }
    property confirmed-stays-confirmed { formula: "AG ({let.stage == \"confirmed\"} -> AG {let.stage == \"confirmed\"})"; }
    property failed-stays-failed { formula: "AG ({let.stage == \"refused\"} -> AG {let.stage == \"refused\"})"; }
    property the-found-issue-never-changes { formula: "AG ({parts.desk.let.newIssue != null && parts.desk.let.newIssue.number == 43} -> AG {parts.desk.let.newIssue.number == 43})"; }
    property an-approved-effect-can-be-settled { formula: "AG ({let.stage == \"dispatched\" || let.stage == \"uncertain\"} -> (EF {let.stage == \"confirmed\"} && EF {let.stage == \"refused\"}))"; }
    property a-lookup-needs-its-right { formula: "AG {parts.desk.reconciliation == null || state.grant == \"full\"}"; }
    property a-lookup-needs-authority { formula: "AG ({state.stopped && parts.desk.reconciliation == null} -> AG {parts.desk.reconciliation == null})"; }
    property a-lookup-can-settle { formula: "AG ({let.stage == \"uncertain\" && state.grant == \"full\" && !state.stopped && state.clock < 40} -> EX {let.stage == \"confirmed\" && parts.desk.reconciliation != null})"; }
    property a-reply-can-be-confirmed { formula: "EF {parts.desk.let.sent == \"10.300\"}"; }
    property an-issue-can-be-confirmed { formula: "EF {parts.desk.let.newIssue != null}"; }
    property a-stopped-desk-can-still-settle { formula: "EF {state.stopped && let.stage == \"confirmed\" && parts.desk.arrival != null}"; }
}

enum Holder { first, later }

/// The whole path with one mention, two workers in turn and the current snapshot of the inbox at every step.
/// The first lease ends at 6. The second worker claims at 6 and holds the mention until 11.
/// The inbox keeps `exhaust` and `pending` for its owner, so this search never runs them.
system HandoverSearch {
    part inbox: agentic-sdk::MentionInbox { notify: true };
    part first: agentic-sdk::Desk {};
    part later: agentic-sdk::Desk {};
    part outbox: agentic-sdk::Outbox { subscription: inbound::support() };

    #[atomic(true)]
    link firstJournal: first.journal -> outbox.reservations {
        deliver first.Approved => outbox.reserve;
        deliver first.Restricted => outbox.restrict;
        deliver first.Recorded => outbox.record;
        deliver first.Returned => outbox.returned;
        deliver first.Confirmed => outbox.confirm;
    };

    #[atomic(true)]
    link laterJournal: later.journal -> outbox.reservations {
        deliver later.Approved => outbox.reserve;
        deliver later.Restricted => outbox.restrict;
        deliver later.Recorded => outbox.record;
        deliver later.Returned => outbox.returned;
        deliver later.Confirmed => outbox.confirm;
    };

    #[atomic(true), affects([later, outbox])]
    link authorities: inbox.changes -> first.leases {
        deliver inbox.Changed => first.invalidate, later.invalidate, outbox.invalidate;
    };

    state {
        approved: agentic-sdk::Epoch? = null;
        approvals: Int = 0;
        sent: Int = 0;
        late: Bool = false;
    }

    let holder: agentic-sdk::Epoch? = if len(parts.inbox.claims) == 1 { parts.inbox.claims[0].generation } else { null };
    let request: agentic-sdk::Intent? = if state.approved == 2 { parts.later.request } else { parts.first.request };
    let stages: List<agentic-sdk::TicketStage> = [parts.first.stage, parts.later.stage];
    let open: Bool = parts.outbox.let.outstanding == 1;

    event Installed { subscription: agentic-sdk::Subscription; }
    event Delivered { tenant: agentic-sdk::InboundTenant; app: String; installation: String; revision: agentic-sdk::InboundRevision; message: agentic-sdk::Mention; }
    event Claimed { event: agentic-sdk::EventId; root: agentic-sdk::Timestamp; revision: agentic-sdk::InboundRevision; worker: agentic-sdk::InboundWorker; at: agentic-sdk::InboundInstant; }
    event FirstBound { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event FirstRead { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; ticket: agentic-sdk::Ticket; }
    event FirstDraft { draft: agentic-sdk::Draft; }
    event FirstReview { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event FirstObserved { receipt: agentic-sdk::TicketReceipt; }
    event FirstReturned { receipt: agentic-sdk::TicketReceipt; }
    event FirstFound { receipt: agentic-sdk::TicketReceipt; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event LaterBound { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; revision: agentic-sdk::InboundRevision; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event LaterRead { tenant: agentic-sdk::InboundTenant; revision: agentic-sdk::InboundRevision; ticket: agentic-sdk::Ticket; }
    event LaterDraft { draft: agentic-sdk::Draft; }
    event LaterReview { review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event LaterObserved { receipt: agentic-sdk::TicketReceipt; }
    event LaterReturned { receipt: agentic-sdk::TicketReceipt; }
    event LaterFound { receipt: agentic-sdk::TicketReceipt; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Issuing { id: agentic-sdk::EffectId; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Finished { event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; generation: agentic-sdk::Epoch; revision: agentic-sdk::InboundRevision; at: agentic-sdk::InboundInstant; status: agentic-sdk::IssueStatus; }
    event Withdrawn { revision: agentic-sdk::InboundRevision; }

    deliver {
        Installed: [inbox.install];
        Delivered: [inbox.receive];
        Claimed: [inbox.claim];
        FirstBound: [first.bind];
        FirstRead: [first.ticketRead];
        FirstDraft: [first.create_issue];
        FirstReview: [first.reviewed];
        FirstObserved: [first.observed];
        FirstReturned: [first.returned];
        FirstFound: [first.reconciled];
        LaterBound: [later.bind];
        LaterRead: [later.ticketRead];
        LaterDraft: [later.create_issue];
        LaterReview: [later.reviewed];
        LaterObserved: [later.observed];
        LaterReturned: [later.returned];
        LaterFound: [later.reconciled];
        Issuing: [outbox.issue];
        Finished: [inbox.finish];
        Withdrawn: [inbox.revoke];
    }

    operation begin() {
        emit Installed {subscription: inbound::support()};
        emit Delivered {tenant: 8, app: "A1", installation: "I1", revision: 7, message: desk::incoming()};
        emit Claimed {event: "E1", root: "10.100", revision: 7, worker: "triage", at: 1};
        update {};
    }

    operation replace() {
        emit Claimed {event: "E1", root: "10.100", revision: 7, worker: "other", at: 6};
        update {};
    }

    /// Bind the desk, read the ticket and propose the bug.
    operation take(who: Holder, at: agentic-sdk::InboundInstant) {
        emit FirstBound {snapshot: parts.inbox.let.snapshot, event: "E1", worker: "triage", revision: 7, binding: desk::support(), at: at} when who == Holder.first;
        emit FirstRead {tenant: 8, revision: 9, ticket: desk::ticket(7)} when who == Holder.first;
        emit FirstDraft {draft: desk::draft(agentic-sdk::IssueKind.bug)} when who == Holder.first;
        emit LaterBound {snapshot: parts.inbox.let.snapshot, event: "E1", worker: "other", revision: 7, binding: desk::support(), at: at} when who == Holder.later;
        emit LaterRead {tenant: 8, revision: 9, ticket: desk::ticket(7)} when who == Holder.later;
        emit LaterDraft {draft: desk::draft(agentic-sdk::IssueKind.bug)} when who == Holder.later;
        update {};
    }

    operation approve(who: Holder, at: agentic-sdk::InboundInstant) {
        let request: agentic-sdk::Intent? = if who == Holder.first { parts.first.request } else { parts.later.request };
        require request != null else idle;
        let review = agentic-sdk::TicketReview {intent: request, allowed: true, expires: 50};
        emit FirstReview {review: review, snapshot: parts.inbox.let.snapshot, binding: desk::support(), at: at} when who == Holder.first;
        emit LaterReview {review: review, snapshot: parts.inbox.let.snapshot, binding: desk::support(), at: at} when who == Holder.later;
        update { approved: if who == Holder.first { 1 } else { 2 }, approvals: state.approvals + 1 };
    }

    operation issue(at: agentic-sdk::InboundInstant) {
        require let.request != null else idle;
        emit Issuing {id: let.request.id, snapshot: parts.inbox.let.snapshot, binding: desk::support(), at: at};
        update { sent: state.sent + 1, late: state.late || state.approved == null || let.holder != state.approved || at >= (if state.approved == 1 { 6 } else { 11 }) };
    }

    operation observe(who: Holder, reply: Return) {
        let request: agentic-sdk::Intent? = if who == Holder.first { parts.first.request } else { parts.later.request };
        require request != null else idle;
        emit FirstObserved {receipt: evidence(request, reply)} when who == Holder.first;
        emit LaterObserved {receipt: evidence(request, reply)} when who == Holder.later;
        update {};
    }

    operation answer(who: Holder, reply: Return) {
        let request: agentic-sdk::Intent? = if who == Holder.first { parts.first.request } else { parts.later.request };
        require request != null else idle;
        emit FirstReturned {receipt: evidence(request, reply)} when who == Holder.first;
        emit LaterReturned {receipt: evidence(request, reply)} when who == Holder.later;
        update {};
    }

    operation find(who: Holder, at: agentic-sdk::InboundInstant) {
        let request: agentic-sdk::Intent? = if who == Holder.first { parts.first.request } else { parts.later.request };
        require request != null else idle;
        emit FirstFound {receipt: evidence(request, Return.made), binding: desk::support(), at: at} when who == Holder.first;
        emit LaterFound {receipt: evidence(request, Return.made), binding: desk::support(), at: at} when who == Holder.later;
        update {};
    }

    operation finish(generation: agentic-sdk::Epoch, at: agentic-sdk::InboundInstant) {
        emit Finished {event: "E1", worker: if generation == 1 { "triage" } else { "other" }, generation: generation, revision: 7, at: at, status: agentic-sdk::IssueStatus.open};
        update {};
    }

    operation withdraw() {
        emit Withdrawn {revision: 7};
        update {};
    }

    explore {
        actions: ["begin", "replace", "take", "approve", "issue", "observe", "answer", "find", "finish", "withdraw", "first.revoke", "outbox.restart"];
        inputs: {
            take: {who: ["first", "later"], at: [2, 6]},
            approve: {who: ["first", "later"], at: [2, 6]},
            issue: {at: [2, 6]},
            observe: {who: ["first", "later"], reply: ["unknown", "made"]},
            answer: {who: ["first", "later"], reply: ["failed", "made"]},
            find: {who: ["first", "later"], at: [6]},
            finish: {generation: [1, 2], at: [2, 6]},
        };
    }

    property handover-stays-valid { formula: "AG invariants"; }
    property one-send-across-both-workers { formula: "AG {state.sent <= 1 && len(parts.outbox.issued) == state.sent}"; }
    property one-approval-across-both-workers { formula: "AG {state.approvals <= 1}"; }
    property only-the-approved-holder-sends { formula: "AG {!state.late}"; }
    property desk-and-journal-agree { formula: "AG {(parts.outbox.let.verified == 1) == contains(let.stages, \"confirmed\") && (parts.outbox.let.failed == 1) == contains(let.stages, \"refused\")}"; }
    property nothing-is-sent-without-the-lease { formula: "AG ({let.holder == null && state.sent == 0 && len(parts.inbox.results) + (if parts.inbox.revoked { 1 } else { 0 }) == 1} -> AG {state.sent == 0})"; }
    property nothing-is-sent-for-a-revoked-desk { formula: "AG ({parts.first.revoked && state.approved == 1 && state.sent == 0} -> AG {state.sent == 0})"; }
    property a-sent-effect-can-always-be-settled { formula: "AG ({let.open} -> (EF {parts.outbox.let.verified == 1} && EF {parts.outbox.let.failed == 1}))"; }
    property the-replacement-can-send { formula: "EF {state.sent == 1 && state.approved == 2}"; }
    property the-first-can-settle-after-its-replacement { formula: "EF {let.holder == 2 && state.approved == 1 && parts.outbox.let.verified == 1 && len(parts.outbox.arrivals) == 1}"; }
}
