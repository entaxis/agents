systems 2

package preview;

enum Investigator { first, second, third }
enum Finding { clear, changes }
enum Tier { small, large }
enum Phase { running, settling, stopped, stalled, exhausted, incomplete, changes, ready }

/// One question about one immutable source revision. The key names the subject, so two workers
/// that discover the same subject propose the same item.
struct Item {
    key: String;
    depth: Int;
    needs: List<String>;
}

struct Claim {
    key: String;
    owner: Investigator;
    epoch: Int;
    tier: Tier;
    renewals: Int;
    expires: Time;
}

struct Evidence {
    key: String;
    owner: Investigator;
    finding: Finding;
    units: Int;
}

fn price(tier: Tier) -> Int {
    match tier {
        Tier.small => 1,
        Tier.large => 4,
    }
}

fn hold(claims: List<Claim>) -> Int {
    sum(map(claims, |c| price(c.tier)))
}

/// A read-only investigation whose work list grows while it runs. The host authenticates the
/// worker and supplies its name. Only the integrator may use the resulting evidence.
system Swarm {
    params {
        duration: Duration = 10;
        stall: Duration = 25;
        parallelism: Int = 2;
        maxItems: Int = 5;
        maxDepth: Int = 2;
        tries: Int = 2;
        renewals: Int = 2;
        budget: Int = 12;
    }

    state {
        items: List<Item> = [];
        claims: List<Claim> = [];
        lost: List<Claim> = [];
        reports: List<Evidence> = [];
        attempts: List<String> = [];
        skipped: List<String> = [];
        settled: Int = 0;
        progress: Time? = null;
        stopped: Bool = false;
        stalled: Bool = false;
    }

    let keys: List<String> = map(state.items, |i| i.key);
    let done: List<String> = map(state.reports, |r| r.key);
    let spent: Int = state.settled + sum(map(state.reports, |r| r.units));
    let held = hold(state.claims) + hold(state.lost);
    let open = filter(state.items, |i| !contains(done, i.key));
    let affordable = filter(open, |i| {
        let tried = count(state.attempts, |k| k == i.key);
        tried < params.tries && spent + held + price(if tried == 0 { Tier.small } else { Tier.large }) <= params.budget
    });
    /// Only the holder of a live claim can propose work. Without a claim the list cannot grow.
    let quiet = len(state.claims) == 0;
    let phase = if state.stopped { if state.stalled { Phase.stalled } else { Phase.stopped } }
        else if !quiet { Phase.running }
        else if len(state.lost) > 0 { Phase.settling }
        else if len(affordable) > 0 || len(state.items) == 0 { Phase.running }
        else if len(open) > 0 { Phase.exhausted }
        else if len(state.skipped) > 0 { Phase.incomplete }
        else if any(state.reports, |r| r.finding == Finding.changes) { Phase.changes }
        else { Phase.ready };

    invariant len(set(keys)) == len(keys) && len(keys) <= params.maxItems;
    invariant all(state.items, |i| i.depth <= params.maxDepth && all(i.needs, |n| contains(keys, n) && n != i.key));
    invariant len(state.claims) <= params.parallelism;
    invariant len(set(map(state.claims, |c| c.key))) == len(state.claims);
    invariant len(set(map(state.claims, |c| c.owner))) == len(state.claims);
    invariant len(set(done)) == len(done) && all(done, |k| contains(keys, k));
    invariant all(state.claims, |c| !contains(done, c.key));
    invariant spent + held <= params.budget;
    invariant !state.stopped || quiet;
    invariant phase != Phase.ready || len(open) == 0 && held == 0 && len(state.skipped) == 0;

    /// The lead seeds the first questions. An item can only wait for an item that already exists,
    /// so the waits never form a cycle.
    operation seed(key: String, needs: List<String>) {
        require !state.stopped else stopped;
        require len(state.attempts) == 0 else started;
        require !contains(keys, key) else known;
        require all(needs, |n| contains(keys, n)) else unknown-need;
        require len(keys) < params.maxItems else full;
        update { items: append(state.items, Item {key: key, depth: 0, needs: needs}), progress: now };
    }

    /// The first attempt uses a small model. An item whose first worker was lost gets a large one.
    operation claim(owner: Investigator, key: String) {
        require !state.stopped else stopped;
        let selected = filter(state.items, |i| i.key == key);
        require len(selected) == 1 else unknown-item;
        require !contains(done, key) else already-answered;
        require all(state.claims, |c| c.key != key) else claimed;
        require all(state.claims, |c| c.owner != owner) else busy;
        require all(selected[0].needs, |n| contains(done, n)) else waiting;
        require len(state.claims) < params.parallelism else crowded;
        let tried = count(state.attempts, |k| k == key);
        require tried < params.tries else exhausted;
        let tier = if tried == 0 { Tier.small } else { Tier.large };
        require spent + held + price(tier) <= params.budget else over-budget;
        update {
            attempts: append(state.attempts, key),
            claims: append(state.claims, Claim {
                key: key, owner: owner, epoch: len(state.attempts) + 1, tier: tier,
                renewals: 0, expires: now + params.duration,
            }),
        };
    }

    /// A slow worker keeps its item a bounded number of times. Renewal is no progress.
    operation renew(owner: Investigator, epoch: Int) {
        let mine = filter(state.claims, |c| c.owner == owner && c.epoch == epoch && c.expires > now);
        require len(mine) == 1 else stale-claim;
        require mine[0].renewals < params.renewals else no-renewals;
        update {
            claims: map(state.claims, |c| if c.epoch == epoch {
                Claim {key: c.key, owner: c.owner, epoch: c.epoch, tier: c.tier, renewals: c.renewals + 1, expires: now + params.duration}
            } else { c }),
        };
    }

    /// A known subject adds nothing. One that exceeds a limit is recorded, because the
    /// result must say what nobody looked at.
    operation propose(owner: Investigator, epoch: Int, key: String) {
        let mine = filter(state.claims, |c| c.owner == owner && c.epoch == epoch && c.expires > now);
        require len(mine) == 1 else stale-claim;
        let parent = filter(state.items, |i| i.key == mine[0].key)[0];
        let known = contains(keys, key) || contains(state.skipped, key);
        let fits = parent.depth < params.maxDepth && len(keys) < params.maxItems;
        update {
            items: if known || !fits { state.items } else { append(state.items, Item {key: key, depth: parent.depth + 1, needs: []}) },
            skipped: if known || fits { state.skipped } else { append(state.skipped, key) },
            progress: if known { state.progress } else { now },
        };
    }

    operation report(owner: Investigator, epoch: Int, finding: Finding, units: Int) {
        let mine = filter(state.claims, |c| c.owner == owner && c.epoch == epoch && c.expires > now);
        require len(mine) == 1 else stale-claim;
        require units >= 0 && units <= price(mine[0].tier) else over-budget;
        update {
            claims: filter(state.claims, |c| c.epoch != epoch),
            reports: append(state.reports, Evidence {key: mine[0].key, owner: owner, finding: finding, units: units}),
            progress: now,
        };
    }

    /// Expiry frees the place at once. The money stays reserved until the charge is known.
    operation expire() {
        update {
            claims: filter(state.claims, |c| c.expires > now),
            lost: state.lost + filter(state.claims, |c| c.expires <= now),
        };
    }

    operation settle(epoch: Int, units: Int) {
        let selected = filter(state.lost, |c| c.epoch == epoch);
        require len(selected) == 1 else unknown-claim;
        require units >= 0 && units <= price(selected[0].tier) else over-budget;
        update { lost: filter(state.lost, |c| c.epoch != epoch), settled: state.settled + units };
    }

    /// Workers can be alive and still learn nothing. Only new items and answers count.
    operation halt() {
        require !state.stopped && len(state.claims) > 0 else idle;
        require state.progress != null && state.progress + params.stall <= now else progressing;
        update { stopped: true, stalled: true, claims: [], lost: state.lost + state.claims };
    }

    operation cancel() {
        require !state.stopped && (phase == Phase.running || phase == Phase.settling) else finished;
        update { stopped: true, claims: [], lost: state.lost + state.claims };
    }

    query board() -> String {
        "Swarm  /  " + str(len(done)) + " of " + str(len(keys)) + " questions answered\n"
            + "  Working   " + str(len(state.claims)) + " of " + str(params.parallelism) + "\n"
            + "  Units     " + str(spent) + " spent, " + str(held) + " held, " + str(params.budget) + " allowed\n"
            + "  Not read  " + str(len(state.skipped)) + "\n"
            + (match phase {
                Phase.running => "In progress",
                Phase.settling => "Waiting for charges",
                Phase.stopped => "Cancelled",
                Phase.stalled => "Stopped, no progress",
                Phase.exhausted => "Attempts or budget used up",
                Phase.incomplete => "Incomplete, some subjects were not read",
                Phase.changes => "Changes requested",
                Phase.ready => "Ready for integration",
            }) + "\n"
    }

    /// Reading the retry rule reveals two callers. Both workers find the same one.
    scenario discover {
        step seed("rule:retry", []);
        step seed("tests:retry", []);
        step seed("summary", ["rule:retry", "tests:retry"]);
        step claim(Investigator.first, "rule:retry");
        step claim(Investigator.second, "tests:retry");
        step claim(Investigator.third, "summary") refused(waiting);
        step propose(Investigator.first, 1, "caller:billing");
        step propose(Investigator.second, 2, "caller:billing");
        step propose(Investigator.first, 1, "caller:search");
        step board() expect { len(state.items) == 5; len(state.skipped) == 0; };
        step report(Investigator.first, 1, Finding.clear, 1);
        step report(Investigator.second, 2, Finding.clear, 1);
        step claim(Investigator.first, "caller:billing");
        step claim(Investigator.third, "caller:search");
        step report(Investigator.first, 3, Finding.clear, 1);
        step report(Investigator.third, 4, Finding.clear, 1);
        step claim(Investigator.second, "summary");
        step report(Investigator.second, 5, Finding.clear, 1);
        step cancel() refused(finished);
        step board();
        expect { phase == Phase.ready; spent == 5; held == 0; }
    }

    /// A lost worker is replaced by a larger model. Its late answer loses, its charge counts.
    scenario reassign {
        step seed("rule:retry", []);
        step claim(Investigator.first, "rule:retry");
        step claim(Investigator.second, "rule:retry") refused(claimed);
        step renew(Investigator.first, 1) at 8;
        step report(Investigator.first, 1, Finding.clear, 1) at 18 refused(stale-claim);
        step expire();
        step board() expect { phase == Phase.settling; held == 1; };
        step claim(Investigator.second, "rule:retry");
        step report(Investigator.first, 1, Finding.clear, 1) refused(stale-claim);
        step report(Investigator.second, 2, Finding.changes, 3);
        step settle(1, 1);
        step settle(1, 1) refused(unknown-claim);
        step board();
        expect { phase == Phase.changes; spent == 4; held == 0; }
    }

    /// The limit holds, and the result says that one caller was not read.
    scenario bounded {
        given { params: {maxItems: 2} }
        step seed("rule:retry", []);
        step claim(Investigator.first, "rule:retry");
        step propose(Investigator.first, 1, "caller:billing");
        step propose(Investigator.first, 1, "caller:search");
        step propose(Investigator.first, 1, "caller:search");
        step report(Investigator.first, 1, Finding.clear, 1);
        step claim(Investigator.second, "caller:billing");
        step report(Investigator.second, 2, Finding.clear, 1);
        step board();
        expect { phase == Phase.incomplete; state.skipped == ["caller:search"]; }
    }

    scenario exhausted {
        given { params: {budget: 2} }
        step seed("rule:retry", []);
        step claim(Investigator.first, "rule:retry");
        step expire() at 10;
        step claim(Investigator.second, "rule:retry") refused(over-budget);
        step settle(1, 1);
        step board();
        expect { phase == Phase.exhausted; spent == 1; }
    }

    /// The worker keeps renewing and never adds an item or an answer.
    scenario stalled {
        step seed("rule:retry", []);
        step claim(Investigator.first, "rule:retry");
        step renew(Investigator.first, 1) at 9;
        step halt() refused(progressing);
        step renew(Investigator.first, 1) at 18;
        step renew(Investigator.first, 1) at 25 refused(no-renewals);
        step halt();
        step report(Investigator.first, 1, Finding.clear, 1) refused(stale-claim);
        step board();
        expect { phase == Phase.stalled; held == 1; }
    }

    scenario cancelled {
        step seed("rule:retry", []);
        step claim(Investigator.first, "rule:retry");
        step cancel();
        step report(Investigator.first, 1, Finding.clear, 1) refused(stale-claim);
        step claim(Investigator.second, "rule:retry") refused(stopped);
        step settle(1, 0);
        step board();
        expect { phase == Phase.stopped; held == 0; }
    }
}
