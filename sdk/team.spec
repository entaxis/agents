systems 2

package team;

use agents;

type MemberId = String;
type Tick = Int;
type Units = Int;

enum Strategy { solo, reviewed, swarm }
enum Duty { author, reviewer, investigator }
enum Job { candidate, review, policy, regression, callers }
enum Verdict { accept, changes }
enum Stage { fresh, running, reconciling, ready, blocked, exhausted, canceled, timedOut }

struct Member {
    id: MemberId;
    duty: Duty;
}

struct Plan {
    revision: Int;
    strategy: Strategy;
    members: List<Member>;
    parallel: Int;
    attempts: Int;
    duration: Tick;
    lease: Tick;
    budget: Units;
    reserve: Units;
}

struct Lease {
    run: agents::RunId;
    owner: MemberId;
    job: Job;
    epoch: Int;
    expires: Tick;
}

struct Assignment {
    lease: Lease;
    artifact: agents::CheckTarget;
    invocation: agents::CheckInvocation?;
}

struct Review {
    artifact: agents::CheckTarget;
    verdict: Verdict;
}

enum Finding { checked(agents::CheckReceipt), reviewed(Review) }

struct Report {
    lease: Lease;
    finding: Finding;
    units: Units;
}

struct Settlement {
    lease: Lease;
    units: Units;
}

struct Metrics {
    strategy: Strategy;
    stage: Stage;
    attempts: Int;
    expired: Int;
    active: Int;
    unresolved: Int;
    completed: Int;
    total: Int;
    spent: Units;
    held: Units;
    elapsed: Tick;
}

/// Admit only terminal measurements a coordinator with this plan could produce.
/// Every settled attempt is either a finished job or a released reservation.
fn finalMetrics(plan: Plan, metrics: Metrics) -> Bool {
    let m = metrics;
    let interrupted = m.attempts - m.completed;
    let canceled = m.stage == Stage.canceled;
    let complete = m.completed == m.total;
    let settled = m.unresolved == 0;
    let timedOut = m.elapsed >= plan.duration;
    let exhausted = m.attempts == plan.attempts || m.spent + plan.reserve > plan.budget;
    let terminal = match m.stage {
        Stage.ready => complete && settled,
        Stage.blocked => complete && settled,
        Stage.timedOut => timedOut,
        Stage.canceled => true,
        Stage.exhausted => !complete && settled && exhausted,
        _ => false,
    };
    terminal && (m.stage == Stage.timedOut) == timedOut
        && m.strategy == plan.strategy && m.total == len(jobs(plan.strategy))
        && m.active == 0 && m.completed >= 0 && m.completed <= m.total
        && m.attempts >= m.completed && m.attempts <= plan.attempts
        && m.unresolved >= 0 && m.unresolved <= interrupted
        && m.expired >= 0 && m.expired <= interrupted
        && (m.expired == interrupted || canceled && interrupted - m.expired <= plan.parallel)
        && m.elapsed >= 0 && (m.expired == 0 || timedOut || m.elapsed >= plan.lease)
        && m.held == m.unresolved * plan.reserve
        && m.spent >= 0 && m.spent <= (m.attempts - m.unresolved) * plan.reserve
        && m.spent + m.held <= plan.budget
}

