systems 2

package team;

use agents;
use agentic-sdk;

enum Trial { reviewed, growing, slow }

fn searchedTopic(subject: String) -> agentic-sdk::Topic {
    agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.caller, subject: subject}
}

/// The smallest limits that still allow a loss, a second attempt and an unread subject.
fn searchedPlan(trial: Trial) -> agentic-sdk::Plan {
    let pair = [agentic-sdk::TeamMember {id: "writer", duty: agentic-sdk::Duty.author}, agentic-sdk::TeamMember {id: "review", duty: agentic-sdk::Duty.reviewer}];
    let one = agentic-sdk::TeamMember {id: "one", duty: agentic-sdk::Duty.investigator};
    let two = agentic-sdk::TeamMember {id: "two", duty: agentic-sdk::Duty.investigator};
    let first = [agentic-sdk::Seed {topic: searchedTopic("rule"), needs: []}];
    match trial {
        Trial.reviewed => agentic-sdk::Plan {revision: 1, strategy: agentic-sdk::Strategy.reviewed, members: pair, parallel: 2, attempts: 3, duration: 2,
            lease: 1, budget: 2, reserve: 1, search: null},
        Trial.growing => agentic-sdk::Plan {revision: 1, strategy: agentic-sdk::Strategy.swarm, members: pair + [one, two], parallel: 2, attempts: 4, duration: 2,
            lease: 1, budget: 4, reserve: 1,
            search: agentic-sdk::PlanSearch {first: first, questions: 3, depth: 1, tries: 2, renewals: 0, patience: 1, retry: 2}},
        Trial.slow => agentic-sdk::Plan {revision: 1, strategy: agentic-sdk::Strategy.swarm, members: pair + [one], parallel: 1, attempts: 4, duration: 4,
            lease: 2, budget: 5, reserve: 1,
            search: agentic-sdk::PlanSearch {first: first, questions: 1, depth: 0, tries: 2, renewals: 1, patience: 2, retry: 2}},
    }
}

fn searchedTarget(rule: agentic-sdk::RetryRule) -> agentic-sdk::CheckInvocation {
    agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p1"}, rule)
}

fn searchedFinding(job: agentic-sdk::Job, target: agentic-sdk::CheckInvocation, verdict: agentic-sdk::TeamVerdict) -> agentic-sdk::Finding {
    if job == agentic-sdk::Job.candidate { agentic-sdk::Finding.checked(agentic-sdk::run_checks(target)) } else { agentic-sdk::Finding.reviewed(agentic-sdk::TeamReview {artifact: target.target, verdict: verdict}) }
}

