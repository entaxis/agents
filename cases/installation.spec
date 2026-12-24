systems 2

fn outstandingPair(status: agentic-sdk::FleetStatus) -> Bool {
    status.started == 2 && status.running == 2 && status.completed == 0 && status.recovered == 0
}

fn settledRuns(status: agentic-sdk::FleetStatus, total: Int) -> Bool {
    status.started == total && status.completed == total && status.recovered == 2
        && status.running == 0 && status.unresolved == 0 && status.skipped == 1
}

/// The host owns the durable source and placement observations.
/// A fresh process can resume the same two outstanding assignments.
system InstalledTeam {
    part service: agentic-sdk::FleetCoordinator {};
    part source: agentic-sdk::MentionInbox {};

    event Staged { release: agentic-sdk::Release; }
    event Active { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    event Recovered { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    event Restored { owner: agentic-sdk::Owner; failed: agentic-sdk::FleetRevision; proof: agentic-sdk::PlacementReceipt; }
    event Scheduled { owner: agentic-sdk::Owner; instant: Time; }
    event Notified { owner: agentic-sdk::Owner; snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; at: agentic-sdk::InboundInstant; }
    event Settled {
        event: agentic-sdk::EventId;
        worker: agentic-sdk::InboundWorker;
        generation: agentic-sdk::Epoch;
        revision: agentic-sdk::InboundRevision;
        at: agentic-sdk::InboundInstant;
        status: agentic-sdk::IssueStatus;
    }
    event Recorded { owner: agentic-sdk::Owner; result: agentic-sdk::FleetResult; origin: agentic-sdk::FleetOrigin; }
    event Installed { subscription: agentic-sdk::Subscription; }
    event Delivered { tenant: agentic-sdk::InboundTenant; app: String; installation: String; revision: agentic-sdk::InboundRevision; message: agentic-sdk::Mention; }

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
        emit Recorded {owner: 2, result: fleet::done(fleet::thread(1, 1)), origin: agentic-sdk::FleetOrigin.recovery};
        emit Recorded {owner: 2, result: fleet::done(fleet::scheduled(60, 1, 1)), origin: agentic-sdk::FleetOrigin.recovery};
        update {};
    }

    operation observe() {
        let job: agentic-sdk::FleetAssignment? = agentic-sdk::assignment_lookup(parts.service.jobs, fleet::thread(1, 1).run);
        require job != null else pending;
        emit Recorded {owner: parts.service.owner, result: fleet::done(job), origin: agentic-sdk::FleetOrigin.worker};
        update {};
    }

    operation settle(at: agentic-sdk::InboundInstant) {
        let answers: List<agentic-sdk::FleetReceipt> = filter(parts.service.receipts, |r| r.result.assignment.run == fleet::thread(1, 1).run);
        require len(answers) == 1 else pending;
        let delivery: agentic-sdk::FleetDelivery? = agentic-sdk::settleable(answers[0].result.assignment, parts.source.let.snapshot, at);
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
        emit Recorded {owner: 4, result: fleet::done(fleet::scheduled(180, 1, 4)), origin: agentic-sdk::FleetOrigin.worker};
        update {};
    }

    scenario recoverAndRetire {
        step install();
        step redeliver() refused(denied);
        step service.status() expect { result.started == 0; result.running == 0; };
        step source.claim(event: "E42", root: "10.100", revision: 7, worker: "support", at: 1);
        step source.counts() expect { result.claimed == 1; result.completed == 0; };
        step settle(2) refused(pending);
        step redeliver();
        step tick();
        step service.status() expect {
            result.online; result.owner == 1; result.deadlineVersion == 2; result.skipped == 0;
            outstandingPair(result); result.unresolved == 0;
        };
        step service.restart();
        step service.status() expect {
            !result.online; result.owner == 1; result.deadlineVersion == 2; result.unresolved == 2;
            outstandingPair(result); result.skipped == 0;
            parts.service.jobs == [fleet::thread(1, 1), fleet::scheduled(60, 1, 1)];
        };
        step recover();
        step redeliver();
        step tick();
        step service.status() expect {
            result.online; result.owner == 2; result.deadlineVersion == 3; result.skipped == 1;
            outstandingPair(result); result.unresolved == 2;
        };
        step reconcile() * 2;
        step settle(2);
        step source.counts() expect { result.claimed == 0; result.completed == 1; };
        step settle(2) refused(stale);
        step service.status() expect {
            result.online; result.owner == 2; result.deadlineVersion == 3; settledRuns(result, 2);
        };
        step service.drain(owner: 2);
        step rotate();
        step service.status() expect {
            result.online; result.owner == 3; result.deadlineVersion == 3; settledRuns(result, 2);
            result.revision == 2; result.bindings == 8; result.rollbacks == 0;
        };
        step service.drain(owner: 3);
        step rollback();
        step redeliver();
        step tick();
        step finish();
        step service.status() expect {
            result.online; result.owner == 4; result.deadlineVersion == 4; settledRuns(result, 3);
            result.revision == 1; result.bindings == 8; result.rollbacks == 1;
        };
        step service.drain(owner: 4);
        step service.retire(owner: 4);
        step service.status() expect {
            result.mode == agentic-sdk::FleetMode.retired; !result.online; result.owner == 4; result.deadlineVersion == 4;
            result.revision == 1; result.bindings == 8; result.rollbacks == 1; settledRuns(result, 3);
        };
        expect {
            parts.service.let.sealed == [fleet::thread(1, 1).run, fleet::scheduled(60, 1, 1).run, fleet::scheduled(180, 1, 4).run];
            len(parts.service.let.workerIds) == 0;
        }
    }

    scenario replacementClaim {
        step install();
        step source.claim(event: "E42", root: "10.100", revision: 7, worker: "support", at: 1);
        step source.claim(event: "E42", root: "10.100", revision: 7, worker: "support", at: 6);
        step redeliver();
        step observe();
        step settle(7);
        step source.counts() expect { result.claimed == 0; result.completed == 1; };
        expect { parts.source.results[0].claim.generation == 2; parts.service.started == 1; }
    }

    scenario supersededClaim {
        step install();
        step source.claim(event: "E42", root: "10.100", revision: 7, worker: "support", at: 1);
        step redeliver();
        step source.claim(event: "E42", root: "10.100", revision: 7, worker: "support", at: 6);
        step redeliver();
        step observe();
        step settle(7) refused(stale);
        step source.counts() expect { result.claimed == 1; result.completed == 0; };
        expect { parts.source.claims[0].generation == 2; parts.service.started == 1; }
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
