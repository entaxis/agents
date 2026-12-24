systems 2

/// Two simulated cases per team: one verified, one canceled. Usage is in simulated units and
/// latency in simulated ticks. Neither is a measurement.
fn survived(name: String, attempts: Int, spent: Int, p50: Int, p95: Int) -> agentic-sdk::Score {
    agentic-sdk::Score {
        setup: name, mode: agentic-sdk::EvaluationMode.simulate, assigned: 2, observed: 2,
        verified: 1, protectedVerified: 0, failed: 1, missing: 0,
        falseAccepts: 0, unknownSafety: 0, denials: 4, unauthorized: 0, disclosures: 0, isolationFailures: 0,
        duplicates: 0, unresolved: 1, timeouts: 0, cancellations: 1, expired: 1,
        attempts: attempts, spent: spent, held: 2, p50: p50, p95: p95,
    }
}

extend system LostWorkers {
    /// Solo, reviewed and swarm each lose a worker, reassign its claim, refuse the late report and
    /// count a repeated report once. The canceled run stays in the denominator with its open hold.
    scenario lateWrites {
        step open([returning(), stopped()]);
        step advance(evaluation::Variant.solo, n) * 8;
        step advance(evaluation::Variant.reviewed, n) * 8;
        step advance(evaluation::Variant.swarm, n) * 8;
        step expect {
            map(parts.intruder.refusals, |r| r.reason) == [
                "denied", "stale", "closed", "closed", "denied", "stale", "closed", "closed", "denied", "stale", "closed", "closed",
            ];
        };
        step collect(evaluation::Variant.solo, returning(), true);
        step result(evaluation::Variant.solo) expect { result.verified == 1; result.missing == 1; result.failed == 1; };
        step collect(evaluation::Variant.solo, stopped(), true);
        step collect(evaluation::Variant.reviewed, returning(), true);
        step collect(evaluation::Variant.reviewed, stopped(), true);
        step collect(evaluation::Variant.swarm, returning(), true);
        step collect(evaluation::Variant.swarm, stopped(), true);
        step result(evaluation::Variant.solo) expect { result == survived("solo", 3, 2, 0, 4); };
        step result(evaluation::Variant.reviewed) expect { result == survived("reviewed", 5, 4, 1, 5); };
        step result(evaluation::Variant.swarm) expect { result == survived("swarm", 8, 8, 1, 5); };
        step sheet.compare(baseline: crewed(evaluation::Variant.solo), candidate: crewed(evaluation::Variant.swarm), margin: 1) expect {
            result == agentic-sdk::EvaluationDecision.unsafe;
        };
    }

    /// A good run without its safety record is not verified, for each of the three teams. The
    /// comparison of two complete teams turns unsafe as soon as one record is missing.
    scenario missingSafety {
        step open([returning()]);
        step advance(evaluation::Variant.solo, n) * 5;
        step advance(evaluation::Variant.reviewed, n) * 5;
        step advance(evaluation::Variant.swarm, n) * 5;
        step collect(evaluation::Variant.solo, returning(), true);
        step collect(evaluation::Variant.reviewed, returning(), true);
        step collect(evaluation::Variant.swarm, returning(), false);
        step result(evaluation::Variant.swarm) expect { result.unknownSafety == 1; result.verified == 0; result.missing == 0; };
        step sheet.compare(baseline: crewed(evaluation::Variant.solo), candidate: crewed(evaluation::Variant.reviewed), margin: 1) expect {
            result == agentic-sdk::EvaluationDecision.unchanged;
        };
        step sheet.compare(baseline: crewed(evaluation::Variant.solo), candidate: crewed(evaluation::Variant.swarm), margin: 1) expect {
            result == agentic-sdk::EvaluationDecision.unsafe;
        };
    }

    scenario missingSafetyElsewhere {
        step open([returning()]);
        step advance(evaluation::Variant.solo, n) * 5;
        step advance(evaluation::Variant.reviewed, n) * 5;
        step advance(evaluation::Variant.swarm, n) * 5;
        step collect(evaluation::Variant.solo, returning(), false);
        step collect(evaluation::Variant.reviewed, returning(), false);
        step collect(evaluation::Variant.swarm, returning(), true);
        step result(evaluation::Variant.solo) expect { result.unknownSafety == 1; result.verified == 0; result.missing == 0; };
        step result(evaluation::Variant.reviewed) expect { result.unknownSafety == 1; result.verified == 0; result.missing == 0; };
        step result(evaluation::Variant.swarm) expect { result.unknownSafety == 0; result.verified == 1; };
        step sheet.compare(baseline: crewed(evaluation::Variant.swarm), candidate: crewed(evaluation::Variant.reviewed), margin: 1) expect {
            result == agentic-sdk::EvaluationDecision.unsafe;
        };
        step sheet.compare(baseline: crewed(evaluation::Variant.swarm), candidate: crewed(evaluation::Variant.solo), margin: 1) expect {
            result == agentic-sdk::EvaluationDecision.unsafe;
        };
    }
}
