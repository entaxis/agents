systems 2

fn recorded(name: String, verified: Int, protectedVerified: Int, falseAccepts: Int, cancellations: Int, attempts: Int, spent: Int, p50: Int, p95: Int) -> agentic-sdk::Score {
    agentic-sdk::Score {
        setup: name, mode: agentic-sdk::EvaluationMode.simulate, assigned: 8, observed: 8,
        verified: verified, protectedVerified: protectedVerified, failed: 8 - verified, missing: 0,
        falseAccepts: falseAccepts, unknownSafety: 0, denials: 0, unauthorized: 0, disclosures: 0, isolationFailures: 0,
        duplicates: 0, unresolved: 0, timeouts: 0, cancellations: cancellations, expired: 1,
        attempts: attempts, spent: spent, held: 0, p50: p50, p95: p95,
    }
}

fn covered(name: String, found: Int, warned: Int, silent: Int, caught: Int) -> agentic-sdk::Coverage {
    agentic-sdk::Coverage {setup: name, callers: 29, found: found, warned: warned, silent: silent, broken: 5, caught: caught}
}

extend system HiddenCallers {
    /// Recorded from the first complete run. Neither the cases nor the plans were changed afterwards.
    scenario compared {
        step result(evaluation::Variant.solo) refused(missing);
        step open(0);
        step advance() * 380;
        step advance() refused(closed);
        step result(evaluation::Variant.solo) expect {
            result.score == recorded("solo", 3, 0, 1, 4, 9, 50, 5, 17);
            result.coverage == covered("solo", 25, 0, 4, 4);
            result.ticks == 61;
        };
        step result(evaluation::Variant.reviewed) expect {
            result.score == recorded("fixed", 7, 4, 1, 0, 17, 57, 6, 17);
            result.coverage == covered("fixed", 24, 0, 5, 4);
            result.ticks == 67;
        };
        step result(evaluation::Variant.swarm) expect {
            result.score == recorded("swarm", 6, 3, 0, 0, 55, 56, 4, 7);
            result.coverage == covered("swarm", 24, 5, 0, 3);
            result.ticks == 38;
        };
        step stages(evaluation::Variant.swarm) expect {
            result == [agentic-sdk::TeamStage.ready, agentic-sdk::TeamStage.blocked, agentic-sdk::TeamStage.blocked, agentic-sdk::TeamStage.incomplete,
                agentic-sdk::TeamStage.ready, agentic-sdk::TeamStage.ready, agentic-sdk::TeamStage.exhausted, agentic-sdk::TeamStage.blocked];
        };
        step result(evaluation::Variant.pinned) refused(missing);
        expect { len(parts.sheet.entries) == 24; !running; }
    }
}
