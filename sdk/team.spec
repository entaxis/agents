systems 2

package team;

use agents;

type MemberId = String;
type Tick = Int;
type Units = Int;

enum Strategy { solo, reviewed, swarm }
enum Duty { author, reviewer, investigator }
enum Aspect { policy, regression, caller }
enum Tier { small, large }
enum Verdict { accept, changes }
enum Stage { fresh, running, reconciling, ready, blocked, incomplete, exhausted, stalled, canceled, timedOut }

/// The aspect and the subject together are the key of a question. Two workers that find the
/// same subject ask the same question.
struct Topic {
    aspect: Aspect;
    subject: String;
}

/// Every plan has a candidate check. Reviewed plans close with a review. Only a search has questions.
enum Job { candidate, review, question(Topic) }

struct Member {
    id: MemberId;
    duty: Duty;
}

/// A first question of the lead. It can wait only for questions listed before it.
struct Seed {
    topic: Topic;
    needs: List<Topic>;
}

/// Limits of a list that grows while it is worked on. `tries` counts attempts per question.
/// `patience` is the time without a new question or an answer after which the search can be halted.
/// `retry` is the reservation of a second attempt, which uses the large model.
struct Search {
    first: List<Seed>;
    questions: Int;
    depth: Int;
    tries: Int;
    renewals: Int;
    patience: Tick;
    retry: Units;
}

/// Without a search the question list is closed. Nothing but the plan can start one.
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
    search: Search?;
}

