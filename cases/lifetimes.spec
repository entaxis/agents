systems 2

package fleet;

use agents;
use inbound;

fn member(name: String, kind: Group, count: Int, revision: Revision) -> Member {
    Member {group: kind, deployment: name, imageDigest: sha256("recorded-image-" + str(revision)), replicas: count}
}

fn support(revision: Revision, bindings: Int) -> Release {
    Release {
        team: Identity {tenant: 8, name: "support"}, revision: revision, configuration: revision, bindings: bindings,
        placements: [
            member("intake", Group.intake, 1, revision), member("workers", Group.workers, 2, revision),
            member("triage", Group.triage, 1, revision),
        ],
        source: inbound::support(), schedule: Schedule {id: "periodic", first: 60, period: 60},
    }
}

fn offGrid(first: Time) -> Release {
    let release = support(1, 7);
    Release {
        team: release.team, revision: release.revision, configuration: release.configuration,
        bindings: release.bindings, placements: release.placements, source: release.source,
        schedule: Schedule {id: release.schedule.id, first: first, period: release.schedule.period},
    }
}

fn proof(revision: Revision, bindings: Int) -> PlacementReceipt {
    let release = support(revision, bindings);
    PlacementReceipt {installed: release, groups: map(release.placements, |p| Observation {
        placement: p, capabilities: required(p.group), ready: p.replicas,
    })}
}

fn partial() -> PlacementReceipt {
    let release = support(1, 7);
    PlacementReceipt {installed: release, groups: map(release.placements, |p| Observation {
        placement: p, capabilities: if p.group == Group.workers { [Capability.leases] } else { required(p.group) }, ready: p.replicas,
    })}
}

fn scheduled(instant: Time, revision: Revision, owner: Owner) -> Assignment {
    let release = support(revision, 7);
    Assignment {run: occurrence(release.team, release.schedule.id, instant), revision: revision, owner: owner, cause: Cause.scheduled(instant)}
}

fn arrived(timestamp: inbound::Timestamp) -> inbound::Mention {
    inbound::mention("E42", "U1", inbound::Origin.member, timestamp, "10.100")
}

fn snapshotFor(message: inbound::Mention, claims: List<inbound::Lease>, revoked: Bool) -> inbound::Snapshot {
    let entry = inbound::Entry {message: message, position: 1, run: inbound::runId(inbound::support(), message)};
    inbound::Snapshot {subscription: inbound::support(), entries: [entry], claims: claims, results: [], clock: 1, expired: 0, revoked: revoked}
}

fn leaseFor(worker: inbound::Worker) -> inbound::Lease {
    inbound::Lease {event: "E42", worker: worker, generation: 1, expires: 6}
}

fn delivery(timestamp: inbound::Timestamp) -> inbound::Snapshot {
    snapshotFor(arrived(timestamp), [leaseFor("support")], false)
}

fn thread(revision: Revision, owner: Owner) -> Assignment {
    let message = arrived("10.200");
    Assignment {run: inbound::runId(inbound::support(), message), revision: revision, owner: owner, cause: Cause.event(Delivery {message: message, source: inbound::support(), claim: leaseFor("support")})}
}

fn done(job: Assignment) -> Result {
    Result {assignment: job, status: agents::IssueStatus.open}
}

