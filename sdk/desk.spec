systems 2

package desk;

use agents;
use inbound;

type ProjectKey = String;
type TicketNumber = Int;
type EffectId = String;

enum Right { ticketRead, issueRead, issueDraft, replyDraft, issueReconcile, replyReconcile }
enum TicketStatus { newTicket, open, pending, onHold, solved, closed }
enum Subject { delivery, refund, outage, access }
enum IssueKind { bug, task }
enum Stage { fresh, proposed, declined, dispatched, uncertain, refused, confirmed }

struct Ticket {
    number: TicketNumber;
    status: TicketStatus;
    subject: Subject;
}

struct IssueRef {
    project: ProjectKey;
    number: agents::IssueNumber;
}

struct Issue {
    reference: IssueRef;
    status: agents::IssueStatus;
}

struct Binding {
    revision: inbound::Revision;
    project: ProjectKey;
    ticket: TicketNumber;
    template: Int;
    expires: inbound::Instant;
    rights: List<Right>;
}

struct Thread {
    workspace: String;
    channel: String;
    root: inbound::Timestamp;
    source: inbound::Timestamp;
}

struct Context {
    tenant: inbound::Tenant;
    run: agents::RunId;
    generation: inbound::Epoch;
    revision: inbound::Revision;
    binding: Binding;
    worker: inbound::Worker;
    expires: inbound::Instant;
    issue: IssueRef;
    thread: Thread;
}

struct Draft {
    source: Ticket;
    kind: IssueKind;
}

struct Creation {
    project: ProjectKey;
    draft: Draft;
}

struct Reply {
    destination: Thread;
    issue: Issue;
}

enum Action { create(Creation), post(Reply) }

/// A decision covers the exact projected fields, destination and fixed rendering template.
struct Intent {
    id: EffectId;
    scope: Context;
    action: Action;
}

/// All attempts for this run and action share an effect ID, even after worker replacement.
fn intent(scope: Context, action: Action) -> Intent {
    let kind = match action { Action.create(c) => "create", Action.post(p) => "reply" };
    Intent {id: sha256("support\n" + scope.run + "\n" + kind), scope: scope, action: action}
}

struct Review {
    intent: Intent;
    allowed: Bool;
    expires: inbound::Instant;
}

enum Proof { created(IssueRef), posted(inbound::Timestamp) }
enum Outcome { success(Proof), failed, unknown }

struct Receipt {
    intent: Intent;
    outcome: Outcome;
}

fn valid(binding: Binding) -> Bool {
    binding.revision > 0 && binding.expires > 0 && binding.template > 0 && matches_regex(binding.project, "^[A-Z][A-Z0-9_]{1,14}$")
        && binding.ticket > 0 && len(set(binding.rights)) == len(binding.rights)
}

/// Issue and reply context come from the current durable claim, never from model text.
fn context(snapshot: inbound::Snapshot, event: inbound::EventId, worker: inbound::Worker, revision: inbound::Revision,
    at: inbound::Instant, binding: Binding) -> Context? {
    let claim = inbound::assignment(snapshot, event, worker, revision, at);
    let route = snapshot.subscription;
    let entry = inbound::saved(snapshot.entries, event);
    if claim == null || route == null || entry == null || !valid(binding) || !inbound::valid(route)
        || !inbound::matchesRoute(route, entry.message) || !inbound::allowed(route, entry.message)
        || claim.run != inbound::runId(route, entry.message) || claim.generation < 1 || claim.generation > route.attempts
        || !inbound::identity(worker) || at < 0 || at >= binding.expires { null } else {
        Context {
            tenant: route.tenant, run: claim.run, generation: claim.generation, revision: revision,
            binding: binding, worker: worker, expires: claim.expires,
            issue: IssueRef {project: binding.project, number: claim.issue},
            thread: Thread {workspace: entry.message.workspace, channel: entry.message.channel, root: inbound::thread(entry.message), source: entry.message.timestamp},
        }
    }
}

