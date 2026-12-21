systems 2

package harness;

use agents;

fn candidate(kind: Kind, mode: Mode, controls: List<Control>) -> Admission {
    Admission {mode: mode, adapter: Adapter {kind: kind, revision: 1, controls: controls}, model: "code", ceiling: 5, deadline: 9}
}

fn fixture(kind: Kind) -> Admission {
    candidate(kind, Mode.recorded, required())
}

fn key(handle: String) -> Lease {
    Lease {run: "r1", handle: handle, revision: 1}
}

fn check(run: agents::RunId) -> agents::CheckInvocation {
    agents::retryInvocation(run, 1, agents::PatchRef {id: "p7"}, agents::RetryRule.first503)
}

fn task() -> Work {
    Work {goal: "Review the retry rule.", target: check("r1").target}
}

fn signal(sequence: Int, used: Int, value: Signal) -> Report {
    Report {lease: key("session"), sequence: sequence, used: used, signal: value}
}

extend system Session {
    scenario oldAttachment {
        step select(fixture(Kind.codex), key("session"));
        step attach(key("session"), 1, 0);
        step send("r1", task(), 1);
        step disconnected(key("session"), 1);
        step attach(key("session"), 2, 0);
        step disconnected(key("session"), 1) refused(stale);
        step report(1, signal(1, 2, Signal.check(check("r1"))), 2) refused(stale);
        step report(2, signal(1, 2, Signal.check(check("r1"))), 2);
        step checked(key("session"), agents::runChecks(check("r1")), 3);
        step disconnected(key("session"), 2);
        step attach(key("session"), 2, 1) refused(stale);
        step attach(key("session"), 3, 1);
        step recover(key("another"), 3, 1) refused(foreign);
        step recover(key("session"), 2, 1) refused(stale);
        step recover(key("session"), 3, 2) refused(missing);
        step recover(key("session"), 3, 1);
        expect { state.connected; }
    }

    scenario refuseBeforeDisclosure {
        step select(candidate(Kind.codex, Mode.supervised, required()), key("session")) refused(unavailable);
        step select(candidate(Kind.claudeCode, Mode.recorded, [Control.interrupt]), key("session")) refused(missing-controls);
        step select(fixture(Kind.other("")), key("session")) refused(missing-controls);
        step send("r1", task(), 1) refused(closed);
        expect { plan == null; state.work == null; !active; }
    }

    scenario scope {
        step select(fixture(Kind.other("example")), key("session"));
        step attach(key("foreign"), 1, 0) refused(foreign);
        step attach(key("session"), 1, 0);
        step send("r1", task(), 1);
        step report(1, signal(2, 1, Signal.progress(Progress.started)), 2) refused(out-of-order);
        step report(1, signal(1, 1, Signal.progress(Progress.started)), 2);
        step report(1, signal(1, 2, Signal.progress(Progress.started)), 2) refused(conflict);
        step report(1, signal(2, 0, Signal.progress(Progress.started)), 2) refused(over-budget);
        step report(1, signal(2, 2, Signal.check(check("foreign"))), 3) refused(wrong-call);
        step report(1, signal(2, 2, Signal.check(check("r1"))), 3);
        step report(1, signal(2, 2, Signal.check(check("r1"))), 4);
        step report(1, signal(3, 5, Signal.completed(agents::runChecks(check("r1")))), 5) refused(invalid-evidence);
        step checked(key("session"), agents::runChecks(check("foreign")), 4) refused(wrong-call);
        step checked(key("session"), agents::runChecks(check("r1")), 4);
        step report(1, signal(2, 2, Signal.check(check("r1"))), 5);
        step expect { state.pending == null; };
        step checked(key("session"), agents::runChecks(check("r1")), 5) refused(wrong-call);
        step interrupt("r1");
        step report(1, signal(3, 5, Signal.completed(agents::runChecks(check("r1")))), 6);
        step report(1, signal(4, 5, Signal.canceled), 7) refused(closed);
        step inspect("foreign") refused(foreign);
        expect { state.outcome == Outcome.completed; used == 5; !state.stopping; state.cursor == 3; }
    }

    scenario disconnected {
        step select(fixture(Kind.codex), key("session"));
        step attach(key("session"), 1, 0);
        step send("r1", task(), 1);
        step report(1, signal(1, 2, Signal.progress(Progress.started)), 2);
        step disconnected(key("session"), 1);
        step report(1, signal(2, 2, Signal.progress(Progress.reviewing)), 3) refused(closed);
        step interrupt("r1");
        step attach(key("session"), 2, 0) refused(stale);
        step attach(key("session"), 2, 1);
        step report(2, signal(2, 3, Signal.check(check("r1"))), 4) refused(stopped);
        step report(2, signal(2, 3, Signal.canceled), 4);
        step report(2, signal(2, 3, Signal.canceled), 4);
        step report(2, signal(3, 3, Signal.completed(agents::runChecks(check("r1")))), 4) refused(closed);
        expect { state.outcome == Outcome.canceled; state.pending == null; !state.stopping; }
    }

    scenario bounds {
        step select(fixture(Kind.native), key("session"));
        step attach(key("session"), 1, 0);
        step send("r1", task(), 1);
        step report(1, signal(1, 6, Signal.check(check("r1"))), 2) refused(over-budget);
        step report(1, signal(1, 4, Signal.check(check("r1"))), 9) refused(expired);
        step report(1, signal(1, 1, Signal.failed(Failure.timeout)), 9);
        step attach(key("session"), 2, 1) refused(closed);
        expect { state.outcome == Outcome.failed(Failure.timeout); used == 1; state.receipt == null; }
    }
}
