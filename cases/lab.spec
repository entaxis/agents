systems 2

struct ComparisonResult {
    phase: agentic-sdk::SelectionPhase;
    selected: agentic-sdk::EvaluationDecision;
    validated: agentic-sdk::EvaluationDecision;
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
    part experiment: agentic-sdk::EvaluationSelection {};
    part audit: agentic-sdk::Scorecard {};
    part sheet: agentic-sdk::Scorecard {};
    #[end(archive), max(1)]
    part trials: team::Coordinator[run] {};

    state {
        setup: agentic-sdk::Setup? = null;
        example: agentic-sdk::Case? = null;
    }

    event Opened { suite: agentic-sdk::Suite; setups: List<agentic-sdk::Setup>; }
    event Committed { training: agentic-sdk::Suite; policy: agentic-sdk::Policy; baseline: agentic-sdk::Setup; candidate: agentic-sdk::Setup; }
    event Compared { rows: List<agentic-sdk::TrialObservation>; }
    event Unsealed { suite: agentic-sdk::Suite; setups: List<agentic-sdk::Setup>; }
    event Audited { sample: agentic-sdk::TrialObservation; }
    event Validated { holdout: agentic-sdk::Suite; rows: List<agentic-sdk::TrialObservation>; }
    event Seeded { run: agentic-sdk::RunId; plan: agentic-sdk::Plan; target: agentic-sdk::CheckInvocation; }
    event Claimed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Submitted { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }
    event Advanced { run: agentic-sdk::RunId; at: agentic-sdk::TeamTick; }
    event Settled { run: agentic-sdk::RunId; value: agentic-sdk::TeamSettlement; }
    event Observed { sample: agentic-sdk::TrialObservation; }
    event Archived { run: agentic-sdk::RunId; }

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

    let rows: List<agentic-sdk::RunId> = keys(parts.trials.parts);

    let summary: agentic-sdk::SelectionReport = parts.experiment.let.summary;
    let auditing: Bool = parts.audit.suite != null;
    let suite: agentic-sdk::Suite? = if auditing { parts.audit.suite } else { parts.sheet.suite };

    operation open() {
        emit Committed {training: evaluation::benchmark(), policy: evaluation::limits(evaluation::holdout(), 14),
            baseline: evaluation::setup(evaluation::Variant.solo), candidate: evaluation::setup(evaluation::Variant.pinned)};
        emit Opened {suite: evaluation::benchmark(), setups: [evaluation::setup(evaluation::Variant.solo),
            evaluation::setup(evaluation::Variant.reviewed), evaluation::setup(evaluation::Variant.swarm), evaluation::setup(evaluation::Variant.pinned)]};
        update {};
    }

    /// A small selection batch leaves just the held-out runs to execute.
    operation sample(baseline: evaluation::Failure) {
        let training = evaluation::small(agentic-sdk::EvaluationMode.simulate);
        emit Committed {training: training, policy: evaluation::limits(evaluation::holdout(), 8),
            baseline: evaluation::setup(evaluation::Variant.solo), candidate: evaluation::setup(evaluation::Variant.pinned)};
        emit Compared {rows: evaluation::pairedRows(training, baseline, evaluation::Failure.none, evaluation::Failure.none)};
        update {};
    }