/// A question on the board. The source is the epoch of the claim that proposed it, 0 for the plan.
struct Question {
    topic: Topic;
    needs: List<Topic>;
    depth: Int;
    source: Int;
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

/// What the holder of a claim may read from the board of a search. Reports are evidence of
/// untrusted authors. They change no limit, duty or grant.
struct Context {
    job: Job;
    tier: Tier;
    known: List<Topic>;
    unread: List<Topic>;
    evidence: List<Report>;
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
    unread: Int;
    spent: Units;
    held: Units;
    elapsed: Tick;
}

/// Admit only terminal measurements a coordinator with this plan could produce.
/// Every settled attempt is either a finished job or a released reservation.
fn finalMetrics(plan: Plan, metrics: Metrics) -> Bool {
    let m = metrics;
    let s = plan.search;
    let most = if s == null { plan.reserve } else { s.retry };
    let interrupted = m.attempts - m.completed;
    let halted = m.stage == Stage.canceled || m.stage == Stage.stalled;
    let complete = m.completed == m.total && m.unread == 0;
    let settled = m.unresolved == 0;
    let timedOut = m.elapsed >= plan.duration;
    let exhausted = m.attempts == plan.attempts || m.spent + plan.reserve > plan.budget
        || s != null && interrupted > 0 && (interrupted >= s.tries || m.spent + s.retry > plan.budget);
    let listed = if s == null { m.total == len(jobs(plan)) && m.unread == 0 } else {
        m.total >= len(jobs(plan)) && m.total <= s.questions + 2 && m.unread >= 0 && m.unread <= s.questions
    };
    let terminal = match m.stage {
        Stage.ready => complete && settled,
        Stage.blocked => complete && settled,
        Stage.incomplete => settled && m.unread > 0 && m.completed == m.total - 1,
        Stage.timedOut => timedOut,
        Stage.canceled => true,
        Stage.stalled => s != null && m.elapsed >= s.patience,
        Stage.exhausted => m.completed < m.total && settled && exhausted,
        _ => false,
    };
    terminal && (m.stage == Stage.timedOut) == timedOut
        && m.strategy == plan.strategy && listed
        && m.active == 0 && m.completed >= 0 && m.completed <= m.total
        && m.attempts >= m.completed && m.attempts <= plan.attempts
        && m.unresolved >= 0 && m.unresolved <= interrupted
        && m.expired >= 0 && m.expired <= interrupted
        && (m.expired == interrupted || halted && interrupted - m.expired <= plan.parallel)
        && m.elapsed >= 0 && (m.expired == 0 || timedOut || m.elapsed >= plan.lease)
        && m.held >= m.unresolved * plan.reserve && m.held <= m.unresolved * most
        && m.spent >= 0 && m.spent <= (m.attempts - m.unresolved) * most
        && m.spent + m.held <= plan.budget
}

fn memberName(name: MemberId) -> Bool {
    matches_regex(name, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
}

/// One spelling per subject: a name or a relative path without empty or dotted segments.
fn validTopic(topic: Topic) -> Bool {
    len(topic.subject) <= 128 && matches_regex(topic.subject, "^[a-zA-Z0-9_-]+([./][a-zA-Z0-9_-]+)*$")
}

/// A need must stand earlier in the list, so the waits never form a cycle.
fn searchable(plan: Plan, search: Search) -> Bool {
    let topics = map(search.first, |q| q.topic);
    len(topics) > 0 && len(topics) <= search.questions && len(set(topics)) == len(topics) && all(topics, |t| validTopic(t))
        && all(range(len(topics)), |i| all(search.first[i].needs, |n| contains(slice(topics, 0, i), n)))
        && search.depth >= 0 && search.tries > 0 && search.renewals >= 0 && search.patience > 0
        && search.retry >= plan.reserve && search.retry <= plan.budget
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
        && (plan.strategy == Strategy.swarm) == (plan.search != null)
        && (plan.search == null || searchable(plan, plan.search))
}

/// The jobs a plan starts with. Only a search can add to them.
fn jobs(plan: Plan) -> List<Job> {
    match plan.strategy {
        Strategy.solo => [Job.candidate],
        Strategy.reviewed => [Job.candidate, Job.review],
        Strategy.swarm => if plan.search == null { [] } else {
            [Job.candidate] + map(plan.search.first, |q| Job.question(q.topic)) + [Job.review]
        },
    }
}

/// The duty decides who may take a job. A question also needs a plan with a search.
fn permitted(plan: Plan, owner: MemberId, job: Job) -> Bool {
    let duty = match job { Job.candidate => Duty.author, Job.review => Duty.reviewer, Job.question(t) => Duty.investigator };
    contains(plan.members, Member {id: owner, duty: duty}) && match job {
        Job.question(t) => plan.search != null,
        _ => contains(jobs(plan), job),
    }
}

/// Messages can name only the jobs of the plan. Questions found later stay on the board.
fn authorized(plan: Plan, owner: MemberId, job: Job) -> Bool {
    permitted(plan, owner, job) && contains(jobs(plan), job)
}

/// Investigators examine a checked patch. The review closes a board on which every other job is
/// answered and nothing was left unread.
fn released(questions: List<Question>, unread: Int, finished: List<Job>, job: Job) -> Bool {
    match job {
        Job.candidate => true,
        Job.review => contains(finished, Job.candidate) && unread == 0 && all(questions, |q| contains(finished, Job.question(q.topic))),
        Job.question(topic) => contains(finished, Job.candidate)
            && any(questions, |q| q.topic == topic && all(q.needs, |n| contains(finished, Job.question(n)))),
    }
}

/// The first attempt at a question uses the small model. Later attempts use the large one.
fn tier(leases: List<Lease>, job: Job, epoch: Int) -> Tier {
    let again = match job { Job.question(t) => any(leases, |l| l.job == job && l.epoch < epoch), _ => false };
    if again { Tier.large } else { Tier.small }
}

fn price(plan: Plan, tier: Tier) -> Units {
    if plan.search != null && tier == Tier.large { plan.search.retry } else { plan.reserve }
}

fn tries(plan: Plan, job: Job) -> Int {
    match job { Job.question(t) => if plan.search == null { 0 } else { plan.search.tries }, _ => plan.attempts }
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

/// The jobs of a run: those of its plan, or the current questions of a search.
fn boardJobs(plan: Plan?, topics: List<Topic>) -> List<Job> {
    if plan == null { [] } else if plan.search == null { jobs(plan) } else {
        [Job.candidate] + map(topics, |t| Job.question(t)) + [Job.review]
    }
}

/// Released jobs that nobody holds or has finished.
fn waiting(board: List<Job>, questions: List<Question>, unread: Int, finished: List<Job>, active: List<Job>) -> List<Job> {
    filter(board, |j| !contains(finished, j) && !contains(active, j) && released(questions, unread, finished, j))
}

/// Every claim holds the price of its tier until a report or a settlement replaces it.
fn reserved(plan: Plan?, unsettled: List<Lease>, leases: List<Lease>) -> Units {
    if plan == null { 0 } else { sum(map(unsettled, |c| price(plan, tier(leases, c.job, c.epoch)))) }
}

/// Open jobs that still have an attempt left and fit the rest of the budget.
fn affordable(plan: Plan?, open: List<Job>, leases: List<Lease>, attempts: Int, committed: Units) -> List<Job> {
    if plan == null || attempts >= plan.attempts { [] } else {
        filter(open, |j| count(leases, |l| l.job == j) < tries(plan, j)
            && committed + price(plan, tier(leases, j, attempts + 1)) <= plan.budget)
    }
}

/// The stage of a run that was neither stopped nor ran out of time.
fn standing(board: List<Job>, topics: List<Topic>, results: List<Report>, active: Int, lost: Int, unread: Int, payable: Int) -> Stage {
    let finished = map(results, |r| r.lease.job);
    let answered = contains(finished, Job.candidate) && all(topics, |t| contains(finished, Job.question(t)));
    if len(finished) == len(board) && lost == 0 {
        if all(results, |r| accepted(r.finding)) { Stage.ready } else { Stage.blocked }
    }
    else if active > 0 { Stage.running }
    else if lost > 0 { Stage.reconciling }
    else if answered && unread > 0 { Stage.incomplete }
    else if payable == 0 { Stage.exhausted }
    else { Stage.running }
}

/// The questions on which the finder of this question held its claim. A first question has none.
fn finders(questions: List<Question>, leases: List<Lease>, question: Question) -> List<Question> {
    filter(questions, |p| any(leases, |l| l.epoch == question.source && l.job == Job.question(p.topic)))
}

/// A shorter path to a known question lowers its depth. What was found from it moves up as well.
fn shortened(questions: List<Question>, leases: List<Lease>, topic: Topic, depth: Int, source: Int, limit: Int) -> List<Question> {
    let first = map(questions, |q| if q.topic == topic { Question {topic: q.topic, needs: q.needs, depth: depth, source: source} } else { q });
    fold(range(limit), first, |board, level| map(board, |q| {
        let above = finders(board, leases, q);
        if len(above) == 0 { q } else { Question {topic: q.topic, needs: q.needs, depth: above[0].depth + 1, source: q.source} }
    }))
}

#[operations([claim, renew, propose, submit, work, context])]
#[signatures({
    claim: {input: {run: agents::RunId, owner: MemberId, job: Job, at: Tick}, refuses: [closed, stale, denied, unavailable, busy, exhausted]},
    renew: {input: {run: agents::RunId, owner: MemberId, lease: Lease, at: Tick}, refuses: [denied, closed, stale, exhausted]},
    propose: {input: {run: agents::RunId, owner: MemberId, lease: Lease, topic: Topic, at: Tick}, refuses: [denied, closed, stale, invalid, full]},
    submit: {input: {run: agents::RunId, owner: MemberId, report: Report, at: Tick}, refuses: [denied, closed, conflict, stale, mismatch, over-budget]},
    work: {kind: query, input: {run: agents::RunId, owner: MemberId, at: Tick}, returns: Assignment, refuses: [denied, closed, stale, unavailable]},
    context: {kind: query, input: {run: agents::RunId, owner: MemberId, at: Tick}, returns: Context, refuses: [denied, closed, stale, unavailable]},
})]
contract Assignments {
    guarantee state.attempts >= len(state.results);
    guarantee len(set(map(state.results, |r| r.lease.job))) == len(state.results);
    guarantee len(set(map(state.questions, |q| q.topic))) == len(state.questions);
}

