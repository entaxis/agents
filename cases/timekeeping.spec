systems 2

package fleet;

extend system Periodic {
    event Restored { owner: Owner; proof: PlacementReceipt; }
    event Finished { owner: Owner; result: Result; origin: Origin; }
    event Restarted {}
    event Staged { release: Release; }
    event Observed { owner: Owner; proof: PlacementReceipt; }
    deliver {
        Restored: [fleet.recover];
        Finished: [fleet.complete];
        Restarted: [fleet.restart];
        Staged: [fleet.stage];
        Observed: [fleet.activate];
    }

    operation boot() {
        emit Staged {release: support(1, 7)};
        emit Observed {owner: 1, proof: proof(1, 7)};
        update {};
    }

    operation loseOwner() {
        emit Restarted;
        update {};
    }

    operation reattach() {
        emit Restored {owner: 2, proof: proof(1, 7)};
        emit Finished {owner: 2, result: done(scheduled(60, 1, 1)), origin: Origin.recovery};
        update {};
    }

    scenario afterDowntime {
        step boot();
        step fleet.status() at 60 expect {
            result.online; result.started == 1; result.completed == 0; result.skipped == 0;
            result.missedWindows == 0; result.deadlineVersion == 2; result.next == 120;
            parts.fleet.jobs == [scheduled(60, 1, 1)];
        };
        step loseOwner() at 70;
        step fleet.status() at 120 expect {
            !result.online; result.started == 1; result.completed == 0; result.skipped == 0;
            result.missedWindows == 0; result.deadlineVersion == 2; result.next == 120;
        };
        step reattach() at 130;
        step fleet.status() at 180 expect {
            result.online; result.started == 2; result.completed == 1; result.skipped == 0;
            result.missedWindows == 1; result.deadlineVersion == 4; result.next == 240;
            parts.fleet.jobs == [scheduled(180, 1, 2)];
        };
        step fleet.status() at 240 expect {
            result.online; result.started == 2; result.completed == 1; result.skipped == 1;
            result.missedWindows == 1; result.deadlineVersion == 5; result.next == 300;
        };
        expect {
            parts.fleet.latestWindow == MissedWindow {first: 120, resume: 180};
            parts.fleet.jobs == [scheduled(180, 1, 2)];
        }
    }

    scenario aligned {
        step boot();
        step at 59 expect { parts.fleet.started == 0; };
        step at 60 expect { parts.fleet.started == 1; };
        step at 120 expect { parts.fleet.started == 1; parts.fleet.skipped == 1; };
        expect { parts.fleet.next == 180; }
    }
}
