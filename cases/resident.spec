systems 2

package fleet;

use agents;
use inbound;

/// The file-backed service uses a synthetic placement and one-turn read receipts.
/// Set the initial deadline from the running service's own periodic clock.
fn timedRelease(first: Time, period: Duration) -> Release {
    let source = support(1, 7);
    Release {
        team: source.team, revision: source.revision, configuration: source.configuration, bindings: source.bindings,
        placements: source.placements, source: source.source,
        schedule: Schedule {id: source.schedule.id, first: first, period: period},
    }
}

fn placed(release: Release) -> PlacementReceipt {
    PlacementReceipt {installed: release, groups: map(release.placements, |p| Observation {
        placement: p, capabilities: required(p.group), ready: p.replicas,
    })}
}

extend system Periodic {
    part source: inbound::MentionInbox {};

    event Subscribed { subscription: inbound::Subscription; }
    event Delivered { tenant: inbound::Tenant; app: String; installation: String; revision: inbound::Revision; message: inbound::Mention; }
    event Claimed { event: inbound::EventId; root: inbound::Timestamp; revision: inbound::Revision; worker: inbound::Worker; at: inbound::Instant; }
    event Notified { owner: Owner; snapshot: inbound::Snapshot; event: inbound::EventId; at: inbound::Instant; }
    event Settled {
        event: inbound::EventId;
        worker: inbound::Worker;
        generation: inbound::Epoch;
        revision: inbound::Revision;
        at: inbound::Instant;
        status: agents::IssueStatus;
    }
    event Install { release: Release; }
    event Ready { owner: Owner; proof: PlacementReceipt; }
    event Reported { owner: Owner; result: Result; origin: Origin; }
    event Sample { at: Time; status: Status; }

    deliver {
        Subscribed: [source.install];
        Delivered: [source.receive];
        Claimed: [source.claim];
        Notified: [fleet.receive];
        Settled: [source.finish];
        Install: [fleet.stage];
        Ready: [fleet.activate];
        Reported: [fleet.complete];
    }

    operation supervise(at: Time) {
        let start = parts.fleet.current == null;
        let release = timedRelease(at + params.period, params.period);
        let jobs: List<Assignment> = parts.fleet.jobs;
        let resident: List<Assignment> = filter(jobs, |job| !background(job.cause));
        let timed: List<Assignment> = filter(jobs, |job| background(job.cause));
        let grant: Delivery? = if len(resident) == 1 { settleable(resident[0], parts.source.let.snapshot, 2) } else { null };
        require len(resident) == 0 || grant != null else stale;
        emit Install {release: release} when start;
        emit Ready {owner: 1, proof: placed(release)} when start;
        emit Subscribed {subscription: inbound::support()} when start;
        emit Delivered {tenant: 8, app: "A1", installation: "I1", revision: 7, message: arrived("10.200")};
        emit Claimed {event: "E42", root: "10.100", revision: 7, worker: "support", at: 1} when start;
        emit Notified {owner: parts.fleet.owner, snapshot: parts.source.let.snapshot, event: "E42", at: parts.source.clock} when !start;
        emit Reported {owner: parts.fleet.owner, result: done(resident[0]), origin: Origin.worker} when len(resident) > 0;
        emit Settled {
            event: grant.claim.event, worker: grant.claim.worker, generation: grant.claim.generation,
            revision: grant.source.revision, at: 2, status: done(resident[0]).status,
        } when grant != null;
        emit Reported {owner: parts.fleet.owner, result: done(timed[0]), origin: Origin.worker} when len(timed) > 0;
        emit Sample {at: at, status: parts.fleet.let.metrics};
        update {};
    }
}
