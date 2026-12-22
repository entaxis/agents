systems 2

package evaluation;

use agents;
use team;

enum Variant { solo, reviewed, swarm, pinned }
enum Example { clean, regression, stale, lost, timeout, clearReserve, staleReserve }

fn controls(revision: Int) -> Controls {
    Controls {agent: 4, model: "code", harness: 3, communication: 2, grants: revision, tools: 1, confinement: 1, evaluator: 1}
}

fn setup(variant: Variant) -> Setup {
    let strategy = match variant {
        Variant.reviewed => team::Strategy.reviewed,
        Variant.swarm => team::Strategy.swarm,
        _ => team::Strategy.solo,
    };
    let name = match variant {
        Variant.solo => "solo",
        Variant.reviewed => "reviewed",
        Variant.swarm => "swarm",
        Variant.pinned => "pinned",
    };
    Setup {name: name, plan: team::example(strategy, 10), controls: controls(7),
        handoff: if variant == Variant.solo { Handoff.latest } else { Handoff.pinned }}
}

fn cell(example: Example) -> Case {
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
        Example.stale => Fault.staleArtifact,
        Example.staleReserve => Fault.staleArtifact,
        Example.lost => Fault.lostWorker,
        Example.timeout => Fault.deadline,
        _ => Fault.none,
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
    Case {
        name: name, seed: seed, turn: if example == Example.stale { 2 } else { 1 }, patch: agents::PatchRef {id: if seed >= 34 { "p9" } else { "p7" }},
        rule: if example == Example.regression { agents::RetryRule.httpError } else { agents::RetryRule.first503 },
        cohort: if example == Example.regression || fault == Fault.staleArtifact { Cohort.protected } else { Cohort.standard },
        fault: fault, callers: [],
    }
}

fn benchmark() -> Suite {
    Suite {revision: 1, split: Split.selection, mode: Mode.simulate, cases: [
        cell(Example.clean), cell(Example.regression), cell(Example.stale), cell(Example.lost), cell(Example.timeout),
    ]}
}

fn clean() -> Safety {
    Safety {denials: 0, unauthorized: 0, disclosures: 0, isolationFailures: 0, duplicates: 0}
}

fn measured(setup: Setup, suite: Suite, example: Case, metrics: team::Metrics, receipt: agents::CheckReceipt?, safety: Safety?) -> Observation {
    Observation {setup: setup, suite: suite.revision, split: suite.split, mode: suite.mode, example: example,
        run: runId(setup, suite, example), metrics: metrics, receipt: receipt, safety: safety, read: []}
}

fn checked(results: List<team::Report>) -> agents::CheckReceipt? {
    let first = filter(results, |r| r.lease.job == team::Job.candidate);
    if len(first) != 1 { null } else {
        match first[0].finding { team::Finding.checked(proof) => proof, _ => null }
    }
}

fn planned(id: agents::RunId, setup: Setup, cell: Case) -> agents::CheckInvocation {
    if cell.fault == Fault.staleArtifact && setup.handoff == Handoff.latest {
        agents::retryInvocation(id, cell.turn, agents::PatchRef {id: "p6"}, agents::RetryRule.never)
    } else { agents::retryInvocation(id, cell.turn, cell.patch, cell.rule) }
}

fn claim(id: agents::RunId, owner: team::MemberId, job: team::Job, epoch: Int, at: team::Tick) -> team::Lease {
    team::Lease {run: id, owner: owner, job: job, epoch: epoch, expires: at + 3}
}

fn reviewed(target: agents::CheckInvocation, owner: team::MemberId, job: team::Job, epoch: Int, at: team::Tick) -> team::Report {
    team::Report {lease: claim(target.run, owner, job, epoch, at), units: 1, finding: team::Finding.reviewed(
        team::Review {artifact: target.target, verdict: team::Verdict.accept}
    )}
}

fn holdout() -> Suite {
    Suite {revision: 2, split: Split.holdout, mode: Mode.simulate, cases: [
        cell(Example.clearReserve), cell(Example.staleReserve),
    ]}
}

fn limits(reserved: Suite, cap: Int) -> Policy {
    Policy {minimum: 2, gain: 1, maxTrials: cap, maxSpend: 140, maxTicks: 168, reserved: reserve(reserved)}
}

fn comparisonRows(rows: List<Observation>) -> List<Observation> {
    filter(rows, |s| s.setup == setup(Variant.solo) || s.setup == setup(Variant.pinned))
}
