systems 2

package evaluation;

use agents;
use team;

/// Cases whose important caller is missing from the first question list. Cases, answers, plans
/// and costs were fixed before the first run.
enum Puzzle { unaffected, near, chained, buried, shared, broad, wide, lost }

struct Assignee {
    owner: team::MemberId;
    job: team::Job;
}

/// Reading a place costs one unit and one tick and reveals what refers to it.
struct Place {
    topic: team::Topic;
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
fn start() -> List<team::Topic> {
    [team::Topic {aspect: team::Aspect.policy, subject: "retry.go"}, team::Topic {aspect: team::Aspect.regression, subject: "retry_test.go"}]
}

fn origin(rule: List<String>, tests: List<String>) -> List<Place> {
    [Place {topic: start()[0], refs: rule, broken: false}, Place {topic: start()[1], refs: tests, broken: false}]
}

fn dependent(name: String, refs: List<String>, broken: Bool) -> Place {
    Place {topic: team::Topic {aspect: team::Aspect.caller, subject: name}, refs: refs, broken: broken}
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
fn answer(puzzle: Puzzle) -> team::Stage {
    match puzzle {
        Puzzle.unaffected => team::Stage.ready,
        Puzzle.near => team::Stage.blocked,
        Puzzle.chained => team::Stage.blocked,
        Puzzle.buried => team::Stage.blocked,
        Puzzle.shared => team::Stage.ready,
        Puzzle.broad => team::Stage.ready,
        Puzzle.wide => team::Stage.blocked,
        Puzzle.lost => team::Stage.blocked,
    }
}

fn puzzleCase(puzzle: Puzzle) -> Case {
    let callers = filter(places(puzzle), |p| p.topic.aspect == team::Aspect.caller);
    Case {
        name: str(puzzle), seed: 41 + index_of(puzzles(), puzzle), turn: 1, patch: agents::PatchRef {id: "p8"}, rule: agents::RetryRule.first503,
        cohort: if answer(puzzle) == team::Stage.blocked { Cohort.protected } else { Cohort.standard },
        fault: if puzzle == Puzzle.lost { Fault.lostWorker } else { Fault.none },
        callers: map(callers, |p| Caller {name: p.topic.subject, broken: p.broken}),
    }
}

fn hidden() -> Suite {
    Suite {revision: 4, split: Split.selection, mode: Mode.simulate, cases: map(puzzles(), |p| puzzleCase(p))}
}

/// One budget and one deadline for all. A solo author and a fixed reviewer may use everything
/// that leaves room for one lost start. The swarm uses the starting limits of its design.
fn allotted(variant: Variant) -> team::Plan {
    let swarm = variant == Variant.swarm;
    team::Plan {
        revision: 1, members: team::roster(), budget: 12, duration: 24, attempts: 12,
        strategy: match variant { Variant.reviewed => team::Strategy.reviewed, Variant.swarm => team::Strategy.swarm, _ => team::Strategy.solo },
        parallel: if swarm { 3 } else { 1 },
        reserve: match variant { Variant.reviewed => 10, Variant.swarm => 2, _ => 11 },
        lease: match variant { Variant.reviewed => 11, Variant.swarm => 3, _ => 12 },
        search: if swarm {
            team::Search {first: map(start(), |t| team::Seed {topic: t, needs: []}), questions: 20, depth: 2, tries: 2, renewals: 2, patience: 6, retry: 4}
        } else { null },
    }
}

fn contender(variant: Variant) -> Setup {
    Setup {name: match variant { Variant.reviewed => "fixed", Variant.swarm => "swarm", _ => "solo" },
        plan: allotted(variant), controls: controls(7), handoff: Handoff.pinned}
}

/// A single reader follows every reference it finds, in order, until its units are used.
fn followed(places: List<Place>, most: Int) -> List<team::Topic> {
    let known = fold(range(most), start(), |seen, i| if i >= len(seen) { seen } else {
        seen + map(filter(refs(places, seen[i]), |n| all(seen, |t| t.subject != n)), |n| team::Topic {aspect: team::Aspect.caller, subject: n})
    });
    if len(known) <= most { known } else { slice(known, 0, most) }
}

fn refs(places: List<Place>, topic: team::Topic) -> List<String> {
    flatten(map(filter(places, |p| p.topic == topic), |p| p.refs))
}

fn broken(places: List<Place>, topics: List<team::Topic>) -> Bool {
    any(places, |p| p.broken && contains(topics, p.topic))
}

/// What the holder of a job reads. The author and the reviewer spend one unit on the patch itself.
fn reading(places: List<Place>, plan: team::Plan, job: team::Job) -> List<team::Topic> {
    match job {
        team::Job.candidate => if plan.strategy == team::Strategy.solo { followed(places, plan.reserve - 1) } else { [] },
        team::Job.review => if plan.strategy == team::Strategy.reviewed { followed(places, plan.reserve - 1) } else { [] },
        team::Job.question(topic) => [topic],
    }
}

/// The large model costs twice as much per question.
fn charge(places: List<Place>, plan: team::Plan, job: team::Job, tier: team::Tier) -> team::Units {
    match job {
        team::Job.question(topic) => if tier == team::Tier.large { 2 } else { 1 },
        _ => 1 + len(reading(places, plan, job)),
    }
}

fn lasts(places: List<Place>, plan: team::Plan, job: team::Job) -> team::Tick {
    match job { team::Job.question(topic) => 1, _ => 1 + len(reading(places, plan, job)) }
}

/// The lost worker is the first one that reads the rule.
fn reads(places: List<Place>, plan: team::Plan, job: team::Job) -> Bool {
    contains(reading(places, plan, job), start()[0])
}
