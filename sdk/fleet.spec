systems 2

package fleet;

use agents;
use inbound;

type Revision = Int;
type Owner = Int;
type DeploymentName = String;

enum Group { intake, workers, triage }
enum Capability { stateStore, leases, timer, authenticatedSource, confinement, secretBoundary, health }
enum Mode { empty, active, paused, draining, retired }
enum Origin { worker, recovery }

struct Identity {
    tenant: inbound::Tenant;
    name: String;
}

/// A group refers to a standard Deployment. The realization owner resolves the resource and image.
struct Member {
    group: Group;
    deployment: DeploymentName;
    imageDigest: String;
    replicas: Int;
}

struct Schedule {
    id: String;
    first: Time;
    period: Duration;
}

/// An immutable setup. Private binding references never enter a worker or its messages.
struct Release {
    team: Identity;
    revision: Revision;
    configuration: Int;
    bindings: Int;
    placements: List<Member>;
    source: inbound::Subscription;
    schedule: Schedule;
}

struct Observation {
    placement: Member;
    capabilities: List<Capability>;
    ready: Int;
}

struct PlacementReceipt {
    installed: Release;
    groups: List<Observation>;
}

/// The worker may settle only the exact grant that launched this run.
struct Delivery {
    message: inbound::Mention;
    source: inbound::Subscription;
    claim: inbound::Lease;
}

enum Cause { event(Delivery), scheduled(Time) }

struct Assignment {
    run: agents::RunId;
    revision: Revision;
    owner: Owner;
    cause: Cause;
}

struct Result {
    assignment: Assignment;
    status: agents::IssueStatus;
}

struct Receipt {
    result: Result;
    recordedBy: Owner;
    origin: Origin;
}

struct MissedWindow {
    first: Time;
    resume: Time;
}

struct Status {
    mode: Mode;
    online: Bool;
    owner: Owner;
    revision: Revision?;
    desired: Revision?;
    bindings: Int?;
    next: Time?;
    running: Int;
    unresolved: Int;
    started: Int;
    completed: Int;
    skipped: Int;
    missedWindows: Int;
    deadlineVersion: Int;
    recovered: Int;
    rollbacks: Int;
}

fn group(release: Release, kind: Group) -> Member? {
    let matches = filter(release.placements, |p| p.group == kind);
    if len(matches) == 1 { matches[0] } else { null }
}

fn required(kind: Group) -> List<Capability> {
    let common = [Capability.stateStore, Capability.leases, Capability.health, Capability.secretBoundary];
    match kind {
        Group.intake => append(common, Capability.authenticatedSource),
        Group.workers => append(common, Capability.confinement),
        Group.triage => append(common, Capability.timer),
    }
}

fn aligned(origin: Time, instant: Time, period: Duration) -> Bool {
    mod(instant - origin, period) == 0
}

fn configured(release: Release, period: Duration) -> Bool {
    let roles = release.placements;
    let schedule = release.schedule;
    inbound::identity(release.team.name) && release.team.tenant == release.source.tenant && inbound::valid(release.source)
        && release.revision > 0 && release.configuration > 0 && release.bindings > 0
        && inbound::identity(schedule.id) && schedule.first >= 0 && period > 0 && schedule.period == period
        && len(roles) == 3 && len(set(map(roles, |r| r.group))) == 3
        && len(set(map(roles, |r| r.deployment))) == 3
        && all(roles, |r| inbound::identity(r.deployment) && matches_regex(r.imageDigest, "^sha256:[a-f0-9]{64}$")
            && r.replicas > 0 && r.replicas <= 8 && (r.group == Group.workers || r.replicas == 1))
}

fn verified(release: Release, proof: PlacementReceipt) -> Bool {
    release == proof.installed && len(proof.groups) == len(release.placements)
        && len(set(map(proof.groups, |g| g.placement.group))) == len(release.placements)
        && all(proof.groups, |g| contains(release.placements, g.placement) && g.ready == g.placement.replicas
            && all(required(g.placement.group), |need| contains(g.capabilities, need)))
}

/// Roll back the prior program without restoring a superseded credential or subscription revision.
fn restored(prior: Release, current: Release) -> Release {
    Release {
        team: prior.team, revision: prior.revision, configuration: prior.configuration,
        bindings: current.bindings, placements: prior.placements, source: current.source, schedule: prior.schedule,
    }
}

