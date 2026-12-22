systems 2

package desk;

use inbound;

/// The owner keeps one journal per installation. A single ID covers all
/// attempts to perform this action for the run, including a replacement worker.
struct Reservation {
    source: inbound::EventId;
    review: Review;
    at: inbound::Instant;
}

struct Attempt {
    id: EffectId;
    at: inbound::Instant;
}

struct Entry {
    reservation: Reservation;
    attempt: Attempt?;
    receipt: Receipt?;
    arrival: Receipt?;
    readback: Receipt?;
    withdrawn: Bool;
}

struct Totals {
    reserved: Int;
    issued: Int;
    unresolved: Int;
    confirmed: Int;
    failed: Int;
    withdrawn: Int;
}

fn reservationOf(rows: List<Reservation>, id: EffectId) -> Reservation? {
    let found = filter(rows, |r| r.review.intent.id == id);
    if len(found) == 1 { found[0] } else { null }
}

fn attemptOf(rows: List<Attempt>, id: EffectId) -> Attempt? {
    let found = filter(rows, |r| r.id == id);
    if len(found) == 1 { found[0] } else { null }
}

fn receiptOf(rows: List<Receipt>, id: EffectId) -> Receipt? {
    let found = filter(rows, |r| r.intent.id == id);
    if len(found) == 1 { found[0] } else { null }
}

fn permitted(request: Intent) -> Bool {
    let scope = request.scope;
    let rights = scope.binding.rights;
    request == intent(scope, request.action) && match request.action {
        Action.create(job) => contains(rights, Right.ticketRead) && contains(rights, Right.issueDraft)
            && job.project == scope.binding.project && job.draft.source.number == scope.binding.ticket,
        Action.post(job) => contains(rights, Right.issueRead) && contains(rights, Right.replyDraft)
            && job.destination == scope.thread && job.issue.reference == scope.issue,
    }
}

fn authorized(row: Reservation, snapshot: inbound::Snapshot, binding: Binding, at: inbound::Instant) -> Bool {
    let scope = row.review.intent.scope;
    row.review.allowed && row.at <= at && at < row.review.expires
        && context(snapshot, row.source, scope.worker, scope.revision, at, binding) == scope
}

#[operations([issue, inspect, totals])]
#[signatures({
    issue: {input: {id: EffectId, snapshot: inbound::Snapshot, binding: Binding, at: inbound::Instant},
        refuses: [missing, issued, denied]},
    inspect: {kind: query, input: {id: EffectId}, returns: Entry, refuses: [missing]},
    totals: {kind: query, input: {}, returns: Totals},
})]
contract Dispatch {
    guarantee len(set(map(state.issued, |r| r.id))) == len(state.issued);
}