fn memberName(name: MemberId) -> Bool {
    matches_regex(name, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

fn admitted(plan: Plan) -> Bool {
    let ids = map(plan.members, |m| m.id);
    let authors = filter(plan.members, |m| m.duty == Duty.author);
    let reviewers = filter(plan.members, |m| m.duty == Duty.reviewer);
    let workers = filter(plan.members, |m| m.duty == Duty.investigator);
    plan.revision > 0 && len(ids) == len(set(ids)) && all(ids, |id| memberName(id))
        && len(authors) == 1 && (plan.strategy == Strategy.solo || len(reviewers) >= 1)
        && (plan.strategy != Strategy.swarm || len(workers) >= 1)
        && plan.parallel > 0 && plan.parallel <= len(ids) && plan.attempts > 0
        && plan.lease > 0 && plan.duration > 0 && plan.reserve > 0 && plan.budget >= plan.reserve
}

fn jobs(strategy: Strategy) -> List<Job> {
    match strategy {
        Strategy.solo => [Job.candidate],
        Strategy.reviewed => [Job.candidate, Job.review],
        Strategy.swarm => [Job.candidate, Job.policy, Job.regression, Job.callers, Job.review],
    }
}

fn authorized(plan: Plan, owner: MemberId, job: Job) -> Bool {
    let duty = match job { Job.candidate => Duty.author, Job.review => Duty.reviewer, _ => Duty.investigator };
    contains(plan.members, Member {id: owner, duty: duty}) && contains(jobs(plan.strategy), job)
}

fn dependencies(plan: Plan, job: Job) -> List<Job> {
    if job == Job.candidate { [] } else {
        if job == Job.review && plan.strategy == Strategy.swarm {
            [Job.candidate, Job.policy, Job.regression, Job.callers]
        } else { [Job.candidate] }
    }
}

fn matching(finding: Finding, job: Job, target: agents::CheckInvocation) -> Bool {
    match finding {
        Finding.checked(receipt) => job == Job.candidate && receipt.invocation == target && agents::validReceipt(receipt),
        Finding.reviewed(review) => job != Job.candidate && review.artifact == target.target,
    }
}

fn accepted(finding: Finding) -> Bool {
    match finding {
        Finding.checked(receipt) => agents::validReceipt(receipt) && agents::grade(receipt.results) == agents::CheckResult.pass,
        Finding.reviewed(review) => review.verdict == Verdict.accept,
    }
}

fn status(plan: Plan, clock: Tick, stopped: Bool, active: Int, lost: Int, results: List<Report>, attempts: Int, spent: Units) -> Stage {
    let complete = len(results) == len(jobs(plan.strategy));
    if stopped { Stage.canceled }
    else if clock >= plan.duration { Stage.timedOut }
    else if complete && lost == 0 { if all(results, |r| accepted(r.finding)) { Stage.ready } else { Stage.blocked } }
    else if active == 0 && lost > 0 { Stage.reconciling }
    else if active == 0 && (attempts == plan.attempts || spent + plan.reserve > plan.budget) { Stage.exhausted }
    else { Stage.running }
}

#[operations([claim, submit, work])]
#[signatures({
    claim: {input: {run: agents::RunId, owner: MemberId, job: Job, at: Tick}, refuses: [closed, stale, denied, unavailable, busy, exhausted]},
    submit: {input: {run: agents::RunId, owner: MemberId, report: Report, at: Tick}, refuses: [denied, closed, conflict, stale, mismatch, over-budget]},
    work: {kind: query, input: {run: agents::RunId, owner: MemberId, at: Tick}, returns: Assignment, refuses: [denied, closed, stale, unavailable]},
})]
contract Assignments {
    guarantee state.attempts >= len(state.results);
    guarantee len(set(map(state.results, |r| r.lease.job))) == len(state.results);
}