/// Compare the validated seconds and fractional digits exactly. Keep the provider's original spelling.
fn stampKey(value: inbound::Timestamp) -> String {
    let sections = split(value, ".");
    let seconds = sections[0];
    slice("00000000000000" + seconds, len(seconds), len(seconds) + 14) + slice(sections[1] + "000000000", 0, 9)
}

fn follows(value: inbound::Timestamp, earlier: inbound::Timestamp) -> Bool {
    if !inbound::timestamp(value) || !inbound::timestamp(earlier) { false } else {
        let a = stampKey(earlier);
        let b = stampKey(value);
        a != b && sorted([a, b])[0] == a
    }
}

fn matchesProof(action: Action, proof: Proof) -> Bool {
    match action {
        Action.create(c) => match proof {
            Proof.created(reference) => reference.project == c.project && reference.number > 0,
            _ => false,
        },
        Action.post(post) => match proof {
            Proof.posted(stamp) => follows(stamp, post.destination.root) && follows(stamp, post.destination.source),
            _ => false,
        },
    }
}

fn readback(action: Action) -> Right {
    match action { Action.create(c) => Right.issueReconcile, Action.post(r) => Right.replyReconcile }
}

fn outcomeStage(outcome: Outcome) -> Stage {
    match outcome { Outcome.unknown => Stage.uncertain, Outcome.failed => Stage.refused, Outcome.success(proof) => Stage.confirmed }
}

#[operations([read_ticket])]
#[signatures({
    read_ticket: {kind: query, input: {ticket: TicketNumber}, returns: Ticket, refuses: [denied, unavailable]},
})]
contract TicketReader {}

#[operations([read_issue])]
#[signatures({
    read_issue: {kind: query, input: {issue: IssueRef}, returns: Issue, refuses: [denied, unavailable]},
})]
contract IssueReader {}

#[operations([create_issue, created_issue])]
#[signatures({
    create_issue: {input: {draft: Draft}, refuses: [denied, missing, conflict]},
    created_issue: {kind: query, input: {}, returns: IssueRef, refuses: [denied, unresolved]},
})]
contract IssueProposal {}

#[operations([reply, posted])]
#[signatures({
    reply: {input: {issue: Issue}, refuses: [denied, missing, conflict]},
    posted: {kind: query, input: {}, returns: inbound::Timestamp, refuses: [denied, unresolved]},
})]
contract ReplyProposal {}

/// Flow supplies a normalized decision. Receipt and readback authorities are separate.
/// No operation on an agent port can supply a decision, originate a provider request or author a receipt.
#[operations([reviewed])]
#[signatures({
    reviewed: {input: {review: Review, snapshot: inbound::Snapshot, binding: Binding, at: inbound::Instant}, refuses: [closed, stale, mismatch]},
})]
contract Workflow {
    guarantee state.handoffs >= 0 && state.handoffs <= 1;
    guarantee state.handoffs == 0 || state.review != null && state.review.allowed && state.review.intent == state.request;
}

/// The original sender may return evidence of an already authorized attempt.
#[operations([observed, returned])]
#[signatures({
    observed: {input: {receipt: Receipt}, refuses: [closed, mismatch]},
    returned: {input: {receipt: Receipt}, refuses: [closed, mismatch, conflict]},
})]
contract DispatchReturns {
    guarantee state.receipt == null || state.handoffs == 1;
    guarantee state.arrival == null || state.receipt.outcome == Outcome.unknown;
}

/// Independent read evidence needs its own live grant.
#[operations([reconciled])]
#[signatures({
    reconciled: {input: {receipt: Receipt, binding: Binding, at: inbound::Instant}, refuses: [closed, denied, mismatch]},
})]
contract Readback {
    guarantee state.reconciliation == null || state.receipt.outcome == Outcome.unknown;
}