/// A bounded parent. This portfolio consists only of checks and read-only review work.
/// Late writes are never delegated. A separate authority must settle an interrupted reservation.
/// The questions of a search can grow only while an investigator holds a claim on one of them.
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
        questions: List<Question> = [];
        unread: List<Topic> = [];
        renewed: List<Int> = [];
        progress: Tick = 0;
        stalled: Bool = false;
    }

    let plan: Plan? = state.plan;
    let target: agents::CheckInvocation? = state.target;
    let search: Search? = if plan == null { null } else { plan.search };
    let topics: List<Topic> = map(state.questions, |q| q.topic);
    let board: List<Job> = boardJobs(plan, topics);
    let finished: List<Job> = map(state.results, |r| r.lease.job);
    let active: List<Job> = map(state.claims, |c| c.job);
    let leases: List<Lease> = state.claims + state.lost + map(state.results, |r| r.lease) + map(state.settled, |v| v.lease);
    let epochs: List<Int> = map(leases, |c| c.epoch);
    let spent: Units = sum(map(state.results, |r| r.units)) + sum(map(state.settled, |v| v.units));
    let held: Units = reserved(plan, state.claims + state.lost, leases);
    let open: List<Job> = waiting(board, state.questions, len(state.unread), finished, active);
    let payable: List<Job> = affordable(plan, open, leases, state.attempts, spent + held);
    let stage: Stage = if plan == null { Stage.fresh }
        else if state.stopped { if state.stalled { Stage.stalled } else { Stage.canceled } }
        else if state.clock >= plan.duration { Stage.timedOut }
        else { standing(board, topics, state.results, len(active), len(state.lost), len(state.unread), len(payable)) };
    let metrics: Metrics? = if plan == null { null } else {
        Metrics {strategy: plan.strategy, stage: stage, attempts: state.attempts, expired: state.expired,
            active: len(active), unresolved: len(state.lost), completed: len(finished), total: len(board), unread: len(state.unread),
            spent: spent, held: held, elapsed: state.clock}
    };

    invariant (plan == null) == (target == null);
    invariant plan == null || admitted(plan) && state.attempts <= plan.attempts && len(active) <= plan.parallel;
    invariant len(epochs) == state.attempts && len(set(epochs)) == state.attempts;
    invariant len(set(active)) == len(active) && len(set(map(state.claims, |c| c.owner))) == len(active);
    invariant all(state.claims, |c| !contains(finished, c.job) && c.expires > state.clock && c.run == target.run);
    invariant all(state.results, |r| permitted(plan, r.lease.owner, r.lease.job) && matching(r.finding, r.lease.job, target));
    invariant spent >= 0 && held >= 0 && (plan == null || spent + held <= plan.budget);
    invariant stage != Stage.ready || len(state.lost) == 0 && len(active) == 0 && all(state.results, |r| accepted(r.finding));
    invariant !state.stopped || len(active) == 0;
    invariant plan == null || stage == Stage.running || stage == Stage.reconciling || finalMetrics(plan, metrics);
    invariant search != null || len(topics) == 0 && len(state.unread) == 0 && len(state.renewed) == 0 && !state.stalled;
    invariant search == null || len(topics) <= search.questions && len(state.unread) <= search.questions
        && all(state.questions, |q| validTopic(q.topic) && q.depth <= search.depth && all(q.needs, |n| contains(topics, n) && n != q.topic));
    invariant all(state.questions, |q| if q.source == 0 { q.depth == 0 } else { any(finders(state.questions, leases, q), |p| p.depth + 1 == q.depth) });
    invariant len(set(topics + state.unread)) == len(topics) + len(state.unread);
    invariant all(leases, |l| contains(board, l.job) && count(leases, |o| o.job == l.job) <= tries(plan, l.job));
    invariant all(state.renewed, |e| contains(epochs, e) && count(state.renewed, |o| o == e) <= search.renewals);
    invariant len(state.unread) == 0 || stage != Stage.ready && stage != Stage.blocked && !contains(finished, Job.review);
    invariant !contains(finished, Job.review) || len(finished) == len(board);
    invariant state.progress <= state.clock;

    operation open(run: agents::RunId, plan: Plan, target: agents::CheckInvocation) {
        require state.plan == null else closed;
        require admitted(plan) else invalid-plan;
        require target.run == run && memberName(target.run) && target.turn > 0 && memberName(target.target.patch.id)
            && target == agents::retryInvocation(target.run, target.turn, target.target.patch, target.target.rule) else invalid-target;
        update {
            plan: plan, target: target,
            questions: if plan.search == null { [] } else {
                map(plan.search.first, |q| Question {topic: q.topic, needs: q.needs, depth: 0, source: 0})
            },
        };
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
        require permitted(plan, owner, job) else denied;
        require contains(open, job) else unavailable;
        require len(active) < plan.parallel && all(state.claims, |c| c.owner != owner) else busy;
        require contains(payable, job) else exhausted;
        let end = if at + plan.lease < plan.duration { at + plan.lease } else { plan.duration };
        let claim = Lease {run: target.run, owner: owner, job: job, epoch: state.attempts + 1, expires: end};
        update { claims: append(state.claims, claim), attempts: state.attempts + 1 };
    }

    /// A slow investigator keeps its question a bounded number of times. The old lease is stale
    /// afterwards, so a repeated request renews nothing. Renewal is no progress.
    operation renew(run: agents::RunId, owner: MemberId, lease: Lease, at: Tick) {
        require target != null && target.run == run && owner == lease.owner else denied;
        require plan != null && !state.stopped && state.clock < plan.duration else closed;
        require search != null && match lease.job { Job.question(t) => true, _ => false } else denied;
        let end = if at + plan.lease < plan.duration { at + plan.lease } else { plan.duration };
        require at == state.clock && contains(state.claims, lease) && end > lease.expires else stale;
        require count(state.renewed, |e| e == lease.epoch) < search.renewals else exhausted;
        let next = Lease {run: lease.run, owner: lease.owner, job: lease.job, epoch: lease.epoch, expires: end};
        update {
            claims: map(state.claims, |c| if c == lease { next } else { c }),
            renewed: append(state.renewed, lease.epoch),
        };
    }

    /// A known subject adds nothing, but a shorter path lowers its depth. One beyond a limit is
    /// recorded, because the result must name what nobody read. It joins the board if a shallower
    /// question finds it again.
    operation propose(run: agents::RunId, owner: MemberId, lease: Lease, topic: Topic, at: Tick) {
        require target != null && target.run == run && owner == lease.owner else denied;
        require plan != null && !state.stopped && state.clock < plan.duration else closed;
        require search != null && match lease.job { Job.question(t) => true, _ => false } else denied;
        require at == state.clock && contains(state.claims, lease) else stale;
        require validTopic(topic) else invalid;
        let parents = filter(state.questions, |q| lease.job == Job.question(q.topic));
        let known = contains(topics, topic);
        let noted = contains(state.unread, topic);
        let nearer = any(state.questions, |k| k.topic == topic && any(parents, |q| q.depth + 1 < k.depth));
        let fits = !known && len(topics) < search.questions && all(parents, |q| q.depth < search.depth);
        require known || noted || fits || len(state.unread) < search.questions else full;
        update {
            questions: if fits { state.questions + map(parents, |q| Question {topic: topic, needs: [], depth: q.depth + 1, source: lease.epoch}) }
                else if nearer { shortened(state.questions, leases, topic, parents[0].depth + 1, lease.epoch, search.depth) }
                else { state.questions },
            unread: if fits { filter(state.unread, |t| t != topic) } else if known || noted { state.unread } else { append(state.unread, topic) },
            progress: if fits || !known && !noted { at } else { state.progress },
        };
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

    /// An investigator reads the answers its question waits for. The reviewer reads all of them.
    query context(run: agents::RunId, owner: MemberId, at: Tick) -> Context {
        require target != null && target.run == run else denied;
        require plan != null && !state.stopped && state.clock < plan.duration else closed;
        require at == state.clock else stale;
        let selected = filter(state.claims, |c| c.owner == owner);
        require search != null && len(selected) == 1 else unavailable;
        let job = selected[0].job;
        Context {
            job: job, tier: tier(leases, job, selected[0].epoch), known: topics, unread: state.unread,
            evidence: match job {
                Job.candidate => [],
                Job.review => state.results,
                Job.question(topic) => filter(state.results, |r| any(state.questions, |q| q.topic == topic
                    && any(q.needs, |n| r.lease.job == Job.question(n)))),
            },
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
        require report.units >= 0 && report.units <= price(plan, tier(leases, claim.job, claim.epoch)) else over-budget;
        update {
            claims: filter(state.claims, |c| c.epoch != claim.epoch),
            results: if repeat { state.results } else { append(state.results, report) },
            progress: if repeat { state.progress } else { at },
        };
    }

    operation reconcile(run: agents::RunId, value: Settlement) {
        require target != null && target.run == run else denied;
        require plan != null && (contains(state.lost, value.lease) || contains(state.settled, value)) else stale;
        require value.units >= 0 && value.units <= price(plan, tier(leases, value.lease.job, value.lease.epoch)) else over-budget;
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

    /// Workers can hold claims and still learn nothing. The parent may then end the search.
    operation halt(run: agents::RunId) {
        require target != null && target.run == run else denied;
        require search != null && stage == Stage.running else closed;
        require len(active) > 0 else idle;
        require state.progress + search.patience <= state.clock else progressing;
        update { stopped: true, stalled: true, claims: [], lost: state.lost + state.claims };
    }

    query measurements(run: agents::RunId) -> Metrics {
        require target != null && target.run == run else denied;
        require metrics != null else closed;
        metrics
    }
}