/// A bounded parent. This portfolio consists only of checks and read-only review work.
/// Late writes are never delegated. A separate authority must settle an interrupted reservation.
system Coordinator {
    port assignments: offers Assignments;

    state {
        plan: Plan? = null;
        target: agents::CheckInvocation? = null;
        clock: Tick = 0;
        attempts: Int = 0;
        claims: List<Lease> = [];
        lost: List<Lease> = [];
        settled: List<Settlement> = [];
        results: List<Report> = [];
        expired: Int = 0;
        stopped: Bool = false;
    }

    let plan: Plan? = state.plan;
    let target: agents::CheckInvocation? = state.target;
    let finished: List<Job> = map(state.results, |r| r.lease.job);
    let active: List<Job> = map(state.claims, |c| c.job);
    let epochs: List<Int> = map(state.claims, |c| c.epoch) + map(state.lost, |c| c.epoch)
        + map(state.results, |r| r.lease.epoch) + map(state.settled, |v| v.lease.epoch);
    let spent: Units = sum(map(state.results, |r| r.units)) + sum(map(state.settled, |v| v.units));
    let held: Units = if plan == null { 0 } else { (len(active) + len(state.lost)) * plan.reserve };
    let stage: Stage = if plan == null { Stage.fresh } else {
        status(plan, state.clock, state.stopped, len(active), len(state.lost), state.results, state.attempts, spent)
    };
    let metrics: Metrics? = if plan == null { null } else {
        Metrics {strategy: plan.strategy, stage: stage, attempts: state.attempts, expired: state.expired,
            active: len(active), unresolved: len(state.lost), completed: len(finished), total: len(jobs(plan.strategy)),
            spent: spent, held: held, elapsed: state.clock}
    };

    invariant (plan == null) == (target == null);
    invariant plan == null || admitted(plan) && state.attempts <= plan.attempts && len(active) <= plan.parallel;
    invariant len(epochs) == state.attempts && len(set(epochs)) == state.attempts;
    invariant len(set(active)) == len(active) && len(set(map(state.claims, |c| c.owner))) == len(active);
    invariant all(state.claims, |c| !contains(finished, c.job) && c.expires > state.clock && c.run == target.run);
    invariant all(state.results, |r| authorized(plan, r.lease.owner, r.lease.job) && matching(r.finding, r.lease.job, target));
    invariant spent >= 0 && held >= 0 && (plan == null || spent + held <= plan.budget);
    invariant stage != Stage.ready || len(state.lost) == 0 && len(active) == 0 && all(state.results, |r| accepted(r.finding));
    invariant !state.stopped || len(active) == 0;
    invariant plan == null || stage == Stage.running || stage == Stage.reconciling || finalMetrics(plan, metrics);

    operation open(run: agents::RunId, plan: Plan, target: agents::CheckInvocation) {
        require state.plan == null else closed;
        require admitted(plan) else invalid-plan;
        require target.run == run && memberName(target.run) && target.turn > 0 && memberName(target.target.patch.id)
            && target == agents::retryInvocation(target.run, target.turn, target.target.patch, target.target.rule) else invalid-target;
        update { plan: plan, target: target };
    }

    /// Time advances explicitly. Expiry releases concurrency but retains the full cost hold.
    operation tick(run: agents::RunId, at: Tick) {
        require target != null && target.run == run else denied;
        require plan != null && !state.stopped && (stage == Stage.running || stage == Stage.reconciling) else closed;
        require at > state.clock else stale;
        let expired = filter(state.claims, |c| c.expires <= at);
        update {
            clock: at, claims: filter(state.claims, |c| c.expires > at),
            lost: state.lost + expired, expired: state.expired + len(expired),
        };
    }

    operation claim(run: agents::RunId, owner: MemberId, job: Job, at: Tick) {
        require target != null && target.run == run else denied;
        require plan != null && !state.stopped && state.clock < plan.duration else closed;
        require at == state.clock else stale;
        require authorized(plan, owner, job) else denied;
        require !contains(finished, job) && !contains(active, job) && all(dependencies(plan, job), |j| contains(finished, j)) else unavailable;
        require len(active) < plan.parallel && all(state.claims, |c| c.owner != owner) else busy;
        require state.attempts < plan.attempts && spent + held + plan.reserve <= plan.budget else exhausted;
        let end = if at + plan.lease < plan.duration { at + plan.lease } else { plan.duration };
        let claim = Lease {run: target.run, owner: owner, job: job, epoch: state.attempts + 1, expires: end};
        update { claims: append(state.claims, claim), attempts: state.attempts + 1 };
    }

    query work(run: agents::RunId, owner: MemberId, at: Tick) -> Assignment {
        require target != null && target.run == run else denied;
        require plan != null && !state.stopped && state.clock < plan.duration else closed;
        require at == state.clock else stale;
        let selected = filter(state.claims, |c| c.owner == owner);
        require len(selected) == 1 else unavailable;
        Assignment {
            lease: selected[0], artifact: target.target,
            invocation: if selected[0].job == Job.candidate { target } else { null },
        }
    }

    operation submit(run: agents::RunId, owner: MemberId, report: Report, at: Tick) {
        require target != null && target.run == run else denied;
        let claim = report.lease;
        require plan != null && owner == claim.owner && claim.run == target.run else denied;
        let repeat = contains(state.results, report);
        require repeat || !state.stopped && state.clock < plan.duration else closed;
        require repeat || all(state.results, |r| r.lease.epoch != claim.epoch) else conflict;
        require repeat || at == state.clock && contains(state.claims, claim) && claim.expires > at else stale;
        require matching(report.finding, claim.job, target) else mismatch;
        require report.units >= 0 && report.units <= plan.reserve else over-budget;
        update {
            claims: filter(state.claims, |c| c.epoch != claim.epoch),
            results: if repeat { state.results } else { append(state.results, report) },
        };
    }

    operation reconcile(run: agents::RunId, value: Settlement) {
        require target != null && target.run == run else denied;
        require plan != null && (contains(state.lost, value.lease) || contains(state.settled, value)) else stale;
        require value.units >= 0 && value.units <= plan.reserve else over-budget;
        update {
            lost: filter(state.lost, |c| c.epoch != value.lease.epoch),
            settled: if contains(state.settled, value) { state.settled } else { append(state.settled, value) },
        };
    }

    operation cancel(run: agents::RunId) {
        require target != null && target.run == run else denied;
        require stage == Stage.running || stage == Stage.reconciling else closed;
        update { stopped: true, claims: [], lost: state.lost + state.claims };
    }

    query measurements(run: agents::RunId) -> Metrics {
        require target != null && target.run == run else denied;
        require metrics != null else closed;
        metrics
    }
}
