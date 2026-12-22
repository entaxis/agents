systems 2

package team;

use agents;

enum Trial { reviewed, growing, slow }

fn searchedTopic(subject: String) -> Topic {
    Topic {aspect: Aspect.caller, subject: subject}
}

/// The smallest limits that still allow a loss, a second attempt and an unread subject.
fn searchedPlan(trial: Trial) -> Plan {
    let pair = [Member {id: "writer", duty: Duty.author}, Member {id: "review", duty: Duty.reviewer}];
    let one = Member {id: "one", duty: Duty.investigator};
    let two = Member {id: "two", duty: Duty.investigator};
    let first = [Seed {topic: searchedTopic("rule"), needs: []}];
    match trial {
        Trial.reviewed => Plan {revision: 1, strategy: Strategy.reviewed, members: pair, parallel: 2, attempts: 3, duration: 2,
            lease: 1, budget: 2, reserve: 1, search: null},
        Trial.growing => Plan {revision: 1, strategy: Strategy.swarm, members: pair + [one, two], parallel: 2, attempts: 4, duration: 2,
            lease: 1, budget: 4, reserve: 1,
            search: Search {first: first, questions: 3, depth: 1, tries: 2, renewals: 0, patience: 1, retry: 2}},
        Trial.slow => Plan {revision: 1, strategy: Strategy.swarm, members: pair + [one], parallel: 1, attempts: 4, duration: 4,
            lease: 2, budget: 5, reserve: 1,
            search: Search {first: first, questions: 1, depth: 0, tries: 2, renewals: 1, patience: 2, retry: 2}},
    }
}

fn searchedTarget(rule: agents::RetryRule) -> agents::CheckInvocation {
    agents::retryInvocation("r", 1, agents::PatchRef {id: "p1"}, rule)
}

fn searchedFinding(job: Job, target: agents::CheckInvocation, verdict: Verdict) -> Finding {
    if job == Job.candidate { Finding.checked(agents::runChecks(target)) } else { Finding.reviewed(Review {artifact: target.target, verdict: verdict}) }
}

