systems 2

package inbound;

use agents;

type Tenant = Int;
type Revision = Int;
type Epoch = Int;
type Instant = Int;
type EventId = String;
type Worker = String;
type Timestamp = String;

enum Origin { member, bot, app, edit, external, unsupported }
enum Role { support }
enum Decision { queued, ignored }

struct Subscription {
    tenant: Tenant;
    app: String;
    installation: String;
    workspace: String;
    channel: String;
    member: String;
    revision: Revision;
    capacity: Int;
    lease: Int;
    attempts: Int;
}

/// Only a trusted authenticated connector can normalize this read request.
/// Event identity is independent of the delivery envelope and the connection.
struct Mention {
    event: EventId;
    workspace: String;
    channel: String;
    sender: String;
    origin: Origin;
    timestamp: Timestamp;
    thread: Timestamp?;
    issue: agents::IssueNumber;
}

struct Entry {
    message: Mention;
    position: Int;
    run: agents::RunId?;
}

struct Lease {
    event: EventId;
    worker: Worker;
    generation: Epoch;
    expires: Instant;
}

struct Receipt {
    claim: Lease;
    status: agents::IssueStatus;
}

struct Exhaustion {
    claim: Lease;
    at: Instant;
}

struct Work {
    run: agents::RunId;
    role: Role;
    generation: Epoch;
    expires: Instant;
    issue: agents::IssueNumber;
}

struct Progress {
    queued: Int;
    claimed: Int;
    awaiting: Int;
    exhausted: Int;
    completed: Int;
    ignored: Int;
    expired: Int;
    revoked: Bool;
}

struct Snapshot {
    subscription: Subscription?;
    entries: List<Entry>;
    claims: List<Lease>;
    results: List<Receipt>;
    clock: Instant;
    expired: Int;
    revoked: Bool;
}

struct Checkpoint {
    history: Snapshot;
    exhausted: List<Exhaustion>;
}

/// The clock is a signed 64-bit integer. A deadline past its end cannot be stored.
fn lastInstant() -> Instant { 9223372036854775807 }

fn identity(value: String) -> Bool {
    matches_regex(value, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,95}$")
}

fn timestamp(value: Timestamp) -> Bool {
    matches_regex(value, "^[0-9]{1,14}[.][0-9]{1,9}$")
}

fn thread(message: Mention) -> Timestamp {
    default(message.thread, message.timestamp)
}

fn allowed(route: Subscription, message: Mention) -> Bool {
    message.origin == Origin.member && message.sender == route.member
}

fn valid(route: Subscription) -> Bool {
    route.tenant > 0 && route.revision > 0 && identity(route.app) && identity(route.installation)
        && identity(route.workspace) && identity(route.channel) && identity(route.member)
        && route.capacity > 0 && route.lease > 0 && route.attempts > 0
}

fn runId(route: Subscription, message: Mention) -> agents::RunId {
    replace(sha256("mention\n" + str(route.tenant) + "\n" + route.app + "\n" + route.installation + "\n" + message.event), "sha256:", "")
}

fn matchesRoute(route: Subscription, message: Mention) -> Bool {
    message.workspace == route.workspace && message.channel == route.channel
        && identity(message.event) && identity(message.sender)
        && timestamp(message.timestamp) && (message.thread == null || timestamp(message.thread))
        && (!allowed(route, message) || message.issue > 0)
}

fn saved(entries: List<Entry>, event: EventId) -> Entry? {
    let found = filter(entries, |entry| entry.message.event == event);
    if len(found) == 1 { found[0] } else { null }
}

fn held(claims: List<Lease>, event: EventId) -> Lease? {
    let found = filter(claims, |claim| claim.event == event);
    if len(found) == 1 { found[0] } else { null }
}

fn expiredFinal(claims: List<Lease>, route: Subscription?, at: Instant) -> List<Lease> {
    filter(claims, |c| route != null && c.expires <= at && c.generation == route.attempts)
}

