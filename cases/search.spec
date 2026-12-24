systems 2

package team;

use agentic-sdk;

fn rule() -> agentic-sdk::Topic {
    agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.policy, subject: "retry.go"}
}

fn tests() -> agentic-sdk::Topic {
    agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.regression, subject: "retry_test.go"}
}

fn summary() -> agentic-sdk::Topic {
    agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.policy, subject: "summary"}
}

fn caller(name: String) -> agentic-sdk::Topic {
    agentic-sdk::Topic {aspect: agentic-sdk::TeamAspect.caller, subject: name}
}

fn seeds(topics: List<agentic-sdk::Topic>) -> List<agentic-sdk::Seed> {
    map(topics, |t| agentic-sdk::Seed {topic: t, needs: []})
}

fn bounds(first: List<agentic-sdk::Seed>, questions: Int, depth: Int) -> agentic-sdk::PlanSearch {
    agentic-sdk::PlanSearch {first: first, questions: questions, depth: depth, tries: 2, renewals: 2, patience: 25, retry: 4}
}

fn searching(search: agentic-sdk::PlanSearch?, strategy: agentic-sdk::Strategy, budget: agentic-sdk::TeamUnits) -> agentic-sdk::Plan {
    agentic-sdk::Plan {revision: 1, strategy: strategy, members: roster(), parallel: 2, attempts: 12, duration: 60, lease: 10,
        budget: budget, reserve: 1, search: search}
}

fn exploring(first: List<agentic-sdk::Seed>, questions: Int, depth: Int, budget: agentic-sdk::TeamUnits) -> agentic-sdk::Plan {
    searching(bounds(first, questions, depth), agentic-sdk::Strategy.swarm, budget)
}

fn passed() -> agentic-sdk::TeamReport {
    agentic-sdk::TeamReport {lease: assigned("writer", agentic-sdk::Job.candidate, 1, 10), finding: agentic-sdk::Finding.checked(agentic-sdk::run_checks(subject("p7"))), units: 1}
}

fn asked(owner: agentic-sdk::MemberId, topic: agentic-sdk::Topic, epoch: Int, expires: agentic-sdk::TeamTick) -> agentic-sdk::TeamLease {
    assigned(owner, agentic-sdk::Job.question(topic), epoch, expires)
}

fn answered(lease: agentic-sdk::TeamLease, verdict: agentic-sdk::TeamVerdict, units: agentic-sdk::TeamUnits) -> agentic-sdk::TeamReport {
    agentic-sdk::TeamReport {lease: lease, finding: agentic-sdk::Finding.reviewed(agentic-sdk::TeamReview {artifact: subject("p7").target, verdict: verdict}), units: units}
}

