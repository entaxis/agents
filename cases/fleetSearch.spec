systems 2

package fleet;

use agentic-sdk;

fn searchedSource() -> agentic-sdk::Subscription {
    agentic-sdk::Subscription {
        tenant: 8, app: "A1", installation: "I1", workspace: "T1", channel: "C1", member: "U1",
        revision: 7, capacity: 2, lease: 5, attempts: 2,
    }
}

/// The second release brings a new program and a new credential.
fn searchedRelease(revision: agentic-sdk::FleetRevision, bindings: Int) -> agentic-sdk::Release {
    let image = if revision == 1 { sha256("one") } else { sha256("two") };
    agentic-sdk::Release {
        team: agentic-sdk::FleetIdentity {tenant: 8, name: "support"}, revision: revision, configuration: revision, bindings: bindings,
        placements: [
            agentic-sdk::FleetMember {group: agentic-sdk::Group.intake, deployment: "intake", imageDigest: image, replicas: 1},
            agentic-sdk::FleetMember {group: agentic-sdk::Group.workers, deployment: "workers", imageDigest: image, replicas: 2},
            agentic-sdk::FleetMember {group: agentic-sdk::Group.triage, deployment: "triage", imageDigest: image, replicas: 1},
        ],
        source: searchedSource(), schedule: agentic-sdk::Schedule {id: "periodic", first: 60, period: 60},
    }
}

fn searchedProof(release: agentic-sdk::Release) -> agentic-sdk::PlacementReceipt {
    agentic-sdk::PlacementReceipt {installed: release, groups: map(release.placements, |p| agentic-sdk::FleetObservation {
        placement: p, capabilities: agentic-sdk::required_capabilities(p.group), ready: p.replicas,
    })}
}

/// `edited` is a second body under the same event.
fn searchedInbox(edited: Bool) -> agentic-sdk::Snapshot {
    let message = agentic-sdk::Mention {
        event: "E1", workspace: "T1", channel: "C1", sender: "U1", origin: agentic-sdk::InboundOrigin.member,
        timestamp: if edited { "10.201" } else { "10.200" }, thread: null, issue: 42,
    };
    agentic-sdk::Snapshot {
        subscription: searchedSource(), entries: [agentic-sdk::InboundEntry {message: message, position: 1, run: agentic-sdk::route_run_id(searchedSource(), message)}],
        claims: [agentic-sdk::InboundLease {event: "E1", worker: "support", generation: 1, expires: 6}], results: [], clock: 1, expired: 0, revoked: false,
    }
}

fn searchedTick(instant: Time) -> agentic-sdk::RunId {
    agentic-sdk::occurrence(agentic-sdk::FleetIdentity {tenant: 8, name: "support"}, "periodic", instant)
}

fn searchedMention() -> agentic-sdk::RunId {
    agentic-sdk::route_run_id(searchedSource(), searchedInbox(false).entries[0].message)
}

/// The cause the fleet keeps for the mention.
fn searchedCause(edited: Bool) -> agentic-sdk::FleetCause {
    let inbox = searchedInbox(edited);
    agentic-sdk::FleetCause.event(agentic-sdk::FleetDelivery {message: inbox.entries[0].message, source: searchedSource(), claim: inbox.claims[0]})
}

enum Step { recover, activate, rollback, pause, resume, drain, retire, miss, tick, mention, report }

