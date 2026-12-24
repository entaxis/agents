systems 2

part fleet;

/// Sample worker and timer state on the same fleet, including a lost owner.
#[extends(agentic-sdk::FleetCoordinator)]
system FleetCoordinator {
    scenario sampleRecovery {
        step stage(support(1, 7));
        step activate(1, proof(1, 7));
        step receive(1, delivery("10.200"), "E42", 1);
        step due(1, 60);
        step due(1, 120);
        step restart();
        step status() expect {
            result.started == 2; result.completed == 0; result.recovered == 0;
            result.unresolved == 2; result.skipped == 1;
        };
        step recover(2, proof(1, 7));
        step complete(2, done(thread(1, 1)), agentic-sdk::FleetOrigin.recovery);
        step complete(2, done(scheduled(60, 1, 1)), agentic-sdk::FleetOrigin.recovery);
        step complete(2, done(thread(1, 1)), agentic-sdk::FleetOrigin.recovery);
        step status() expect {
            result.started == 2; result.completed == 2; result.recovered == 2;
            result.running == 0; result.unresolved == 0; result.skipped == 1;
        };
        expect {
            measures.peakWorkers == 2; measures.peakUnresolved == 2;
            measures.jobsStarted == 2; measures.jobsRecovered == 2; measures.occurrencesSkipped == 1;
            measures.jobsCompleted == 2; measures.remaining == 0;
        }
    }
}

Measure peakWorkers {
    of: FleetCoordinator.let.metrics.running;
    over: Aggregate.Max;
    unit: "maximum workers";
}

Measure peakUnresolved {
    of: FleetCoordinator.let.metrics.unresolved;
    over: Aggregate.Max;
    unit: "maximum assignments awaiting evidence";
}

Measure jobsStarted {
    of: FleetCoordinator.state.started;
    unit: "sessions started";
}

Measure jobsCompleted {
    of: FleetCoordinator.let.metrics.completed;
    unit: "sessions completed";
}

Measure jobsRecovered {
    of: FleetCoordinator.let.metrics.recovered;
    unit: "sessions reconciled";
}

Measure occurrencesSkipped {
    of: FleetCoordinator.state.skipped;
    unit: "skipped occurrences";
}

Measure remaining {
    of: FleetCoordinator.let.metrics.unresolved;
    unit: "assignments awaiting evidence";
    better: Better.Lower;
}

Measure timerWakes {
    of: agentic-sdk::Periodic.counts.wake.accepted;
    unit: "timer firings";
    reference: [{scenario: "afterDowntime", value: 4, tolerance: 0, source: "Four periods, including one offline"}];
}