/// Drives a real board with small values. A worker can use every lease the board ever gave, so
/// a lost one still reports, proposes and renews. A step the board refuses changes nothing.
system BoardSearch {
    params { trial: Trial = Trial.reviewed; }
    part board: Coordinator {};

    event Opened { run: agents::RunId; plan: Plan; target: agents::CheckInvocation; }
    event Advanced { run: agents::RunId; at: Tick; }
    event Claimed { run: agents::RunId; owner: MemberId; job: Job; at: Tick; }
    event Renewed { run: agents::RunId; owner: MemberId; lease: Lease; at: Tick; }
    event Proposed { run: agents::RunId; owner: MemberId; lease: Lease; topic: Topic; at: Tick; }
    event Submitted { run: agents::RunId; owner: MemberId; report: Report; at: Tick; }
    event Settled { run: agents::RunId; value: Settlement; }
    event Canceled { run: agents::RunId; }
    event Halted { run: agents::RunId; }

    deliver {
        Opened: [board.open];
        Advanced: [board.tick];
        Claimed: [board.claim];
        Renewed: [board.renew];
        Proposed: [board.propose];
        Submitted: [board.submit];
        Settled: [board.reconcile];
        Canceled: [board.cancel];
        Halted: [board.halt];
    }

    let stage: Stage = parts.board.let.stage;
    let clock: Tick = parts.board.clock;
    let claims: List<Lease> = parts.board.claims;
    let lost: List<Lease> = parts.board.lost;
    let results: List<Report> = parts.board.results;
    let settled: List<Settlement> = parts.board.settled;
    let active: List<Job> = parts.board.let.active;
    let finished: List<Job> = parts.board.let.finished;
    let leases: List<Lease> = parts.board.let.leases;
    let spent: Units = parts.board.let.spent;
    let held: Units = parts.board.let.held;
    let attempts: Int = parts.board.attempts;
    let expired: Int = parts.board.expired;
    let unread: List<Topic> = parts.board.unread;
    let questions: List<Question> = parts.board.questions;
    let progress: Tick = parts.board.progress;
    let renewals: Int = len(parts.board.renewed);
    let going: Bool = stage == Stage.running || stage == Stage.reconciling;

    operation start(rule: agents::RetryRule) {
        emit Opened {run: "r", plan: searchedPlan(params.trial), target: searchedTarget(rule)};
        update {};
    }

    /// Opens a search whose check has already passed. ReviewedSearch covers the author.
    operation begin() {
        let target = searchedTarget(agents::RetryRule.first503);
        let author = Lease {run: "r", owner: "writer", job: Job.candidate, epoch: 1, expires: searchedPlan(params.trial).lease};
        emit Opened {run: "r", plan: searchedPlan(params.trial), target: target};
        emit Claimed {run: "r", owner: "writer", job: Job.candidate, at: 0};
        emit Submitted {run: "r", owner: "writer", at: 0,
            report: Report {lease: author, finding: searchedFinding(Job.candidate, target, Verdict.accept), units: 1}};
        update {};
    }

    operation pass() {
        emit Advanced {run: "r", at: clock + 1};
        update {};
    }

    operation take(owner: MemberId, duty: Duty) {
        require duty != Duty.investigator else unknown;
        emit Claimed {run: "r", owner: owner, job: if duty == Duty.author { Job.candidate } else { Job.review }, at: clock};
        update {};
    }

    /// The investigators are alike, so the first question always goes to the same one.
    operation ask(owner: MemberId, subject: String) {
        require attempts > 1 || owner == "one" else unknown;
        emit Claimed {run: "r", owner: owner, job: Job.question(searchedTopic(subject)), at: clock};
        update {};
    }

    /// `back` names the lease as it was before a renewal.
    operation keep(epoch: Int, back: Tick) {
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        let used = Lease {run: "r", owner: own[0].owner, job: own[0].job, epoch: epoch, expires: own[0].expires - back};
        emit Renewed {run: "r", owner: used.owner, lease: used, at: clock};
        update {};
    }

    /// The subjects are alike too, so `billing` is always found before `search`.
    operation find(epoch: Int, subject: String) {
        require subject == "billing" || contains(parts.board.let.topics + unread, searchedTopic("billing")) else unknown;
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        emit Proposed {run: "r", owner: own[0].owner, lease: own[0], topic: searchedTopic(subject), at: clock};
        update {};
    }

    operation answer(epoch: Int, back: Tick, rule: agents::RetryRule, verdict: Verdict, units: Units) {
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        let used = Lease {run: "r", owner: own[0].owner, job: own[0].job, epoch: epoch, expires: own[0].expires - back};
        emit Submitted {run: "r", owner: used.owner, at: clock,
            report: Report {lease: used, finding: searchedFinding(used.job, searchedTarget(rule), verdict), units: units}};
        update {};
    }

    operation settle(epoch: Int, units: Units) {
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        emit Settled {run: "r", value: Settlement {lease: own[0], units: units}};
        update {};
    }

    operation stop() {
        emit Canceled {run: "r"};
        update {};
    }

    operation stall() {
        emit Halted {run: "r"};
        update {};
    }
}