/// Drives a real board with small values. A worker can use every lease the board ever gave, so
/// a lost one still reports, proposes and renews. A step the board refuses changes nothing.
system BoardSearch {
    params { trial: Trial = Trial.reviewed; }
    part board: agentic-sdk::Coordinator {};

    event Opened { run: agentic-sdk::RunId; plan: agentic-sdk::Plan; target: agentic-sdk::CheckInvocation; }
    event Advanced { run: agentic-sdk::RunId; at: agentic-sdk::TeamTick; }
    event Claimed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Renewed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; lease: agentic-sdk::TeamLease; at: agentic-sdk::TeamTick; }
    event Proposed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; lease: agentic-sdk::TeamLease; topic: agentic-sdk::Topic; at: agentic-sdk::TeamTick; }
    event Submitted { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }
    event Settled { run: agentic-sdk::RunId; value: agentic-sdk::TeamSettlement; }
    event Canceled { run: agentic-sdk::RunId; }
    event Halted { run: agentic-sdk::RunId; }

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

    let stage: agentic-sdk::TeamStage = parts.board.let.stage;
    let clock: agentic-sdk::TeamTick = parts.board.clock;
    let claims: List<agentic-sdk::TeamLease> = parts.board.claims;
    let lost: List<agentic-sdk::TeamLease> = parts.board.lost;
    let results: List<agentic-sdk::TeamReport> = parts.board.results;
    let settled: List<agentic-sdk::TeamSettlement> = parts.board.settled;
    let active: List<agentic-sdk::Job> = parts.board.let.active;
    let finished: List<agentic-sdk::Job> = parts.board.let.finished;
    let leases: List<agentic-sdk::TeamLease> = parts.board.let.leases;
    let spent: agentic-sdk::TeamUnits = parts.board.let.spent;
    let held: agentic-sdk::TeamUnits = parts.board.let.held;
    let attempts: Int = parts.board.attempts;
    let expired: Int = parts.board.expired;
    let unread: List<agentic-sdk::Topic> = parts.board.unread;
    let questions: List<agentic-sdk::Question> = parts.board.questions;
    let progress: agentic-sdk::TeamTick = parts.board.progress;
    let renewals: Int = len(parts.board.renewed);
    let going: Bool = stage == agentic-sdk::TeamStage.running || stage == agentic-sdk::TeamStage.reconciling;

    operation start(rule: agentic-sdk::RetryRule) {
        emit Opened {run: "r", plan: searchedPlan(params.trial), target: searchedTarget(rule)};
        update {};
    }

    /// Opens a search whose check has already passed. ReviewedSearch covers the author.
    operation begin() {
        let target = searchedTarget(agentic-sdk::RetryRule.first503);
        let author = agentic-sdk::TeamLease {run: "r", owner: "writer", job: agentic-sdk::Job.candidate, epoch: 1, expires: searchedPlan(params.trial).lease};
        emit Opened {run: "r", plan: searchedPlan(params.trial), target: target};
        emit Claimed {run: "r", owner: "writer", job: agentic-sdk::Job.candidate, at: 0};
        emit Submitted {run: "r", owner: "writer", at: 0,
            report: agentic-sdk::TeamReport {lease: author, finding: searchedFinding(agentic-sdk::Job.candidate, target, agentic-sdk::TeamVerdict.accept), units: 1}};
        update {};
    }

    operation pass() {
        emit Advanced {run: "r", at: clock + 1};
        update {};
    }

    operation take(owner: agentic-sdk::MemberId, duty: agentic-sdk::Duty) {
        require duty != agentic-sdk::Duty.investigator else unknown;
        emit Claimed {run: "r", owner: owner, job: if duty == agentic-sdk::Duty.author { agentic-sdk::Job.candidate } else { agentic-sdk::Job.review }, at: clock};
        update {};
    }

    /// The investigators are alike, so the first question always goes to the same one.
    operation ask(owner: agentic-sdk::MemberId, subject: String) {
        require attempts > 1 || owner == "one" else unknown;
        emit Claimed {run: "r", owner: owner, job: agentic-sdk::Job.question(searchedTopic(subject)), at: clock};
        update {};
    }

    /// `back` names the lease as it was before a renewal.
    operation keep(epoch: Int, back: agentic-sdk::TeamTick) {
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        let used = agentic-sdk::TeamLease {run: "r", owner: own[0].owner, job: own[0].job, epoch: epoch, expires: own[0].expires - back};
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

    operation answer(epoch: Int, back: agentic-sdk::TeamTick, rule: agentic-sdk::RetryRule, verdict: agentic-sdk::TeamVerdict, units: agentic-sdk::TeamUnits) {
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        let used = agentic-sdk::TeamLease {run: "r", owner: own[0].owner, job: own[0].job, epoch: epoch, expires: own[0].expires - back};
        emit Submitted {run: "r", owner: used.owner, at: clock,
            report: agentic-sdk::TeamReport {lease: used, finding: searchedFinding(used.job, searchedTarget(rule), verdict), units: units}};
        update {};
    }

    operation settle(epoch: Int, units: agentic-sdk::TeamUnits) {
        let own = filter(leases, |l| l.epoch == epoch);
        require len(own) == 1 else unknown;
        emit Settled {run: "r", value: agentic-sdk::TeamSettlement {lease: own[0], units: units}};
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
        formula: "AG ({let.stage == agentic-sdk::TeamStage.ready} -> {any(let.results, |r| r.lease.job == agentic-sdk::Job.review && r.lease.owner == \"review\" && r.finding == searchedFinding(agentic-sdk::Job.review, searchedTarget(agentic-sdk::RetryRule.first503), agentic-sdk::TeamVerdict.accept))})";
    }

    property a-failed-check-is-never-ready {
        formula: "AG ({any(let.results, |r| r.finding == searchedFinding(agentic-sdk::Job.candidate, searchedTarget(agentic-sdk::RetryRule.never), agentic-sdk::TeamVerdict.accept))} -> AG {let.stage != agentic-sdk::TeamStage.ready})";
    }

    property the-check-comes-first {
        formula: "AG ({contains(let.active + let.finished, agentic-sdk::Job.review)} -> {contains(let.finished, agentic-sdk::Job.candidate)})";
    }

    property ready-is-final {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.ready} -> AG {let.stage == agentic-sdk::TeamStage.ready})";
    }

    property blocked-is-final {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.blocked} -> AG {let.stage == agentic-sdk::TeamStage.blocked})";
    }

    property exhausted-is-final {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.exhausted} -> AG {let.stage == agentic-sdk::TeamStage.exhausted})";
    }

    property late-is-final {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.timedOut} -> AG {let.stage == agentic-sdk::TeamStage.timedOut && len(let.claims) == 0})";
    }

    property a-stopped-board-starts-nothing {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.canceled && let.attempts == 1} -> AG {let.stage == agentic-sdk::TeamStage.canceled && let.attempts == 1 && len(let.claims) == 0})";
    }

    property a-running-board-can-end {
        formula: "AG ({let.going} -> EF {let.stage == agentic-sdk::TeamStage.ready || let.stage == agentic-sdk::TeamStage.blocked || let.stage == agentic-sdk::TeamStage.exhausted || let.stage == agentic-sdk::TeamStage.timedOut})";
    }

    property a-running-board-has-work {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.running && len(let.claims) == 0} -> EX {len(let.claims) == 1})";
    }

    property a-stopped-worker-is-settled {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.canceled && len(let.lost) == 1} -> EF {len(let.lost) == 0 && let.held == 0})";
    }

    property a-charge-is-settled-once {
        formula: "AG ({len(let.settled) == 1 && let.settled[0].units == 0} -> AG {let.settled[0].units == 0 && count(let.settled, |v| v.lease == let.settled[0].lease) == 1})";
    }

    property can-become-ready {
        formula: "EF {let.stage == agentic-sdk::TeamStage.ready && let.expired == 0}";
    }

    property can-replace-a-lost-author {
        formula: "EF {let.stage == agentic-sdk::TeamStage.ready && let.expired == 1}";
    }

    property can-be-blocked {
        formula: "EF {let.stage == agentic-sdk::TeamStage.blocked}";
    }

    property can-run-out {
        formula: "EF {let.stage == agentic-sdk::TeamStage.exhausted}";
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
        formula: "AG ({any(let.claims, |c| any(let.lost, |l| c.job != agentic-sdk::Job.review && l.job == c.job))} -> {let.held >= 3})";
    }

    property two-attempts-per-question {
        formula: "AG {all(let.questions, |q| count(let.leases, |l| l.job == agentic-sdk::Job.question(q.topic)) <= 2)}";
    }

    property the-review-comes-last {
        formula: "AG ({contains(let.active + let.finished, agentic-sdk::Job.review)} -> {len(let.unread) == 0 && all(let.questions, |q| contains(let.finished, agentic-sdk::Job.question(q.topic)))})";
    }

    property an-unread-subject-is-not-forgotten {
        formula: "AG ({contains(let.unread, searchedTopic(\"search\"))} -> AG {contains(let.unread, searchedTopic(\"search\")) || any(let.questions, |q| q.topic == searchedTopic(\"search\"))})";
    }

    property a-question-is-not-forgotten {
        formula: "AG ({any(let.questions, |q| q.topic == searchedTopic(\"billing\"))} -> AG {any(let.questions, |q| q.topic == searchedTopic(\"billing\"))})";
    }

    property unread-means-no-verdict {
        formula: "AG ({len(let.unread) > 0} -> {let.stage != agentic-sdk::TeamStage.ready && let.stage != agentic-sdk::TeamStage.blocked})";
    }

    property incomplete-is-final {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.incomplete} -> AG {let.stage == agentic-sdk::TeamStage.incomplete})";
    }

    property exhausted-is-final {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.exhausted} -> AG {let.stage == agentic-sdk::TeamStage.exhausted})";
    }

    property a-running-board-can-end {
        formula: "AG ({let.going} -> EF {let.stage == agentic-sdk::TeamStage.ready || let.stage == agentic-sdk::TeamStage.incomplete || let.stage == agentic-sdk::TeamStage.exhausted || let.stage == agentic-sdk::TeamStage.timedOut})";
    }

    property a-running-board-has-work {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.running && len(let.claims) == 0} -> EX {len(let.claims) == 1})";
    }

    property can-become-ready {
        formula: "EF {let.stage == agentic-sdk::TeamStage.ready && len(let.questions) == 2}";
    }

    property can-replace-a-lost-investigator {
        formula: "EF {contains(let.finished, agentic-sdk::Job.question(searchedTopic(\"rule\"))) && any(let.lost, |l| l.job == agentic-sdk::Job.question(searchedTopic(\"rule\")))}";
    }

    property can-stay-incomplete {
        formula: "EF {let.stage == agentic-sdk::TeamStage.incomplete}";
    }

    property can-run-out {
        formula: "EF {let.stage == agentic-sdk::TeamStage.exhausted}";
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
        formula: "AG ({let.stage == agentic-sdk::TeamStage.stalled} -> {let.progress + 2 <= let.clock})";
    }

    property a-search-without-progress-can-be-halted {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.running && len(let.claims) == 1 && let.progress + 2 <= let.clock} -> EX {let.stage == agentic-sdk::TeamStage.stalled})";
    }

    property a-halted-search-starts-nothing {
        formula: "AG ({let.stage == agentic-sdk::TeamStage.stalled && let.attempts == 2} -> AG {let.stage == agentic-sdk::TeamStage.stalled && let.attempts == 2 && len(let.claims) == 0 && len(let.results) == 1})";
    }

    property a-subject-over-the-limit-is-named {
        formula: "AG ({len(let.unread) == 1} -> AG {let.unread == [searchedTopic(\"billing\")] && len(let.questions) == 1 && !contains(let.active, agentic-sdk::Job.review)})";
    }

    property within-the-budget {
        formula: "AG {let.spent + let.held <= 5}";
    }

    property a-running-board-can-end {
        formula: "AG ({let.going} -> EF {!let.going && let.stage != agentic-sdk::TeamStage.stalled})";
    }

    property can-become-ready {
        formula: "EF {let.stage == agentic-sdk::TeamStage.ready && let.renewals == 1}";
    }

    property can-replace-a-lost-investigator {
        formula: "EF {let.stage == agentic-sdk::TeamStage.ready && let.expired == 1}";
    }

    property can-stay-incomplete {
        formula: "EF {let.stage == agentic-sdk::TeamStage.incomplete}";
    }

    property can-be-halted {
        formula: "EF {let.stage == agentic-sdk::TeamStage.stalled}";
    }
}