    operation start(variant: evaluation::Variant, example: evaluation::Example) {
        require len(rows) == 0 && suite != null else busy;
        require if auditing { parts.experiment.phase == agentic-sdk::SelectionPhase.frozen } else { parts.experiment.phase == agentic-sdk::SelectionPhase.comparing } else closed;
        let setup = evaluation::setup(variant);
        let cell = evaluation::cell(example);
        require contains(suite.cases, cell) else invalid;
        require contains(if auditing { parts.audit.setups } else { parts.sheet.setups }, setup) else unknown;
        let id = agentic-sdk::evaluation_run_id(setup, suite, cell);
        require all(if auditing { parts.audit.entries } else { parts.sheet.entries }, |s| s.run != id) else duplicate;
        require setup.plan.lease == 3 && setup.plan.duration == 12 else fixture;
        let target = evaluation::planned(id, setup, cell);
        let lost = cell.fault == agentic-sdk::Fault.lostWorker;
        let late = params.delayed && auditing && variant == evaluation::Variant.solo && example == evaluation::Example.clearReserve;
        let outage = late || cell.fault == agentic-sdk::Fault.deadline;
        let start = if lost { 3 } else { 0 };
        let epoch = if lost { 2 } else { 1 };
        let done = start + 1 + mod(cell.seed, 2);
        let swarm = !outage && setup.plan.strategy == agentic-sdk::Strategy.swarm;
        let review = !outage && setup.plan.strategy != agentic-sdk::Strategy.solo;
        let sign = if swarm { done + 2 } else { done + 1 };
        let author = agentic-sdk::TeamReport {
            lease: evaluation::claim(id, "writer", agentic-sdk::Job.candidate, epoch, start),
            finding: agentic-sdk::Finding.checked(agentic-sdk::run_checks(target)), units: 1,
        };
        emit Seeded {run: id, plan: setup.plan, target: target};
        emit Claimed {run: id, owner: "writer", job: agentic-sdk::Job.candidate, at: 0};
        emit Advanced {run: id, at: if lost { 3 } else if late { 169 } else { 12 }} when lost || outage;
        emit Settled {run: id, value: agentic-sdk::TeamSettlement {lease: evaluation::claim(id, "writer", agentic-sdk::Job.candidate, 1, 0), units: 1}} when lost || outage;
        emit Claimed {run: id, owner: "writer", job: agentic-sdk::Job.candidate, at: start} when lost;
        emit Advanced {run: id, at: done} when !outage;
        emit Submitted {run: id, owner: "writer", report: author, at: done} when !outage;
        emit Claimed {run: id, owner: "one", job: agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.policy)), at: done} when swarm;
        emit Claimed {run: id, owner: "two", job: agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.regression)), at: done} when swarm;
        emit Advanced {run: id, at: done + 1} when swarm;
        emit Submitted {run: id, owner: "one", report: evaluation::reviewed(target, "one", agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.policy)), epoch + 1, done), at: done + 1} when swarm;
        emit Submitted {run: id, owner: "two", report: evaluation::reviewed(target, "two", agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.regression)), epoch + 2, done), at: done + 1} when swarm;
        emit Claimed {run: id, owner: "three", job: agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.caller)), at: done + 1} when swarm;
        emit Submitted {run: id, owner: "three", report: evaluation::reviewed(target, "three", agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.caller)), epoch + 3, done + 1), at: done + 1} when swarm;
        emit Claimed {run: id, owner: "review", job: agentic-sdk::Job.review, at: sign - 1} when review;
        emit Advanced {run: id, at: sign} when review;
        emit Submitted {run: id, owner: "review", report: evaluation::reviewed(target, "review", agentic-sdk::Job.review,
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
        require len(rows) == 0 && parts.experiment.phase == agentic-sdk::SelectionPhase.comparing else closed;
        require len(parts.sheet.entries) == len(parts.sheet.setups) * len(parts.sheet.suite.cases) else incomplete;
        emit Compared {rows: evaluation::comparisonRows(parts.sheet.entries)};
        update {};
    }

    operation unseal() {
        require !auditing && parts.experiment.phase == agentic-sdk::SelectionPhase.frozen else closed;
        emit Unsealed {suite: evaluation::holdout(), setups: [evaluation::setup(evaluation::Variant.solo), evaluation::setup(evaluation::Variant.pinned)]};
        update {};
    }

    operation validate() {
        require len(rows) == 0 && auditing && parts.experiment.phase == agentic-sdk::SelectionPhase.frozen else closed;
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

    query result(variant: evaluation::Variant) -> agentic-sdk::Score {
        require parts.sheet.suite != null else missing;
        agentic-sdk::score(parts.sheet.suite, evaluation::setup(variant), parts.sheet.entries)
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
