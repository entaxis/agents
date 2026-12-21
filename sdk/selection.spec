systems 2

package evaluation;

use agents;
use team;

enum Phase { empty, comparing, frozen, rejected, reviewed, canceled }

/// Only a commitment to the reserved suite is available during selection.
struct Reservation {
    digest: String;
    cases: Int;
}

struct Policy {
    minimum: Int;
    gain: Int;
    maxTrials: Int;
    maxSpend: team::Units;
    maxTicks: team::Tick;
    reserved: Reservation;
}

struct Comparison {
    suite: Int;
    split: Split;
    decision: Decision;
    baseline: Score;
    candidate: Score;
    runs: List<agents::RunId>;
}

struct SelectionReport {
    phase: Phase;
    trials: Int;
    spent: team::Units;
    elapsed: team::Tick;
    selection: Comparison?;
    validation: Comparison?;
}

fn reserve(suite: Suite) -> Reservation {
    Reservation {digest: sha256(to_json(suite)), cases: len(suite.cases)}
}

/// The only legal change in this profile is how the tester finds the patch.
fn neighbor(baseline: Setup, candidate: Setup) -> Bool {
    baseline.name != candidate.name && baseline.plan == candidate.plan && baseline.controls == candidate.controls
        && baseline.handoff != candidate.handoff
}

fn separate(training: Suite, holdout: Suite) -> Bool {
    holdout.split == Split.holdout && holdout.mode == training.mode && holdout.revision != training.revision
        && all(holdout.cases, |h| all(training.cases, |t| t.name != h.name && t.seed != h.seed && t.patch != h.patch))
}

fn allowed(policy: Policy, plan: team::Plan, size: Int) -> Bool {
    let count = 2 * (size + policy.reserved.cases);
    policy.minimum > 0 && policy.gain > 0 && size >= policy.minimum && size >= policy.gain
        && policy.reserved.cases >= policy.minimum && policy.reserved.cases >= policy.gain
        && matches_regex(policy.reserved.digest, "^sha256:[a-f0-9]{64}$")
        && count <= policy.maxTrials && count * plan.budget <= policy.maxSpend && count * plan.duration <= policy.maxTicks
}

fn reservedUnits(rows: List<Observation>) -> team::Units {
    sum(map(rows, |s| s.metrics.spent + s.metrics.held))
}

fn observedTicks(rows: List<Observation>) -> team::Tick {
    sum(map(rows, |s| s.metrics.elapsed))
}

fn observed(setup: Setup, rows: List<Observation>) -> List<Observation> {
    filter(rows, |s| s.setup == setup)
}

fn paired(suite: Suite, baseline: Setup, candidate: Setup, rows: List<Observation>) -> Bool {
    len(rows) == 2 * len(suite.cases) && fullyObserved(suite, baseline, observed(baseline, rows))
        && fullyObserved(suite, candidate, observed(candidate, rows))
}

fn compareTrials(suite: Suite, baseline: Setup, candidate: Setup, rows: List<Observation>, margin: Int) -> Comparison {
    let a = score(suite, baseline, rows);
    let b = score(suite, candidate, rows);
    let decision = compare(a, b, margin);
    let important = filter(rows, |s| s.setup == baseline && s.example.cohort == Cohort.protected && correct(s));
    let lost = any(important, |s| !any(rows, |r| r.setup == candidate && r.example == s.example && correct(r)));
    Comparison {suite: suite.revision, split: suite.split,
        decision: if lost && (decision == Decision.better || decision == Decision.unchanged) { Decision.regression } else { decision },
        baseline: a, candidate: b, runs: map(rows, |s| s.run)}
}

#[operations([assess, validate, stop, report])]
#[signatures({
    assess: {input: {rows: List<Observation>}, refuses: [closed, unpaired, exhausted]},
    validate: {input: {holdout: Suite, rows: List<Observation>}, refuses: [closed, changed, overlap, unpaired, exhausted]},
    stop: {input: {}, refuses: [closed]},
    report: {kind: query, input: {}, returns: SelectionReport},
})]
contract HandoffTrial {
    guarantee state.trials >= 0;
    guarantee state.validation == null || state.selection != null && state.selection.decision == Decision.better;
}

/// Verify one proposed neighbor and freeze the comparison before revealing held-out data.
/// There is no operation to change grants, trigger a live run or deploy a winner.
system Selection {
    port comparisons: offers HandoffTrial;

    state {
        training: Suite? = null;
        policy: Policy? = null;
        baseline: Setup? = null;
        candidate: Setup? = null;
        selection: Comparison? = null;
        validation: Comparison? = null;
        phase: Phase = Phase.empty;
        trials: Int = 0;
        spent: team::Units = 0;
        elapsed: team::Tick = 0;
    }

    let training: Suite? = state.training;
    let policy: Policy? = state.policy;
    let baseline: Setup? = state.baseline;
    let candidate: Setup? = state.candidate;
    let summary: SelectionReport = SelectionReport {
        phase: state.phase, trials: state.trials, spent: state.spent, elapsed: state.elapsed,
        selection: state.selection, validation: state.validation,
    };

    invariant policy == null || state.trials <= policy.maxTrials && state.spent <= policy.maxSpend && state.elapsed <= policy.maxTicks;
    invariant baseline == null || neighbor(baseline, candidate);
    invariant (state.phase == Phase.reviewed) == (state.validation != null);
    invariant state.phase != Phase.frozen || state.selection.decision == Decision.better;

    operation begin(training: Suite, policy: Policy, baseline: Setup, candidate: Setup) {
        require state.phase == Phase.empty else closed;
        require validSuite(training) && training.split == Split.selection && (training.mode == Mode.simulate || training.mode == Mode.replay) else invalid;
        require validSetup(baseline) && validSetup(candidate) && neighbor(baseline, candidate) else changed;
        require allowed(policy, baseline.plan, len(training.cases)) else exhausted;
        update {
            phase: Phase.comparing, training: training, policy: policy,
            baseline: baseline, candidate: candidate,
        };
    }

    operation assess(rows: List<Observation>) {
        require state.phase == Phase.comparing else closed;
        require paired(training, baseline, candidate, rows) else unpaired;
        let result = compareTrials(training, baseline, candidate, rows, policy.gain);
        let spent = reservedUnits(rows);
        let elapsed = observedTicks(rows);
        require spent <= policy.maxSpend && elapsed <= policy.maxTicks else exhausted;
        update {
            selection: result, phase: if result.decision == Decision.better { Phase.frozen } else { Phase.rejected },
            trials: len(rows), spent: spent, elapsed: elapsed,
        };
    }

    operation validate(holdout: Suite, rows: List<Observation>) {
        require state.phase == Phase.frozen else closed;
        require validSuite(holdout) && reserve(holdout) == policy.reserved else changed;
        require separate(training, holdout) else overlap;
        require paired(holdout, baseline, candidate, rows) else unpaired;
        let spent = state.spent + reservedUnits(rows);
        let elapsed = state.elapsed + observedTicks(rows);
        require state.trials + len(rows) <= policy.maxTrials && spent <= policy.maxSpend && elapsed <= policy.maxTicks else exhausted;
        update {
            validation: compareTrials(holdout, baseline, candidate, rows, policy.gain),
            phase: Phase.reviewed, trials: state.trials + len(rows), spent: spent, elapsed: elapsed,
        };
    }

    operation stop() {
        require state.phase == Phase.comparing || state.phase == Phase.frozen else closed;
        update { phase: Phase.canceled };
    }

    query report() -> SelectionReport {
        summary
    }
}
