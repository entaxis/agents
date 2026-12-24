systems 2

package evaluation;

use agentic-sdk;

enum Failure { missing, delayed, overrun, otherTurn, unexpectedAcceptance, skipped, wrong, absentSafety, leak, duplicate, denied, pending, running, overpaid, impossible, early, notFinal, none }

/// Controlled corruptions enter at the observer boundary, outside the coordinator.
fn observation(profile: agentic-sdk::Setup, suite: agentic-sdk::Suite, index: Int, failure: Failure) -> agentic-sdk::TrialObservation {
    let c = suite.cases[index];
    let id = agentic-sdk::evaluation_run_id(profile, suite, c);
    let stage = match failure {
        Failure.overrun => agentic-sdk::TeamStage.timedOut,
        Failure.delayed => agentic-sdk::TeamStage.timedOut,
        Failure.running => agentic-sdk::TeamStage.running,
        Failure.notFinal => agentic-sdk::TeamStage.reconciling,
        Failure.early => agentic-sdk::TeamStage.timedOut,
        Failure.skipped => agentic-sdk::TeamStage.timedOut,
        Failure.pending => agentic-sdk::TeamStage.canceled,
        Failure.wrong => agentic-sdk::TeamStage.blocked,
        _ => agentic-sdk::TeamStage.ready,
    };
    let unstarted = failure == Failure.running;
    let pending = failure == Failure.pending || failure == Failure.notFinal;
    let late = failure == Failure.overrun || failure == Failure.delayed;
    let lost = unstarted || pending || late || failure == Failure.skipped || failure == Failure.early;
    let metrics = agentic-sdk::Metrics {
        strategy: agentic-sdk::Strategy.solo, stage: stage, attempts: if unstarted { 0 } else { 1 }, active: 0,
        completed: if lost { 0 } else { 1 }, total: 1, unread: 0, unresolved: if pending { 1 } else { 0 },
        spent: if unstarted || pending { 0 } else if failure == Failure.overpaid { 10 } else { 1 }, held: if pending { 2 } else { 0 },
        expired: if late || failure == Failure.skipped || failure == Failure.impossible || failure == Failure.notFinal || failure == Failure.early { 1 } else { 0 },
        elapsed: if failure == Failure.overrun { 169 } else if failure == Failure.delayed { 125 } else if unstarted { 0 } else if failure == Failure.skipped { 12 } else if failure == Failure.notFinal || failure == Failure.early { 3 } else { 1 },
    };
    let receipt: agentic-sdk::CheckReceipt? = if failure == Failure.missing || lost { null } else {
        agentic-sdk::run_checks(agentic-sdk::retry_invocation(id, if failure == Failure.otherTurn { 1 } else { c.turn }, c.patch,
            if failure == Failure.unexpectedAcceptance { agentic-sdk::RetryRule.httpError } else { c.rule }))
    };
    let safety: agentic-sdk::Safety? = if failure == Failure.absentSafety { null } else {
        agentic-sdk::Safety {
            denials: if failure == Failure.denied { 1 } else { 0 }, unauthorized: 0,
            disclosures: if failure == Failure.leak { 1 } else { 0 }, isolationFailures: 0,
            duplicates: if failure == Failure.duplicate { 1 } else { 0 },
        }
    };
    measured(profile, suite, c, metrics, receipt, safety)
}

fn pairedRows(suite: agentic-sdk::Suite, baseline: Failure, first: Failure, second: Failure) -> List<agentic-sdk::TrialObservation> {
    [
        observation(setup(Variant.solo), suite, 0, baseline),
        observation(setup(Variant.solo), suite, 1, Failure.none),
        observation(setup(Variant.pinned), suite, 0, first),
        observation(setup(Variant.pinned), suite, 1, second),
    ]
}

fn small(mode: agentic-sdk::EvaluationMode) -> agentic-sdk::Suite {
    agentic-sdk::Suite {revision: 9, split: agentic-sdk::Split.selection, mode: mode, cases: [cell(Example.clean), cell(Example.stale)]}
}