fn assignment(snapshot: Snapshot, event: EventId, worker: Worker, revision: Revision, at: Instant) -> Work? {
    let claim = held(snapshot.claims, event);
    let entry = saved(snapshot.entries, event);
    if snapshot.subscription != null && !snapshot.revoked && revision == snapshot.subscription.revision
        && entry != null && entry.run != null && claim != null && claim.worker == worker
        && at >= snapshot.clock && at < claim.expires {
        Work {
            run: entry.run, role: Role.support, generation: claim.generation, expires: claim.expires,
            issue: entry.message.issue,
        }
    } else { null }
}

/// A bound service observes every change that can end its authority.
/// Standalone durable stores use snapshots instead of subscribing to these events.
struct Change {
    at: Instant;
    released: EventId?;
    disabled: Bool;
}

#[operations([invalidate])]
#[signatures({
    invalidate: {input: {change: Change}},
})]
contract LeaseChanges {}

/// A single writer persists this snapshot for one immutable installation binding.
/// Receipt and task are one transition. The connector can acknowledge only after commit.
system MentionInbox {
    params { notify: Bool = false; }
    port changes: requires LeaseChanges;
    event Changed { change: Change; }

    state {
        subscription: Subscription? = null;
        entries: List<Entry> = [];
        claims: List<Lease> = [];
        results: List<Receipt> = [];
        exhausted: List<Exhaustion> = [];
        clock: Instant = 0;
        expired: Int = 0;
        revoked: Bool = false;
    }

    let route: Subscription? = state.subscription;
    let enabled: Bool = route != null && !state.revoked;
    let tasks: List<Entry> = filter(state.entries, |e| e.run != null);
    let completed: List<EventId> = map(state.results, |r| r.claim.event);
    let failed: List<EventId> = map(state.exhausted, |x| x.claim.event);
    let terminal: List<EventId> = completed + failed;
    let remaining: List<Entry> = filter(tasks, |e| !contains(terminal, e.message.event));
    let active: List<Lease> = filter(state.claims, |c| c.expires > state.clock);
    let awaiting: List<Lease> = expiredFinal(state.claims, route, state.clock);
    let history: Snapshot = Snapshot {
        subscription: route, entries: state.entries, claims: state.claims, results: state.results,
        clock: state.clock, expired: state.expired, revoked: state.revoked,
    };
    let checkpoint: Checkpoint = Checkpoint {history: history, exhausted: state.exhausted};
    let progress: Progress = Progress {
        queued: len(remaining) - len(active) - len(awaiting), claimed: len(active),
        awaiting: len(awaiting), exhausted: len(failed), completed: len(state.results),
        ignored: len(state.entries) - len(tasks), expired: state.expired + len(state.claims) - len(active), revoked: state.revoked,
    };
    let snapshot: Snapshot = Snapshot {
        subscription: route, entries: filter(state.entries, |e| !contains(failed, e.message.event)),
        claims: active, results: state.results, clock: state.clock, expired: progress.expired, revoked: state.revoked,
    };

    invariant type_problems(checkpoint, Checkpoint) == [];
    invariant route != null || len(state.entries) == 0 && !state.revoked;
    invariant route == null || valid(route) && len(state.entries) <= route.capacity;
    invariant len(set(map(state.entries, |e| e.message.event))) == len(state.entries);
    invariant len(set(map(tasks, |e| e.run))) == len(tasks);
    invariant all(state.entries, |e| matchesRoute(route, e.message)
        && e.position > 0 && e.position <= len(state.entries) && state.entries[e.position - 1] == e
        && e.run == (if allowed(route, e.message) { runId(route, e.message) } else { null }));
    invariant len(set(terminal)) == len(terminal);
    invariant all(terminal, |id| contains(map(tasks, |e| e.message.event), id));
    invariant all(state.exhausted, |x| identity(x.claim.worker) && x.claim.generation == route.attempts
        && x.claim.expires > 0 && x.claim.expires <= x.at && x.at <= state.clock);
    invariant len(set(map(state.claims, |c| c.event))) == len(state.claims);
    invariant all(state.claims, |c| contains(map(remaining, |e| e.message.event), c.event)
        && identity(c.worker) && c.generation > 0 && c.generation <= route.attempts);
    invariant progress.queued >= 0 && state.expired >= len(failed) && state.clock >= 0;
    invariant !state.revoked || len(state.claims) == 0;

    operation install(subscription: Subscription) {
        require route == null else installed;
        require valid(subscription) else invalid-subscription;
        update { subscription: subscription };
    }

    operation receive(tenant: Tenant, app: String, installation: String, revision: Revision, message: Mention) {
        require enabled, revision == route.revision else disabled;
        require tenant == route.tenant, app == route.app, installation == route.installation else foreign-installation;
        let prior = saved(state.entries, message.event);
        require prior == null || prior.message == message else conflicting;
        require matchesRoute(route, message) else foreign-message;
        require prior != null || len(state.entries) < route.capacity else full;
        let entry = Entry {
            message: message, position: len(state.entries) + 1,
            run: if allowed(route, message) { runId(route, message) } else { null },
        };
        update { entries: if prior == null { append(state.entries, entry) } else { state.entries } };
    }

    query decision(event: EventId) -> Decision {
        require enabled else disabled;
        let entry = saved(state.entries, event);
        require entry != null else not-committed;
        if entry.run == null { Decision.ignored } else { Decision.queued }
    }

    operation claim(event: EventId, root: Timestamp, revision: Revision, worker: Worker, at: Instant) {
        require enabled, revision == route.revision else disabled;
        require identity(worker), at >= state.clock, at <= lastInstant() - route.lease else invalid-claim;
        let entry = saved(remaining, event);
        require entry != null else unavailable;
        require thread(entry.message) == root else wrong-thread;
        require all(remaining, |e| e.position >= entry.position || thread(e.message) != root) else earlier-work;
        let prior = held(state.claims, event);
        require prior == null || at >= prior.expires else already-claimed;
        let generation = if prior == null { 1 } else { prior.generation + 1 };
        require generation <= route.attempts else exhausted;
        let claim = Lease {event: event, worker: worker, generation: generation, expires: at + route.lease};
        emit Changed {change: Change {at: at, released: event, disabled: false}} when params.notify;
        update {
            clock: at, expired: if prior != null { state.expired + 1 } else { state.expired },
            claims: append(filter(state.claims, |c| c.event != event), claim),
        };
    }

    query work(event: EventId, worker: Worker, revision: Revision, at: Instant) -> Work {
        require enabled, revision == route.revision else disabled;
        let result = assignment(snapshot, event, worker, revision, at);
        require result != null else stale;
        result
    }

    operation finish(event: EventId, worker: Worker, generation: Epoch, revision: Revision, at: Instant, status: agents::IssueStatus) {
        require enabled, revision == route.revision else disabled;
        let claim = held(state.claims, event);
        require claim != null, claim.worker == worker, claim.generation == generation else stale;
        require at >= state.clock, at < claim.expires else expired;
        emit Changed {change: Change {at: at, released: event, disabled: false}} when params.notify;
        update {
            clock: at, claims: filter(state.claims, |c| c.event != event),
            results: append(state.results, Receipt {claim: claim, status: status}),
        };
    }

    /// Recover the final expired leases even if no later operation has advanced the clock.
    #[callers([owner])]
    query pending(revision: Revision, at: Instant) -> List<Lease> {
        require enabled, revision == route.revision else disabled;
        require at >= state.clock else stale;
        expiredFinal(state.claims, route, at)
    }

    /// Only the inbox owner can retire a final expired lease. No issue status is inferred.
    #[callers([owner])]
    operation exhaust(event: EventId, worker: Worker, generation: Epoch, revision: Revision, at: Instant) {
        require enabled, revision == route.revision else disabled;
        let claim = held(state.claims, event);
        require claim != null, claim.worker == worker, claim.generation == generation, at >= state.clock else stale;
        require at >= claim.expires else active-lease;
        require claim.generation == route.attempts else retryable;
        emit Changed {change: Change {at: at, released: event, disabled: false}} when params.notify;
        update {
            clock: at, claims: filter(state.claims, |c| c.event != event), expired: state.expired + 1,
            exhausted: append(state.exhausted, Exhaustion {claim: claim, at: at}),
        };
    }

    operation revoke(revision: Revision) {
        require enabled, revision == route.revision else disabled;
        emit Changed {change: Change {at: state.clock, released: null, disabled: true}} when params.notify;
        update { revoked: true, claims: [], expired: progress.expired };
    }

    query counts() -> Progress { progress }
}
