systems 2

package preview;

enum Work { retryRule, callSites, regression }
enum Investigator { first, second, third }
enum Finding { clear, changes }

struct Lease {
    owner: Investigator;
    work: Work;
    epoch: Int;
    expires: Time;
}

struct Evidence {
    work: Work;
    owner: Investigator;
    finding: Finding;
}

/// A bounded investigation for one immutable source revision. Claims consume one attempt.
/// The host authenticates the worker. Only the integrator may use the resulting evidence.
system ReviewBoard {
    params {
        duration: Duration = 10;
        maxAttempts: Int = 4;
        parallelism: Int = 2;
    }

    state {
        claims: List<Lease> = [];
        reports: List<Evidence> = [];
        attempts: Int = 0;
        cancelled: Bool = false;
    }

    let tasks = [Work.retryRule, Work.callSites, Work.regression];
    let complete = len(state.reports) == len(tasks);
    let clear = complete && all(state.reports, |r| r.finding == Finding.clear);
    invariant len(state.claims) <= params.parallelism;
    invariant len(state.claims) + len(state.reports) <= len(tasks);
    invariant len(set(map(state.claims, |c| c.work))) == len(state.claims);
    invariant len(set(map(state.claims, |c| c.owner))) == len(state.claims);
    invariant len(set(map(state.reports, |r| r.work))) == len(state.reports);
    invariant state.attempts <= params.maxAttempts;
    invariant !state.cancelled || len(state.claims) == 0;

    operation claim(owner: Investigator, work: Work) {
        require !state.cancelled else stopped;
        require state.attempts < params.maxAttempts else exhausted;
        require all(state.reports, |r| r.work != work) else already-reviewed;
        require all(state.claims, |c| c.work != work) else claimed;
        require all(state.claims, |c| c.owner != owner) else busy;
        require len(state.claims) < params.parallelism else full;
        update {
            attempts: state.attempts + 1,
            claims: append(state.claims, Lease {
                work: work, owner: owner, epoch: state.attempts + 1, expires: now + params.duration,
            }),
        };
    }

    // Only read-only work can be reassigned automatically. Reconcile any writes first.
    operation expire() {
        update { claims: filter(state.claims, |c| c.expires > now) };
    }

    operation report(owner: Investigator, work: Work, epoch: Int, finding: Finding) {
        require !state.cancelled else stopped;
        let matching = filter(state.claims, |c| c.work == work && c.owner == owner && c.epoch == epoch);
        require len(matching) == 1 else stale-claim;
        require matching[0].expires > now else expired;
        update {
            claims: filter(state.claims, |c| c.epoch != epoch),
            reports: append(state.reports, Evidence {work: work, owner: owner, finding: finding}),
        };
    }

    operation cancel() {
        require !complete else finished;
        update { cancelled: true, claims: [] };
    }

    query board() -> String {
        "Review  /  " + str(len(state.reports)) + " of " + str(len(tasks)) + " findings\n"
            + "  Claims    " + str(len(state.claims)) + " of " + str(params.parallelism) + "\n"
            + "  Attempts  " + str(state.attempts) + " of " + str(params.maxAttempts) + "\n"
            + (if state.cancelled { "Cancelled" } else if clear { "Ready for integration" }
                else if complete { "Changes requested" } else if len(state.claims) == 0 && state.attempts == params.maxAttempts {
                    "Budget exhausted"
                } else { "In progress" }) + "\n"
    }

    scenario reassign {
        step claim(Investigator.first, Work.retryRule);
        step claim(Investigator.second, Work.retryRule) refused(claimed);
        step claim(Investigator.second, Work.callSites);
        step claim(Investigator.third, Work.regression) refused(full);
        step board();
        step report(Investigator.second, Work.callSites, 2, Finding.clear) at 2;
        step claim(Investigator.third, Work.regression);
        step report(Investigator.first, Work.retryRule, 1, Finding.clear) at 10 refused(expired);
        step expire();
        step claim(Investigator.second, Work.retryRule);
        step board();
        step report(Investigator.first, Work.retryRule, 1, Finding.clear) refused(stale-claim);
        step report(Investigator.second, Work.retryRule, 4, Finding.changes);
        step report(Investigator.third, Work.regression, 3, Finding.clear);
        step board();
        expect { complete; !clear; state.attempts == 4; len(state.claims) == 0; }
    }

    scenario ready {
        step claim(Investigator.first, Work.retryRule);
        step claim(Investigator.second, Work.callSites);
        step report(Investigator.first, Work.retryRule, 1, Finding.clear);
        step claim(Investigator.third, Work.regression);
        step report(Investigator.third, Work.regression, 3, Finding.clear);
        step report(Investigator.second, Work.callSites, 2, Finding.clear);
        step claim(Investigator.first, Work.retryRule) refused(already-reviewed);
        step cancel() refused(finished);
        step board();
        expect { complete; clear; state.attempts == 3; }
    }

    scenario bounded {
        given { params: {maxAttempts: 1} }
        step claim(Investigator.first, Work.retryRule);
        step expire() at 12;
        step claim(Investigator.second, Work.retryRule) refused(exhausted);
        step board();
        expect { !complete; !clear; len(state.claims) == 0; }
    }

    scenario cancelled {
        step claim(Investigator.first, Work.retryRule);
        step cancel();
        step report(Investigator.first, Work.retryRule, 1, Finding.clear) refused(stopped);
        step claim(Investigator.first, Work.callSites) refused(stopped);
        step board();
        expect { !complete; state.cancelled; len(state.claims) == 0; }
    }
}
