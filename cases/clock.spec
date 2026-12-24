systems 2

use agentic-sdk;
use fleet;

/// The clock of the package with the owner events of the recorded case.
#[extends(agentic-sdk::Periodic)]
system ClockExample {
    event Restored { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    event Finished { owner: agentic-sdk::Owner; result: agentic-sdk::FleetResult; origin: agentic-sdk::FleetOrigin; }
    event Restarted {}
    event Staged { release: agentic-sdk::Release; }
    event Observed { owner: agentic-sdk::Owner; proof: agentic-sdk::PlacementReceipt; }
    deliver {
        Restored: [fleet.recover];
        Finished: [fleet.complete];
        Restarted: [fleet.restart];
        Staged: [fleet.stage];
        Observed: [fleet.activate];
    }

    operation boot() {
        emit Staged {release: fleet::support(1, 7)};
        emit Observed {owner: 1, proof: fleet::proof(1, 7)};
        update {};
    }

    operation loseOwner() {
        emit Restarted;
        update {};
    }

    operation reattach() {
        emit Restored {owner: 2, proof: fleet::proof(1, 7)};
        emit Finished {owner: 2, result: fleet::done(fleet::scheduled(60, 1, 1)), origin: agentic-sdk::FleetOrigin.recovery};
        update {};
    }
}

instance clock {
    system: ClockExample;
}
