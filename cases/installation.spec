systems 2

use agents;
use fleet;
use inbound;

/// The host owns the durable source and placement observations.
/// A fresh process can resume the same two outstanding assignments.
system InstalledTeam {
    part service: fleet::Fleet {};
    part source: inbound::MentionInbox {};

    event Staged { release: fleet::Release; }
    event Active { owner: fleet::Owner; proof: fleet::PlacementReceipt; }
    event Recovered { owner: fleet::Owner; proof: fleet::PlacementReceipt; }
    event Restored { owner: fleet::Owner; failed: fleet::Revision; proof: fleet::PlacementReceipt; }
    event Scheduled { owner: fleet::Owner; instant: Time; }
    event Notified { owner: fleet::Owner; snapshot: inbound::Snapshot; event: inbound::EventId; at: inbound::Instant; }
    event Settled {
        event: inbound::EventId;
        worker: inbound::Worker;
        generation: inbound::Epoch;
        revision: inbound::Revision;
        at: inbound::Instant;
        status: agents::IssueStatus;
    }
    event Recorded { owner: fleet::Owner; result: fleet::Result; origin: fleet::Origin; }
    event Installed { subscription: inbound::Subscription; }
    event Delivered { tenant: inbound::Tenant; app: String; installation: String; revision: inbound::Revision; message: inbound::Mention; }

    deliver {
        Staged: [service.stage];
        Active: [service.activate];
        Recovered: [service.recover];
        Restored: [service.rollback];
        Scheduled: [service.due];
        Notified: [service.receive];
        Recorded: [service.complete];
        Settled: [source.finish];
        Installed: [source.install];
        Delivered: [source.receive];
    }

    operation install() {
        emit Staged {release: fleet::support(1, 7)};
        emit Active {owner: 1, proof: fleet::proof(1, 7)};
        emit Installed {subscription: inbound::support()};
        emit Delivered {tenant: 8, app: "A1", installation: "I1", revision: 7, message: fleet::arrived("10.200")};
        update {};
    }

    operation tick() {
        require parts.service.next != null else offline;
        emit Scheduled {owner: parts.service.owner, instant: parts.service.next};
        update {};
    }

    operation redeliver() {
        emit Delivered {tenant: 8, app: "A1", installation: "I1", revision: 7, message: fleet::arrived("10.200")};
        emit Notified {owner: parts.service.owner, snapshot: parts.source.let.snapshot, event: "E42", at: parts.source.clock};
        update {};
    }

    operation recover() {
        emit Recovered {owner: 2, proof: fleet::proof(1, 7)};
        update {};
    }

    operation reconcile() {
        emit Recorded {owner: 2, result: fleet::done(fleet::thread(1, 1)), origin: fleet::Origin.recovery};
        emit Recorded {owner: 2, result: fleet::done(fleet::scheduled(60, 1, 1)), origin: fleet::Origin.recovery};
        update {};
    }

    operation observe() {
        let job: fleet::Assignment? = fleet::lookup(parts.service.jobs, fleet::thread(1, 1).run);
        require job != null else pending;
        emit Recorded {owner: parts.service.owner, result: fleet::done(job), origin: fleet::Origin.worker};
        update {};
    }

    operation settle(at: inbound::Instant) {
        let answers: List<fleet::Receipt> = filter(parts.service.receipts, |r| r.result.assignment.run == fleet::thread(1, 1).run);
        require len(answers) == 1 else pending;
        let delivery: fleet::Delivery? = fleet::settleable(answers[0].result.assignment, parts.source.let.snapshot, at);
        require delivery != null else stale;
        emit Settled {
            event: delivery.claim.event, worker: delivery.claim.worker, generation: delivery.claim.generation, revision: delivery.source.revision, at: at,
            status: answers[0].result.status,
        };
        update {};
    }

    operation rotate() {
        emit Staged {release: fleet::support(2, 8)};
        emit Active {owner: parts.service.owner + 1, proof: fleet::proof(2, 8)};
        update {};
    }

    operation rollback() {
        emit Restored {owner: parts.service.owner + 1, failed: 2, proof: fleet::proof(1, 8)};
        update {};
    }

    operation finish() {
        emit Recorded {owner: 4, result: fleet::done(fleet::scheduled(180, 1, 4)), origin: fleet::Origin.worker};
        update {};
    }
}

instance installed {
    system: InstalledTeam;
}

instance paused {
    system: InstalledTeam;
}

instance currentLease {
    system: InstalledTeam;
}

instance oldLease {
    system: InstalledTeam;
}

instance offline {
    system: InstalledTeam;
}
