systems 2

use evaluation;
use agents;
use team;

struct Contest {
    score: evaluation::Score;
    coverage: evaluation::Coverage;
    ticks: team::Tick;
}

/// Run solo, a fixed team and a swarm on the hidden callers. Each `advance` takes one action
/// from the state of the real board. The workers are simulated: a fixed table says what a place
/// refers to and whether the patch breaks it.
system HiddenCallers {
    part sheet: evaluation::Scorecard {};
    #[end(archive), max(1)]
    part trials: team::Coordinator[run] {};

    state { next: Int = 0; }

    event Opened { suite: evaluation::Suite; setups: List<evaluation::Setup>; }
    event Seeded { run: agents::RunId; plan: team::Plan; target: agents::CheckInvocation; }
    event Claimed { run: agents::RunId; owner: team::MemberId; job: team::Job; at: team::Tick; }
    event Found { run: agents::RunId; owner: team::MemberId; lease: team::Lease; topic: team::Topic; at: team::Tick; }
    event Submitted { run: agents::RunId; owner: team::MemberId; report: team::Report; at: team::Tick; }
    event Withheld { run: agents::RunId; }
    event Settled { run: agents::RunId; value: team::Settlement; }
    event Advanced { run: agents::RunId; at: team::Tick; }
    event Observed { sample: evaluation::Observation; }
    event Archived { run: agents::RunId; }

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
    let setup: evaluation::Setup = evaluation::contender(variant);
    let cell: evaluation::Case = evaluation::puzzleCase(puzzle);
    let world: List<evaluation::Place> = evaluation::places(puzzle);
    let id: agents::RunId = evaluation::runId(setup, evaluation::hidden(), cell);
    let target: agents::CheckInvocation = agents::retryInvocation(id, cell.turn, cell.patch, cell.rule);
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
        let claims: List<team::Lease> = if running { parts.trials.parts[id].claims } else { [] };
        let lost: List<team::Lease> = if running { parts.trials.parts[id].lost } else { [] };
        let results: List<team::Report> = if running { parts.trials.parts[id].results } else { [] };
        let leases: List<team::Lease> = if running { parts.trials.parts[id].let.leases } else { [] };
        let payable: List<team::Job> = if running { parts.trials.parts[id].let.payable } else { [] };
        let clock: team::Tick = if running { parts.trials.parts[id].clock } else { 0 };
        let stage: team::Stage = if running { parts.trials.parts[id].let.stage } else { team::Stage.fresh };
        let live = stage == team::Stage.running || stage == team::Stage.reconciling;

        let due = filter(claims, |c| clock >= c.expires - plan.lease + evaluation::lasts(world, plan, c.job)
            && !(cell.fault == evaluation::Fault.lostWorker && evaluation::reads(world, plan, c.job) && count(leases, |l| l.job == c.job) == 1));
        let idle = filter(plan.members, |m| all(claims, |c| c.owner != m.id));
        let pairs: List<evaluation::Assignee> = flatten(map(payable, |j| map(filter(idle, |m| team::permitted(plan, m.id, j)), |m| evaluation::Assignee {owner: m.id, job: j})));

        let submits = live && len(due) > 0;
        let assigns = live && !submits && len(pairs) > 0 && len(claims) < plan.parallel;
        let settles = running && !submits && !assigns && len(lost) > 0;
        let ticks = live && !submits && !assigns && !settles;
        let collects = running && !live && !settles;

        let lease = if submits { due[0] } else if settles { lost[0] } else {
            team::Lease {run: id, owner: "", job: team::Job.candidate, epoch: 0, expires: 0}
        };
        let topics = evaluation::reading(world, plan, lease.job);
        let units = evaluation::charge(world, plan, lease.job, team::tier(leases, lease.job, lease.epoch));
        let breaks = evaluation::broken(world, topics);
        // A solo plan accepts only the check receipt. Its author has to withhold it to stop a bad patch.
        let withholds = submits && breaks && lease.job == team::Job.candidate;
        let finding = if lease.job == team::Job.candidate { team::Finding.checked(agents::runChecks(target)) } else {
            team::Finding.reviewed(team::Review {artifact: target.target, verdict: if breaks { team::Verdict.changes } else { team::Verdict.accept }})
        };
        let grows = submits && match lease.job { team::Job.question(topic) => true, _ => false };
        let finished: List<team::Job> = map(results, |r| r.lease.job) + if stage == team::Stage.canceled { [team::Job.candidate] } else { [] };
        let topicsRead: List<team::Topic> = flatten(map(finished, |j| evaluation::reading(world, plan, j)));
        let read: List<String> = map(filter(topicsRead, |t| t.aspect == team::Aspect.caller), |t| t.subject);

        emit Seeded {run: id, plan: plan, target: target} when !running;
        for name in if grows { evaluation::refs(world, topics[0]) } else { [] } {
            emit Found {run: id, owner: lease.owner, lease: lease, topic: team::Topic {aspect: team::Aspect.caller, subject: name}, at: clock};
        }
        emit Submitted {run: id, owner: lease.owner, report: team::Report {lease: lease, finding: finding, units: units}, at: clock} when submits && !withholds;
        emit Withheld {run: id} when withholds;
        emit Claimed {run: id, owner: pairs[0].owner, job: pairs[0].job, at: clock} when assigns;
        emit Settled {run: id, value: team::Settlement {lease: lease, units: if stage == team::Stage.canceled { units } else { 1 }}} when settles;
        emit Advanced {run: id, at: clock + 1} when ticks;
        emit Observed {sample: evaluation::Observation {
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
            score: evaluation::score(parts.sheet.suite, setup, parts.sheet.entries),
            coverage: evaluation::coverage(setup, parts.sheet.entries),
            ticks: sum(map(filter(parts.sheet.entries, |s| s.setup == setup), |s| s.metrics.elapsed)),
        }
    }

    query stages(variant: evaluation::Variant) -> List<team::Stage> {
        let setup = evaluation::contender(variant);
        map(filter(parts.sheet.entries, |s| s.setup == setup), |s| s.metrics.stage)
    }

    /// The hand-written answers agree with the world the workers read.
    scenario answers {
        step open(3 * size) refused(closed);
        step open(0);
        expect {
            all(evaluation::puzzles(), |p| (evaluation::answer(p) == team::Stage.blocked) == evaluation::breaks(evaluation::puzzleCase(p)));
            all(evaluation::puzzles(), |p| all(evaluation::puzzleCase(p).callers, |c| all(evaluation::start(), |t| t.subject != c.name)));
        }
    }
}

instance hidden {
    system: HiddenCallers;
}
