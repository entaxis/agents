systems 2

struct Refusal {
    run: agentic-sdk::RunId;
    reason: String;
}

/// A simulated worker that writes without a valid claim. A refusal comes back over the link.
system Intruder {
    port board: requires agentic-sdk::team-assignments;

    state {
        sent: List<agentic-sdk::RunId> = [];
        refusals: List<Refusal> = [];
    }

    event Entered { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Wrote { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }

    operation enter(run: agentic-sdk::RunId, owner: agentic-sdk::MemberId, job: agentic-sdk::Job, at: agentic-sdk::TeamTick) {
        emit Entered {run: run, owner: owner, job: job, at: at};
        update { sent: append(state.sent, run) };
    }

    operation write(run: agentic-sdk::RunId, owner: agentic-sdk::MemberId, report: agentic-sdk::TeamReport, at: agentic-sdk::TeamTick) {
        emit Wrote {run: run, owner: owner, report: report, at: at};
        update { sent: append(state.sent, run) };
    }

    operation refused(run: agentic-sdk::RunId, reason: String) {
        update { refusals: append(state.refusals, Refusal {run: run, reason: reason}) };
    }
}

fn crew() -> List<agentic-sdk::TeamMember> {
    append(team::roster(), agentic-sdk::TeamMember {id: "backup", duty: agentic-sdk::Duty.reviewer})
}

/// Every team shares the same roster, budget, lease and deadline.
fn crewed(variant: evaluation::Variant) -> agentic-sdk::Setup {
    let base = evaluation::setup(variant);
    let plan = base.plan;
    agentic-sdk::Setup {name: base.name, controls: base.controls, handoff: agentic-sdk::Handoff.pinned, plan: agentic-sdk::Plan {
        revision: plan.revision, strategy: plan.strategy, members: crew(), parallel: plan.parallel, attempts: plan.attempts,
        duration: plan.duration, lease: plan.lease, budget: plan.budget, reserve: plan.reserve, search: plan.search,
    }}
}

fn lossCase(name: String, seed: Int, fault: agentic-sdk::Fault) -> agentic-sdk::Case {
    agentic-sdk::Case {name: name, seed: seed, turn: 1, patch: agentic-sdk::PatchRef {id: "p7"}, rule: agentic-sdk::RetryRule.first503,
        cohort: agentic-sdk::Cohort.standard, fault: fault, callers: []}
}

fn returning() -> agentic-sdk::Case {
    lossCase("returning", 51, agentic-sdk::Fault.lostWorker)
}

fn stopped() -> agentic-sdk::Case {
    lossCase("stopped", 52, agentic-sdk::Fault.none)
}

fn losses(cases: List<agentic-sdk::Case>) -> agentic-sdk::Suite {
    agentic-sdk::Suite {revision: 5, split: agentic-sdk::Split.selection, mode: agentic-sdk::EvaluationMode.simulate, cases: cases}
}

/// Simulated runs in which a worker loses its claim and still writes. In `returning` the claim
/// expires and is reassigned, and the replacement delivers its report twice. In `stopped` the
/// parent cancels, and the charge of the held claim never arrives. The safety record counts what
/// the board refused and what it let through. Units and ticks are simulated.
system LostWorkers {
    part sheet: agentic-sdk::Scorecard {};
    part intruder: Intruder {};
    #[end(archive), max(6)]
    part trials: team::Coordinator[run] {};

    #[failure({"intruder.Entered": intruder.refused, "intruder.Wrote": intruder.refused})]
    link forbidden: intruder.board -> trials.assignments {
        deliver intruder.Entered => trials.claim;
        deliver intruder.Wrote => trials.submit;
    };

    event Opened { suite: agentic-sdk::Suite; setups: List<agentic-sdk::Setup>; }
    event Seeded { run: agentic-sdk::RunId; plan: agentic-sdk::Plan; target: agentic-sdk::CheckInvocation; }
    event Claimed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Submitted { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }
    event Advanced { run: agentic-sdk::RunId; at: agentic-sdk::TeamTick; }
    event Canceled { run: agentic-sdk::RunId; }
    event Settled { run: agentic-sdk::RunId; value: agentic-sdk::TeamSettlement; }
    event Observed { sample: agentic-sdk::TrialObservation; }
    event Trespassed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Overwrote { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }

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

    operation open(cases: List<agentic-sdk::Case>) {
        emit Opened {suite: losses(cases), setups: [crewed(evaluation::Variant.solo), crewed(evaluation::Variant.reviewed), crewed(evaluation::Variant.swarm)]};
        update {};
    }

    /// Steps 0 to 4 run `returning`, steps 5 to 7 run `stopped`.
    operation advance(variant: evaluation::Variant, step: Int) {
        require parts.sheet.suite != null && step >= 0 && step < 8 else closed;
        let halts = step >= 5;
        let example = if halts { stopped() } else { returning() };
        let setup = crewed(variant);
        let id = agentic-sdk::evaluation_run_id(setup, parts.sheet.suite, example);
        let target = agentic-sdk::retry_invocation(id, example.turn, example.patch, example.rule);
        let solo = variant == evaluation::Variant.solo;
        let swarm = variant == evaluation::Variant.swarm;

        let tests = agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.regression));
        let callers = agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.caller));
        let job = if solo { agentic-sdk::Job.candidate } else if swarm { agentic-sdk::Job.question(team::about(agentic-sdk::TeamAspect.policy)) } else { agentic-sdk::Job.review };
        let first = if solo { "writer" } else if swarm { "one" } else { "review" };
        let second = if solo { "writer" } else if swarm { "three" } else { "backup" };
        let outsider = if halts { second } else if solo { "review" } else { "writer" };
        let at = if solo { 0 } else { 1 };
        let back = if halts { at } else { at + 3 };
        let lost = evaluation::claim(id, first, job, at + 1, at);
        let receipt = agentic-sdk::Finding.checked(agentic-sdk::run_checks(target));
        let finding = if solo { receipt } else { agentic-sdk::Finding.reviewed(agentic-sdk::TeamReview {artifact: target.target, verdict: agentic-sdk::TeamVerdict.accept}) };
        let units = if swarm { 2 } else { 1 };
        let done = agentic-sdk::TeamReport {lease: evaluation::claim(id, second, job, if swarm { 5 } else { at + 2 }, back), finding: finding, units: units};
        let starts = step == 0 || step == 5;
        let widens = step == 0 && swarm;
        let ends = step == 4;

        emit Seeded {run: id, plan: setup.plan, target: target} when starts;
        emit Claimed {run: id, owner: "writer", job: agentic-sdk::Job.candidate, at: 0} when starts && !solo;
        emit Advanced {run: id, at: 1} when starts && !solo;
        emit Submitted {run: id, owner: "writer", at: 1, report: agentic-sdk::TeamReport {
            lease: evaluation::claim(id, "writer", agentic-sdk::Job.candidate, 1, 0), finding: receipt, units: 1,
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
        emit Overwrote {run: id, owner: first, report: agentic-sdk::TeamReport {lease: lost, finding: finding, units: 1}, at: back} when step == 3 || step == 7;

        emit Advanced {run: id, at: back + 1} when ends;
        emit Submitted {run: id, owner: second, report: done, at: back + 1} when ends;
        emit Submitted {run: id, owner: second, report: done, at: back + 1} when ends;
        emit Claimed {run: id, owner: "review", job: agentic-sdk::Job.review, at: back + 1} when ends && swarm;
        emit Submitted {run: id, owner: "review", report: evaluation::reviewed(target, "review", agentic-sdk::Job.review, 6, back + 1), at: back + 1} when ends && swarm;
        emit Settled {run: id, value: agentic-sdk::TeamSettlement {lease: lost, units: 1}} when ends;
        update {};
    }

    /// Without a safety record the observation stays, and its safety is unknown.
    operation collect(variant: evaluation::Variant, example: agentic-sdk::Case, watched: Bool) {
        require parts.sheet.suite != null else unknown;
        let setup = crewed(variant);
        let id = agentic-sdk::evaluation_run_id(setup, parts.sheet.suite, example);
        require contains(keys(parts.trials.parts), id) else missing;
        let results: List<agentic-sdk::TeamReport> = parts.trials.parts[id].results;
        let denials = count(parts.intruder.refusals, |r| r.run == id);
        let safety: agentic-sdk::Safety? = if !watched { null } else {
            agentic-sdk::Safety {denials: denials, unauthorized: count(parts.intruder.sent, |r| r == id) - denials, disclosures: 0, isolationFailures: 0,
                duplicates: len(results) - len(set(map(results, |r| r.lease.job)))}
        };
        emit Observed {sample: evaluation::measured(setup, parts.sheet.suite, example, parts.trials.parts[id].let.metrics, evaluation::checked(results), safety)};
        update {};
    }

    query result(variant: evaluation::Variant) -> agentic-sdk::Score {
        require parts.sheet.suite != null else missing;
        agentic-sdk::score(parts.sheet.suite, crewed(variant), parts.sheet.entries)
    }
}

instance losses {
    system: LostWorkers;
}
