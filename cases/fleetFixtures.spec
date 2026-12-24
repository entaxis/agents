systems 2

package fleet;

use agentic-sdk;
use inbound;

fn arrived(timestamp: agentic-sdk::Timestamp) -> agentic-sdk::Mention {
    inbound::mention("E42", "U1", agentic-sdk::InboundOrigin.member, timestamp, "10.100")
}

fn delivery(timestamp: agentic-sdk::Timestamp) -> agentic-sdk::Snapshot {
    snapshotFor(arrived(timestamp), [leaseFor("support")], false)
}

fn done(job: agentic-sdk::FleetAssignment) -> agentic-sdk::FleetResult {
    agentic-sdk::FleetResult {assignment: job, status: agentic-sdk::IssueStatus.open}
}

fn leaseFor(worker: agentic-sdk::InboundWorker) -> agentic-sdk::InboundLease {
    agentic-sdk::InboundLease {event: "E42", worker: worker, generation: 1, expires: 6}
}

fn member(name: String, kind: agentic-sdk::Group, count: Int, revision: agentic-sdk::FleetRevision) -> agentic-sdk::FleetMember {
    agentic-sdk::FleetMember {group: kind, deployment: name, imageDigest: sha256("recorded-image-" + str(revision)), replicas: count}
}

fn proof(revision: agentic-sdk::FleetRevision, bindings: Int) -> agentic-sdk::PlacementReceipt {
    let release = support(revision, bindings);
    agentic-sdk::PlacementReceipt {installed: release, groups: map(release.placements, |p| agentic-sdk::FleetObservation {
        placement: p, capabilities: agentic-sdk::required_capabilities(p.group), ready: p.replicas,
    })}
}

fn scheduled(instant: Time, revision: agentic-sdk::FleetRevision, owner: agentic-sdk::Owner) -> agentic-sdk::FleetAssignment {
    let release = support(revision, 7);
    agentic-sdk::FleetAssignment {run: agentic-sdk::occurrence(release.team, release.schedule.id, instant), revision: revision, owner: owner, cause: agentic-sdk::FleetCause.scheduled(instant)}
}

fn snapshotFor(message: agentic-sdk::Mention, claims: List<agentic-sdk::InboundLease>, revoked: Bool) -> agentic-sdk::Snapshot {
    let entry = agentic-sdk::InboundEntry {message: message, position: 1, run: agentic-sdk::route_run_id(inbound::support(), message)};
    agentic-sdk::Snapshot {subscription: inbound::support(), entries: [entry], claims: claims, results: [], clock: 1, expired: 0, revoked: revoked}
}

fn support(revision: agentic-sdk::FleetRevision, bindings: Int) -> agentic-sdk::Release {
    agentic-sdk::Release {
        team: agentic-sdk::FleetIdentity {tenant: 8, name: "support"}, revision: revision, configuration: revision, bindings: bindings,
        placements: [
            member("intake", agentic-sdk::Group.intake, 1, revision), member("workers", agentic-sdk::Group.workers, 2, revision),
            member("triage", agentic-sdk::Group.triage, 1, revision),
        ],
        source: inbound::support(), schedule: agentic-sdk::Schedule {id: "periodic", first: 60, period: 60},
    }
}

fn thread(revision: agentic-sdk::FleetRevision, owner: agentic-sdk::Owner) -> agentic-sdk::FleetAssignment {
    let message = arrived("10.200");
    agentic-sdk::FleetAssignment {run: agentic-sdk::route_run_id(inbound::support(), message), revision: revision, owner: owner, cause: agentic-sdk::FleetCause.event(agentic-sdk::FleetDelivery {message: message, source: inbound::support(), claim: leaseFor("support")})}
}