/// Only a trusted host can use this system. Commit the entire transition
/// before consuming an Issued event. An inspection never emits one.
system Outbox {
    params {
        subscription: inbound::Subscription? = null;
        capacity: Int = 100;
    }

    port reservations: offers Reservations;
    port control: offers Dispatch;
    port leases: offers inbound::LeaseChanges;

    state {
        #[persistent(true)]
        reservations: List<Reservation> = [];
        #[persistent(true)]
        issued: List<Attempt> = [];
        #[persistent(true)]
        observations: List<Receipt> = [];
        #[persistent(true)]
        arrivals: List<Receipt> = [];
        #[persistent(true)]
        reconciled: List<Receipt> = [];
        #[persistent(true)]
        withdrawn: List<EffectId> = [];
        #[persistent(true)]
        disabled: Bool = false;
        #[persistent(true)]
        clock: inbound::Instant = 0;
    }

    let ids: List<EffectId> = map(state.reservations, |r| r.review.intent.id);
    let used: List<EffectId> = map(state.issued, |r| r.id);
    let verified: Int = len(state.reconciled) + count(state.observations, |r| outcomeStage(r.outcome) == Stage.confirmed)
        + count(state.arrivals, |r| outcomeStage(r.outcome) == Stage.confirmed && receiptOf(state.reconciled, r.intent.id) == null);
    let failed: Int = count(state.observations + state.arrivals, |r| r.outcome == Outcome.failed);
    let outstanding: Int = len(used) - verified - failed;
    let evidence: List<Receipt> = state.observations + state.arrivals + state.reconciled;

    invariant len(set(ids)) == len(ids) && (len(ids) == 0 || len(ids) <= params.capacity);
    invariant len(set(used)) == len(used) && all(used, |id| contains(ids, id));
    invariant len(set(state.withdrawn)) == len(state.withdrawn) && all(state.withdrawn, |id| contains(ids, id));
    invariant len(set(map(state.observations, |r| r.intent.id))) == len(state.observations);
    invariant len(set(map(state.arrivals, |r| r.intent.id))) == len(state.arrivals);
    invariant all(state.arrivals, |r| receiptOf(state.observations, r.intent.id).outcome == Outcome.unknown
        && r.outcome != Outcome.unknown && agrees(r, reservationOf(state.reservations, r.intent.id).review.intent)
        && (receiptOf(state.reconciled, r.intent.id) == null || receiptOf(state.reconciled, r.intent.id) == r));
    invariant len(set(map(state.reconciled, |r| r.intent.id))) == len(state.reconciled);
    invariant all(state.reservations, |r| r.review.allowed && permitted(r.review.intent)
        && r.at >= 0 && r.at < r.review.expires && r.at <= state.clock);
    invariant all(state.issued, |a| a.at >= reservationOf(state.reservations, a.id).at
        && a.at < reservationOf(state.reservations, a.id).review.expires && a.at <= state.clock);
    invariant all(state.observations, |r| contains(used, r.intent.id)
        && agrees(r, reservationOf(state.reservations, r.intent.id).review.intent));
    invariant all(state.reconciled, |r| receiptOf(state.observations, r.intent.id).outcome == Outcome.unknown
        && outcomeStage(r.outcome) == Stage.confirmed && agrees(r, reservationOf(state.reservations, r.intent.id).review.intent));
    invariant verified + failed <= len(used);
    invariant all(evidence, |r| !taken(evidence, r));

    /// Release only this projection to the matching connector after a durable commit.
    event Issued { id: EffectId; action: Action; template: Int; }

    operation reserve(source: inbound::EventId, review: Review, snapshot: inbound::Snapshot, at: inbound::Instant) {
        let request = review.intent;
        require !state.disabled && params.subscription != null && snapshot.subscription == params.subscription
            && permitted(request) && review.allowed else denied;
        let row = Reservation {source: source, review: review, at: at};
        require at >= state.clock && authorized(row, snapshot, request.scope.binding, at) else stale;
        let prior = reservationOf(state.reservations, request.id);
        require prior == null || prior.review.intent == request else conflict;
        require prior == null else duplicate;
        require len(ids) < params.capacity else full;
        update { reservations: append(state.reservations, row), clock: at };
    }

    /// One desk can lower its own authority independently of its sibling.
    operation restrict(id: EffectId, at: inbound::Instant, withdraw: Bool) {
        let revoke = withdraw && contains(ids, id) && !contains(state.withdrawn, id);
        update {
            clock: if at > state.clock { at } else { state.clock },
            withdrawn: if revoke { append(state.withdrawn, id) } else { state.withdrawn },
        };
    }

    operation invalidate(change: inbound::Change) {
        let affected: List<Reservation> = filter(state.reservations, |r| change.disabled || change.released == r.source);
        let fresh: List<EffectId> = filter(map(affected, |r| r.review.intent.id), |id| !contains(state.withdrawn, id));
        update {
            clock: if change.at > state.clock { change.at } else { state.clock },
            disabled: state.disabled || change.disabled, withdrawn: state.withdrawn + fresh,
        };
    }

    /// The issuer reads the current claim and private policy again. A lost
    /// return after commit requires readback, even if no bytes were sent.
    operation issue(id: EffectId, snapshot: inbound::Snapshot, binding: Binding, at: inbound::Instant) {
        let row = reservationOf(state.reservations, id);
        require row != null else missing;
        require !contains(used, id) else issued;
        require !state.disabled && !contains(state.withdrawn, id) && snapshot.subscription == params.subscription
            && at >= state.clock && authorized(row, snapshot, binding, at) else denied;
        emit Issued {id: id, action: row.review.intent.action, template: binding.template};
        update { issued: append(state.issued, Attempt {id: id, at: at}), clock: at };
    }

    /// A proof that another effect already used is refused, and this effect stays unresolved.
    operation record(receipt: Receipt) {
        let id = receipt.intent.id;
        let row = reservationOf(state.reservations, id);
        require row != null && contains(used, id) else unissued;
        require agrees(receipt, row.review.intent) else mismatch;
        let prior = receiptOf(state.observations, id);
        require (prior == null || prior == receipt) && !taken(evidence, receipt) else conflict;
        update { observations: if prior == null { append(state.observations, receipt) } else { state.observations } };
    }

    /// A delayed authenticated return belongs to the original attempt.
    /// It neither needs nor grants permission to contact the provider.
    operation returned(receipt: Receipt) {
        let id = receipt.intent.id;
        let observation = receiptOf(state.observations, id);
        require observation != null && observation.outcome == Outcome.unknown else unresolved;
        require receipt.outcome != Outcome.unknown && agrees(receipt, observation.intent) else mismatch;
        let prior = receiptOf(state.arrivals, id);
        let read = receiptOf(state.reconciled, id);
        require (prior == null || prior == receipt) && (read == null || read == receipt) && !taken(evidence, receipt) else conflict;
        update { arrivals: if prior == null { append(state.arrivals, receipt) } else { state.arrivals } };
    }

    operation confirm(receipt: Receipt, binding: Binding, at: inbound::Instant) {
        let id = receipt.intent.id;
        let row = reservationOf(state.reservations, id);
        let observation = receiptOf(state.observations, id);
        require row != null && observation != null && observation.outcome == Outcome.unknown else unresolved;
        require !state.disabled && !contains(state.withdrawn, id) && binding == row.review.intent.scope.binding
            && at >= state.clock && at < binding.expires && contains(binding.rights, readback(row.review.intent.action)) else denied;
        require agrees(receipt, row.review.intent) && outcomeStage(receipt.outcome) == Stage.confirmed else mismatch;
        let prior = receiptOf(state.reconciled, id);
        require receiptOf(state.arrivals, id) == null || prior != null else unresolved;
        require (prior == null || prior == receipt) && !taken(evidence, receipt) else conflict;
        update { reconciled: if prior == null { append(state.reconciled, receipt) } else { state.reconciled }, clock: at };
    }

    #[restart(true)]
    operation restart() { update {}; }

    query inspect(id: EffectId) -> Entry {
        let row = reservationOf(state.reservations, id);
        require row != null else missing;
        Entry {
            reservation: row, attempt: attemptOf(state.issued, id), receipt: receiptOf(state.observations, id),
            arrival: receiptOf(state.arrivals, id), readback: receiptOf(state.reconciled, id), withdrawn: contains(state.withdrawn, id),
        }
    }

    query totals() -> Totals {
        Totals {
            reserved: len(ids), issued: len(used), unresolved: outstanding,
            confirmed: verified, failed: failed, withdrawn: len(state.withdrawn),
        }
    }
}
