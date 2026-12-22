systems 2

use team;
use agents;

/// One worker keeps its question and learns nothing more. The parent ends the search.
system StalledSearch {
    part board: team::Coordinator {};

    event Opened { run: agents::RunId; plan: team::Plan; target: agents::CheckInvocation; }
    event Claimed { run: agents::RunId; owner: team::MemberId; job: team::Job; at: team::Tick; }
    event Submitted { run: agents::RunId; owner: team::MemberId; report: team::Report; at: team::Tick; }
    event Found { run: agents::RunId; owner: team::MemberId; lease: team::Lease; topic: team::Topic; at: team::Tick; }
    event Extended { run: agents::RunId; owner: team::MemberId; lease: team::Lease; at: team::Tick; }
    event Advanced { run: agents::RunId; at: team::Tick; }
    event Halted { run: agents::RunId; }
    event Settled { run: agents::RunId; value: team::Settlement; }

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

    let claims: List<team::Lease> = parts.board.claims;

    operation start() {
        emit Opened {run: "r", plan: team::exploring(team::seeds([team::rule()]), 1, 2, 20), target: team::subject("p7")};
        emit Claimed {run: "r", owner: "writer", job: team::Job.candidate, at: 0};
        emit Submitted {run: "r", owner: "writer", report: team::passed(), at: 0};
        emit Claimed {run: "r", owner: "one", job: team::Job.question(team::rule()), at: 0};
        emit Found {run: "r", owner: "one", lease: team::asked("one", team::rule(), 2, 10), topic: team::caller("billing"), at: 0};
        update {};
    }

    operation wait(at: team::Tick) {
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
        emit Settled {run: "r", value: team::Settlement {lease: parts.board.lost[0], units: 1}};
        update {};
    }

    scenario renewedAndHalted {
        step start();
        step board.context(run: "r", owner: "one", at: 0) expect { result.unread == [team::caller("billing")]; result.tier == team::Tier.small; };
        step wait(9);
        step extend();
        step wait(18);
        step extend();
        step wait(25);
        step halt();
        step settle();
        step board.measurements(run: "r") expect {
            result.stage == team::Stage.stalled; result.unread == 1; result.spent == 2; result.held == 0; result.elapsed == 25;
        };
        expect { len(claims) == 0; }
    }
}

instance stalled {
    system: StalledSearch;
}