/// Schedule identity is stable across owner, image, model and binding changes.
/// The instant is written in whole milliseconds, so that the identity does not depend on how a compiler writes a time.
fn occurrence(team: Identity, schedule: String, instant: Time) -> agents::RunId {
    let epoch: Time = 0;
    let unit: Duration = 0.001;
    replace(sha256(to_json(team) + "\ntriage\n" + schedule + "\n" + str(round((instant - epoch) / unit))), "sha256:", "")
}

fn lookup(jobs: List<Assignment>, run: agents::RunId) -> Assignment? {
    let found = filter(jobs, |j| j.run == run);
    if len(found) == 1 { found[0] } else { null }
}

fn delivered(job: Assignment) -> Delivery? {
    match job.cause { Cause.event(delivery) => delivery, _ => null }
}

/// A second delivery may represent a newer lease on the same thread.
fn settleable(job: Assignment, snapshot: inbound::Snapshot, at: inbound::Instant) -> Delivery? {
    let delivery = delivered(job);
    if delivery == null { null } else {
        let entry = inbound::saved(snapshot.entries, delivery.claim.event);
        let work = inbound::assignment(snapshot, delivery.claim.event, delivery.claim.worker, delivery.source.revision, at);
        if work != null && work.run == job.run && delivery.source == snapshot.subscription
            && entry != null && entry.message == delivery.message
            && inbound::held(snapshot.claims, delivery.claim.event) == delivery.claim
            && !any(snapshot.results, |r| r.claim.event == delivery.claim.event) { delivery } else { null }
    }
}

fn background(cause: Cause) -> Bool {
    match cause { Cause.scheduled(at) => true, _ => false }
}

fn committed(release: Release, snapshot: inbound::Snapshot, event: inbound::EventId) -> inbound::Entry? {
    let entry = inbound::saved(snapshot.entries, event);
    if snapshot.revoked || snapshot.subscription != release.source || entry == null
        || !inbound::matchesRoute(release.source, entry.message) || !inbound::allowed(release.source, entry.message)
        || entry.run != inbound::runId(release.source, entry.message) { null } else { entry }
}

#[operations([due, receive, complete, status])]
#[signatures({
    due: {input: {owner: Owner, instant: Time}, refuses: [offline, stale, out-of-order]},
    receive: {input: {owner: Owner, snapshot: inbound::Snapshot, event: inbound::EventId, at: inbound::Instant}, refuses: [offline, stale, denied, conflict, unavailable, full]},
    complete: {input: {owner: Owner, result: Result, origin: Origin}, refuses: [offline, stale, conflict, missing, reconcile]},
    status: {kind: query, input: {}, returns: Status},
})]
contract Lifetimes {
    guarantee len(state.jobs) + len(state.receipts) == state.started;
    guarantee state.owner >= 0;
}