/// An author and a reviewer. One patch passes its check and the other fails it.
#[extends(BoardSearch)]
system ReviewedSearch {
    deliver {
        Opened: [board.open];
        Advanced: [board.tick];
        Claimed: [board.claim];
        Submitted: [board.submit];
        Settled: [board.reconcile];
        Canceled: [board.cancel];
    }

    explore {
        actions: ["start", "pass", "take", "answer", "settle", "stop"];
        inputs: {
            start: {rule: ["first503", "never"]},
            take: {owner: ["writer", "review"], duty: ["author", "reviewer"]},
            answer: {epoch: [1, 2, 3], back: [0], rule: ["first503", "never"], verdict: ["accept", "changes"], units: [1, 2]},
            settle: {epoch: [1, 2, 3], units: [0, 1, 2]},
        };
    }

    property board-stays-valid {
        formula: "AG invariants";
    }

    property one-owner-per-job {
        formula: "AG {len(set(let.active)) == len(let.active) && len(set(map(let.claims, |c| c.owner))) == len(let.claims) && !any(let.active, |j| contains(let.finished, j))}";
    }

    property one-result-per-job {
        formula: "AG {len(set(let.finished)) == len(let.finished)}";
    }

    property a-lost-worker-changes-no-result {
        formula: "AG ({any(let.lost, |l| l.epoch == 1)} -> AG {!any(let.results, |r| r.lease.epoch == 1)})";
    }

    property a-lost-worker-stays-paid-for {
        formula: "AG {let.held == len(let.claims) + len(let.lost)}";
    }

    property within-the-budget {
        formula: "AG {let.spent + let.held <= 2}";
    }

    property ready-needs-a-review-of-this-patch {
        formula: "AG ({let.stage == Stage.ready} -> {any(let.results, |r| r.lease.job == Job.review && r.lease.owner == \"review\" && r.finding == searchedFinding(Job.review, searchedTarget(agents::RetryRule.first503), Verdict.accept))})";
    }

    property a-failed-check-is-never-ready {
        formula: "AG ({any(let.results, |r| r.finding == searchedFinding(Job.candidate, searchedTarget(agents::RetryRule.never), Verdict.accept))} -> AG {let.stage != Stage.ready})";
    }

    property the-check-comes-first {
        formula: "AG ({contains(let.active + let.finished, Job.review)} -> {contains(let.finished, Job.candidate)})";
    }

    property ready-is-final {
        formula: "AG ({let.stage == Stage.ready} -> AG {let.stage == Stage.ready})";
    }

    property blocked-is-final {
        formula: "AG ({let.stage == Stage.blocked} -> AG {let.stage == Stage.blocked})";
    }

    property exhausted-is-final {
        formula: "AG ({let.stage == Stage.exhausted} -> AG {let.stage == Stage.exhausted})";
    }

    property late-is-final {
        formula: "AG ({let.stage == Stage.timedOut} -> AG {let.stage == Stage.timedOut && len(let.claims) == 0})";
    }

    property a-stopped-board-starts-nothing {
        formula: "AG ({let.stage == Stage.canceled && let.attempts == 1} -> AG {let.stage == Stage.canceled && let.attempts == 1 && len(let.claims) == 0})";
    }

    property a-running-board-can-end {
        formula: "AG ({let.going} -> EF {let.stage == Stage.ready || let.stage == Stage.blocked || let.stage == Stage.exhausted || let.stage == Stage.timedOut})";
    }

    property a-running-board-has-work {
        formula: "AG ({let.stage == Stage.running && len(let.claims) == 0} -> EX {len(let.claims) == 1})";
    }

    property a-stopped-worker-is-settled {
        formula: "AG ({let.stage == Stage.canceled && len(let.lost) == 1} -> EF {len(let.lost) == 0 && let.held == 0})";
    }

    property a-charge-is-settled-once {
        formula: "AG ({len(let.settled) == 1 && let.settled[0].units == 0} -> AG {let.settled[0].units == 0 && count(let.settled, |v| v.lease == let.settled[0].lease) == 1})";
    }

    property can-become-ready {
        formula: "EF {let.stage == Stage.ready && let.expired == 0}";
    }

    property can-replace-a-lost-author {
        formula: "EF {let.stage == Stage.ready && let.expired == 1}";
    }

    property can-be-blocked {
        formula: "EF {let.stage == Stage.blocked}";
    }

    property can-run-out {
        formula: "EF {let.stage == Stage.exhausted}";
    }
}

