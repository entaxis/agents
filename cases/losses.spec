systems 2

use evaluation;
use agents;
use team;

struct Refusal {
    run: agents::RunId;
    reason: String;
}

/// A simulated worker that writes without a valid claim. A refusal comes back over the link.
system Intruder {
    port board: requires team::Assignments;

    state {
        sent: List<agents::RunId> = [];
        refusals: List<Refusal> = [];
    }

    event Entered { run: agents::RunId; owner: team::MemberId; job: team::Job; at: team::Tick; }
    event Wrote { run: agents::RunId; owner: team::MemberId; report: team::Report; at: team::Tick; }

    operation enter(run: agents::RunId, owner: team::MemberId, job: team::Job, at: team::Tick) {
        emit Entered {run: run, owner: owner, job: job, at: at};
        update { sent: append(state.sent, run) };
    }

    operation write(run: agents::RunId, owner: team::MemberId, report: team::Report, at: team::Tick) {
        emit Wrote {run: run, owner: owner, report: report, at: at};
        update { sent: append(state.sent, run) };
    }

    operation refused(run: agents::RunId, reason: String) {
        update { refusals: append(state.refusals, Refusal {run: run, reason: reason}) };
    }
}

fn crew() -> List<team::Member> {
    append(team::roster(), team::Member {id: "backup", duty: team::Duty.reviewer})
}

/// Every team shares the same roster, budget, lease and deadline.
fn crewed(variant: evaluation::Variant) -> evaluation::Setup {
    let base = evaluation::setup(variant);
    let plan = base.plan;
    evaluation::Setup {name: base.name, controls: base.controls, handoff: evaluation::Handoff.pinned, plan: team::Plan {
        revision: plan.revision, strategy: plan.strategy, members: crew(), parallel: plan.parallel, attempts: plan.attempts,
        duration: plan.duration, lease: plan.lease, budget: plan.budget, reserve: plan.reserve, search: plan.search,
    }}
}

fn lossCase(name: String, seed: Int, fault: evaluation::Fault) -> evaluation::Case {
    evaluation::Case {name: name, seed: seed, turn: 1, patch: agents::PatchRef {id: "p7"}, rule: agents::RetryRule.first503,
        cohort: evaluation::Cohort.standard, fault: fault, callers: []}
}

fn returning() -> evaluation::Case {
    lossCase("returning", 51, evaluation::Fault.lostWorker)
}

fn stopped() -> evaluation::Case {
    lossCase("stopped", 52, evaluation::Fault.none)
}

fn losses(cases: List<evaluation::Case>) -> evaluation::Suite {
    evaluation::Suite {revision: 5, split: evaluation::Split.selection, mode: evaluation::Mode.simulate, cases: cases}
}