/// One owner, up to eight finite read-only workers and a retained history.
/// Installing, observing and replacing a release belong to the trusted control plane.
/// Provider observations stand for enforcement only in an authorized live deployment.
system Fleet {
    params {
        period: Duration = 60;
        periodic: Bool = false;
        capacity: Int = 100;
    }

    port lifetimes: offers Lifetimes;
    #[end(finish), max(8)]
    part workers: agents::AgentSession[run] { model: "support", tools: [], maxTurns: 1 };

    state {
        online: Bool = false;
        #[persistent(true)]
        mode: Mode = Mode.empty;
        #[persistent(true)]
        current: Release? = null;
        #[persistent(true)]
        prior: Release? = null;
        #[persistent(true)]
        candidate: Release? = null;
        #[persistent(true)]
        high: Revision = 0;
        #[persistent(true)]
        owner: Owner = 0;
        #[persistent(true)]
        next: Time? = null;
        #[persistent(true)]
        deadlineVersion: Int = 0;
        #[persistent(true)]
        jobs: List<Assignment> = [];
        #[persistent(true)]
        receipts: List<Receipt> = [];
        #[persistent(true)]
        started: Int = 0;
        #[persistent(true)]
        skipped: Int = 0;
        #[persistent(true)]
        rollbacks: Int = 0;
        #[persistent(true)]
        missedWindows: Int = 0;
        #[persistent(true)]
        latestWindow: MissedWindow? = null;
    }

    let current: Release? = state.current;
    let desired: Release? = state.candidate;
    let accepting: Bool = state.online && state.mode == Mode.active;
    let capacity: Int = if current == null { 0 } else { group(current, Group.workers).replicas };
    let available: Bool = len(state.jobs) < capacity;
    let busy: Bool = len(state.jobs) > 0;
    let activeIds: List<agents::RunId> = map(state.jobs, |j| j.run);
    let sealed: List<agents::RunId> = map(state.receipts, |r| r.result.assignment.run);
    let workerIds: List<agents::RunId> = keys(parts.workers.parts);
    let metrics: Status = Status {
        mode: state.mode, online: state.online, owner: state.owner,
        revision: if current == null { null } else { current.revision },
        desired: if desired == null { null } else { desired.revision },
        bindings: if current == null { null } else { current.bindings },
        next: state.next, deadlineVersion: state.deadlineVersion, running: len(state.jobs),
        unresolved: count(state.jobs, |j| !state.online || j.owner != state.owner),
        started: state.started, completed: len(state.receipts), skipped: state.skipped, missedWindows: state.missedWindows,
        recovered: count(state.receipts, |r| r.origin == Origin.recovery), rollbacks: state.rollbacks,
    };

    invariant (state.next == null) == (state.deadlineVersion == 0);
    invariant current == null || state.deadlineVersion == 1 + state.missedWindows + state.skipped
        + count(state.jobs, |j| background(j.cause))
        + count(state.receipts, |r| background(r.result.assignment.cause));
    invariant current == null || configured(current, params.period) && current.revision <= state.high;
    invariant desired == null || configured(desired, params.period) && desired.revision == state.high && !busy;
    invariant !state.online || current != null && state.owner > 0 && state.mode != Mode.retired;
    invariant current != null || state.mode == Mode.empty;
    invariant len(state.jobs) <= capacity && (state.started == 0 || state.started <= params.capacity);
    invariant len(set(activeIds + sealed)) == state.started;
    invariant all(state.jobs, |j| j.owner <= state.owner && j.revision == current.revision);
    invariant count(state.jobs, |j| background(j.cause)) <= 1;
    invariant all(state.receipts, |r| r.recordedBy >= r.result.assignment.owner
        && (r.origin == Origin.worker) == (r.recordedBy == r.result.assignment.owner));

    event Assigned { run: agents::RunId; prompt: agents::Prompt; }
    event Finished { run: agents::RunId; turn: agents::Turn; text: agents::Answer; }

    deliver {
        Assigned: [workers.start];
        Finished: [workers.finish];
    }

    operation stage(release: Release) {
        require state.mode != Mode.retired && (current == null || state.mode == Mode.draining && !busy) else drain;
        require desired == null || desired == release else conflict;
        require configured(release, params.period) && params.capacity > 0 else invalid;
        require !params.periodic || release.schedule.first > 0 && aligned(0, release.schedule.first, params.period) else invalid;
        require current == null || current.team == release.team && current.schedule == release.schedule else conflict;
        require current == null || release.bindings >= current.bindings
            && (release.source == current.source || release.source.revision > current.source.revision) else stale;
        require desired == release || release.revision > state.high else stale;
        update { candidate: release, high: release.revision };
    }

    /// The observed revision becomes active only after each group has proved readiness.
    operation activate(owner: Owner, proof: PlacementReceipt) {
        require state.mode != Mode.retired && desired != null && !busy else unavailable;
        require owner == state.owner + 1 else stale;
        require verified(desired, proof) else unready;
        update {
            prior: current, current: desired, candidate: null, owner: owner, mode: Mode.active, online: true,
            next: if state.next == null { desired.schedule.first } else { state.next },
            deadlineVersion: if state.next == null { 1 } else { state.deadlineVersion },
        };
    }

    operation abandon(revision: Revision) {
        require desired != null && revision == desired.revision else stale;
        update { candidate: null };
    }

    #[restart(true)]
    operation restart() {
        update {};
    }

    operation recover(owner: Owner, proof: PlacementReceipt) {
        require !state.online && current != null && state.mode != Mode.retired else unavailable;
        require owner == state.owner + 1 else stale;
        require verified(current, proof) else unready;
        update { online: true, owner: owner };
    }

    operation pause(owner: Owner) {
        require accepting && owner == state.owner else unavailable;
        update { mode: Mode.paused };
    }

    operation resume(owner: Owner) {
        require state.online && owner == state.owner && desired == null && (state.mode == Mode.paused || state.mode == Mode.draining) else unavailable;
        update { mode: Mode.active };
    }

    operation drain(owner: Owner) {
        require (state.online && owner == state.owner)
            || (!state.online && current != null && state.mode != Mode.retired && !busy && owner == state.owner + 1) else unavailable;
        update { mode: Mode.draining };
    }

    operation rollback(owner: Owner, failed: Revision, proof: PlacementReceipt) {
        require current != null && state.mode == Mode.draining
            && !busy && desired == null else drain;
        require owner == state.owner + 1 && current.revision == failed else stale;
        require state.prior != null && verified(restored(state.prior, current), proof) else unready;
        update {
            owner: owner, current: proof.installed, prior: null, mode: Mode.active, online: true,
            rollbacks: state.rollbacks + 1,
        };
    }

    operation retire(owner: Owner) {
        require state.mode == Mode.draining && !busy && desired == null
            && owner == (if state.online { state.owner } else { state.owner + 1 }) else drain;
        update { owner: owner, mode: Mode.retired, online: false };
    }

    /// The trusted periodic timer identifies a missed interval on reattachment.
    /// Keep a receipt for the gap and resume at the next actual tick with no burst.
    operation missed(owner: Owner, window: MissedWindow) {
        require state.online && owner == state.owner else offline;
        require state.next != null && window.first == state.next && window.resume >= window.first + params.period else invalid;
        require aligned(window.first, window.resume, params.period) else invalid;
        update {
            next: window.resume, deadlineVersion: state.deadlineVersion + 1,
            latestWindow: window, missedWindows: state.missedWindows + 1,
        };
    }

    /// The installed timer or its durable owner supplies the exact intended instant.
    /// The next instant, assignment and skipped count advance together.
    operation due(owner: Owner, instant: Time) {
        require state.online && current != null && state.next != null else offline;
        require state.owner == owner else stale;
        require instant == state.next else out-of-order;
        let skip = !accepting || !available || state.started >= params.capacity || any(state.jobs, |j| background(j.cause));
        let run = occurrence(current.team, current.schedule.id, instant);
        let job = Assignment {run: run, revision: current.revision, owner: owner, cause: Cause.scheduled(instant)};
        emit Assigned {run: run, prompt: "Triage pending issues."} when !skip;
        update {
            next: instant + params.period, deadlineVersion: state.deadlineVersion + 1,
            jobs: if skip { state.jobs } else { append(state.jobs, job) },
            started: if skip { state.started } else { state.started + 1 },
            skipped: if skip { state.skipped + 1 } else { state.skipped },
        };
    }

    /// Keep a committed thread event idempotent even after its worker has completed.
    /// Only the inbox grants the team a turn. An acknowledged event can still be deduplicated.
    operation receive(owner: Owner, snapshot: inbound::Snapshot, event: inbound::EventId, at: inbound::Instant) {
        require state.online && current != null else offline;
        require state.owner == owner else stale;
        let entry = committed(current, snapshot, event);
        require entry != null && entry.run != null else denied;
        let existing = lookup(state.jobs + map(state.receipts, |r| r.result.assignment), entry.run);
        let earlier: Delivery? = if existing == null { null } else { delivered(existing) };
        require existing == null || earlier != null && earlier.message == entry.message else conflict;
        let claim = inbound::held(snapshot.claims, event);
        let work = inbound::assignment(snapshot, event, current.team.name, current.source.revision, at);
        require existing != null || claim != null && work != null && work.run == entry.run && work.issue == entry.message.issue
            && work.generation > 0 && work.generation <= current.source.attempts
            && !contains(map(snapshot.results, |r| r.claim.event), event) else denied;
        require existing != null || accepting && available else unavailable;
        require existing != null || state.started < params.capacity else full;
        let job: Assignment = if existing != null { existing } else {
            Assignment {
                run: entry.run, revision: current.revision, owner: owner,
                cause: Cause.event(Delivery {message: entry.message, source: current.source, claim: claim}),
            }
        };
        emit Assigned {run: entry.run, prompt: "Check issue " + str(entry.message.issue) + "."} when existing == null;
        update {
            jobs: if existing != null { state.jobs } else { append(state.jobs, job) },
            started: if existing != null { state.started } else { state.started + 1 },
        };
    }

    /// A replacement owner reads back earlier work. It may never dispatch it a second time.
    operation complete(owner: Owner, result: Result, origin: Origin) {
        require state.online else offline;
        require state.owner == owner else stale;
        let job = result.assignment;
        let receipt = Receipt {result: result, recordedBy: owner, origin: origin};
        let repeat = any(state.receipts, |r| r.result == result);
        require repeat || !contains(sealed, job.run) else conflict;
        require repeat || contains(state.jobs, job) && contains(workerIds, job.run) else missing;
        require (job.owner == owner) == (origin == Origin.worker) else reconcile;
        emit Finished {run: job.run, turn: 1, text: str(result.status)} when !repeat;
        update {
            jobs: filter(state.jobs, |j| j.run != job.run),
            receipts: if repeat { state.receipts } else { append(state.receipts, receipt) },
        };
    }

    query status() -> Status { metrics }
}
