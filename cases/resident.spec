systems 2

package fleet;

use inbound;
use agentic-sdk;

/// The file-backed service uses a synthetic placement and one-turn read receipts.
/// Set the initial deadline from the running service's own periodic clock.
fn timedRelease(first: Time, period: Duration) -> agentic-sdk::Release {
    let source = support(1, 7);
    agentic-sdk::Release {
        team: source.team, revision: source.revision, configuration: source.configuration, bindings: source.bindings,
        placements: source.placements, source: source.source,
        schedule: agentic-sdk::Schedule {id: source.schedule.id, first: first, period: period},
    }
}

fn placed(release: agentic-sdk::Release) -> agentic-sdk::PlacementReceipt {
    agentic-sdk::PlacementReceipt {installed: release, groups: map(release.placements, |p| agentic-sdk::FleetObservation {
        placement: p, capabilities: agentic-sdk::required_capabilities(p.group), ready: p.replicas,
    })}
}

#[extends(agentic-sdk::Periodic)]
system Periodic {
    part source: agentic-sdk::MentionInbox {};

    event Subscribed { subscription: agentic-sdk::Subscription; }
    event Delivered { tenant: agentic-sdk::InboundTenant; app: String; installation: String; revision: agentic-sdk::InboundRevision; message: agentic-sdk::Mention; }
    event Claimed { event: agentic-sdk::EventId; root: agentic-sdk::Timestamp; revision: agentic-sdk::InboundRevision; worker: agentic-sdk::InboundWorker; at: agentic-sdk::InboundInstant; }
    event Notified { owner: agentic-sdk::Owner; snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; at: agentic-sdk::InboundInstant; }
    event Settled {
        event: agentic-sdk::EventId;
        worker: agentic-sdk::InboundWorker;
        generation: agentic-sdk::Epoch;
        revision: agentic-sdk::InboundRevision;
        at: agentic-sdk::InboundInstant;
        status: agentic-sdk::IssueStatus;
    }
    event Install { release: agentic-sdk::Release; }
    event Ready { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    event Reported { owner: agentic-sdk::Owner; result: agentic-sdk::FleetResult; origin: agentic-sdk::FleetOrigin; }
    event Sample { at: Time; status: agentic-sdk::FleetStatus; }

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
        let jobs: List<agentic-sdk::FleetAssignment> = parts.fleet.jobs;
        let resident: List<agentic-sdk::FleetAssignment> = filter(jobs, |job| !agentic-sdk::background(job.cause));
        let timed: List<agentic-sdk::FleetAssignment> = filter(jobs, |job| agentic-sdk::background(job.cause));
        let grant: agentic-sdk::FleetDelivery? = if len(resident) == 1 { agentic-sdk::settleable(resident[0], parts.source.let.snapshot, 2) } else { null };
        require len(resident) == 0 || grant != null else stale;
        emit Install {release: release} when start;
        emit Ready {owner: 1, proof: placed(release)} when start;
        emit Subscribed {subscription: inbound::support()} when start;
        emit Delivered {tenant: 8, app: "A1", installation: "I1", revision: 7, message: arrived("10.200")};
        emit Claimed {event: "E42", root: "10.100", revision: 7, worker: "support", at: 1} when start;
        emit Notified {owner: parts.fleet.owner, snapshot: parts.source.let.snapshot, event: "E42", at: parts.source.clock} when !start;
        emit Reported {owner: parts.fleet.owner, result: done(resident[0]), origin: agentic-sdk::FleetOrigin.worker} when len(resident) > 0;
        emit Settled {
            event: grant.claim.event, worker: grant.claim.worker, generation: grant.claim.generation,
            revision: grant.source.revision, at: 2, status: done(resident[0]).status,
        } when grant != null;
        emit Reported {owner: parts.fleet.owner, result: done(timed[0]), origin: agentic-sdk::FleetOrigin.worker} when len(timed) > 0;
        emit Sample {at: at, status: parts.fleet.let.metrics};
        update {};
    }
}
