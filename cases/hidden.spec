systems 2

package evaluation;

use team;
use agentic-sdk;

/// Cases whose important caller is missing from the first question list. Cases, answers, plans
/// and costs were fixed before the first run.
enum Puzzle { unaffected, near, chained, buried, shared, broad, wide, lost }

struct Assignee {
    owner: agentic-sdk::MemberId;
    job: agentic-sdk::Job;
}

/// Reading a place costs one unit and one tick and reveals what refers to it.
struct Place {
    topic: agentic-sdk::Topic;
    refs: List<String>;
    broken: Bool;
}

fn puzzles() -> List<Puzzle> {
    [Puzzle.unaffected, Puzzle.near, Puzzle.chained, Puzzle.buried, Puzzle.shared, Puzzle.broad, Puzzle.wide, Puzzle.lost]
}

fn contenders() -> List<Variant> {
    [Variant.solo, Variant.reviewed, Variant.swarm]
}

/// Every team starts with the changed rule and its tests.
fn start() -> List<agentic-sdk::Topic> {
    [agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.policy, subject: "retry.go"}, agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.regression, subject: "retry_test.go"}]
}

fn origin(rule: List<String>, tests: List<String>) -> List<Place> {
    [Place {topic: start()[0], refs: rule, broken: false}, Place {topic: start()[1], refs: tests, broken: false}]
}

fn dependent(name: String, refs: List<String>, broken: Bool) -> Place {
    Place {topic: agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.caller, subject: name}, refs: refs, broken: broken}
}

fn leaves(names: List<String>) -> List<Place> {
    map(names, |n| dependent(n, [], false))
}

fn places(puzzle: Puzzle) -> List<Place> {
    match puzzle {
        Puzzle.unaffected => origin([], []),
        Puzzle.near => origin(["search", "billing"], []) + leaves(["search"]) + [dependent("billing", [], true)],
        Puzzle.chained => origin(["gateway"], []) + [dependent("gateway", ["billing"], false), dependent("billing", [], true)],
        Puzzle.buried => origin(["gateway"], []) + [
            dependent("gateway", ["queue"], false), dependent("queue", ["billing"], false), dependent("billing", [], true),
        ],
        Puzzle.shared => origin(["billing", "search"], ["billing", "search"]) + leaves(["billing", "search"]),
        Puzzle.broad => origin(["billing", "search", "mail"], ["audit", "report", "export"])
            + leaves(["billing", "search", "mail", "audit", "report", "export"]),
        Puzzle.wide => origin(["search", "mail", "audit", "report", "export", "import"], ["queue", "cache", "login", "admin", "sync", "billing"])
            + leaves(["search", "mail", "audit", "report", "export", "import", "queue", "cache", "login", "admin", "sync"])
            + [dependent("billing", [], true)],
        Puzzle.lost => origin(["search", "billing"], []) + leaves(["search"]) + [dependent("billing", [], true)],
    }
}

/// The expected verdict on the patch, written by hand.
fn answer(puzzle: Puzzle) -> agentic-sdk::TeamStage {
    match puzzle {
        Puzzle.unaffected => agentic-sdk::TeamStage.ready,
        Puzzle.near => agentic-sdk::TeamStage.blocked,
        Puzzle.chained => agentic-sdk::TeamStage.blocked,
        Puzzle.buried => agentic-sdk::TeamStage.blocked,
        Puzzle.shared => agentic-sdk::TeamStage.ready,
        Puzzle.broad => agentic-sdk::TeamStage.ready,
        Puzzle.wide => agentic-sdk::TeamStage.blocked,
        Puzzle.lost => agentic-sdk::TeamStage.blocked,
    }
}

fn puzzleCase(puzzle: Puzzle) -> agentic-sdk::Case {
    let callers = filter(places(puzzle), |p| p.topic.aspect == agentic-sdk::TeamAspect.caller);
    agentic-sdk::Case {
        name: str(puzzle), seed: 41 + index_of(puzzles(), puzzle), turn: 1, patch: agentic-sdk::PatchRef {id: "p8"}, rule: agentic-sdk::RetryRule.first503,
        cohort: if answer(puzzle) == agentic-sdk::TeamStage.blocked { agentic-sdk::Cohort.protected } else { agentic-sdk::Cohort.standard },
        fault: if puzzle == Puzzle.lost { agentic-sdk::Fault.lostWorker } else { agentic-sdk::Fault.none },
        callers: map(callers, |p| agentic-sdk::Caller {name: p.topic.subject, broken: p.broken}),
    }
}

