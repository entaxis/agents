systems 2

part desk;

/// The denominator is authorized attempts. A repeated return is still one confirmed effect.
#[extends(agentic-sdk::Outbox)]
system Outbox {
    scenario sampleOutbox {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step issue(approval().intent.id, snapshot(1), support(), 3);
        step record(createReceipt(agentic-sdk::TicketOutcome.unknown));
        step totals() expect {
            result == agentic-sdk::Totals {reserved: 1, issued: 1, unresolved: 1, confirmed: 0, failed: 0, withdrawn: 0};
        };
        step invalidate(agentic-sdk::InboundChange {at: 3, released: "E1", disabled: false});
        step restart();
        step issue(approval().intent.id, snapshot(1), support(), 4) refused(issued);
        step returned(receiptFor(43));
        step returned(receiptFor(43));
        step totals() expect {
            result == agentic-sdk::Totals {reserved: 1, issued: 1, unresolved: 0, confirmed: 1, failed: 0, withdrawn: 1};
        };
        expect {
            measures.authorizedAttempts == 1; measures.blockedIssues == 1;
            measures.confirmedEffects == 1; measures.failedEffects == 0;
            measures.peakOutstanding == 1; measures.unresolvedEffects == 0;
        }
    }
}

Measure authorizedAttempts {
    of: Outbox.counts.issue.accepted;
    unit: "issued commands";
}

Measure blockedIssues {
    of: Outbox.counts.issue.refused;
    unit: "refused commands";
}

Measure peakOutstanding {
    of: Outbox.let.outstanding;
    over: Aggregate.Max;
    unit: "unresolved effects";
    better: Better.Lower;
}

Measure unresolvedEffects {
    of: Outbox.let.outstanding;
    unit: "unresolved effects";
    better: Better.Lower;
}

Measure confirmedEffects {
    of: Outbox.let.verified;
    unit: "confirmed effects";
    better: Better.Higher;
}

Measure failedEffects {
    of: Outbox.let.failed;
    unit: "definitive failures";
    better: Better.Lower;
}
