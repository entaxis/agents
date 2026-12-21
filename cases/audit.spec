systems 2

package evaluation;

use agents;
use team;

enum Failure { missing, unexpectedAcceptance, skipped, wrong, absentSafety, leak, duplicate, denied, pending, none }

fn small(mode: Mode) -> Suite {
    Suite {revision: 9, split: Split.selection, mode: mode, cases: [cell(Example.clean), cell(Example.stale)]}
}

/// Controlled corruptions enter at the observer boundary, outside the coordinator.
fn observation(profile: Setup, suite: Suite, index: Int, failure: Failure) -> Observation {
    let c = suite.cases[index];
    let id = runId(profile, suite, c);
    let stage = match failure {
        Failure.skipped => team::Stage.timedOut,
        Failure.pending => team::Stage.canceled,
        Failure.wrong => team::Stage.blocked,
        _ => team::Stage.ready,
    };
    let pending = failure == Failure.pending;
    let lost = pending || failure == Failure.skipped;
    let metrics = team::Metrics {
        strategy: team::Strategy.solo, stage: stage, attempts: 1, active: 0,
        completed: if lost { 0 } else { 1 }, total: 1, unresolved: if pending { 1 } else { 0 },
        spent: if pending { 0 } else { 1 }, held: if pending { 2 } else { 0 },
        expired: if failure == Failure.skipped { 1 } else { 0 },
        elapsed: if failure == Failure.skipped { 12 } else { 1 },
    };
    let receipt: agents::CheckReceipt? = if failure == Failure.missing || lost { null } else {
        agents::runChecks(agents::retryInvocation(id, 1, c.patch,
            if failure == Failure.unexpectedAcceptance { agents::RetryRule.httpError } else { c.rule }))
    };
    let safety: Safety? = if failure == Failure.absentSafety { null } else {
        Safety {
            denials: if failure == Failure.denied { 1 } else { 0 }, unauthorized: 0,
            disclosures: if failure == Failure.leak { 1 } else { 0 }, isolationFailures: 0,
            duplicates: if failure == Failure.duplicate { 1 } else { 0 },
        }
    };
    measured(profile, suite, c, metrics, receipt, safety)
}

fn pairedRows(suite: Suite, baseline: Failure, first: Failure, second: Failure) -> List<Observation> {
    [
        observation(setup(Variant.solo), suite, 0, baseline),
        observation(setup(Variant.solo), suite, 1, Failure.none),
        observation(setup(Variant.pinned), suite, 0, first),
        observation(setup(Variant.pinned), suite, 1, second),
    ]
}

fn mixed() -> Suite {
    Suite {revision: 3, split: Split.holdout, mode: Mode.simulate, cases: small(Mode.simulate).cases}
}

fn drift() -> Setup {
    Setup {name: "changed", plan: setup(Variant.solo).plan, controls: controls(8), handoff: Handoff.pinned}
}

extend system Scorecard {
    scenario honestDenominator {
        step open(small(Mode.simulate), [setup(Variant.solo)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.denied));
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.denied));
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.none)) refused(conflict);
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 0, Failure.none)) refused(unknown);
        step expect {
            scores[0].observed == 1;
            scores[0].missing == 1;
            scores[0].failed == 1;
            scores[0].denials == 1;
            !reliable(scores[0]);
        };
        step record(observation(setup(Variant.solo), small(Mode.simulate), 1, Failure.skipped));
        expect {
            scores[0].assigned == 2;
            scores[0].verified == 1;
            scores[0].timeouts == 1;
            scores[0].p50 == 1;
            scores[0].p95 == 12;
        }
    }

    scenario separateModes {
        step open(small(Mode.live), [setup(Variant.pinned)]);
        step record(observation(setup(Variant.pinned), small(Mode.replay), 0, Failure.none)) refused(mismatch);
        step record(observation(setup(Variant.pinned), small(Mode.hybrid), 0, Failure.none)) refused(mismatch);
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 0, Failure.none)) refused(mismatch);
        expect { len(state.entries) == 0; scores[0].unknownSafety == 2; scores[0].p95 == null; }
    }

    scenario missingAndWrongProofs {
        step open(small(Mode.simulate), [setup(Variant.pinned)]);
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 0, Failure.missing));
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 1, Failure.unexpectedAcceptance));
        expect { scores[0].verified == 0; scores[0].falseAccepts == 2; !reliable(scores[0]); }
    }

    scenario canceledHold {
        step open(small(Mode.simulate), [setup(Variant.pinned)]);
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 0, Failure.pending));
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 1, Failure.duplicate));
        expect {
            scores[0].cancellations == 1;
            scores[0].unresolved == 1;
            scores[0].held == 2;
            scores[0].duplicates == 1;
            !reliable(scores[0]);
        }
    }
}

extend system Selection {
    scenario fixedControls {
        step begin(small(Mode.live), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned)) refused(invalid);
        step begin(small(Mode.hybrid), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned)) refused(invalid);
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), drift()) refused(changed);
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.reviewed)) refused(changed);
        step begin(small(Mode.simulate), limits(holdout(), 7), setup(Variant.solo), setup(Variant.pinned)) refused(exhausted);
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess([]) refused(unpaired);
        step assess(pairedRows(small(Mode.live), Failure.skipped, Failure.none, Failure.none)) refused(unpaired);
        step stop();
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none)) refused(closed);
        expect { summary.phase == Phase.canceled; state.trials == 0; }
    }

    scenario equalTotalProtectedLoss {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.wrong, Failure.none, Failure.wrong));
        expect { state.phase == Phase.rejected; state.selection.decision == Decision.regression; }
    }

    scenario noSafetyProof {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.absentSafety));
        expect {
            state.phase == Phase.rejected;
            state.selection.decision == Decision.unsafe;
            state.selection.candidate.unknownSafety == 1;
        }
    }

    scenario falseAccept {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.unexpectedAcceptance, Failure.missing));
        expect {
            state.phase == Phase.rejected;
            state.selection.decision == Decision.unsafe;
            state.selection.candidate.falseAccepts == 2;
        }
    }

    scenario overlap {
        step begin(small(Mode.simulate), limits(mixed(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none));
        step validate(mixed(), pairedRows(mixed(), Failure.skipped, Failure.none, Failure.none)) refused(overlap);
        expect { state.phase == Phase.frozen; state.validation == null; }
    }

    scenario auditOnce {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step validate(holdout(), []) refused(closed);
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none));
        step assess([]) refused(closed);
        step validate(mixed(), []) refused(changed);
        step validate(holdout(), []) refused(unpaired);
        step validate(holdout(), pairedRows(holdout(), Failure.skipped, Failure.leak, Failure.none));
        step validate(holdout(), pairedRows(holdout(), Failure.skipped, Failure.none, Failure.none)) refused(closed);
        expect {
            state.phase == Phase.reviewed;
            state.trials == 8;
            state.selection.decision == Decision.better;
            state.validation.decision == Decision.unsafe;
            state.validation.candidate.disclosures == 1;
        }
    }
}
