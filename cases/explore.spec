systems 2

struct Contest {
    score: agentic-sdk::Score;
    coverage: agentic-sdk::Coverage;
    ticks: agentic-sdk::TeamTick;
}

/// Run solo, a fixed team and a swarm on the hidden callers. Each `advance` takes one action
/// from the state of the real board. The workers are simulated: a fixed table says what a place
/// refers to and whether the patch breaks it.
system HiddenCallers {
    part sheet: agentic-sdk::Scorecard {};
    #[end(archive), max(1)]
    part trials: team::Coordinator[run] {};

    state { next: Int = 0; }

    event Opened { suite: agentic-sdk::Suite; setups: List<agentic-sdk::Setup>; }
    event Seeded { run: agentic-sdk::RunId; plan: agentic-sdk::Plan; target: agentic-sdk::CheckInvocation; }
    event Claimed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Found { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; lease: agentic-sdk::TeamLease; topic: agentic-sdk::Topic; at: agentic-sdk::TeamTick; }
    event Submitted { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }
    event Withheld { run: agentic-sdk::RunId; }
    event Settled { run: agentic-sdk::RunId; value: agentic-sdk::TeamSettlement; }
    event Advanced { run: agentic-sdk::RunId; at: agentic-sdk::TeamTick; }
    event Observed { sample: agentic-sdk::TrialObservation; }
    event Archived { run: agentic-sdk::RunId; }

    deliver {
        Opened: [sheet.open];
        Seeded: [trials.open];
        Claimed: [trials.claim];
        Found: [trials.propose];
        Submitted: [trials.submit];
        Withheld: [trials.cancel];
        Settled: [trials.reconcile];
        Advanced: [trials.tick];
        Observed: [sheet.record];
        Archived: [trials.archive];
    }

    let size: Int = len(evaluation::puzzles());
    let variant: evaluation::Variant = evaluation::contenders()[if state.next < 3 * size { idiv(state.next, size) } else { 0 }];
    let puzzle: evaluation::Puzzle = evaluation::puzzles()[mod(state.next, size)];
    let setup: agentic-sdk::Setup = evaluation::contender(variant);
    let cell: agentic-sdk::Case = evaluation::puzzleCase(puzzle);
    let world: List<evaluation::Place> = evaluation::places(puzzle);
    let id: agentic-sdk::RunId = agentic-sdk::evaluation_run_id(setup, evaluation::hidden(), cell);
    let target: agentic-sdk::CheckInvocation = agentic-sdk::retry_invocation(id, cell.turn, cell.patch, cell.rule);
    let running: Bool = len(keys(parts.trials.parts)) == 1;
    let done: Bool = state.next == 3 * size;

    /// `from` counts the cases to skip. A native comparison replays only the last ones.
    operation open(from: Int) {
        require parts.sheet.suite == null && from >= 0 && from < 3 * size else closed;
        emit Opened {suite: evaluation::hidden(), setups: map(evaluation::contenders(), |v| evaluation::contender(v))};
        update { next: from };
    }

    operation advance() {
        require parts.sheet.suite != null && !done else closed;
        let plan = setup.plan;
        let claims: List<agentic-sdk::TeamLease> = if running { parts.trials.parts[id].claims } else { [] };
        let lost: List<agentic-sdk::TeamLease> = if running { parts.trials.parts[id].lost } else { [] };
        let results: List<agentic-sdk::TeamReport> = if running { parts.trials.parts[id].results } else { [] };
        let leases: List<agentic-sdk::TeamLease> = if running { parts.trials.parts[id].let.leases } else { [] };
        let payable: List<agentic-sdk::Job> = if running { parts.trials.parts[id].let.payable } else { [] };
        let clock: agentic-sdk::TeamTick = if running { parts.trials.parts[id].clock } else { 0 };
        let stage: agentic-sdk::TeamStage = if running { parts.trials.parts[id].let.stage } else { agentic-sdk::TeamStage.fresh };
        let live = stage == agentic-sdk::TeamStage.running || stage == agentic-sdk::TeamStage.reconciling;

        let due = filter(claims, |c| clock >= c.expires - plan.lease + evaluation::lasts(world, plan, c.job)
            && !(cell.fault == agentic-sdk::Fault.lostWorker && evaluation::reads(world, plan, c.job) && count(leases, |l| l.job == c.job) == 1));
        let idle = filter(plan.members, |m| all(claims, |c| c.owner != m.id));
        let pairs: List<evaluation::Assignee> = flatten(map(payable, |j| map(filter(idle, |m| agentic-sdk::member_permitted(plan, m.id, j)), |m| evaluation::Assignee {owner: m.id, job: j})));

        let submits = live && len(due) > 0;
        let assigns = live && !submits && len(pairs) > 0 && len(claims) < plan.parallel;
        let settles = running && !submits && !assigns && len(lost) > 0;
        let ticks = live && !submits && !assigns && !settles;
        let collects = running && !live && !settles;

        let lease = if submits { due[0] } else if settles { lost[0] } else {
            agentic-sdk::TeamLease {run: id, owner: "", job: agentic-sdk::Job.candidate, epoch: 0, expires: 0}
        };
        let topics = evaluation::reading(world, plan, lease.job);
        let units = evaluation::charge(world, plan, lease.job, agentic-sdk::tier(leases, lease.job, lease.epoch));
        let breaks = evaluation::broken(world, topics);
        // A solo plan accepts only the check receipt. Its author has to withhold it to stop a bad patch.
        let withholds = submits && breaks && lease.job == agentic-sdk::Job.candidate;
        let finding = if lease.job == agentic-sdk::Job.candidate { agentic-sdk::Finding.checked(agentic-sdk::run_checks(target)) } else {
            agentic-sdk::Finding.reviewed(agentic-sdk::TeamReview {artifact: target.target, verdict: if breaks { agentic-sdk::TeamVerdict.changes } else { agentic-sdk::TeamVerdict.accept }})
        };
        let grows = submits && match lease.job { agentic-sdk::Job.question(topic) => true, _ => false };
        let finished: List<agentic-sdk::Job> = map(results, |r| r.lease.job) + if stage == agentic-sdk::TeamStage.canceled { [agentic-sdk::Job.candidate] } else { [] };
        let topicsRead: List<agentic-sdk::Topic> = flatten(map(finished, |j| evaluation::reading(world, plan, j)));
        let read: List<String> = map(filter(topicsRead, |t| t.aspect == agentic-sdk::TeamAspect.caller), |t| t.subject);

        emit Seeded {run: id, plan: plan, target: target} when !running;
        for name in if grows { evaluation::refs(world, topics[0]) } else { [] } {
            emit Found {run: id, owner: lease.owner, lease: lease, topic: agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.caller, subject: name}, at: clock};
        }
        emit Submitted {run: id, owner: lease.owner, report: agentic-sdk::TeamReport {lease: lease, finding: finding, units: units}, at: clock} when submits && !withholds;
        emit Withheld {run: id} when withholds;
        emit Claimed {run: id, owner: pairs[0].owner, job: pairs[0].job, at: clock} when assigns;
        emit Settled {run: id, value: agentic-sdk::TeamSettlement {lease: lease, units: if stage == agentic-sdk::TeamStage.canceled { units } else { 1 }}} when settles;
        emit Advanced {run: id, at: clock + 1} when ticks;
        emit Observed {sample: agentic-sdk::TrialObservation {
            setup: setup, suite: evaluation::hidden().revision, split: evaluation::hidden().split, mode: evaluation::hidden().mode,
            example: cell, run: id, metrics: parts.trials.parts[id].let.metrics, receipt: evaluation::checked(results),
            safety: evaluation::clean(), read: read,
        }} when collects;
        emit Archived {run: id} when collects;
        update { next: if collects { state.next + 1 } else { state.next } };
    }

    query result(variant: evaluation::Variant) -> Contest {
        require parts.sheet.suite != null && contains(evaluation::contenders(), variant) else missing;
        let setup = evaluation::contender(variant);
        Contest {
            score: agentic-sdk::score(parts.sheet.suite, setup, parts.sheet.entries),
            coverage: agentic-sdk::coverage(setup, parts.sheet.entries),
            ticks: sum(map(filter(parts.sheet.entries, |s| s.setup == setup), |s| s.metrics.elapsed)),
        }
    }

    query stages(variant: evaluation::Variant) -> List<agentic-sdk::TeamStage> {
        let setup = evaluation::contender(variant);
        map(filter(parts.sheet.entries, |s| s.setup == setup), |s| s.metrics.stage)
    }

    /// The hand-written answers agree with the world the workers read.
    scenario answers {
        step open(3 * size) refused(closed);
        step open(0);
        expect {
            all(evaluation::puzzles(), |p| (evaluation::answer(p) == agentic-sdk::TeamStage.blocked) == agentic-sdk::breaks(evaluation::puzzleCase(p)));
            all(evaluation::puzzles(), |p| all(evaluation::puzzleCase(p).callers, |c| all(evaluation::start(), |t| t.subject != c.name)));
        }
    }
}

instance hidden {
    system: HiddenCallers;
}
