systems 2

package team;

use agents;

fn roster() -> List<Member> {
    [
        Member {id: "writer", duty: Duty.author},
        Member {id: "review", duty: Duty.reviewer},
        Member {id: "one", duty: Duty.investigator},
        Member {id: "two", duty: Duty.investigator},
        Member {id: "three", duty: Duty.investigator},
    ]
}

fn about(aspect: Aspect) -> Topic {
    Topic {aspect: aspect, subject: "retry"}
}

/// The three reviews every swarm of the first benchmark starts with.
fn topics() -> List<Topic> {
    [about(Aspect.policy), about(Aspect.regression), about(Aspect.caller)]
}

fn listed() -> Search {
    Search {first: map(topics(), |t| Seed {topic: t, needs: []}), questions: 3, depth: 0, tries: 2, renewals: 0, patience: 12, retry: 2}
}

fn example(strategy: Strategy, budget: Units) -> Plan {
    Plan {revision: 1, strategy: strategy, members: roster(), parallel: 2, attempts: 6, duration: 12, lease: 3, budget: budget, reserve: 2,
        search: if strategy == Strategy.swarm { listed() } else { null }}
}

fn subject(name: String) -> agents::CheckInvocation {
    agents::retryInvocation("r", 1, agents::PatchRef {id: name}, agents::RetryRule.first503)
}

fn assigned(owner: MemberId, job: Job, epoch: Int, expires: Tick) -> Lease {
    Lease {run: "r", owner: owner, job: job, epoch: epoch, expires: expires}
}

fn proof(units: Units) -> Report {
    Report {lease: assigned("writer", Job.candidate, 1, 3), finding: Finding.checked(agents::runChecks(subject("p7"))), units: units}
}

fn review(lease: Lease, target: agents::CheckInvocation, verdict: Verdict) -> Report {
    Report {lease: lease, finding: Finding.reviewed(Review {artifact: target.target, verdict: verdict}), units: 1}
}