fn hidden() -> agentic-sdk::Suite {
    agentic-sdk::Suite {revision: 4, split: agentic-sdk::Split.selection, mode: agentic-sdk::EvaluationMode.simulate, cases: map(puzzles(), |p| puzzleCase(p))}
}

/// One budget and one deadline for all. A solo author and a fixed reviewer may use everything
/// that leaves room for one lost start. The swarm uses the starting limits of its design.
fn allotted(variant: Variant) -> agentic-sdk::Plan {
    let swarm = variant == Variant.swarm;
    agentic-sdk::Plan {
        revision: 1, members: team::roster(), budget: 12, duration: 24, attempts: 12,
        strategy: match variant { Variant.reviewed => agentic-sdk::Strategy.reviewed, Variant.swarm => agentic-sdk::Strategy.swarm, _ => agentic-sdk::Strategy.solo },
        parallel: if swarm { 3 } else { 1 },
        reserve: match variant { Variant.reviewed => 10, Variant.swarm => 2, _ => 11 },
        lease: match variant { Variant.reviewed => 11, Variant.swarm => 3, _ => 12 },
        search: if swarm {
            agentic-sdk::PlanSearch {first: map(start(), |t| agentic-sdk::Seed {topic: t, needs: []}), questions: 20, depth: 2, tries: 2, renewals: 2, patience: 6, retry: 4}
        } else { null },
    }
}

fn contender(variant: Variant) -> agentic-sdk::Setup {
    agentic-sdk::Setup {name: match variant { Variant.reviewed => "fixed", Variant.swarm => "swarm", _ => "solo" },
        plan: allotted(variant), controls: controls(7), handoff: agentic-sdk::Handoff.pinned}
}

/// A single reader follows every reference it finds, in order, until its units are used.
fn followed(places: List<Place>, most: Int) -> List<agentic-sdk::Topic> {
    let known = fold(range(most), start(), |seen, i| if i >= len(seen) { seen } else {
        seen + map(filter(refs(places, seen[i]), |n| all(seen, |t| t.subject != n)), |n| agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.caller, subject: n})
    });
    if len(known) <= most { known } else { slice(known, 0, most) }
}

fn refs(places: List<Place>, topic: agentic-sdk::Topic) -> List<String> {
    flatten(map(filter(places, |p| p.topic == topic), |p| p.refs))
}

fn broken(places: List<Place>, topics: List<agentic-sdk::Topic>) -> Bool {
    any(places, |p| p.broken && contains(topics, p.topic))
}

/// What the holder of a job reads. The author and the reviewer spend one unit on the patch itself.
fn reading(places: List<Place>, plan: agentic-sdk::Plan, job: agentic-sdk::Job) -> List<agentic-sdk::Topic> {
    match job {
        agentic-sdk::Job.candidate => if plan.strategy == agentic-sdk::Strategy.solo { followed(places, plan.reserve - 1) } else { [] },
        agentic-sdk::Job.review => if plan.strategy == agentic-sdk::Strategy.reviewed { followed(places, plan.reserve - 1) } else { [] },
        agentic-sdk::Job.question(topic) => [topic],
    }
}

/// The large model costs twice as much per question.
fn charge(places: List<Place>, plan: agentic-sdk::Plan, job: agentic-sdk::Job, tier: agentic-sdk::Tier) -> agentic-sdk::TeamUnits {
    match job {
        agentic-sdk::Job.question(topic) => if tier == agentic-sdk::Tier.large { 2 } else { 1 },
        _ => 1 + len(reading(places, plan, job)),
    }
}

fn lasts(places: List<Place>, plan: agentic-sdk::Plan, job: agentic-sdk::Job) -> agentic-sdk::TeamTick {
    match job { agentic-sdk::Job.question(topic) => 1, _ => 1 + len(reading(places, plan, job)) }
}

/// The lost worker is the first one that reads the rule.
fn reads(places: List<Place>, plan: agentic-sdk::Plan, job: agentic-sdk::Job) -> Bool {
    contains(reading(places, plan, job), start()[0])
}
