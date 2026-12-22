systems 2

use evaluation;
use agents;
use team;

struct ComparisonResult {
    phase: evaluation::Phase;
    selected: evaluation::Decision;
    validated: evaluation::Decision;
    original: Int;
    improved: Int;
    trials: Int;
    spent: Int;
    held: Int;
    qualifies: Bool;
    elapsed: Int;
}

/// Read the board and its receipt before dropping the isolated trial.
/// A timeout is a recorded observation with no passing proof.
system Benchmark {
    params { delayed: Bool = false; }
    part experiment: evaluation::Selection {};
    part audit: evaluation::Scorecard {};
    part sheet: evaluation::Scorecard {};
    #[end(archive), max(1)]
    part trials: team::Coordinator[run] {};

    state {
        setup: evaluation::Setup? = null;
        example: evaluation::Case? = null;
    }

    event Opened { suite: evaluation::Suite; setups: List<evaluation::Setup>; }
    event Committed { training: evaluation::Suite; policy: evaluation::Policy; baseline: evaluation::Setup; candidate: evaluation::Setup; }
    event Compared { rows: List<evaluation::Observation>; }
    event Unsealed { suite: evaluation::Suite; setups: List<evaluation::Setup>; }
    event Audited { sample: evaluation::Observation; }
    event Validated { holdout: evaluation::Suite; rows: List<evaluation::Observation>; }
    event Seeded { run: agents::RunId; plan: team::Plan; target: agents::CheckInvocation; }
    event Claimed { run: agents::RunId; owner: team::MemberId; job: team::Job; at: team::Tick; }
    event Submitted { run: agents::RunId; owner: team::MemberId; report: team::Report; at: team::Tick; }
    event Advanced { run: agents::RunId; at: team::Tick; }
    event Settled { run: agents::RunId; value: team::Settlement; }
    event Observed { sample: evaluation::Observation; }
    event Archived { run: agents::RunId; }

    deliver {
        Opened: [sheet.open];
        Committed: [experiment.begin];
        Compared: [experiment.assess];
        Unsealed: [audit.open];
        Audited: [audit.record];
        Validated: [experiment.validate];
        Seeded: [trials.open];
        Claimed: [trials.claim];
        Submitted: [trials.submit];
        Advanced: [trials.tick];
        Settled: [trials.reconcile];
        Observed: [sheet.record];
        Archived: [trials.archive];
    }

    let rows: List<agents::RunId> = keys(parts.trials.parts);

    let summary: evaluation::SelectionReport = parts.experiment.let.summary;
    let auditing: Bool = parts.audit.suite != null;
    let suite: evaluation::Suite? = if auditing { parts.audit.suite } else { parts.sheet.suite };

    operation open() {
        emit Committed {training: evaluation::benchmark(), policy: evaluation::limits(evaluation::holdout(), 14),
            baseline: evaluation::setup(evaluation::Variant.solo), candidate: evaluation::setup(evaluation::Variant.pinned)};
        emit Opened {suite: evaluation::benchmark(), setups: [evaluation::setup(evaluation::Variant.solo),
            evaluation::setup(evaluation::Variant.reviewed), evaluation::setup(evaluation::Variant.swarm), evaluation::setup(evaluation::Variant.pinned)]};
        update {};
    }

    /// A small selection batch leaves just the held-out runs to execute.
    operation sample(baseline: evaluation::Failure) {
        let training = evaluation::small(evaluation::Mode.simulate);
        emit Committed {training: training, policy: evaluation::limits(evaluation::holdout(), 8),
            baseline: evaluation::setup(evaluation::Variant.solo), candidate: evaluation::setup(evaluation::Variant.pinned)};
        emit Compared {rows: evaluation::pairedRows(training, baseline, evaluation::Failure.none, evaluation::Failure.none)};
        update {};
    }

    operation start(variant: evaluation::Variant, example: evaluation::Example) {
        require len(rows) == 0 && suite != null else busy;
        require if auditing { parts.experiment.phase == evaluation::Phase.frozen } else { parts.experiment.phase == evaluation::Phase.comparing } else closed;
        let setup = evaluation::setup(variant);
        let cell = evaluation::cell(example);
        require contains(suite.cases, cell) else invalid;
        require contains(if auditing { parts.audit.setups } else { parts.sheet.setups }, setup) else unknown;
        let id = evaluation::runId(setup, suite, cell);
        require all(if auditing { parts.audit.entries } else { parts.sheet.entries }, |s| s.run != id) else duplicate;
        require setup.plan.lease == 3 && setup.plan.duration == 12 else fixture;
        let target = evaluation::planned(id, setup, cell);
        let lost = cell.fault == evaluation::Fault.lostWorker;
        let late = params.delayed && auditing && variant == evaluation::Variant.solo && example == evaluation::Example.clearReserve;
        let outage = late || cell.fault == evaluation::Fault.deadline;
        let start = if lost { 3 } else { 0 };
        let epoch = if lost { 2 } else { 1 };
        let done = start + 1 + mod(cell.seed, 2);
        let swarm = !outage && setup.plan.strategy == team::Strategy.swarm;
        let review = !outage && setup.plan.strategy != team::Strategy.solo;
        let sign = if swarm { done + 2 } else { done + 1 };
        let author = team::Report {
            lease: evaluation::claim(id, "writer", team::Job.candidate, epoch, start),
            finding: team::Finding.checked(agents::runChecks(target)), units: 1,
        };
        emit Seeded {run: id, plan: setup.plan, target: target};
        emit Claimed {run: id, owner: "writer", job: team::Job.candidate, at: 0};
        emit Advanced {run: id, at: if lost { 3 } else if late { 169 } else { 12 }} when lost || outage;
        emit Settled {run: id, value: team::Settlement {lease: evaluation::claim(id, "writer", team::Job.candidate, 1, 0), units: 1}} when lost || outage;
        emit Claimed {run: id, owner: "writer", job: team::Job.candidate, at: start} when lost;
        emit Advanced {run: id, at: done} when !outage;
        emit Submitted {run: id, owner: "writer", report: author, at: done} when !outage;
        emit Claimed {run: id, owner: "one", job: team::Job.question(team::about(team::Aspect.policy)), at: done} when swarm;
        emit Claimed {run: id, owner: "two", job: team::Job.question(team::about(team::Aspect.regression)), at: done} when swarm;
        emit Advanced {run: id, at: done + 1} when swarm;
        emit Submitted {run: id, owner: "one", report: evaluation::reviewed(target, "one", team::Job.question(team::about(team::Aspect.policy)), epoch + 1, done), at: done + 1} when swarm;
        emit Submitted {run: id, owner: "two", report: evaluation::reviewed(target, "two", team::Job.question(team::about(team::Aspect.regression)), epoch + 2, done), at: done + 1} when swarm;
        emit Claimed {run: id, owner: "three", job: team::Job.question(team::about(team::Aspect.caller)), at: done + 1} when swarm;
        emit Submitted {run: id, owner: "three", report: evaluation::reviewed(target, "three", team::Job.question(team::about(team::Aspect.caller)), epoch + 3, done + 1), at: done + 1} when swarm;
        emit Claimed {run: id, owner: "review", job: team::Job.review, at: sign - 1} when review;
        emit Advanced {run: id, at: sign} when review;
        emit Submitted {run: id, owner: "review", report: evaluation::reviewed(target, "review", team::Job.review,
            if swarm { epoch + 4 } else { epoch + 1 }, sign - 1), at: sign} when review;
        update { setup: setup, example: cell };
    }

    operation collect() {
        require len(rows) == 1 else missing;
        let id = rows[0];
        let receipt = evaluation::checked(parts.trials.parts[id].results);
        require parts.trials.parts[id].let.metrics != null && parts.trials.parts[id].let.metrics.active == 0 else incomplete;
        let sample = evaluation::measured(state.setup, suite, state.example, parts.trials.parts[id].let.metrics, receipt, evaluation::clean());
        emit Observed {sample: sample} when !auditing;
        emit Audited {sample: sample} when auditing;
        emit Archived {run: id};
        update { setup: null, example: null };
    }

    operation compare() {
        require len(rows) == 0 && parts.experiment.phase == evaluation::Phase.comparing else closed;
        require len(parts.sheet.entries) == len(parts.sheet.setups) * len(parts.sheet.suite.cases) else incomplete;
        emit Compared {rows: evaluation::comparisonRows(parts.sheet.entries)};
        update {};
    }

    operation unseal() {
        require !auditing && parts.experiment.phase == evaluation::Phase.frozen else closed;
        emit Unsealed {suite: evaluation::holdout(), setups: [evaluation::setup(evaluation::Variant.solo), evaluation::setup(evaluation::Variant.pinned)]};
        update {};
    }

    operation validate() {
        require len(rows) == 0 && auditing && parts.experiment.phase == evaluation::Phase.frozen else closed;
        require len(parts.audit.entries) == len(parts.audit.setups) * len(parts.audit.suite.cases) else incomplete;
        emit Validated {holdout: parts.audit.suite, rows: parts.audit.entries};
        update {};
    }

    query report() -> ComparisonResult {
        require summary.selection != null && summary.validation != null else incomplete;
        ComparisonResult {
            phase: summary.phase, selected: summary.selection.decision, validated: summary.validation.decision,
            original: summary.validation.baseline.verified, improved: summary.validation.candidate.verified,
            trials: summary.trials, spent: summary.spent, held: summary.held, qualifies: summary.qualifies, elapsed: summary.elapsed,
        }
    }

    query result(variant: evaluation::Variant) -> evaluation::Score {
        require parts.sheet.suite != null else missing;
        evaluation::score(parts.sheet.suite, evaluation::setup(variant), parts.sheet.entries)
    }
}

instance benchmark {
    system: Benchmark;
}

instance overdue {
    system: Benchmark;
    params: {delayed: true};
}

instance holding {
    system: Benchmark;
}