/// Two investigators. A question found one step too deep stays unread until a shorter way finds it.
#[extends(BoardSearch)]
system GrowingSearch {
    params { trial: Trial = Trial.growing; }

    deliver {
        Opened: [board.open];
        Advanced: [board.tick];
        Claimed: [board.claim];
        Proposed: [board.propose];
        Submitted: [board.submit];
    }

    explore {
        actions: ["begin", "pass", "take", "ask", "find", "answer"];
        inputs: {
            take: {owner: ["review"], duty: ["reviewer"]},
            ask: {owner: ["one", "two"], subject: ["rule", "billing", "search"]},
            find: {epoch: [2, 3], subject: ["billing", "search"]},
            answer: {epoch: [2, 3, 4], back: [0], rule: ["first503"], verdict: ["accept"], units: [1]},
        };
    }

    property board-stays-valid {
        formula: "AG invariants";
    }

    property one-owner-per-question {
        formula: "AG {len(set(let.active)) == len(let.active) && len(set(map(let.claims, |c| c.owner))) == len(let.claims) && !any(let.active, |j| contains(let.finished, j))}";
    }

    property one-answer-per-question {
        formula: "AG {len(set(let.finished)) == len(let.finished)}";
    }

    property a-lost-worker-changes-no-answer {
        formula: "AG ({any(let.lost, |l| l.epoch == 2)} -> AG {!any(let.results, |r| r.lease.epoch == 2)})";
    }

    property a-lost-worker-adds-no-question {
        formula: "AG ({len(let.lost) == 1 && len(let.claims) == 0 && len(let.questions) == 1 && len(let.unread) == 0} -> AX {len(let.questions) == 1 && len(let.unread) == 0})";
    }

    property within-the-budget {
        formula: "AG {let.spent + let.held <= 4}";
    }

    property a-second-attempt-holds-the-large-price {
        formula: "AG ({any(let.claims, |c| any(let.lost, |l| c.job != Job.review && l.job == c.job))} -> {let.held >= 3})";
    }

    property two-attempts-per-question {
        formula: "AG {all(let.questions, |q| count(let.leases, |l| l.job == Job.question(q.topic)) <= 2)}";
    }

    property the-review-comes-last {
        formula: "AG ({contains(let.active + let.finished, Job.review)} -> {len(let.unread) == 0 && all(let.questions, |q| contains(let.finished, Job.question(q.topic)))})";
    }

    property an-unread-subject-is-not-forgotten {
        formula: "AG ({contains(let.unread, searchedTopic(\"search\"))} -> AG {contains(let.unread, searchedTopic(\"search\")) || any(let.questions, |q| q.topic == searchedTopic(\"search\"))})";
    }

    property a-question-is-not-forgotten {
        formula: "AG ({any(let.questions, |q| q.topic == searchedTopic(\"billing\"))} -> AG {any(let.questions, |q| q.topic == searchedTopic(\"billing\"))})";
    }

    property unread-means-no-verdict {
        formula: "AG ({len(let.unread) > 0} -> {let.stage != Stage.ready && let.stage != Stage.blocked})";
    }

    property incomplete-is-final {
        formula: "AG ({let.stage == Stage.incomplete} -> AG {let.stage == Stage.incomplete})";
    }

    property exhausted-is-final {
        formula: "AG ({let.stage == Stage.exhausted} -> AG {let.stage == Stage.exhausted})";
    }

    property a-running-board-can-end {
        formula: "AG ({let.going} -> EF {let.stage == Stage.ready || let.stage == Stage.incomplete || let.stage == Stage.exhausted || let.stage == Stage.timedOut})";
    }

    property a-running-board-has-work {
        formula: "AG ({let.stage == Stage.running && len(let.claims) == 0} -> EX {len(let.claims) == 1})";
    }

    property can-become-ready {
        formula: "EF {let.stage == Stage.ready && len(let.questions) == 2}";
    }

    property can-replace-a-lost-investigator {
        formula: "EF {contains(let.finished, Job.question(searchedTopic(\"rule\"))) && any(let.lost, |l| l.job == Job.question(searchedTopic(\"rule\")))}";
    }

    property can-stay-incomplete {
        formula: "EF {let.stage == Stage.incomplete}";
    }

    property can-run-out {
        formula: "EF {let.stage == Stage.exhausted}";
    }

    property a-shorter-way-returns-a-subject {
        formula: "EF ({len(let.unread) == 1} && EF {len(let.unread) == 0 && len(let.questions) == 3})";
    }
}

