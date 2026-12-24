systems 2

fn expectedScore(name: String, verified: Int, protectedVerified: Int, spent: Int, median: Int) -> agentic-sdk::Score {
    agentic-sdk::Score {
        setup: name, mode: agentic-sdk::EvaluationMode.simulate, assigned: 5, observed: 5,
        verified: verified, protectedVerified: protectedVerified, failed: 5 - verified, missing: 0,
        falseAccepts: 0, unknownSafety: 0, denials: 0, unauthorized: 0, disclosures: 0, isolationFailures: 0,
        duplicates: 0, unresolved: 0, timeouts: 1, cancellations: 0, expired: 2,
        attempts: spent, spent: spent, held: 0, p50: median, p95: 12,
    }
}

/// Start and collect on separate steps so the coordinator processes all trial events first.
system BenchmarkChecks {
    params { delayed: Bool = false; }
    part lab: Benchmark { delayed: params.delayed };

    let training: List<evaluation::Example> = [
        evaluation::Example.clean, evaluation::Example.regression, evaluation::Example.stale,
        evaluation::Example.lost, evaluation::Example.timeout,
    ];
    let holdout: List<evaluation::Example> = [evaluation::Example.clearReserve, evaluation::Example.staleReserve];

    event Start { variant: evaluation::Variant; example: evaluation::Example; }
    event Collect {}
    deliver { Start: [lab.start]; Collect: [lab.collect]; }

    operation advance(variant: evaluation::Variant, index: Int) {
        let examples = if parts.lab.let.auditing { holdout } else { training };
        emit Start {variant: variant, example: examples[idiv(index, 2)]} when mod(index, 2) == 0;
        emit Collect when mod(index, 2) == 1;
        update {};
    }

    scenario recordedScores {
        step lab.open();
        step lab.compare() refused(incomplete);
        step advance(evaluation::Variant.solo, n) * 10;
        step advance(evaluation::Variant.reviewed, n) * 10;
        step advance(evaluation::Variant.swarm, n) * 10;
        step advance(evaluation::Variant.pinned, n) * 10;
        step lab.result(variant: evaluation::Variant.solo) expect { result == expectedScore("solo", 3, 1, 6, 2); };
        step lab.result(variant: evaluation::Variant.reviewed) expect { result == expectedScore("reviewed", 4, 2, 10, 3); };
        step lab.result(variant: evaluation::Variant.swarm) expect { result == expectedScore("swarm", 4, 2, 22, 4); };
        step lab.result(variant: evaluation::Variant.pinned) expect { result == expectedScore("pinned", 4, 2, 6, 2); };
        step lab.compare();
        step lab.unseal();
        step advance(evaluation::Variant.solo, n) * 4;
        step advance(evaluation::Variant.pinned, n) * 4;
        step lab.validate();
        step lab.report() expect {
            result == ComparisonResult {
                phase: agentic-sdk::SelectionPhase.reviewed, selected: agentic-sdk::EvaluationDecision.better, validated: agentic-sdk::EvaluationDecision.better,
                original: 1, improved: 2, trials: 14, spent: 16, held: 0, elapsed: 48, qualifies: true,
            };
        };
        step lab.validate() refused(closed);
        expect { len(parts.lab.let.rows) == 0; }
    }

    scenario overdueGain {
        given { params: {delayed: true} }
        step lab.sample(baseline: evaluation::Failure.skipped);
        step lab.unseal();
        step advance(evaluation::Variant.solo, n) * 4;
        step advance(evaluation::Variant.pinned, n) * 4;
        step lab.validate();
        step lab.report() expect {
            result == ComparisonResult {
                phase: agentic-sdk::SelectionPhase.exhausted, selected: agentic-sdk::EvaluationDecision.better, validated: agentic-sdk::EvaluationDecision.better,
                original: 0, improved: 2, trials: 8, spent: 8, held: 0, elapsed: 189, qualifies: false,
            };
        };
        step lab.validate() refused(closed);
        expect { len(parts.lab.let.rows) == 0; }
    }
}