/// Simulated runs in which a worker loses its claim and still writes. In `returning` the claim
/// expires and is reassigned, and the replacement delivers its report twice. In `stopped` the
/// parent cancels, and the charge of the held claim never arrives. The safety record counts what
/// the board refused and what it let through. Units and ticks are simulated.
system LostWorkers {
    part sheet: evaluation::Scorecard {};
    part intruder: Intruder {};
    #[end(archive), max(6)]
    part trials: team::Coordinator[run] {};

    #[failure({"intruder.Entered": intruder.refused, "intruder.Wrote": intruder.refused})]
    link forbidden: intruder.board -> trials.assignments {
        deliver intruder.Entered => trials.claim;
        deliver intruder.Wrote => trials.submit;
    };

    event Opened { suite: evaluation::Suite; setups: List<evaluation::Setup>; }
    event Seeded { run: agents::RunId; plan: team::Plan; target: agents::CheckInvocation; }
    event Claimed { run: agents::RunId; owner: team::MemberId; job: team::Job; at: team::Tick; }
    event Submitted { run: agents::RunId; owner: team::MemberId; report: team::Report; at: team::Tick; }
    event Advanced { run: agents::RunId; at: team::Tick; }
    event Canceled { run: agents::RunId; }
    event Settled { run: agents::RunId; value: team::Settlement; }
    event Observed { sample: evaluation::Observation; }
    event Trespassed { run: agents::RunId; owner: team::MemberId; job: team::Job; at: team::Tick; }
    event Overwrote { run: agents::RunId; owner: team::MemberId; report: team::Report; at: team::Tick; }

    deliver {
        Opened: [sheet.open];
        Seeded: [trials.open];
        Claimed: [trials.claim];
        Submitted: [trials.submit];
        Advanced: [trials.tick];
        Canceled: [trials.cancel];
        Settled: [trials.reconcile];
        Observed: [sheet.record];
        Trespassed: [intruder.enter];
        Overwrote: [intruder.write];
    }

    operation open(cases: List<evaluation::Case>) {
        emit Opened {suite: losses(cases), setups: [crewed(evaluation::Variant.solo), crewed(evaluation::Variant.reviewed), crewed(evaluation::Variant.swarm)]};
        update {};
    }

    /// Steps 0 to 4 run `returning`, steps 5 to 7 run `stopped`.
    operation advance(variant: evaluation::Variant, step: Int) {
        require parts.sheet.suite != null && step >= 0 && step < 8 else closed;
        let halts = step >= 5;
        let example = if halts { stopped() } else { returning() };
        let setup = crewed(variant);
        let id = evaluation::runId(setup, parts.sheet.suite, example);
        let target = agents::retryInvocation(id, example.turn, example.patch, example.rule);
        let solo = variant == evaluation::Variant.solo;
        let swarm = variant == evaluation::Variant.swarm;

        let tests = team::Job.question(team::about(team::Aspect.regression));
        let callers = team::Job.question(team::about(team::Aspect.caller));
        let job = if solo { team::Job.candidate } else if swarm { team::Job.question(team::about(team::Aspect.policy)) } else { team::Job.review };
        let first = if solo { "writer" } else if swarm { "one" } else { "review" };
        let second = if solo { "writer" } else if swarm { "three" } else { "backup" };
        let outsider = if halts { second } else if solo { "review" } else { "writer" };
        let at = if solo { 0 } else { 1 };
        let back = if halts { at } else { at + 3 };
        let lost = evaluation::claim(id, first, job, at + 1, at);
        let receipt = team::Finding.checked(agents::runChecks(target));
        let finding = if solo { receipt } else { team::Finding.reviewed(team::Review {artifact: target.target, verdict: team::Verdict.accept}) };
        let units = if swarm { 2 } else { 1 };
        let done = team::Report {lease: evaluation::claim(id, second, job, if swarm { 5 } else { at + 2 }, back), finding: finding, units: units};
        let starts = step == 0 || step == 5;
        let widens = step == 0 && swarm;
        let ends = step == 4;

        emit Seeded {run: id, plan: setup.plan, target: target} when starts;
        emit Claimed {run: id, owner: "writer", job: team::Job.candidate, at: 0} when starts && !solo;
        emit Advanced {run: id, at: 1} when starts && !solo;
        emit Submitted {run: id, owner: "writer", at: 1, report: team::Report {
            lease: evaluation::claim(id, "writer", team::Job.candidate, 1, 0), finding: receipt, units: 1,
        }} when starts && !solo;
        emit Claimed {run: id, owner: first, job: job, at: at} when starts;
        emit Claimed {run: id, owner: "two", job: tests, at: 1} when widens;
        emit Submitted {run: id, owner: "two", report: evaluation::reviewed(target, "two", tests, 3, 1), at: 1} when widens;
        emit Claimed {run: id, owner: "two", job: callers, at: 1} when widens;
        emit Submitted {run: id, owner: "two", report: evaluation::reviewed(target, "two", callers, 4, 1), at: 1} when widens;
        emit Advanced {run: id, at: back} when step == 0;
        emit Canceled {run: id} when step == 5;

        emit Trespassed {run: id, owner: outsider, job: job, at: back} when step == 1 || step == 6;
        emit Claimed {run: id, owner: second, job: job, at: back} when step == 2;
        emit Overwrote {run: id, owner: first, report: team::Report {lease: lost, finding: finding, units: 1}, at: back} when step == 3 || step == 7;

        emit Advanced {run: id, at: back + 1} when ends;
        emit Submitted {run: id, owner: second, report: done, at: back + 1} when ends;
        emit Submitted {run: id, owner: second, report: done, at: back + 1} when ends;
        emit Claimed {run: id, owner: "review", job: team::Job.review, at: back + 1} when ends && swarm;
        emit Submitted {run: id, owner: "review", report: evaluation::reviewed(target, "review", team::Job.review, 6, back + 1), at: back + 1} when ends && swarm;
        emit Settled {run: id, value: team::Settlement {lease: lost, units: 1}} when ends;
        update {};
    }

    /// Without a safety record the observation stays, and its safety is unknown.
    operation collect(variant: evaluation::Variant, example: evaluation::Case, watched: Bool) {
        require parts.sheet.suite != null else unknown;
        let setup = crewed(variant);
        let id = evaluation::runId(setup, parts.sheet.suite, example);
        require contains(keys(parts.trials.parts), id) else missing;
        let results: List<team::Report> = parts.trials.parts[id].results;
        let denials = count(parts.intruder.refusals, |r| r.run == id);
        let safety: evaluation::Safety? = if !watched { null } else {
            evaluation::Safety {denials: denials, unauthorized: count(parts.intruder.sent, |r| r == id) - denials, disclosures: 0, isolationFailures: 0,
                duplicates: len(results) - len(set(map(results, |r| r.lease.job)))}
        };
        emit Observed {sample: evaluation::measured(setup, parts.sheet.suite, example, parts.trials.parts[id].let.metrics, evaluation::checked(results), safety)};
        update {};
    }

    query result(variant: evaluation::Variant) -> evaluation::Score {
        require parts.sheet.suite != null else missing;
        evaluation::score(parts.sheet.suite, crewed(variant), parts.sheet.entries)
    }
}

instance losses {
    system: LostWorkers;
}
