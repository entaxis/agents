systems 2

package team;

use agentic-sdk;

fn about(aspect: agentic-sdk::TeamAspect) -> agentic-sdk::Topic {
    agentic-sdk::Topic {aspect: aspect, subject: "retry"}
}

fn assigned(owner: agentic-sdk::MemberId, job: agentic-sdk::Job, epoch: Int, expires: agentic-sdk::TeamTick) -> agentic-sdk::TeamLease {
    agentic-sdk::TeamLease {run: "r", owner: owner, job: job, epoch: epoch, expires: expires}
}

fn example(strategy: agentic-sdk::Strategy, budget: agentic-sdk::TeamUnits) -> agentic-sdk::Plan {
    agentic-sdk::Plan {revision: 1, strategy: strategy, members: roster(), parallel: 2, attempts: 6, duration: 12, lease: 3, budget: budget, reserve: 2,
        search: if strategy == agentic-sdk::Strategy.swarm { listed() } else { null }}
}

fn listed() -> agentic-sdk::PlanSearch {
    agentic-sdk::PlanSearch {first: map(topics(), |t| agentic-sdk::Seed {topic: t, needs: []}), questions: 3, depth: 0, tries: 2, renewals: 0, patience: 12, retry: 2}
}

fn proof(units: agentic-sdk::TeamUnits) -> agentic-sdk::TeamReport {
    agentic-sdk::TeamReport {lease: assigned("writer", agentic-sdk::Job.candidate, 1, 3), finding: agentic-sdk::Finding.checked(agentic-sdk::run_checks(subject("p7"))), units: units}
}

fn roster() -> List<agentic-sdk::TeamMember> {
    [
        agentic-sdk::TeamMember {id: "writer", duty: agentic-sdk::Duty.author},
        agentic-sdk::TeamMember {id: "review", duty: agentic-sdk::Duty.reviewer},
        agentic-sdk::TeamMember {id: "one", duty: agentic-sdk::Duty.investigator},
        agentic-sdk::TeamMember {id: "two", duty: agentic-sdk::Duty.investigator},
        agentic-sdk::TeamMember {id: "three", duty: agentic-sdk::Duty.investigator},
    ]
}

fn subject(name: String) -> agentic-sdk::CheckInvocation {
    agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: name}, agentic-sdk::RetryRule.first503)
}

/// The three reviews every swarm of the first benchmark starts with.
fn topics() -> List<agentic-sdk::Topic> {
    [about(agentic-sdk::TeamAspect.policy), about(agentic-sdk::TeamAspect.regression), about(agentic-sdk::TeamAspect.caller)]
}

/// The board of the catalog, with an operation that ends a finished run in a search.
#[extends(agentic-sdk::Coordinator)]
system Coordinator {
    operation archive(run: agentic-sdk::RunId) {
        require target != null && target.run == run else denied;
        require len(state.claims) == 0 && len(state.lost) == 0 && stage != agentic-sdk::TeamStage.running else busy;
        update {};
    }
}
