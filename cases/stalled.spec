systems 2

/// One worker keeps its question and learns nothing more. The parent ends the search.
system StalledSearch {
    part board: agentic-sdk::Coordinator {};

    event Opened { run: agentic-sdk::RunId; plan: agentic-sdk::Plan; target: agentic-sdk::CheckInvocation; }
    event Claimed { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; job: agentic-sdk::Job; at: agentic-sdk::TeamTick; }
    event Submitted { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; report: agentic-sdk::TeamReport; at: agentic-sdk::TeamTick; }
    event Found { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; lease: agentic-sdk::TeamLease; topic: agentic-sdk::Topic; at: agentic-sdk::TeamTick; }
    event Extended { run: agentic-sdk::RunId; owner: agentic-sdk::MemberId; lease: agentic-sdk::TeamLease; at: agentic-sdk::TeamTick; }
    event Advanced { run: agentic-sdk::RunId; at: agentic-sdk::TeamTick; }
    event Halted { run: agentic-sdk::RunId; }
    event Settled { run: agentic-sdk::RunId; value: agentic-sdk::TeamSettlement; }

    deliver {
        Opened: [board.open];
        Claimed: [board.claim];
        Submitted: [board.submit];
        Found: [board.propose];
        Extended: [board.renew];
        Advanced: [board.tick];
        Halted: [board.halt];
        Settled: [board.reconcile];
    }

    let claims: List<agentic-sdk::TeamLease> = parts.board.claims;

    operation start() {
        emit Opened {run: "r", plan: team::exploring(team::seeds([team::rule()]), 1, 2, 20), target: team::subject("p7")};
        emit Claimed {run: "r", owner: "writer", job: agentic-sdk::Job.candidate, at: 0};
        emit Submitted {run: "r", owner: "writer", report: team::passed(), at: 0};
        emit Claimed {run: "r", owner: "one", job: agentic-sdk::Job.question(team::rule()), at: 0};
        emit Found {run: "r", owner: "one", lease: team::asked("one", team::rule(), 2, 10), topic: team::caller("billing"), at: 0};
        update {};
    }

    operation wait(at: agentic-sdk::TeamTick) {
        emit Advanced {run: "r", at: at};
        update {};
    }

    operation extend() {
        require len(claims) == 1 else idle;
        emit Extended {run: "r", owner: "one", lease: claims[0], at: parts.board.clock};
        update {};
    }

    operation halt() {
        emit Halted {run: "r"};
        update {};
    }

    operation settle() {
        require len(parts.board.lost) == 1 else idle;
        emit Settled {run: "r", value: agentic-sdk::TeamSettlement {lease: parts.board.lost[0], units: 1}};
        update {};
    }

    scenario renewedAndHalted {
        step start();
        step board.context(run: "r", owner: "one", at: 0) expect { result.unread == [team::caller("billing")]; result.tier == agentic-sdk::Tier.small; };
        step wait(9);
        step extend();
        step wait(18);
        step extend();
        step wait(25);
        step halt();
        step settle();
        step board.measurements(run: "r") expect {
            result.stage == agentic-sdk::TeamStage.stalled; result.unread == 1; result.spent == 2; result.held == 0; result.elapsed == 25;
        };
        expect { len(claims) == 0; }
    }
}

instance stalled {
    system: StalledSearch;
}