/// Drives a real fleet with small values. A step the fleet refuses changes nothing.
/// The clock stops at `until`. `late` lets the owner before this one try a step.
system FleetSearch {
    params { restarts: Int = 1; until: Time = 180; }
    part service: agentic-sdk::FleetCoordinator { capacity: 3 };
    state { restarts: Int = 0; trespassed: Bool = false; swallowed: Bool = false; }

    event Staged { release: agentic-sdk::Release; }
    event Activated { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    event Restarted {}
    event Recovered { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    event Paused { owner: agentic-sdk::Owner; }
    event Resumed { owner: agentic-sdk::Owner; }
    event Drained { owner: agentic-sdk::Owner; }
    event Abandoned { revision: agentic-sdk::FleetRevision; }
    event RolledBack { owner: agentic-sdk::Owner; failed: agentic-sdk::FleetRevision; proof: agentic-sdk::PlacementReceipt; }
    event Retired { owner: agentic-sdk::Owner; }
    event Missed { owner: agentic-sdk::Owner; window: agentic-sdk::MissedWindow; }
    event Ticked { owner: agentic-sdk::Owner; instant: Time; }
    event Notified { owner: agentic-sdk::Owner; snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; at: agentic-sdk::InboundInstant; }
    event Recorded { owner: agentic-sdk::Owner; result: agentic-sdk::FleetResult; origin: agentic-sdk::FleetOrigin; }

    deliver {
        Staged: [service.stage];
        Activated: [service.activate];
        Restarted: [service.restart];
        Recovered: [service.recover];
        Paused: [service.pause];
        Resumed: [service.resume];
        Drained: [service.drain];
        Abandoned: [service.abandon];
        RolledBack: [service.rollback];
        Retired: [service.retire];
        Missed: [service.missed];
        Ticked: [service.due];
        Notified: [service.receive];
        Recorded: [service.complete];
    }

    let going: Bool = !state.trespassed && !state.swallowed;
    let mode: agentic-sdk::FleetMode = parts.service.mode;
    let online: Bool = parts.service.online;
    let owner: agentic-sdk::Owner = parts.service.owner;
    /// The owner of an online fleet, or the next one of an offline fleet.
    let acting: agentic-sdk::Owner = if online { owner } else { owner + 1 };
    let current: agentic-sdk::Release? = parts.service.current;
    let candidate: agentic-sdk::Release? = parts.service.candidate;
    let next: Time? = parts.service.next;
    let jobs: List<agentic-sdk::FleetAssignment> = parts.service.jobs;
    let receipts: List<agentic-sdk::FleetReceipt> = parts.service.receipts;
    let started: Int = parts.service.started;
    let skipped: Int = parts.service.skipped;
    let rollbacks: Int = parts.service.rollbacks;
    let windows: Int = parts.service.missed_windows;
    let done: List<agentic-sdk::FleetAssignment> = map(receipts, |r| r.result.assignment);
    let runs: List<agentic-sdk::RunId> = map(jobs + done, |j| j.run);

    operation begin() {
        emit Staged {release: searchedRelease(1, 7)};
        emit Activated {owner: 1, proof: searchedProof(searchedRelease(1, 7))};
        update {};
    }

    operation stop() {
        require going && online && state.restarts < params.restarts else unknown;
        emit Restarted;
        update { restarts: state.restarts + 1 };
    }

    operation recover() {
        require going && current != null else unknown;
        emit Recovered {owner: owner + 1, proof: searchedProof(current)};
        update {};
    }

    operation pause() {
        require going else unknown;
        emit Paused {owner: owner};
        update {};
    }

    operation resume() {
        require going else unknown;
        emit Resumed {owner: owner};
        update {};
    }

    operation drain() {
        require going else unknown;
        emit Drained {owner: acting};
        update {};
    }

    operation retire() {
        require going else unknown;
        emit Retired {owner: acting};
        update {};
    }

    operation miss() {
        require going && next != null && next < params.until else unknown;
        emit Missed {owner: owner, window: agentic-sdk::MissedWindow {first: next, resume: next + 60}};
        update {};
    }

    /// `again` repeats the instant before the next one.
    operation tick(again: Bool) {
        require going && next != null && (again || next < params.until) else unknown;
        emit Ticked {owner: owner, instant: if again { next - 60 } else { next }};
        update {};
    }

    /// The bodies are alike, so the edited one never comes first.
    /// `swallowed` says that the fleet accepted a second body under a known event.
    operation mention(edited: Bool) {
        require going && (!edited || contains(runs, searchedMention())) else unknown;
        emit Notified {owner: owner, snapshot: searchedInbox(edited), event: "E1", at: 1};
        update { swallowed: edited };
    }

    /// Reports the run at this place in the history, finished or not.
    operation report(index: Int, origin: agentic-sdk::FleetOrigin) {
        require going && index < len(jobs + done) else unknown;
        emit Recorded {owner: owner, result: agentic-sdk::FleetResult {assignment: (jobs + done)[index], status: agentic-sdk::IssueStatus.open}, origin: origin};
        update {};
    }

    /// Only replaces an installed release. `begin` installs the first one.
    operation stage(revision: agentic-sdk::FleetRevision, bindings: Int) {
        require going && current != null else unknown;
        emit Staged {release: searchedRelease(revision, bindings)};
        update {};
    }

    operation activate() {
        require going && candidate != null else unknown;
        emit Activated {owner: owner + 1, proof: searchedProof(candidate)};
        update {};
    }

    operation abandon() {
        require going && candidate != null else unknown;
        emit Abandoned {revision: candidate.revision};
        update {};
    }

    operation rollback(bindings: Int) {
        require going && current != null else unknown;
        emit RolledBack {owner: owner + 1, failed: current.revision, proof: searchedProof(searchedRelease(1, bindings))};
        update {};
    }

    /// The owner before this one tries one step. A refusal leaves no trace, so `trespassed`
    /// says that the fleet accepted it.
    operation late(step: Step) {
        require going && current != null && next != null && owner > 1 && (step != Step.report || len(jobs) > 0) else unknown;
        emit Recovered {owner: owner, proof: searchedProof(current)} when step == Step.recover;
        emit Activated {owner: owner, proof: searchedProof(if candidate == null { current } else { candidate })} when step == Step.activate;
        emit RolledBack {owner: owner, failed: current.revision, proof: searchedProof(searchedRelease(1, 8))} when step == Step.rollback;
        emit Paused {owner: acting - 1} when step == Step.pause;
        emit Resumed {owner: acting - 1} when step == Step.resume;
        emit Drained {owner: acting - 1} when step == Step.drain;
        emit Retired {owner: acting - 1} when step == Step.retire;
        emit Missed {owner: acting - 1, window: agentic-sdk::MissedWindow {first: next, resume: next + 60}} when step == Step.miss;
        emit Ticked {owner: acting - 1, instant: next} when step == Step.tick;
        emit Notified {owner: acting - 1, snapshot: searchedInbox(false), event: "E1", at: 1} when step == Step.mention;
        emit Recorded {owner: acting - 1, result: agentic-sdk::FleetResult {assignment: jobs[0], status: agentic-sdk::IssueStatus.open}, origin: agentic-sdk::FleetOrigin.worker} when step == Step.report;
        update { trespassed: true };
    }
}

/// A schedule and a mention under one release, while the owner is lost and replaced once.
#[extends(FleetSearch)]
system WorkSearch {
    deliver {
        Staged: [service.stage];
        Activated: [service.activate];
        Restarted: [service.restart];
        Recovered: [service.recover];
        Paused: [service.pause];
        Resumed: [service.resume];
        Drained: [service.drain];
        RolledBack: [service.rollback];
        Retired: [service.retire];
        Missed: [service.missed];
        Ticked: [service.due];
        Notified: [service.receive];
        Recorded: [service.complete];
    }

    let mentioned: Bool = contains(runs, searchedMention());
    let first: Bool = contains(runs, searchedTick(60));

    explore {
        actions: ["begin", "stop", "recover", "drain", "retire", "tick", "mention", "report", "late"];
        inputs: {
            tick: {again: [false, true]},
            mention: {edited: [false, true]},
            late: {step: ["recover", "drain", "retire", "tick", "mention", "report"]},
            report: {index: [0, 1], origin: ["worker", "recovery"]},
        };
    }

    property fleet-stays-valid {
        formula: "AG invariants";
    }

    property an-earlier-owner-can-do-nothing {
        formula: "AG {!state.trespassed}";
    }

    property a-run-has-one-assignment {
        formula: "AG {len(set(let.runs)) == len(let.runs) && len(let.runs) == let.started}";
    }

    property a-finished-mention-stays-finished {
        formula: "AG ({any(let.done, |j| j.run == searchedMention())} -> AG {any(let.done, |j| j.run == searchedMention()) && !any(let.jobs, |j| j.run == searchedMention())})";
    }

    property a-finished-tick-stays-finished {
        formula: "AG ({any(let.done, |j| j.run == searchedTick(60))} -> AG {any(let.done, |j| j.run == searchedTick(60)) && !any(let.jobs, |j| j.run == searchedTick(60))})";
    }

    property a-started-mention-is-never-lost {
        formula: "AG ({let.mentioned} -> AG {let.mentioned})";
    }

    property a-started-tick-is-never-lost {
        formula: "AG ({let.first} -> AG {let.first})";
    }

    property a-passed-instant-never-starts {
        formula: "AG ({let.next != null && let.next > 60 && !let.first} -> AG {!let.first})";
    }

    property the-first-body-of-a-mention-counts {
        formula: "AG ({any(let.jobs, |j| j.cause == searchedCause(false))} -> AG {!any(let.jobs + let.done, |j| j.cause == searchedCause(true))})";
    }

    property a-second-body-is-refused {
        formula: "AG {!state.swallowed}";
    }

    property a-receipt-names-its-recorder {
        formula: "AG {all(let.receipts, |r| (r.origin == agentic-sdk::FleetOrigin.recovery) == (r.result.assignment.owner == 1 && r.recordedBy == 2))}";
    }

    property one-scheduled-run-at-a-time {
        formula: "AG {count(let.jobs, |j| j.run != searchedMention()) <= 1}";
    }

    property a-draining-fleet-starts-nothing {
        formula: "AG ({let.mode == agentic-sdk::FleetMode.draining && let.started == 1} -> AG {let.started == 1})";
    }

    property a-retired-fleet-stays-retired {
        formula: "AG ({let.mode == agentic-sdk::FleetMode.retired} -> AG {let.mode == agentic-sdk::FleetMode.retired && !let.online && len(let.jobs) == 0})";
    }

    property an-offline-fleet-starts-nothing {
        formula: "AG ({!let.online && let.started == 1} -> AX {let.started == 1})";
    }

    property every-job-can-finish {
        formula: "AG ({let.going && len(let.jobs) > 0} -> EF {len(let.jobs) == 0})";
    }

    property every-fleet-can-retire {
        formula: "AG ({let.going} -> EF {let.mode == agentic-sdk::FleetMode.retired})";
    }

    property can-recover-a-run {
        formula: "EF {any(let.receipts, |r| r.origin == agentic-sdk::FleetOrigin.recovery)}";
    }

    property can-finish-a-run {
        formula: "EF {any(let.receipts, |r| r.origin == agentic-sdk::FleetOrigin.worker)}";
    }

    property can-run-both-sources {
        formula: "EF {len(let.jobs) == 2}";
    }

    property can-skip-an-overlap {
        formula: "EF {let.skipped == 1 && len(let.jobs) == 1 && let.mode == agentic-sdk::FleetMode.active}";
    }

    property can-retire-after-work {
        formula: "EF {let.mode == agentic-sdk::FleetMode.retired && len(let.receipts) == 2}";
    }
}

/// Two releases, a rollback and one instant, while the fleet is paused, drained and lost once.
#[extends(FleetSearch)]
system ReleaseSearch {
    params { restarts: Int = 1; until: Time = 120; }

    deliver {
        Staged: [service.stage];
        Activated: [service.activate];
        Restarted: [service.restart];
        Recovered: [service.recover];
        Paused: [service.pause];
        Resumed: [service.resume];
        Drained: [service.drain];
        Abandoned: [service.abandon];
        RolledBack: [service.rollback];
        Retired: [service.retire];
        Missed: [service.missed];
        Ticked: [service.due];
        Notified: [service.receive];
        Recorded: [service.complete];
    }

    explore {
        actions: ["begin", "stop", "recover", "pause", "resume", "drain", "retire", "miss", "tick", "report", "stage", "activate", "abandon", "rollback", "late"];
        inputs: {
            tick: {again: [false]},
            report: {index: [0], origin: ["worker", "recovery"]},
            stage: {revision: [1, 2], bindings: [8]},
            rollback: {bindings: [7, 8]},
            late: {step: ["recover", "activate", "rollback", "pause", "resume", "drain", "retire", "miss", "tick", "report"]},
        };
    }

    property fleet-stays-valid {
        formula: "AG invariants";
    }

    property an-earlier-owner-can-do-nothing {
        formula: "AG {!state.trespassed}";
    }

    property a-rollback-keeps-the-new-bindings {
        formula: "AG ({let.current != null && let.current.bindings == 8} -> AG {let.current.bindings == 8})";
    }

    property a-failed-release-never-returns {
        formula: "AG ({let.rollbacks == 1} -> AG {let.rollbacks == 1 && let.current.revision == 1 && let.candidate == null})";
    }

    property a-rollback-revives-no-run {
        formula: "AG ({len(let.done) == 1} -> AG {len(let.done) == 1 && let.started == 1 && len(let.jobs) == 0})";
    }

    property a-release-changes-without-open-work {
        formula: "AG ({len(let.jobs) == 1 && let.current.revision == 1} -> AX {let.current.revision == 1})";
    }

    property a-passed-instant-never-starts {
        formula: "AG ({let.next == 120 && let.started == 0} -> AG {let.next == 120 && let.started == 0})";
    }

    property a-paused-fleet-starts-nothing {
        formula: "AG ({let.mode == agentic-sdk::FleetMode.paused && let.started == 0} -> AX {let.started == 0})";
    }

    property a-restart-keeps-the-pause {
        formula: "AG ({let.mode == agentic-sdk::FleetMode.paused && !let.online} -> AX {let.mode != agentic-sdk::FleetMode.active})";
    }

    property a-staged-release-is-not-in-use {
        formula: "AG ({let.candidate != null && let.current != null} -> {let.mode == agentic-sdk::FleetMode.draining && let.current.revision == 1 && len(let.jobs) == 0})";
    }

    property a-retired-fleet-stays-retired {
        formula: "AG ({let.mode == agentic-sdk::FleetMode.retired} -> AG {let.mode == agentic-sdk::FleetMode.retired && !let.online && len(let.jobs) == 0})";
    }

    property a-retired-fleet-starts-nothing {
        formula: "AG ({let.mode == agentic-sdk::FleetMode.retired && let.started == 0} -> AG {let.started == 0})";
    }

    property every-job-can-finish {
        formula: "AG ({let.going && len(let.jobs) > 0} -> EF {len(let.jobs) == 0})";
    }

    property every-fleet-can-retire {
        formula: "AG ({let.going} -> EF {let.mode == agentic-sdk::FleetMode.retired})";
    }

    property every-fleet-can-serve-again {
        formula: "AG ({let.going && let.mode != agentic-sdk::FleetMode.retired} -> EF {let.mode == agentic-sdk::FleetMode.active && let.online})";
    }

    property can-roll-back-and-work {
        formula: "EF {let.rollbacks == 1 && len(let.jobs) == 1}";
    }

    property can-run-the-second-release {
        formula: "EF {let.current != null && let.current.revision == 2 && len(let.jobs) == 1}";
    }

    property can-miss-an-instant {
        formula: "EF {let.windows == 1}";
    }

    property can-skip-while-paused {
        formula: "EF {let.mode == agentic-sdk::FleetMode.paused && let.skipped == 1}";
    }

    property can-resume {
        formula: "EF ({let.mode == agentic-sdk::FleetMode.paused} && EX {let.mode == agentic-sdk::FleetMode.active})";
    }

    property can-abandon-a-release {
        formula: "EF ({let.current != null && let.candidate != null} && EX {let.candidate == null && let.current.revision == 1})";
    }
}
