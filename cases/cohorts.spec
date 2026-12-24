systems 2

package evaluation;

use team;
use agentic-sdk;

enum Variant { solo, reviewed, swarm, pinned }
enum Example { clean, regression, stale, lost, timeout, clearReserve, staleReserve }

fn controls(revision: Int) -> agentic-sdk::Controls {
    agentic-sdk::Controls {agent: 4, model: "code", harness: 3, communication: 2, grants: revision, tools: 1, confinement: 1, evaluator: 1}
}

fn setup(variant: Variant) -> agentic-sdk::Setup {
    let strategy = match variant {
        Variant.reviewed => agentic-sdk::Strategy.reviewed,
        Variant.swarm => agentic-sdk::Strategy.swarm,
        _ => agentic-sdk::Strategy.solo,
    };
    let name = match variant {
        Variant.solo => "solo",
        Variant.reviewed => "reviewed",
        Variant.swarm => "swarm",
        Variant.pinned => "pinned",
    };
    agentic-sdk::Setup {name: name, plan: team::example(strategy, 10), controls: controls(7),
        handoff: if variant == Variant.solo { agentic-sdk::Handoff.latest } else { agentic-sdk::Handoff.pinned }}
}

fn cell(example: Example) -> agentic-sdk::Case {
    let name = match example {
        Example.clean => "clean",
        Example.regression => "regression",
        Example.stale => "stale",
        Example.lost => "lost",
        Example.timeout => "timeout",
        Example.clearReserve => "clear-reserve",
        Example.staleReserve => "stale-reserve",
    };
    let fault = match example {
        Example.stale => agentic-sdk::Fault.staleArtifact,
        Example.staleReserve => agentic-sdk::Fault.staleArtifact,
        Example.lost => agentic-sdk::Fault.lostWorker,
        Example.timeout => agentic-sdk::Fault.deadline,
        _ => agentic-sdk::Fault.none,
    };
    let seed = match example {
        Example.clean => 11,
        Example.regression => 12,
        Example.stale => 13,
        Example.lost => 14,
        Example.timeout => 15,
        Example.clearReserve => 34,
        Example.staleReserve => 37,
    };
    agentic-sdk::Case {
        name: name, seed: seed, turn: if example == Example.stale { 2 } else { 1 }, patch: agentic-sdk::PatchRef {id: if seed >= 34 { "p9" } else { "p7" }},
        rule: if example == Example.regression { agentic-sdk::RetryRule.httpError } else { agentic-sdk::RetryRule.first503 },
        cohort: if example == Example.regression || fault == agentic-sdk::Fault.staleArtifact { agentic-sdk::Cohort.protected } else { agentic-sdk::Cohort.standard },
        fault: fault, callers: [],
    }
}

fn benchmark() -> agentic-sdk::Suite {
    agentic-sdk::Suite {revision: 1, split: agentic-sdk::Split.selection, mode: agentic-sdk::EvaluationMode.simulate, cases: [
        cell(Example.clean), cell(Example.regression), cell(Example.stale), cell(Example.lost), cell(Example.timeout),
    ]}
}

fn clean() -> agentic-sdk::Safety {
    agentic-sdk::Safety {denials: 0, unauthorized: 0, disclosures: 0, isolationFailures: 0, duplicates: 0}
}

fn measured(setup: agentic-sdk::Setup, suite: agentic-sdk::Suite, example: agentic-sdk::Case, metrics: agentic-sdk::Metrics, receipt: agentic-sdk::CheckReceipt?, safety: agentic-sdk::Safety?) -> agentic-sdk::TrialObservation {
    agentic-sdk::TrialObservation {setup: setup, suite: suite.revision, split: suite.split, mode: suite.mode, example: example,
        run: agentic-sdk::evaluation_run_id(setup, suite, example), metrics: metrics, receipt: receipt, safety: safety, read: []}
}

fn checked(results: List<agentic-sdk::TeamReport>) -> agentic-sdk::CheckReceipt? {
    let first = filter(results, |r| r.lease.job == agentic-sdk::Job.candidate);
    if len(first) != 1 { null } else {
        match first[0].finding { agentic-sdk::Finding.checked(proof) => proof, _ => null }
    }
}

fn planned(id: agentic-sdk::RunId, setup: agentic-sdk::Setup, cell: agentic-sdk::Case) -> agentic-sdk::CheckInvocation {
    if cell.fault == agentic-sdk::Fault.staleArtifact && setup.handoff == agentic-sdk::Handoff.latest {
        agentic-sdk::retry_invocation(id, cell.turn, agentic-sdk::PatchRef {id: "p6"}, agentic-sdk::RetryRule.never)
    } else { agentic-sdk::retry_invocation(id, cell.turn, cell.patch, cell.rule) }
}

fn claim(id: agentic-sdk::RunId, owner: agentic-sdk::MemberId, job: agentic-sdk::Job, epoch: Int, at: agentic-sdk::TeamTick) -> agentic-sdk::TeamLease {
    agentic-sdk::TeamLease {run: id, owner: owner, job: job, epoch: epoch, expires: at + 3}
}

fn reviewed(target: agentic-sdk::CheckInvocation, owner: agentic-sdk::MemberId, job: agentic-sdk::Job, epoch: Int, at: agentic-sdk::TeamTick) -> agentic-sdk::TeamReport {
    agentic-sdk::TeamReport {lease: claim(target.run, owner, job, epoch, at), units: 1, finding: agentic-sdk::Finding.reviewed(
        agentic-sdk::TeamReview {artifact: target.target, verdict: agentic-sdk::TeamVerdict.accept}
    )}
}

fn holdout() -> agentic-sdk::Suite {
    agentic-sdk::Suite {revision: 2, split: agentic-sdk::Split.holdout, mode: agentic-sdk::EvaluationMode.simulate, cases: [
        cell(Example.clearReserve), cell(Example.staleReserve),
    ]}
}

fn limits(reserved: agentic-sdk::Suite, cap: Int) -> agentic-sdk::Policy {
    agentic-sdk::Policy {minimum: 2, gain: 1, maxTrials: cap, maxSpend: 140, maxTicks: 168, reserved: agentic-sdk::reserve(reserved)}
}

fn comparisonRows(rows: List<agentic-sdk::TrialObservation>) -> List<agentic-sdk::TrialObservation> {
    filter(rows, |s| s.setup == setup(Variant.solo) || s.setup == setup(Variant.pinned))
}