extend system Coordinator {
    scenario secondTurn {
        step open("r", example(Strategy.solo, 10), agents::retryInvocation("r", 2, agents::PatchRef {id: "p7"}, agents::RetryRule.first503));
        step claim("r", "writer", Job.candidate, 0);
        step work("r", "writer", 0) expect { result.invocation == target; result.invocation.turn == 2; };
        step submit("r", "writer", proof(1), 0) refused(mismatch);
        step submit("r", "writer", Report {
            lease: assigned("writer", Job.candidate, 1, 3),
            finding: Finding.checked(agents::runChecks(agents::retryInvocation("r", 2, agents::PatchRef {id: "p7"}, agents::RetryRule.first503))),
            units: 1,
        }, 0);
        expect { target.turn == 2; state.attempts == 1; stage == Stage.ready; }
    }

    operation archive(run: agents::RunId) {
        require target != null && target.run == run else denied;
        require len(state.claims) == 0 && len(state.lost) == 0 && stage != Stage.running else busy;
        update {};
    }

    scenario foreignRun {
        step open("wrong", example(Strategy.solo, 4), subject("p7")) refused(invalid-target);
        step open("r", example(Strategy.solo, 4), subject("p7"));
        step claim("other", "writer", Job.candidate, 0) refused(denied);
        step claim("r", "writer", Job.candidate, 0);
        step work("other", "writer", 0) refused(denied);
        step submit("other", "writer", proof(1), 0) refused(denied);
        step cancel("other") refused(denied);
        step archive("r") refused(busy);
        expect { stage == Stage.running; metrics.active == 1; }
    }

    scenario independent {
        step open("r", example(Strategy.reviewed, 3), subject("p7"));
        step claim("r", "review", Job.review, 0) refused(unavailable);
        step claim("r", "writer", Job.candidate, 0);
        step submit("r", "writer", proof(3), 0) refused(over-budget);
        step submit("r", "writer", proof(1), 0);
        step submit("r", "writer", proof(1), 0);
        step submit("r", "writer", proof(2), 0) refused(conflict);
        step claim("r", "writer", Job.review, 0) refused(denied);
        step claim("r", "review", Job.review, 0);
        step submit("r", "review", review(assigned("review", Job.review, 2, 3), subject("p8"), Verdict.accept), 0) refused(mismatch);
        step submit("r", "review", review(assigned("review", Job.review, 2, 3), subject("p7"), Verdict.changes), 0);
        step cancel("r") refused(closed);
        expect { stage == Stage.blocked; metrics.completed == 2; spent == 2; held == 0; }
    }

    scenario reassign {
        step open("r", example(Strategy.swarm, 10), subject("p7"));
        step claim("r", "writer", Job.candidate, 0);
        step submit("r", "writer", proof(1), 0);
        step claim("r", "one", Job.question(about(Aspect.policy)), 0);
        step claim("r", "one", Job.question(about(Aspect.caller)), 0) refused(busy);
        step claim("r", "two", Job.question(about(Aspect.policy)), 0) refused(unavailable);
        step claim("r", "two", Job.question(about(Aspect.regression)), 0);
        step claim("r", "three", Job.question(about(Aspect.caller)), 0) refused(busy);
        step tick("r", 1);
        step submit("r", "two", review(assigned("two", Job.question(about(Aspect.regression)), 3, 3), subject("p7"), Verdict.accept), 1);
        step claim("r", "two", Job.question(about(Aspect.caller)), 1);
        step tick("r", 3);
        step work("r", "one", 3) refused(unavailable);
        step claim("r", "three", Job.question(about(Aspect.policy)), 3);
        step submit("r", "one", review(assigned("one", Job.question(about(Aspect.policy)), 2, 3), subject("p7"), Verdict.changes), 3) refused(stale);
        step submit("r", "one", review(assigned("three", Job.question(about(Aspect.policy)), 5, 6), subject("p7"), Verdict.accept), 3) refused(denied);
        step submit("r", "three", review(assigned("three", Job.question(about(Aspect.policy)), 5, 6), subject("p7"), Verdict.accept), 3);
        step submit("r", "two", review(assigned("two", Job.question(about(Aspect.caller)), 4, 4), subject("p7"), Verdict.accept), 3);
        step claim("r", "review", Job.review, 3);
        step submit("r", "review", review(assigned("review", Job.review, 6, 6), subject("p7"), Verdict.accept), 3);
        step expect { stage == Stage.reconciling; metrics.completed == 5; metrics.unresolved == 1; held == 2; };
        step reconcile("r", Settlement {lease: assigned("one", Job.question(about(Aspect.policy)), 2, 3), units: 1});
        step reconcile("r", Settlement {lease: assigned("one", Job.question(about(Aspect.policy)), 2, 3), units: 1});
        step reconcile("r", Settlement {lease: assigned("one", Job.question(about(Aspect.policy)), 2, 3), units: 2}) refused(stale);
        expect { stage == Stage.ready; metrics.expired == 1; spent == 6; held == 0; metrics.attempts == 6; }
    }

    scenario sharedLimit {
        step open("r", example(Strategy.reviewed, 2), subject("p7"));
        step claim("r", "writer", Job.candidate, 0);
        step tick("r", 3);
        step claim("r", "writer", Job.candidate, 3) refused(exhausted);
        step reconcile("r", Settlement {lease: assigned("writer", Job.candidate, 1, 3), units: 1});
        step claim("r", "writer", Job.candidate, 3) refused(exhausted);
        expect { stage == Stage.exhausted; spent == 1; metrics.expired == 1; }
    }

    /// The hold of a lost solo worker counts against the budget, before and after its charge.
    scenario soloLimit {
        step open("r", example(Strategy.solo, 2), subject("p7"));
        step claim("r", "writer", Job.candidate, 0);
        step tick("r", 3);
        step claim("r", "writer", Job.candidate, 3) refused(exhausted);
        step reconcile("r", Settlement {lease: assigned("writer", Job.candidate, 1, 3), units: 1});
        step claim("r", "writer", Job.candidate, 3) refused(exhausted);
        expect { stage == Stage.exhausted; spent == 1; held == 0; metrics.attempts == 1; }
    }

    /// Two workers share one budget. The second claim waits until the first charge is known.
    scenario parallelLimit {
        step open("r", example(Strategy.swarm, 4), subject("p7"));
        step claim("r", "writer", Job.candidate, 0);
        step submit("r", "writer", proof(1), 0);
        step claim("r", "one", Job.question(about(Aspect.policy)), 0);
        step claim("r", "two", Job.question(about(Aspect.regression)), 0) refused(exhausted);
        step submit("r", "one", review(assigned("one", Job.question(about(Aspect.policy)), 2, 3), subject("p7"), Verdict.accept), 0);
        step claim("r", "two", Job.question(about(Aspect.regression)), 0);
        expect { spent == 2; held == 2; metrics.attempts == 3; }
    }

    scenario cancel {
        step open("r", example(Strategy.solo, 4), subject("p7"));
        step claim("r", "writer", Job.candidate, 0);
        step cancel("r");
        step submit("r", "writer", proof(1), 0) refused(closed);
        step claim("r", "writer", Job.candidate, 0) refused(closed);
        step expect { metrics.unresolved == 1; held == 2; };
        step reconcile("r", Settlement {lease: assigned("writer", Job.candidate, 1, 3), units: 0});
        expect { held == 0; spent == 0; stage == Stage.canceled; }
    }

    scenario deadline {
        step open("r", example(Strategy.solo, 4), subject("p7"));
        step claim("r", "writer", Job.candidate, 0);
        step tick("r", 12);
        step submit("r", "writer", proof(1), 12) refused(closed);
        step claim("r", "writer", Job.candidate, 12) refused(closed);
        step reconcile("r", Settlement {lease: assigned("writer", Job.candidate, 1, 3), units: 2});
        expect { stage == Stage.timedOut; metrics.completed == 0; metrics.spent == 2; }
    }
}