/// Private atomic delivery from a reviewed desk to the owner's effect journal.
/// An accepted proposal reserves its ID. Only the owner can release it for delivery.
#[operations([reserve, restrict, record, returned, confirm])]
#[signatures({
    restrict: {input: {id: EffectId, at: inbound::Instant, withdraw: Bool}},
    reserve: {input: {source: inbound::EventId, review: Review, snapshot: inbound::Snapshot, at: inbound::Instant},
        refuses: [denied, stale, duplicate, conflict, full]},
    record: {input: {receipt: Receipt}, refuses: [unissued, mismatch, conflict]},
    returned: {input: {receipt: Receipt}, refuses: [unresolved, mismatch, conflict]},
    confirm: {input: {receipt: Receipt, binding: Binding, at: inbound::Instant}, refuses: [unresolved, denied, mismatch, conflict]},
})]
contract Reservations {
    guarantee len(state.issued) <= len(state.reservations);
    guarantee len(state.observations) <= len(state.issued);
    guarantee len(state.reconciled) <= len(state.observations);
    guarantee len(state.arrivals) <= len(state.observations);
}

fn agrees(receipt: Receipt, request: Intent) -> Bool {
    receipt.intent == request && match receipt.outcome {
        Outcome.success(proof) => matchesProof(request.action, proof) && proof != Proof.created(request.scope.issue),
        _ => true,
    }
}

/// Two proofs name the same remote record. One timestamp can have two spellings.
fn sameProof(a: Proof, b: Proof) -> Bool {
    match a {
        Proof.created(x) => match b { Proof.created(y) => x == y, _ => false },
        Proof.posted(x) => match b { Proof.posted(y) => stampKey(x) == stampKey(y), _ => false },
    }
}

fn proofOf(receipt: Receipt) -> Proof? {
    match receipt.outcome { Outcome.success(proof) => proof, _ => null }
}

/// One remote record can prove only one effect.
fn taken(rows: List<Receipt>, receipt: Receipt) -> Bool {
    let proof = proofOf(receipt);
    proof != null && !all(rows, |r| r.intent.id == receipt.intent.id || proofOf(r) == null || !sameProof(proofOf(r), proof))
}

fn created(receipt: Receipt?) -> IssueRef? {
    if receipt == null { null } else {
        match receipt.outcome {
            Outcome.success(proof) => match proof { Proof.created(issue) => issue, _ => null },
            _ => null,
        }
    }
}

fn timestamp(receipt: Receipt?) -> inbound::Timestamp? {
    if receipt == null { null } else {
        match receipt.outcome {
            Outcome.success(proof) => match proof { Proof.posted(stamp) => stamp, _ => null },
            _ => null,
        }
    }
}