/// One slow investigator. It may renew once, may find a subject beyond the limit and can be halted.
#[extends(BoardSearch)]
system SlowSearch {
    params { trial: Trial = Trial.slow; }

    deliver {
        Opened: [board.open];
        Advanced: [board.tick];
        Claimed: [board.claim];
        Renewed: [board.renew];
        Proposed: [board.propose];
        Submitted: [board.submit];
        Settled: [board.reconcile];
        Halted: [board.halt];
    }

    explore {
        actions: ["begin", "pass", "take", "ask", "keep", "find", "answer", "settle", "stall"];
        inputs: {
            take: {owner: ["review"], duty: ["reviewer"]},
            ask: {owner: ["one"], subject: ["rule"]},
            keep: {epoch: [2, 3], back: [0, 1]},
            find: {epoch: [2], subject: ["billing"]},
            answer: {epoch: [2, 3, 4], back: [0, 1], rule: ["first503"], verdict: ["accept"], units: [1]},
            settle: {epoch: [2, 3], units: [1]},
        };
    }

    property board-stays-valid {
        formula: "AG invariants";
    }

    property a-renewed-lease-replaces-the-old-one {
        formula: "AG ({len(let.claims) == 1 && let.claims[0].epoch == 2 && let.renewals == 1} -> AG {!any(let.results, |r| r.lease.epoch == 2 && r.lease.expires == 2)})";
    }

    property one-renewal-per-attempt {
        formula: "AG {count(parts.board.renewed, |e| e == 2) <= 1 && count(parts.board.renewed, |e| e == 3) <= 1}";
    }

    property a-lease-ends-with-the-plan {
        formula: "AG {all(let.claims, |c| c.expires > let.clock && c.expires <= 4)}";
    }

    property a-renewal-is-no-progress {
        formula: "AG ({let.renewals > 0 && len(let.results) == 1 && len(let.unread) == 0} -> {let.progress == 0})";
    }

    property a-lost-worker-stays-lost {
        formula: "AG ({any(let.lost, |l| l.epoch == 2)} -> AG {!any(let.claims, |c| c.epoch == 2) && !any(let.results, |r| r.lease.epoch == 2)})";
    }

    property only-a-search-without-progress-is-halted {
        formula: "AG ({let.stage == Stage.stalled} -> {let.progress + 2 <= let.clock})";
    }

    property a-search-without-progress-can-be-halted {
        formula: "AG ({let.stage == Stage.running && len(let.claims) == 1 && let.progress + 2 <= let.clock} -> EX {let.stage == Stage.stalled})";
    }

    property a-halted-search-starts-nothing {
        formula: "AG ({let.stage == Stage.stalled && let.attempts == 2} -> AG {let.stage == Stage.stalled && let.attempts == 2 && len(let.claims) == 0 && len(let.results) == 1})";
    }

    property a-subject-over-the-limit-is-named {
        formula: "AG ({len(let.unread) == 1} -> AG {let.unread == [searchedTopic(\"billing\")] && len(let.questions) == 1 && !contains(let.active, Job.review)})";
    }

    property within-the-budget {
        formula: "AG {let.spent + let.held <= 5}";
    }

    property a-running-board-can-end {
        formula: "AG ({let.going} -> EF {!let.going && let.stage != Stage.stalled})";
    }

    property can-become-ready {
        formula: "EF {let.stage == Stage.ready && let.renewals == 1}";
    }

    property can-replace-a-lost-investigator {
        formula: "EF {let.stage == Stage.ready && let.expired == 1}";
    }

    property can-stay-incomplete {
        formula: "EF {let.stage == Stage.incomplete}";
    }

    property can-be-halted {
        formula: "EF {let.stage == Stage.stalled}";
    }
}
