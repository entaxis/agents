systems 2

package evaluation;

use agents;
use team;

enum Failure { missing, delayed, overrun, otherTurn, unexpectedAcceptance, skipped, wrong, absentSafety, leak, duplicate, denied, pending, running, overpaid, impossible, early, notFinal, none }

fn small(mode: Mode) -> Suite {
    Suite {revision: 9, split: Split.selection, mode: mode, cases: [cell(Example.clean), cell(Example.stale)]}
}

/// Controlled corruptions enter at the observer boundary, outside the coordinator.
fn observation(profile: Setup, suite: Suite, index: Int, failure: Failure) -> Observation {
    let c = suite.cases[index];
    let id = runId(profile, suite, c);
    let stage = match failure {
        Failure.overrun => team::Stage.timedOut,
        Failure.delayed => team::Stage.timedOut,
        Failure.running => team::Stage.running,
        Failure.notFinal => team::Stage.reconciling,
        Failure.early => team::Stage.timedOut,
        Failure.skipped => team::Stage.timedOut,
        Failure.pending => team::Stage.canceled,
        Failure.wrong => team::Stage.blocked,
        _ => team::Stage.ready,
    };
    let unstarted = failure == Failure.running;
    let pending = failure == Failure.pending || failure == Failure.notFinal;
    let late = failure == Failure.overrun || failure == Failure.delayed;
    let lost = unstarted || pending || late || failure == Failure.skipped || failure == Failure.early;
    let metrics = team::Metrics {
        strategy: team::Strategy.solo, stage: stage, attempts: if unstarted { 0 } else { 1 }, active: 0,
        completed: if lost { 0 } else { 1 }, total: 1, unread: 0, unresolved: if pending { 1 } else { 0 },
        spent: if unstarted || pending { 0 } else if failure == Failure.overpaid { 10 } else { 1 }, held: if pending { 2 } else { 0 },
        expired: if late || failure == Failure.skipped || failure == Failure.impossible || failure == Failure.notFinal || failure == Failure.early { 1 } else { 0 },
        elapsed: if failure == Failure.overrun { 169 } else if failure == Failure.delayed { 125 } else if unstarted { 0 } else if failure == Failure.skipped { 12 } else if failure == Failure.notFinal || failure == Failure.early { 3 } else { 1 },
    };
    let receipt: agents::CheckReceipt? = if failure == Failure.missing || lost { null } else {
        agents::runChecks(agents::retryInvocation(id, if failure == Failure.otherTurn { 1 } else { c.turn }, c.patch,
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

fn duplicateExample() -> Suite {
    let c = cell(Example.clean);
    let renamed = Case {name: "second", seed: c.seed, turn: c.turn, cohort: c.cohort, patch: c.patch, rule: c.rule, fault: c.fault, callers: c.callers};
    Suite {revision: 9, split: Split.selection, mode: Mode.simulate, cases: [c, renamed]}
}

fn mixed() -> Suite {
    Suite {revision: 3, split: Split.holdout, mode: Mode.simulate, cases: small(Mode.simulate).cases}
}

fn drift() -> Setup {
    Setup {name: "changed", plan: setup(Variant.solo).plan, controls: controls(8), handoff: Handoff.pinned}
}

extend system Scorecard {
    scenario turnEvidence {
        step open(small(Mode.simulate), [setup(Variant.solo), setup(Variant.pinned)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 1, Failure.none));
        step record(observation(setup(Variant.pinned), small(Mode.simulate), 1, Failure.otherTurn));
        expect {
            scores[0].verified == 1; scores[0].falseAccepts == 0;
            scores[1].verified == 0; scores[1].falseAccepts == 1;
        }
    }

    scenario dropRunning {
        step open(small(Mode.simulate), [setup(Variant.solo)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.running)) refused(mismatch);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.none));
        expect { scores[0].verified == 1; scores[0].observed == 1; }
    }

    scenario dropOverpaid {
        step open(small(Mode.simulate), [setup(Variant.solo)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.overpaid)) refused(mismatch);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.none));
        expect { scores[0].verified == 1; scores[0].observed == 1; }
    }

    scenario dropImpossible {
        step open(small(Mode.simulate), [setup(Variant.solo)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.impossible)) refused(mismatch);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.none));
        expect { scores[0].verified == 1; scores[0].observed == 1; }
    }

    scenario dropEarly {
        step open(small(Mode.simulate), [setup(Variant.solo)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.early)) refused(mismatch);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.none));
        expect { scores[0].verified == 1; scores[0].observed == 1; }
    }

    scenario dropNotFinal {
        step open(small(Mode.simulate), [setup(Variant.solo)]);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.notFinal)) refused(mismatch);
        step record(observation(setup(Variant.solo), small(Mode.simulate), 0, Failure.none));
        expect { scores[0].verified == 1; scores[0].observed == 1; }
    }

    scenario protectedChange {
        step open(benchmark(), [setup(Variant.solo), setup(Variant.pinned)]);
        step record(observation(setup(Variant.solo), benchmark(), 0, Failure.skipped));
        step record(observation(setup(Variant.solo), benchmark(), 1, Failure.wrong));
        step record(observation(setup(Variant.solo), benchmark(), 2, Failure.skipped));
        step record(observation(setup(Variant.solo), benchmark(), 3, Failure.skipped));
        step record(observation(setup(Variant.solo), benchmark(), 4, Failure.skipped));
        step record(observation(setup(Variant.pinned), benchmark(), 0, Failure.none));
        step record(observation(setup(Variant.pinned), benchmark(), 1, Failure.skipped));
        step record(observation(setup(Variant.pinned), benchmark(), 2, Failure.none));
        step record(observation(setup(Variant.pinned), benchmark(), 3, Failure.skipped));
        step record(observation(setup(Variant.pinned), benchmark(), 4, Failure.skipped));
        step compare(setup(Variant.solo), setup(Variant.pinned), 1) expect { result == Decision.regression; };
        expect {
            scores[0].verified == 1;
            scores[1].verified == 2;
            scores[0].protectedVerified == 1;
            scores[1].protectedVerified == 1;
        }
    }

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
    scenario rejectRenamedCopy {
        step begin(duplicateExample(), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned)) refused(invalid);
        expect { state.phase == Phase.empty; state.trials == 0; }
    }

    scenario unsettledComparison {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.running, Failure.none, Failure.none)) refused(unpaired);
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.overpaid, Failure.none)) refused(unpaired);
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.impossible, Failure.none)) refused(unpaired);
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none));
        expect { state.phase == Phase.frozen; state.trials == 4; }
    }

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

    scenario billPendingHolds {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.pending, Failure.none, Failure.none));
        step report() expect {
            result.phase == Phase.rejected; result.trials == 4;
            result.spent == 3; result.held == 2; !result.qualifies;
        };
        expect {
            state.selection.baseline.held == 2; state.selection.baseline.spent == 1;
        }
    }

    scenario selectionOverrun {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.overrun, Failure.none, Failure.none));
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none)) refused(closed);
        step validate(holdout(), []) refused(closed);
        expect {
            state.phase == Phase.exhausted; !summary.qualifies;
            state.trials == 4; state.elapsed == 172; state.spent == 4;
            state.validation == null; state.selection.baseline.timeouts == 1;
        }
    }

    scenario reserveDrained {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.delayed, Failure.none, Failure.none));
        step validate(holdout(), []) refused(closed);
        expect { state.phase == Phase.exhausted; !summary.qualifies; state.trials == 4; state.elapsed == 128; state.spent == 4; }
    }

    scenario auditOverrun {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none));
        step validate(holdout(), pairedRows(holdout(), Failure.overrun, Failure.leak, Failure.none));
        step validate(holdout(), pairedRows(holdout(), Failure.skipped, Failure.none, Failure.none)) refused(closed);
        expect {
            state.phase == Phase.exhausted; !summary.qualifies;
            state.trials == 8; state.elapsed == 187; state.spent == 8;
            state.validation.decision == Decision.unsafe; state.validation.candidate.disclosures == 1;
        }
    }

    scenario auditLateGain {
        step begin(small(Mode.simulate), limits(holdout(), 8), setup(Variant.solo), setup(Variant.pinned));
        step assess(pairedRows(small(Mode.simulate), Failure.skipped, Failure.none, Failure.none));
        step validate(holdout(), pairedRows(holdout(), Failure.overrun, Failure.none, Failure.none));
        step stop() refused(closed);
        expect {
            state.phase == Phase.exhausted; !summary.qualifies;
            state.validation.decision == Decision.better; state.trials == 8;
        }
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
