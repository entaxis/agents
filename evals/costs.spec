systems 2

part native;

/// Distinguish reservations from sends and peak exposure from the closing balance.
extend system NativeSession {
    scenario sampleCancellation {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], max_turns: 2} }
        step start("r", "Check my issue.", 1);
        step reserve("r", 1, routes(), 2);
        step expect { measures.reservedUnits == 6; measures.modelSends == 0; };
        step sendModel(attempt(1, 1), 7, 3);
        step missingCharge(attempt(1, 1));
        step reserve("r", 1, routes(), 4) refused(outstanding);
        step cancel("r");
        step usage() expect { result.attempts == 1; result.uncertain; result.reserved == 6; result.spent == 0; };
        step expect { measures.reservedUnits == 6; measures.spentUnits == 0; };
        step settle(charge(attempt(1, 1), agentic-sdk::RouteTier.primary, 3));
        step usage() expect { result.attempts == 1; !result.uncertain; result.spent == 3; result.reserved == 0; };
        expect {
            measures.peakReserved == 6; measures.reservedUnits == 0; measures.spentUnits == 3;
            measures.modelSends == 1; measures.blockedReservations == 1; measures.readSends == 0;
        }
    }

    scenario sampleReleased {
        given { params: {needs: testPolicy(), max_turns: 1} }
        step start("r", "Check my request.", 1);
        step reserve("r", 1, routes(), 2);
        step releaseUnsent(attempt(1, 1));
        step cancel("r");
        step usage() expect { result.attempts == 1; !result.uncertain; result.spent == 0; result.reserved == 0; };
        expect {
            measures.peakReserved == 6; measures.reservedUnits == 0; measures.spentUnits == 0;
            measures.modelSends == 0; measures.blockedReservations == 0; measures.readSends == 0;
        }
    }
}

Measure reservedUnits {
    of: agentic-sdk::NativeSession.let.reserved;
    unit: "unsettled units";
    better: Better.Lower;
}

Measure peakReserved {
    of: agentic-sdk::NativeSession.let.reserved;
    over: Aggregate.Max;
    unit: "maximum units held";
}

Measure spentUnits {
    of: agentic-sdk::NativeSession.state.spent;
    unit: "settled units";
    better: Better.Lower;
}

Measure modelSends {
    of: agentic-sdk::NativeSession.counts.sendModel.accepted;
    unit: "model requests";
}

Measure blockedReservations {
    of: agentic-sdk::NativeSession.counts.reserve.refused;
    unit: "refused reservations";
}

Measure readSends {
    of: agentic-sdk::NativeSession.counts.sendRead.accepted;
    unit: "tool requests";
}