extend system Fleet {
    scenario offlineReplacement {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step restart();
        step drain(1) refused(unavailable);
        step drain(2);
        step stage(support(2, 8));
        step activate(2, proof(1, 7)) refused(unready);
        step activate(2, proof(2, 8));
        step due(2, 60);
        expect { metrics.revision == 2; metrics.bindings == 8; metrics.started == 1; }
    }

    scenario pausedAcrossRestart {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step drain(1);
        step stage(support(2, 8));
        step activate(2, proof(2, 8));
        step pause(2);
        step restart();
        step rollback(3, 2, proof(1, 8)) refused(drain);
        step status() expect {
            result.mode == Mode.paused; !result.online; result.owner == 2;
            result.revision == 2; result.bindings == 8;
        };
        step drain(3);
        step rollback(3, 2, proof(1, 8));
        expect { metrics.mode == Mode.active; metrics.online; metrics.owner == 3; metrics.revision == 1; metrics.bindings == 8; }
    }

    scenario retireOffline {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step restart();
        step drain(2);
        step retire(1) refused(drain);
        step retire(2);
        step drain(3) refused(unavailable);
        expect { metrics.mode == Mode.retired; !state.online; state.owner == 2; }
    }

    scenario repeatedReadback {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step due(1, 60);
        step restart();
        step recover(2, proof(1, 7));
        step complete(2, done(scheduled(60, 1, 1)), Origin.recovery);
        step restart();
        step recover(3, proof(1, 7));
        step complete(3, done(scheduled(60, 1, 1)), Origin.recovery);
        step complete(3, done(scheduled(60, 1, 1)), Origin.worker) refused(reconcile);
        step complete(3, Result {assignment: scheduled(60, 1, 1), status: agents::IssueStatus.closed}, Origin.recovery) refused(conflict);
        expect {
            metrics.completed == 1; metrics.recovered == 1;
            state.receipts[0].recordedBy == 2;
        }
    }

    scenario residentGrant {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step receive(1, snapshotFor(arrived("10.200"), [], false), "E42", 1) refused(denied);
        step receive(1, snapshotFor(arrived("10.200"), [leaseFor("foreign")], false), "E42", 1) refused(denied);
        step receive(1, snapshotFor(arrived("10.200"), [leaseFor("support")], true), "E42", 1) refused(denied);
        step receive(1, snapshotFor(inbound::mention("E42", "U2", inbound::Origin.member, "10.200", "10.100"),
            [leaseFor("support")], false), "E42", 1) refused(denied);
        step receive(1, delivery("10.200"), "E42", 0) refused(denied);
        step receive(1, delivery("10.200"), "E42", 6) refused(denied);
        expect { metrics.started == 0; len(workerIds) == 0; }
    }

    /// A stored assignment names its run by this identity, so another compiler must give the same one.
    scenario occurrenceKeepsItsIdentity {
        expect { occurrence(Identity {tenant: 8, name: "support"}, "periodic", 60) == "5b9f7c6e0b6a49a65b94d910c8bd50d5424eeb21f66959cc8b386381e9aec966"; }
    }

    scenario periodAlignment {
        given { params: {periodic: true} }
        step stage(offGrid(0)) refused(invalid);
        step stage(offGrid(45)) refused(invalid);
        step stage(support(1, 7));
        expect { desired.revision == 1; }
    }

    scenario skippedThenRestart {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step pause(1);
        step due(1, 60);
        step status() expect {
            result.next == 120; result.deadlineVersion == 2; result.started == 0; result.skipped == 1; result.owner == 1;
        };
        step restart();
        step recover(2, proof(1, 7));
        step resume(2);
        step due(2, 60) refused(out-of-order);
        step missed(2, MissedWindow {first: 120, resume: 195}) refused(invalid);
        step status() expect {
            result.next == 120; result.deadlineVersion == 2; result.started == 0; result.skipped == 1; result.owner == 2;
        };
        step due(2, 120);
        expect {
            metrics.next == 180; metrics.deadlineVersion == 3;
            metrics.skipped == 1; metrics.started == 1; metrics.owner == 2; state.jobs == [scheduled(120, 1, 2)];
        }
    }

    scenario retainedAtCapacity {
        given { params: {capacity: 1} }
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step due(1, 60);
        step complete(1, done(scheduled(60, 1, 1)), Origin.worker);
        step due(1, 120);
        step restart();
        step recover(2, proof(1, 7));
        step due(2, 120) refused(out-of-order);
        expect {
            metrics.next == 180; metrics.deadlineVersion == 3;
            metrics.skipped == 1; metrics.started == 1; metrics.completed == 1;
        }
    }

    scenario readiness {
        step stage(support(1, 7));
        step receive(1, delivery("10.200"), "E42", 1) refused(offline);
        step activate(1, partial()) refused(unready);
        step activate(1, proof(2, 8)) refused(unready);
        step activate(2, proof(1, 7)) refused(stale);
        step activate(1, proof(1, 7));
        step stage(support(2, 8)) refused(drain);
        step pause(1);
        step receive(1, delivery("10.200"), "E42", 1) refused(unavailable);
        step due(1, 60);
        step resume(1);
        step due(1, 60) refused(out-of-order);
        step due(1, 180) refused(out-of-order);
        step due(1, 120);
        step due(1, 180);
        expect {
            metrics.skipped == 2;
            metrics.started == 1;
            metrics.running == 1;
            workerIds == activeIds;
            metrics.next == 240;
        }
    }

    scenario restartDuringWork {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step receive(1, delivery("10.200"), "E42", 1);
        step receive(1, delivery("10.200"), "E42", 1);
        step due(1, 60);
        step expect { metrics.started == 2; len(workerIds) == 2; };
        step restart();
        step expect { !state.online; metrics.unresolved == 2; len(workerIds) == 2; };
        step drain(2) refused(unavailable);
        step recover(1, proof(1, 7)) refused(stale);
        step recover(2, proof(2, 8)) refused(unready);
        step recover(2, proof(1, 7));
        step due(2, 60) refused(out-of-order);
        step receive(2, delivery("10.200"), "E42", 1);
        step receive(2, delivery("10.201"), "E42", 1) refused(conflict);
        step complete(1, done(thread(1, 1)), Origin.worker) refused(stale);
        step complete(2, done(thread(1, 1)), Origin.worker) refused(reconcile);
        step complete(2, done(thread(1, 1)), Origin.recovery);
        step complete(2, done(thread(1, 1)), Origin.recovery);
        step complete(2, done(scheduled(60, 1, 1)), Origin.recovery);
        step receive(2, delivery("10.200"), "E42", 1);
        expect {
            metrics.started == 2;
            metrics.recovered == 2;
            metrics.completed == 2;
            metrics.unresolved == 0;
            len(workerIds) == 0;
            len(sealed) == 2;
        }
    }

    scenario rotateAndRollback {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step due(1, 60);
        step drain(1);
        step stage(support(2, 8)) refused(drain);
        step retire(1) refused(drain);
        step complete(1, done(scheduled(60, 1, 1)), Origin.worker);
        step stage(support(2, 6)) refused(stale);
        step stage(support(2, 8));
        step activate(2, proof(2, 8));
        step due(2, 60) refused(out-of-order);
        step drain(2);
        step rollback(3, 2, proof(1, 7)) refused(unready);
        step rollback(3, 2, proof(1, 8));
        step due(2, 120) refused(stale);
        step due(3, 120);
        step complete(3, done(scheduled(120, 1, 3)), Origin.worker);
        step drain(3);
        step stage(support(2, 8)) refused(stale);
        step retire(3);
        step recover(4, proof(1, 8)) refused(unavailable);
        expect {
            metrics.mode == Mode.retired;
            metrics.bindings == 8;
            metrics.revision == 1;
            metrics.rollbacks == 1;
            metrics.completed == 2;
            metrics.started == 2;
            !accepting;
        }
    }
}
