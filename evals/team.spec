systems 2

part team;

extend system Coordinator {
    scenario sampleClaims {
        step open("r", example(agentic-sdk::Strategy.solo, 4), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step tick("r", 3);
        step submit("r", "writer", proof(1), 3) refused(stale);
        step expect {
            measures.refusedResults == 1;
            measures.expiredClaims == 1;
            measures.heldUnits == 2;
            measures.settledUnits == 0;
        };
        step measurements("r") expect {
            result.attempts == 1; result.expired == 1; result.unresolved == 1;
            result.held == measures.heldUnits; result.spent == measures.settledUnits;
        };
        step reconcile("r", agentic-sdk::TeamSettlement {lease: assigned("writer", agentic-sdk::Job.candidate, 1, 3), units: 1});
        step measurements("r") expect {
            result.attempts == 1; result.expired == 1; result.unresolved == 0;
            result.held == measures.heldUnits; result.spent == measures.settledUnits;
        };
        expect { measures.heldUnits == 0; measures.peakHeld == 2; measures.settledUnits == 1; }
    }
}

Measure refusedResults {
    of: Coordinator.counts.submit.refused;
    unit: "refused reports";
    better: Better.Lower;
}

Measure expiredClaims {
    of: Coordinator.state.expired;
    unit: "expired leases";
    better: Better.Lower;
}

Measure heldUnits {
    of: Coordinator.let.held;
    unit: "reserved units";
    better: Better.Lower;
}

Measure peakHeld {
    of: Coordinator.let.held;
    over: Aggregate.Max;
    unit: "reserved units";
    better: Better.Lower;
}

Measure settledUnits {
    of: Coordinator.let.spent;
    unit: "spent units";
    better: Better.Lower;
}