system Desk {
    port tickets: offers TicketReader;
    port issues: offers IssueReader;
    port drafts: offers IssueProposal;
    port replies: offers ReplyProposal;
    port workflow: offers Workflow;
    port responses: offers DispatchReturns;
    port lookup: offers Readback;
    port leases: offers inbound::LeaseChanges;
    port journal: requires Reservations;

    event Approved { source: inbound::EventId; review: Review; snapshot: inbound::Snapshot; at: inbound::Instant; }
    event Restricted { id: EffectId; at: inbound::Instant; withdraw: Bool; }
    event Recorded { receipt: Receipt; }
    event Returned { receipt: Receipt; }
    event Confirmed { receipt: Receipt; binding: Binding; at: inbound::Instant; }

    state {
        scope: Context? = null;
        source: inbound::EventId? = null;
        clock: inbound::Instant = 0;
        revoked: Bool = false;
        ticket: Ticket? = null;
        issue: Issue? = null;
        stage: Stage = Stage.fresh;
        request: Intent? = null;
        review: Review? = null;
        handoffs: Int = 0;
        receipt: Receipt? = null;
        arrival: Receipt? = null;
        reconciliation: Receipt? = null;
    }

    let scope: Context? = state.scope;
    let active: Bool = scope != null && !state.revoked && state.clock < scope.expires && state.clock < scope.binding.expires;
    let ticketAccess: Bool = active && contains(scope.binding.rights, Right.ticketRead);
    let issueAccess: Bool = active && contains(scope.binding.rights, Right.issueRead);
    let canCreate: Bool = ticketAccess && contains(scope.binding.rights, Right.issueDraft);
    let canReply: Bool = issueAccess && contains(scope.binding.rights, Right.replyDraft);
    let request: Intent? = state.request;
    let approved: Bool = state.review != null && state.review.allowed && request != null;
    let resolution: Receipt? = if state.arrival != null { state.arrival } else {
        if state.reconciliation != null { state.reconciliation } else { state.receipt }
    };
    let newIssue: IssueRef? = created(resolution);
    let sent: inbound::Timestamp? = timestamp(resolution);

    invariant (state.stage == Stage.fresh) == (request == null);
    invariant request == null || request.scope == scope && request == intent(scope, request.action);
    invariant state.stage != Stage.confirmed || state.handoffs == 1 && (newIssue != null || sent != null);
    invariant state.receipt == null || agrees(state.receipt, request);
    invariant state.arrival == null || agrees(state.arrival, request)
        && state.receipt.outcome == Outcome.unknown && state.arrival.outcome != Outcome.unknown
        && (state.reconciliation == null || state.arrival == state.reconciliation);
    invariant state.reconciliation == null || agrees(state.reconciliation, request)
        && state.receipt.outcome == Outcome.unknown && state.reconciliation.outcome != Outcome.unknown;

    operation bind(snapshot: inbound::Snapshot, event: inbound::EventId, worker: inbound::Worker,
        revision: inbound::Revision, binding: Binding, at: inbound::Instant) {
        require state.scope == null && !state.revoked else closed;
        let granted = context(snapshot, event, worker, revision, at, binding);
        require at >= state.clock && granted != null else denied;
        update { scope: granted, source: event, clock: at };
    }

    /// One trusted inbox owns the binding. Losing a claim ends access to cached reads
    /// and proposals. A later receipt can still account for an earlier handoff.
    operation invalidate(change: inbound::Change) {
        let lost = scope != null && change.released == state.source;
        emit Restricted {id: request.id, at: change.at, withdraw: change.disabled || lost} when approved;
        update {
            clock: if change.at > state.clock { change.at } else { state.clock },
            revoked: state.revoked || change.disabled || lost,
        };
    }

    operation advance(at: inbound::Instant) {
        require at > state.clock else stale;
        emit Restricted {id: request.id, at: at, withdraw: false} when approved;
        update { clock: at };
    }

    operation revoke() {
        require scope != null && !state.revoked else closed;
        emit Restricted {id: request.id, at: state.clock, withdraw: true} when approved;
        update { revoked: true };
    }

    operation ticketRead(tenant: inbound::Tenant, revision: inbound::Revision, ticket: Ticket) {
        require ticketAccess && tenant == scope.tenant && revision == scope.binding.revision
            && ticket.number == scope.binding.ticket else denied;
        require state.ticket == null || state.ticket == ticket else conflict;
        update { ticket: ticket };
    }

    operation issueRead(tenant: inbound::Tenant, revision: inbound::Revision, issue: Issue) {
        require issueAccess && tenant == scope.tenant && revision == scope.binding.revision
            && issue.reference == scope.issue else denied;
        require state.issue == null || state.issue == issue else conflict;
        update { issue: issue };
    }

    query read_ticket(ticket: TicketNumber) -> Ticket {
        require ticketAccess && ticket == scope.binding.ticket else denied;
        require state.ticket != null else unavailable;
        state.ticket
    }

    query read_issue(issue: IssueRef) -> Issue {
        require issueAccess && issue == scope.issue else denied;
        require state.issue != null else unavailable;
        state.issue
    }

    operation create_issue(draft: Draft) {
        require canCreate else denied;
        require state.ticket != null && state.ticket == draft.source else missing;
        let proposal = intent(scope, Action.create(Creation {project: scope.binding.project, draft: draft}));
        require request == null || request == proposal else conflict;
        update { request: proposal, stage: if request == null { Stage.proposed } else { state.stage } };
    }

    operation reply(issue: Issue) {
        require canReply else denied;
        require state.issue != null && state.issue == issue else missing;
        let proposal = intent(scope, Action.post(Reply {destination: scope.thread, issue: issue}));
        require request == null || request == proposal else conflict;
        update { request: proposal, stage: if request == null { Stage.proposed } else { state.stage } };
    }

    /// The workflow owner consumes this decision once under the original active claim.
    operation reviewed(review: Review, snapshot: inbound::Snapshot, binding: Binding, at: inbound::Instant) {
        require state.stage == Stage.proposed else closed;
        require active && at >= state.clock && at < review.expires
            && context(snapshot, state.source, scope.worker, scope.revision, at, binding) == scope else stale;
        require review.intent == request else mismatch;
        emit Approved {source: state.source, review: review, snapshot: snapshot, at: at} when review.allowed;
        update {
            stage: if review.allowed { Stage.dispatched } else { Stage.declined },
            review: review, handoffs: if review.allowed { 1 } else { 0 }, clock: at,
        };
    }

    /// A late receipt can still account for an existing handoff after revocation.
    operation observed(receipt: Receipt) {
        require state.stage == Stage.dispatched || state.receipt == receipt else closed;
        require agrees(receipt, request) else mismatch;
        emit Recorded {receipt: receipt} when state.receipt == null;
        update { receipt: receipt, stage: if state.receipt == null { outcomeStage(receipt.outcome) } else { state.stage } };
    }

    /// Only the owner may supply the authenticated final return of the original request.
    /// No new lookup is authorized. Keep the timeout and any earlier readback.
    operation returned(receipt: Receipt) {
        require state.receipt != null && state.receipt.outcome == Outcome.unknown else closed;
        require receipt.outcome != Outcome.unknown && agrees(receipt, request) else mismatch;
        require (state.arrival == null || state.arrival == receipt)
            && (state.reconciliation == null || state.reconciliation == receipt) else conflict;
        emit Returned {receipt: receipt} when state.arrival == null;
        update { arrival: receipt, stage: outcomeStage(receipt.outcome) };
    }

    /// A trusted connector uses an independent, still enabled read on this exact effect.
    operation reconciled(receipt: Receipt, binding: Binding, at: inbound::Instant) {
        require state.stage == Stage.uncertain || state.reconciliation == receipt else closed;
        require scope != null && !state.revoked && binding == scope.binding && at >= state.clock && at < binding.expires
            && contains(binding.rights, readback(request.action)) else denied;
        require outcomeStage(receipt.outcome) == Stage.confirmed && agrees(receipt, request) else mismatch;
        emit Confirmed {receipt: receipt, binding: binding, at: at} when state.reconciliation == null;
        update { reconciliation: receipt, stage: outcomeStage(receipt.outcome), clock: at };
    }

    query created_issue() -> IssueRef {
        require canCreate && state.stage != Stage.declined && state.stage != Stage.refused else denied;
        require newIssue != null else unresolved;
        newIssue
    }

    query posted() -> inbound::Timestamp {
        require canReply && state.stage != Stage.declined && state.stage != Stage.refused else denied;
        require sent != null else unresolved;
        sent
    }
}
/// A caller can propose the projected ticket or issue. The recipient and credentials stay with the trusted binding.
system Client {
    port escalation: requires IssueProposal;
    port conversation: requires ReplyProposal;

    event Drafted { draft: Draft; }
    event Answered { issue: Issue; }

    operation escalate(source: Ticket, kind: IssueKind) {
        emit Drafted {draft: Draft {source: source, kind: kind}};
        update {};
    }

    operation answer(issue: Issue) {
        emit Answered {issue: issue};
        update {};
    }
}