extend system Coordinator {
    /// Two workers find the billing caller. The board asks about it once.
    scenario foundTwice {
        step open("r", exploring([agentic-sdk::Seed {topic: rule(), needs: []}, agentic-sdk::Seed {topic: tests(), needs: []},
            agentic-sdk::Seed {topic: summary(), needs: [rule(), tests()]}], 20, 2, 20), subject("p7"));
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0) refused(unavailable);
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step claim("r", "two", agentic-sdk::Job.question(tests()), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 0);
        step propose("r", "two", asked("two", tests(), 3, 10), caller("billing"), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("search"), 0);
        step context("r", "one", 0) expect {
            result.job == agentic-sdk::Job.question(rule()); result.tier == agentic-sdk::Tier.small; result.evidence == [];
            result.known == [rule(), tests(), summary(), caller("billing"), caller("search")];
        };
        step expect {
            state.questions[3] == agentic-sdk::Question {topic: caller("billing"), needs: [], depth: 1, source: 2};
            len(state.questions) == 5; metrics.total == 7; metrics.unread == 0;
        };
        step submit("r", "one", answered(asked("one", rule(), 2, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "one", agentic-sdk::Job.question(summary()), 0) refused(unavailable);
        step submit("r", "two", answered(asked("two", tests(), 3, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "review", agentic-sdk::Job.review, 0) refused(unavailable);
        step claim("r", "three", agentic-sdk::Job.question(summary()), 0);
        step context("r", "three", 0) expect { len(result.evidence) == 2; };
        step claim("r", "one", agentic-sdk::Job.question(caller("billing")), 0);
        step submit("r", "three", answered(asked("three", summary(), 4, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step submit("r", "one", answered(asked("one", caller("billing"), 5, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "two", agentic-sdk::Job.question(caller("search")), 0);
        step submit("r", "two", answered(asked("two", caller("search"), 6, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "review", agentic-sdk::Job.review, 0);
        step context("r", "review", 0) expect { len(result.evidence) == 6; };
        step propose("r", "review", assigned("review", agentic-sdk::Job.review, 7, 10), caller("late"), 0) refused(denied);
        step submit("r", "review", answered(assigned("review", agentic-sdk::Job.review, 7, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step cancel("r") refused(closed);
        expect { stage == agentic-sdk::TeamStage.ready; spent == 7; held == 0; metrics.completed == 7; }
    }

    /// The second worker gets the large model. The first one's answer and its repeat both lose.
    scenario staleClaim {
        step open("r", exploring(seeds([rule()]), 20, 2, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step tick("r", 8);
        step renew("r", "one", asked("one", rule(), 2, 10), 8);
        step renew("r", "one", asked("one", rule(), 2, 10), 8) refused(stale);
        step submit("r", "one", answered(asked("one", rule(), 2, 10), agentic-sdk::TeamVerdict.accept, 1), 8) refused(stale);
        step work("r", "one", 8) expect { result.lease == asked("one", rule(), 2, 18); };
        step tick("r", 18);
        step renew("r", "one", asked("one", rule(), 2, 18), 18) refused(stale);
        step propose("r", "one", asked("one", rule(), 2, 18), caller("billing"), 18) refused(stale);
        step submit("r", "one", answered(asked("one", rule(), 2, 18), agentic-sdk::TeamVerdict.accept, 1), 18) refused(stale);
        step expect { stage == agentic-sdk::TeamStage.reconciling; held == 1; metrics.expired == 1; };
        step claim("r", "two", agentic-sdk::Job.question(rule()), 18);
        step context("r", "two", 18) expect { result.tier == agentic-sdk::Tier.large; };
        step expect { held == 5; };
        step submit("r", "one", answered(asked("one", rule(), 2, 18), agentic-sdk::TeamVerdict.accept, 1), 18) refused(stale);
        step submit("r", "one", answered(asked("two", rule(), 3, 28), agentic-sdk::TeamVerdict.accept, 1), 18) refused(denied);
        step submit("r", "two", answered(asked("two", rule(), 3, 28), agentic-sdk::TeamVerdict.changes, 5), 18) refused(over-budget);
        step submit("r", "two", answered(asked("two", rule(), 3, 28), agentic-sdk::TeamVerdict.changes, 3), 18);
        step submit("r", "two", answered(asked("two", rule(), 3, 28), agentic-sdk::TeamVerdict.changes, 3), 18);
        step submit("r", "two", answered(asked("two", rule(), 3, 28), agentic-sdk::TeamVerdict.accept, 3), 18) refused(conflict);
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("one", rule(), 2, 18), units: 2}) refused(over-budget);
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("one", rule(), 2, 18), units: 1});
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("one", rule(), 2, 18), units: 1});
        step claim("r", "review", agentic-sdk::Job.review, 18);
        step submit("r", "review", answered(assigned("review", agentic-sdk::Job.review, 4, 28), agentic-sdk::TeamVerdict.accept, 1), 18);
        expect { stage == agentic-sdk::TeamStage.blocked; spent == 6; held == 0; metrics.attempts == 4; }
    }

    /// Beyond the item limit a caller is named as unread. The board cannot become ready.
    scenario itemLimit {
        step open("r", exploring(seeds([rule()]), 2, 2, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("search"), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("search"), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("mail"), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("audit"), 0) refused(full);
        step submit("r", "one", answered(asked("one", rule(), 2, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "one", agentic-sdk::Job.question(caller("search")), 0) refused(unavailable);
        step claim("r", "one", agentic-sdk::Job.question(caller("billing")), 0);
        step submit("r", "one", answered(asked("one", caller("billing"), 3, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "review", agentic-sdk::Job.review, 0) refused(unavailable);
        step tick("r", 1) refused(closed);
        expect { stage == agentic-sdk::TeamStage.incomplete; state.unread == [caller("search"), caller("mail")]; metrics.unread == 2; spent == 3; }
    }

    /// The depth limit depends on the path. A shorter path puts an unread caller on the board.
    scenario shorterPath {
        step open("r", exploring(seeds([rule(), tests()]), 20, 1, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step claim("r", "two", agentic-sdk::Job.question(tests()), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 0);
        step submit("r", "one", answered(asked("one", rule(), 2, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "one", agentic-sdk::Job.question(caller("billing")), 0);
        step propose("r", "one", asked("one", caller("billing"), 4, 10), caller("search"), 0);
        step expect { state.unread == [caller("search")]; len(topics) == 3; };
        step propose("r", "two", asked("two", tests(), 3, 10), caller("search"), 0);
        step expect { state.unread == []; state.questions[3].depth == 1; };
        step submit("r", "one", answered(asked("one", caller("billing"), 4, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step submit("r", "two", answered(asked("two", tests(), 3, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "two", agentic-sdk::Job.question(caller("search")), 0);
        step submit("r", "two", answered(asked("two", caller("search"), 5, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "review", agentic-sdk::Job.review, 0);
        step submit("r", "review", answered(assigned("review", agentic-sdk::Job.review, 6, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        expect { stage == agentic-sdk::TeamStage.ready; spent == 6; }
    }

    /// A long path finds the billing caller before a short one. The short one counts, also for what the billing caller led to.
    scenario shorterPathLater {
        step open("r", exploring(seeds([rule(), tests()]), 20, 3, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step claim("r", "two", agentic-sdk::Job.question(tests()), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("audit"), 0);
        step submit("r", "one", answered(asked("one", rule(), 2, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "one", agentic-sdk::Job.question(caller("audit")), 0);
        step propose("r", "one", asked("one", caller("audit"), 4, 10), caller("billing"), 0);
        step submit("r", "one", answered(asked("one", caller("audit"), 4, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "one", agentic-sdk::Job.question(caller("billing")), 0);
        step propose("r", "one", asked("one", caller("billing"), 5, 10), caller("search"), 0);
        step submit("r", "one", answered(asked("one", caller("billing"), 5, 10), agentic-sdk::TeamVerdict.accept, 1), 0);
        step claim("r", "one", agentic-sdk::Job.question(caller("search")), 0);
        step expect { map(state.questions, |q| q.depth) == [0, 0, 1, 2, 3]; };
        step propose("r", "two", asked("two", tests(), 3, 10), caller("billing"), 0);
        step expect { map(state.questions, |q| q.depth) == [0, 0, 1, 1, 2]; len(topics) == 5; };
        step propose("r", "two", asked("two", tests(), 3, 10), caller("audit"), 0);
        step expect { map(state.questions, |q| q.depth) == [0, 0, 1, 1, 2]; };
        step propose("r", "one", asked("one", caller("search"), 6, 10), caller("mail"), 0);
        expect { state.unread == []; state.questions[5].depth == 3; }
    }

    /// Two lost workers use up a question. The other question is still answered.
    scenario twoTries {
        step open("r", exploring(seeds([rule(), tests()]), 20, 2, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step tick("r", 10);
        step claim("r", "two", agentic-sdk::Job.question(rule()), 10);
        step tick("r", 20);
        step claim("r", "three", agentic-sdk::Job.question(rule()), 20) refused(exhausted);
        step claim("r", "three", agentic-sdk::Job.question(tests()), 20);
        step submit("r", "three", answered(asked("three", tests(), 4, 30), agentic-sdk::TeamVerdict.accept, 1), 20);
        step expect { stage == agentic-sdk::TeamStage.reconciling; held == 5; };
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("one", rule(), 2, 10), units: 1});
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("two", rule(), 3, 20), units: 4});
        step claim("r", "review", agentic-sdk::Job.review, 20) refused(unavailable);
        expect { stage == agentic-sdk::TeamStage.exhausted; metrics.completed == 2; spent == 7; held == 0; }
    }

    /// The small attempt fits the budget and the large one does not.
    scenario noMoney {
        step open("r", exploring(seeds([rule()]), 20, 2, 5), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step tick("r", 10);
        step claim("r", "two", agentic-sdk::Job.question(rule()), 10) refused(exhausted);
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("one", rule(), 2, 10), units: 1});
        step claim("r", "two", agentic-sdk::Job.question(rule()), 10) refused(exhausted);
        expect { stage == agentic-sdk::TeamStage.exhausted; spent == 2; held == 0; }
    }

    /// Renewals and known subjects are no progress. A new caller is.
    scenario noProgress {
        step open("r", exploring(seeds([rule()]), 20, 2, 20), subject("p7"));
        step halt("r") refused(idle);
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step tick("r", 5);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 5);
        step expect { state.progress == 5; };
        step tick("r", 9);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 9);
        step renew("r", "one", asked("one", rule(), 2, 10), 9);
        step tick("r", 18);
        step renew("r", "one", asked("one", rule(), 2, 19), 18);
        step tick("r", 27);
        step renew("r", "one", asked("one", rule(), 2, 28), 27) refused(exhausted);
        step submit("r", "one", answered(asked("one", rule(), 2, 28), agentic-sdk::TeamVerdict.accept, 1), 27);
        step claim("r", "two", agentic-sdk::Job.question(caller("billing")), 27);
        step tick("r", 36);
        step renew("r", "two", asked("two", caller("billing"), 3, 37), 36);
        step tick("r", 45);
        step renew("r", "two", asked("two", caller("billing"), 3, 46), 45);
        step tick("r", 51);
        step halt("r") refused(progressing);
        step tick("r", 52);
        step halt("other") refused(denied);
        step halt("r");
        step submit("r", "two", answered(asked("two", caller("billing"), 3, 55), agentic-sdk::TeamVerdict.accept, 1), 52) refused(closed);
        step halt("r") refused(closed);
        step expect { held == 1; metrics.unresolved == 1; };
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("two", caller("billing"), 3, 55), units: 0});
        expect { stage == agentic-sdk::TeamStage.stalled; held == 0; spent == 2; metrics.expired == 0; }
    }

    /// The parent stops the run while a worker holds a question it has already extended.
    scenario cancelSearch {
        step open("r", exploring(seeds([rule()]), 1, 2, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("billing"), 0);
        step cancel("r");
        step propose("r", "one", asked("one", rule(), 2, 10), caller("search"), 0) refused(closed);
        step renew("r", "one", asked("one", rule(), 2, 10), 0) refused(closed);
        step submit("r", "one", answered(asked("one", rule(), 2, 10), agentic-sdk::TeamVerdict.accept, 1), 0) refused(closed);
        step context("r", "one", 0) refused(closed);
        step claim("r", "two", agentic-sdk::Job.question(rule()), 0) refused(closed);
        step expect { held == 1; metrics.unread == 1; };
        step reconcile("r", agentic-sdk::TeamSettlement {lease: asked("one", rule(), 2, 10), units: 1});
        expect { stage == agentic-sdk::TeamStage.canceled; held == 0; spent == 2; }
    }

    scenario foreignSearch {
        step open("r", exploring(seeds([rule()]), 20, 2, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step propose("r", "writer", assigned("writer", agentic-sdk::Job.candidate, 1, 10), caller("billing"), 0) refused(denied);
        step renew("r", "writer", assigned("writer", agentic-sdk::Job.candidate, 1, 10), 0) refused(denied);
        step submit("r", "writer", passed(), 0);
        step claim("r", "writer", agentic-sdk::Job.question(rule()), 0) refused(denied);
        step claim("r", "one", agentic-sdk::Job.question(caller("billing")), 0) refused(unavailable);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0);
        step propose("other", "one", asked("one", rule(), 2, 10), caller("billing"), 0) refused(denied);
        step propose("r", "two", asked("one", rule(), 2, 10), caller("billing"), 0) refused(denied);
        step propose("r", "one", asked("one", rule(), 3, 10), caller("billing"), 0) refused(stale);
        step propose("r", "one", asked("one", rule(), 2, 10), caller("../billing"), 0) refused(invalid);
        step renew("other", "one", asked("one", rule(), 2, 10), 0) refused(denied);
        step renew("r", "two", asked("one", rule(), 2, 10), 0) refused(denied);
        step context("other", "one", 0) refused(denied);
        step context("r", "two", 0) refused(unavailable);
        step submit("r", "one", agentic-sdk::TeamReport {lease: asked("one", rule(), 2, 10), units: 1,
            finding: agentic-sdk::Finding.reviewed(agentic-sdk::TeamReview {artifact: subject("p8").target, verdict: agentic-sdk::TeamVerdict.accept})}, 0) refused(mismatch);
        step submit("r", "one", agentic-sdk::TeamReport {lease: asked("one", rule(), 2, 10), units: 1,
            finding: agentic-sdk::Finding.checked(agentic-sdk::run_checks(subject("p7")))}, 0) refused(mismatch);
        expect { len(topics) == 1; metrics.active == 1; spent == 1; }
    }

    /// Both the strategy and the limits must ask for a search. Plans without one stay closed.
    scenario optIn {
        step open("r", searching(null, agentic-sdk::Strategy.swarm, 20), subject("p7")) refused(invalid-plan);
        step open("r", searching(bounds(seeds([rule()]), 20, 2), agentic-sdk::Strategy.solo, 20), subject("p7")) refused(invalid-plan);
        step open("r", searching(bounds(seeds([rule()]), 20, 2), agentic-sdk::Strategy.reviewed, 20), subject("p7")) refused(invalid-plan);
        step open("r", exploring([], 20, 2, 20), subject("p7")) refused(invalid-plan);
        step open("r", exploring(seeds([rule(), rule()]), 20, 2, 20), subject("p7")) refused(invalid-plan);
        step open("r", exploring(seeds([rule(), tests()]), 1, 2, 20), subject("p7")) refused(invalid-plan);
        step open("r", exploring([agentic-sdk::Seed {topic: summary(), needs: [rule()]}, agentic-sdk::Seed {topic: rule(), needs: []}], 20, 2, 20), subject("p7")) refused(invalid-plan);
        step open("r", exploring([agentic-sdk::Seed {topic: rule(), needs: [rule()]}], 20, 2, 20), subject("p7")) refused(invalid-plan);
        step open("r", exploring(seeds([rule()]), 20, 2, 3), subject("p7")) refused(invalid-plan);
        step open("r", searching(null, agentic-sdk::Strategy.reviewed, 20), subject("p7"));
        step claim("r", "writer", agentic-sdk::Job.candidate, 0);
        step context("r", "writer", 0) refused(unavailable);
        step renew("r", "writer", assigned("writer", agentic-sdk::Job.candidate, 1, 10), 0) refused(denied);
        step propose("r", "writer", assigned("writer", agentic-sdk::Job.candidate, 1, 10), rule(), 0) refused(denied);
        step halt("r") refused(closed);
        step submit("r", "writer", passed(), 0);
        step claim("r", "one", agentic-sdk::Job.question(rule()), 0) refused(denied);
        expect { len(board) == 2; len(topics) == 0; metrics.unread == 0; }
    }
}
