systems 2

package workforce;

use agents;
use harness;

fn job(goal: agents::Prompt) -> Task {
    Task {
        role: "implementer", goal: goal, workspace: "copy-1", tools: [], ceiling: 500, duration: 99,
        fields: [Field {name: "summary", kind: FieldType.text, required: true}, Field {name: "passed", kind: FieldType.flag, required: true},
            Field {name: "note", kind: FieldType.text, required: false}],
    }
}

fn asked(role: Role, ceiling: Cost, duration: Tick) -> Task {
    let base = job("Read the change.");
    Task {role: role, goal: base.goal, workspace: base.workspace, tools: [], fields: base.fields, ceiling: ceiling, duration: duration}
}

fn placed(workspace: Workspace) -> Task {
    let base = job("Fix the retry rule.");
    Task {role: base.role, goal: base.goal, workspace: workspace, tools: base.tools, fields: base.fields, ceiling: base.ceiling, duration: base.duration}
}

fn equipped(role: Role, tools: List<ToolName>) -> Task {
    let base = job("Fix the retry rule.");
    Task {role: role, goal: base.goal, workspace: base.workspace, tools: tools, fields: base.fields, ceiling: base.ceiling, duration: base.duration}
}

fn restarted(run: Key) -> Proof {
    Proof {run: run, restarted: true, boots: null}
}

fn rebooted(run: Key, before: String, now: String) -> Proof {
    Proof {run: run, restarted: null, boots: Boots {before: before, now: now}}
}

fn answer() -> List<Entry> {
    [Entry {name: "summary", value: Answer.text("Two files changed.")}, Entry {name: "passed", value: Answer.flag(true)}]
}

fn commit() -> Commit {
    "0123456789abcdef0123456789abcdef01234567"
}

fn done() -> Result {
    Result {fields: answer(), change: null}
}

fn change(base: Commit, patch: PatchText) -> Result {
    Result {fields: answer(), change: Change {base: base, patch: patch}}
}

fn sandbox(stops: List<Hazard>, sets: List<Bound>) -> Confinement {
    Confinement {stops: stops, sets: sets}
}

/// Recorded ends of a bounded worker. No program starts here.
extend system Crew {
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario resultComesBack {
        step start("k1", job("Fix the retry rule."), 1);
        step running() expect { result == ["k1"]; };
        step spent("k1", 200, 5);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 200, measured: false, stopping: false, end: null, late: null}; };
        step finished("k1", Reply.answered(done()), 300, 9);
        step running() expect { result == []; };
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 300, measured: true, stopping: false, end: End.completed(done()), late: null}; };
        step finished("k1", Reply.answered(done()), 300, 12);
        step finished("k1", Reply.exited, 300, 12) refused(ended);
        step stop("k1") refused(ended);
        step spent("k1", 400, 12) refused(ended);
        step lost("k1") refused(ended);
        expect { len(filter(events, |e| e.event == "Ended")) == 1; state.clock == 9; }
    }

    /// The caller asks again after a lost answer. The same key starts nothing, also after the end.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario sameKeyStartsNothing {
        step start("k1", job("Fix the retry rule."), 1);
        step start("k1", job("Fix the retry rule."), 2);
        step start("k1", job("Fix another rule."), 2) refused(conflict);
        step finished("k1", Reply.answered(done()), 300, 9);
        step start("k1", job("Fix the retry rule."), 10);
        step start("k1", job("Fix the retry rule."), 200);
        expect { len(filter(events, |e| e.event == "Started")) == 1; len(state.workers) == 1; }
    }

    /// The caller has read the end. The content goes, and the key, the cost and the kind of the end stay.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario releasedAfterReading {
        step start("k1", job("Fix the retry rule."), 1);
        step release("k1") refused(unfinished);
        step finished("k1", Reply.answered(done()), 300, 9);
        step release("k1") expect { len(state.workers) == 0; len(state.past) == 1; };
        step release("k1");
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 300, measured: true, stopping: false, end: End.released(Ending.completed), late: null}; };
        step start("k1", job("Fix the retry rule."), 10);
        step start("k1", job("Fix another rule."), 10) refused(conflict);
        step stop("k1") refused(ended);
        step spent("k1", 400, 12) refused(ended);
        step finished("k1", Reply.answered(done()), 300, 12) refused(ended);
        step lost("k1") refused(ended);
        step release("k2") refused(unknown-key);
        step running() expect { result == []; };
        step open() expect { result == []; };
        expect { len(filter(events, |e| e.event == "Started")) == 1; len(filter(events, |e| e.event == "Released")) == 1; state.clock == 9; }
    }

    /// The kind of the end and an unknown cost stay after the release.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario releasedWithoutResult {
        step start("k1", placed("copy-1"), 1);
        step finished("k1", Reply.failed(harness::Failure.rateLimited), null, 2);
        step release("k1");
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 0, measured: false, stopping: false, end: End.released(Ending.failed(harness::Failure.rateLimited)), late: null}; };
        step start("k2", placed("copy-1"), 3);
        step stop("k2");
        step finished("k2", Reply.answered(done()), 10, 4);
        step release("k2");
        step result("k2") expect { result.end == End.released(Ending.stopped); };
    }

    /// Nobody saw the end, so the worker can still write. Its goal and its workspace stay until the end is seen.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario unknownEndIsKept {
        step start("k1", placed("copy-1"), 1);
        step lost("k1");
        step release("k1") refused(unfinished);
        step stop("k1");
        step release("k1") refused(unfinished);
        step start("k2", placed("copy-1"), 2) refused(occupied);
        step finished("k1", Reply.exited, 5, 3);
        step release("k1");
        step start("k2", placed("copy-1"), 4);
    }

    /// A caller that forgets to release cannot fill the memory. The known key is still answered.
    #[cases([{name: "two", params: {total: 100000, held: 2}}])]
    scenario unreleasedResultsBlockAStart {
        step start("k1", placed("copy-1"), 1);
        step finished("k1", Reply.answered(done()), 1, 2);
        step start("k2", placed("copy-1"), 3);
        step finished("k2", Reply.answered(done()), 1, 4);
        step start("k3", placed("copy-1"), 5) refused(unreleased);
        step start("k2", placed("copy-1"), 5);
        step result("k3") refused(unknown-key);
        step release("k1");
        step start("k3", placed("copy-1"), 6);
        expect { map(state.workers, |worker| worker.key) == ["k2", "k3"]; }
    }

    /// With fewer places than workers that may run, the capacity could never be reached.
    #[cases([{name: "below", params: {total: 100000, capacity: 3, held: 2}}, {name: "none", params: {total: 100000, capacity: 0}}])]
    scenario wrongLimits {
        step start("k1", placed("copy-1"), 1) refused(invalid-limit);
        expect { len(state.workers) == 0; }
    }

    #[cases([{name: "three", params: {total: 100000, capacity: 3}}])]
    scenario twiceTheCapacityIsHeld {
        step start("k1", placed("copy-1"), 1);
        expect { let.held == 6; }
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario stoppedByTheCaller {
        step start("k1", job("Fix the retry rule."), 1);
        step stop("k1");
        step stop("k1");
        step running() expect { result == ["k1"]; };
        step result("k1") expect { result.stopping; result.end == null; };
        step start("k2", job("Fix another rule."), 3) refused(busy);
        step finished("k1", Reply.answered(done()), 100, 4);
        step result("k1") expect { result.end == End.stopped; !result.stopping; };
        step start("k2", job("Fix another rule."), 5);
        expect { map(filter(events, |e| e.event == "Halted"), |e| e.data.keys) == [["k1"]]; }
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario timeLimit {
        step start("k1", job("Fix the retry rule."), 1);
        step tick(99);
        step tick(98) refused(stale);
        step tick(100);
        step tick(101);
        step finished("k1", Reply.answered(done()), 100, 102);
        step result("k1") expect { result.end == End.failed(harness::Failure.timeout); };
        expect { map(filter(events, |e| e.event == "Halted"), |e| e.data.keys) == [["k1"]]; }
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario lateResultWithoutTick {
        step start("k1", job("Fix the retry rule."), 1);
        step finished("k1", Reply.answered(done()), 100, 100);
        step result("k1") expect { result.end == End.failed(harness::Failure.timeout); };
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario spendingLimit {
        step start("k1", job("Fix the retry rule."), 1);
        step spent("k1", 500, 2);
        step spent("k1", 501, 3);
        step spent("k1", 520, 4);
        step spent("k1", 519, 5) refused(stale);
        step finished("k1", Reply.answered(done()), 530, 6);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 530, measured: true, stopping: false, end: End.failed(harness::Failure.overBudget), late: null}; };
        expect { map(filter(events, |e| e.event == "Halted"), |e| e.data.keys) == [["k1"]]; }
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario overspentAtTheEnd {
        step start("k1", job("Fix the retry rule."), 1);
        step finished("k1", Reply.answered(done()), 501, 6);
        step result("k1") expect { result.end == End.failed(harness::Failure.overBudget); result.used == 501; };
    }

    #[cases([{name: "four", params: {total: 100000, held: 4}}])]
    scenario endsWithAnError {
        step start("k1", job("First goal."), 1);
        step finished("k1", Reply.failed(harness::Failure.rateLimited), 100, 2);
        step result("k1") expect { result.end == End.failed(harness::Failure.rateLimited); };
        step start("k2", job("Second goal."), 3);
        step finished("k2", Reply.exited, 100, 4);
        step result("k2") expect { result.end == End.failed(harness::Failure.invalidOutput); };
        step start("k3", job("Third goal."), 5);
        step finished("k3", Reply.answered(Result {fields: [Entry {name: "summary", value: Answer.text("Done.")}], change: null}), 100, 6);
        step result("k3") expect { result.end == End.failed(harness::Failure.invalidOutput); };
        step start("k4", job("Fourth goal."), 7);
        step finished("k4", Reply.answered(Result {fields: [Entry {name: "summary", value: Answer.text("Done.")}, Entry {name: "passed", value: Answer.text("yes")}], change: null}), 100, 8);
        step result("k4") expect { result.end == End.failed(harness::Failure.invalidOutput); };
    }

    /// Somebody stopped the unit from outside, and the caller asked for no stop. The task was interrupted: it is not done, and the worker made no mistake.
    /// A cause that `Crew` has recorded before still decides.
    #[cases([{name: "four", params: {total: 100000, held: 4}}])]
    scenario stoppedFromOutside {
        step start("k1", job("First goal."), 1);
        step finished("k1", Reply.stopped, null, 2);
        step finished("k1", Reply.stopped, null, 3);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("First goal."), model: null, used: 0, measured: false, stopping: false, end: End.stopped, late: null}; };
        step start("k1", job("First goal."), 3);
        step release("k1");
        step result("k1") expect { result.end == End.released(Ending.stopped); };
        step start("k2", job("Second goal."), 4);
        step spent("k2", 501, 5);
        step finished("k2", Reply.stopped, 501, 6);
        step result("k2") expect { result.end == End.failed(harness::Failure.overBudget); };
        step start("k3", job("Third goal."), 7);
        step tick(106);
        step finished("k3", Reply.stopped, null, 107);
        step result("k3") expect { result.end == End.failed(harness::Failure.timeout); };
        step start("k4", job("Fourth goal."), 108);
        step finished("k4", Reply.exited, 100, 109);
        step result("k4") expect { result.end == End.failed(harness::Failure.invalidOutput); };
        expect { len(filter(events, |e| e.event == "Started")) == 4; len(filter(events, |e| e.event == "Halted")) == 2; }
    }

    /// Nobody saw the end. The caller must not count the task as not done. The end can still arrive.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario endUnknown {
        step start("k1", job("Fix the retry rule."), 1);
        step lost("k1");
        step running() expect { result == []; };
        step result("k1") expect { result.end == End.unknown; };
        step start("k1", job("Fix the retry rule."), 5);
        step finished("k1", Reply.answered(done()), 250, 7);
        step result("k1") expect { result.end == End.completed(done()); };
        expect { len(filter(events, |e| e.event == "Started")) == 1; }
    }

    /// A worker that nobody saw end can still run. The caller stops it before the task gets a new key.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario stopAnUnknownWorker {
        step start("k1", job("Fix the retry rule."), 1);
        step lost("k1");
        step stop("k1");
        step stop("k1");
        step result("k1") expect { result.end == End.abandoned; !result.stopping; };
        step start("item.3-2", placed("copy-1"), 5) refused(occupied);
        step start("item.3-2", placed("copy-2"), 5);
        step finished("k1", Reply.answered(done()), 250, 7);
        step result("k1") expect { result.end == End.stopped; };
        expect { map(filter(events, |e| e.event == "Halted"), |e| e.data.keys) == [["k1"]]; }
    }

    /// A killed worker reports no cost. An answer without a cost is refused.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario costUnknown {
        step start("k1", job("Fix the retry rule."), 1);
        step spent("k1", 40, 2);
        step stop("k1");
        step finished("k1", Reply.answered(done()), null, 3) refused(no-cost);
        step finished("k1", Reply.exited, null, 3);
        step finished("k1", Reply.exited, null, 4);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 40, measured: false, stopping: false, end: End.stopped, late: null}; };
        expect { len(filter(events, |e| e.event == "Ended")) == 1; }
    }

    /// A program writes its fields in any order. An optional field may be there or not. An extra or a double field is no answer.
    #[cases([{name: "one", params: {total: 100000, capacity: 4}}])]
    scenario fieldsOfTheAnswer {
        step start("k1", job("First goal."), 1);
        step finished("k1", Reply.answered(Result {fields: reverse(answer()), change: null}), 1, 2);
        step result("k1") expect { result.end == End.completed(Result {fields: reverse(answer()), change: null}); };
        step start("k2", job("Second goal."), 2);
        step finished("k2", Reply.answered(Result {fields: append(answer(), Entry {name: "note", value: Answer.text("Read it.")}), change: null}), 1, 2);
        step result("k2") expect { result.end != End.failed(harness::Failure.invalidOutput); result.end != null; };
        step start("k3", job("Third goal."), 2);
        step finished("k3", Reply.answered(Result {fields: append(answer(), Entry {name: "extra", value: Answer.text("Read it.")}), change: null}), 1, 2);
        step result("k3") expect { result.end == End.failed(harness::Failure.invalidOutput); };
        step start("k4", job("Fourth goal."), 2);
        step finished("k4", Reply.answered(Result {fields: append(answer(), Entry {name: "passed", value: Answer.flag(false)}), change: null}), 1, 2);
        step result("k4") expect { result.end == End.failed(harness::Failure.invalidOutput); };
    }

    /// The caller asked for the stop before the end was missed, so it does not have to ask again.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario lossAfterAStop {
        step start("k1", job("Fix the retry rule."), 1);
        step stop("k1");
        step lost("k1");
        step result("k1") expect { result.end == End.abandoned; !result.stopping; };
        step start("item.3-2", placed("copy-1"), 5) refused(occupied);
        step stop("k1");
        step finished("k1", Reply.answered(done()), 250, 7);
        step result("k1") expect { result.end == End.stopped; };
        expect { map(filter(events, |e| e.event == "Ended"), |e| e.data.end) == [End.abandoned, End.stopped]; }
    }

    /// A stop was asked for, then the end was missed. The caller can ask again and the first cause stays.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario stopAgainAfterALoss {
        step start("k1", job("Fix the retry rule."), 1);
        step tick(100);
        step lost("k1");
        step stop("k1");
        step lost("k1") refused(ended);
        step result("k1") expect { result.end == End.abandoned; };
        step finished("k1", Reply.exited, null, 101);
        step result("k1") expect { result.end == End.failed(harness::Failure.timeout); };
        expect { map(filter(events, |e| e.event == "Halted"), |e| e.data.keys) == [["k1"], ["k1"]]; }
    }

    /// The change comes back as a patch against a full commit id. A role that only reads returns none.
    #[cases([{name: "two", params: {total: 100000, held: 4, limits: [Limit {role: "implementer", tools: [], ceiling: 500, duration: 99, writes: true}, Limit {role: "reviewer", tools: [], ceiling: 500, duration: 99, writes: false}]}}])]
    scenario changeOfAWorker {
        step start("k1", job("First goal."), 1);
        step finished("k1", Reply.answered(change(commit(), "+ one line")), 1, 2);
        step result("k1") expect { result.end == End.completed(change(commit(), "+ one line")); };
        step start("k2", job("Second goal."), 2);
        step finished("k2", Reply.answered(change("main", "+ one line")), 1, 2);
        step result("k2") expect { result.end == End.failed(harness::Failure.invalidOutput); };
        step start("k3", job("Third goal."), 2);
        step finished("k3", Reply.answered(change(commit(), " ")), 1, 2);
        step result("k3") expect { result.end == End.failed(harness::Failure.invalidOutput); };
        step start("k4", asked("reviewer", 1, 1), 2);
        step finished("k4", Reply.answered(change(commit(), "+ one line")), 1, 2);
        step result("k4") expect { result.end == End.failed(harness::Failure.invalidOutput); };
    }

    /// A second worker never starts where another one can still write. A stop that was only asked for does not free the workspace.
    #[cases([{name: "free", params: {total: 100000, capacity: 2}}])]
    scenario workspaceOfARunningWorker {
        step start("k1", placed("copy-1"), 1);
        step start("k2", placed("copy-1"), 1) refused(occupied);
        step stop("k1");
        step start("k2", placed("copy-1"), 1) refused(occupied);
        step start("k2", placed("copy-2"), 1);
        step finished("k1", Reply.exited, null, 2);
        step start("k3", placed("copy-1"), 2);
        step start("k1", placed("copy-1"), 3);
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario workspaceOfAnUnknownWorker {
        step start("k1", placed("copy-1"), 1);
        step lost("k1");
        step start("k2", placed("copy-1"), 2) refused(occupied);
        step finished("k1", Reply.answered(done()), 1, 3);
        step start("k2", placed("copy-1"), 3);
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario workspaceOfAnAbandonedWorker {
        step start("k1", placed("copy-1"), 1);
        step lost("k1");
        step stop("k1");
        step start("k2", placed("copy-1"), 2) refused(occupied);
        step finished("k1", Reply.exited, null, 3);
        step start("k2", placed("copy-1"), 3);
    }

    /// It is proven that nothing of the worker runs any more, and nobody saw its end. That is neither a stop nor a result.
    /// The workspace is free, and the whole ceiling counts, because nobody knows the cost.
    #[cases([{name: "low", params: {total: 1000, held: 4}}])]
    scenario provenGone {
        step start("k1", asked("implementer", 500, 9), 1);
        step spent("k1", 40, 2);
        step finished("k1", Reply.lost(restarted("k1")), null, 3);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Read the change."), model: null, used: 40, measured: false, stopping: false, end: End.lost, late: null}; };
        step finished("k1", Reply.lost(restarted("k1")), null, 9);
        step open() expect { result == []; };
        step start("k1", asked("implementer", 500, 9), 4);
        step start("k2", asked("implementer", 501, 9), 4) refused(over-total);
        step release("k1");
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Read the change."), model: null, used: 40, measured: false, stopping: false, end: End.released(Ending.lost), late: null}; };
        step start("k1", asked("implementer", 500, 9), 4);
        step start("k2", asked("implementer", 501, 9), 4) refused(over-total);
        step start("k2", asked("implementer", 500, 9), 4);
        expect { map(state.workers, |worker| worker.key) == ["k2"]; len(filter(events, |e| e.event == "Started")) == 2; }
    }

    /// The unknown and the abandoned worker leave the same way. A stop that came before does not turn the proof into `stopped`.
    /// A cost that is given with the proof is the last one that is known and not the whole.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario provenGoneAfterAStop {
        step start("k1", job("Fix the retry rule."), 1);
        step lost("k1");
        step stop("k1") expect { state.workers[0].end == End.abandoned; };
        step release("k1") refused(unfinished);
        step finished("k1", Reply.lost(rebooted("k1", "boot-1", "boot-2")), null, 3) expect { state.workers[0].end == End.lost; };
        step release("k1");
        step start("k2", job("Fix the retry rule."), 200);
        step tick(299) expect { state.workers[0].cause == Cause.deadline; };
        step finished("k2", Reply.lost(restarted("k2")), 40, 300) expect { state.workers[0].end == End.lost; state.workers[0].used == 40; !state.workers[0].measured; };
    }

    /// A missing process proves nothing. The mark has to name the run, and a boot has to be another one.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario noProof {
        step start("k1", job("Fix the retry rule."), 1);
        step lost("k1");
        step finished("k1", Reply.lost(restarted("k2")), null, 2) refused(no-proof);
        step finished("k1", Reply.lost(rebooted("k1", "boot-1", "boot-1")), null, 2) refused(no-proof);
        step finished("k1", Reply.lost(rebooted("k1", "", "boot-2")), null, 2) refused(no-proof);
        step finished("k1", Reply.lost(Proof {run: "k1", restarted: false, boots: null}), null, 2) refused(no-proof);
        step finished("k1", Reply.lost(Proof {run: "k1", restarted: true, boots: Boots {before: "boot-1", now: "boot-2"}}), null, 2) refused(no-proof);
        step result("k1") expect { result.end == End.unknown; };
        step release("k1") refused(unfinished);
        step start("k2", job("Fix the retry rule."), 2) refused(occupied);
    }

    /// The true end arrives after the proof. The first one decides, and the caller can read both, also after the release.
    #[cases([{name: "low", params: {total: 1000, held: 4}}])]
    scenario endAfterTheProof {
        step start("k1", asked("implementer", 500, 9), 1);
        step finished("k1", Reply.lost(restarted("k1")), null, 2);
        step finished("k1", Reply.answered(done()), 300, 3) expect { filter(events, |e| e.event == "Late")[0].data.end == Ending.completed; };
        step finished("k1", Reply.answered(done()), 300, 3);
        step finished("k1", Reply.exited, 300, 3) refused(ended);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Read the change."), model: null, used: 0, measured: false, stopping: false, end: End.lost, late: Ending.completed}; };
        step start("k2", asked("implementer", 501, 9), 3) refused(over-total);
        step release("k1");
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Read the change."), model: null, used: 0, measured: false, stopping: false, end: End.released(Ending.lost), late: Ending.completed}; };
        expect { len(filter(events, |e| e.event == "Ended")) == 1; len(filter(events, |e| e.event == "Late")) == 1; }
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario endAfterTheReleaseOfALostWorker {
        step start("k1", job("Fix the retry rule."), 1);
        step finished("k1", Reply.lost(restarted("k1")), null, 2);
        step release("k1");
        step finished("k1", Reply.stopped, null, 3);
        step finished("k1", Reply.stopped, null, 3);
        step finished("k1", Reply.exited, null, 3) refused(ended);
        step result("k1") expect { result.end == End.released(Ending.lost); result.late == Ending.stopped; };
    }

    /// The digest is there from the start on. The model comes with the first report, and both stay after the release.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario goalAndModel {
        step routed("k1", "code") refused(unknown-key);
        step start("k1", job("Fix the retry rule."), 1) expect { state.workers[0].model == null; };
        step result("k1") expect { result.goal == goalDigest("Fix the retry rule."); result.model == null; };
        step routed("k1", "") refused(invalid);
        step routed("k1", "code");
        step routed("k1", "code");
        step routed("k1", "other") refused(conflict);
        step spent("k1", 10, 2) expect { state.workers[0].model == "code"; };
        step lost("k1") expect { state.workers[0].model == "code"; };
        step stop("k1");
        step finished("k1", Reply.exited, 20, 3);
        step routed("k1", "code") refused(ended);
        step result("k1") expect { result.model == "code"; };
        step release("k1");
        step routed("k1", "code") refused(ended);
        step result("k1") expect { result.goal == goalDigest("Fix the retry rule."); result.model == "code"; };
    }

    /// The program was away while the worker ran. The model is reported before the end, also of a worker whose end was unknown.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario modelOfAnUnknownWorker {
        step start("k1", job("Fix the retry rule."), 1);
        step lost("k1");
        step routed("k1", "code");
        step finished("k1", Reply.lost(restarted("k1")), null, 2);
        step result("k1") expect { result.end == End.lost; result.model == "code"; };
    }

    /// The caller can follow the record while the worker runs and after its end, until it releases the worker.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario recordOfAWorker {
        step record("k1", 0) refused(unknown-key);
        step start("k1", job("Fix the retry rule."), 1);
        step record("k1", 0) expect { map(filter(events, |e| e.event == "Wanted"), |e| e.data.from) == [0]; };
        step record("k1", -1) refused(invalid);
        step lost("k1");
        step record("k1", 100);
        step finished("k1", Reply.answered(done()), 300, 9);
        step record("k1", 200);
        step release("k1");
        step record("k1", 200) refused(released);
        expect { len(filter(events, |e| e.event == "Wanted")) == 3; }
    }

    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario refusedStarts {
        step start("", job("Fix the retry rule."), 1) refused(invalid);
        step start("k1", job(" "), 1) refused(invalid);
        step tick(10);
        step start("k1", job("Fix the retry rule."), 9) refused(stale);
        step stop("k1") refused(unknown-key);
        step spent("k1", 1, 11) refused(unknown-key);
        step finished("k1", Reply.exited, 1, 11) refused(unknown-key);
        step lost("k1") refused(unknown-key);
        step result("k1") refused(unknown-key);
        expect { state.workers == []; events == []; }
    }

    #[cases([{name: "low", params: {total: 100000, limits: [Limit {role: "implementer", tools: [], ceiling: 500, duration: 99, writes: true}, Limit {role: "reviewer", tools: [], ceiling: 499, duration: 98, writes: false}]}}])]
    scenario limitsOfTheRole {
        step start("k1", asked("reviewer", 500, 98), 1) refused(over-ceiling);
        step start("k1", asked("reviewer", 499, 99), 1) refused(over-duration);
        step start("k1", asked("owner", 1, 1), 1) refused(unknown-role);
        step start("k1", asked("reviewer", 499, 98), 1);
    }

    /// The service has a longest deadline of its own. A role that allows more changes nothing.
    #[cases([{name: "default", params: {total: 100000, limits: [Limit {role: "implementer", tools: [], ceiling: 500, duration: 9000, writes: true}]}}])]
    scenario longestTask {
        step start("k1", asked("implementer", 500, 3001), 1) refused(over-duration);
        step start("k1", asked("implementer", 500, 9000), 1) refused(over-duration);
        step start("k1", asked("implementer", 500, 3000), 1) expect { state.workers[0].due == 3001; };
        step start("k1", asked("implementer", 500, 3000), 2);
        step start("k1", asked("implementer", 500, 3001), 2) refused(conflict);
        expect { len(filter(events, |e| e.event == "Started")) == 1; }
    }

    #[cases([{name: "other", params: {total: 100000, longestTask: 60}}])]
    scenario anotherLongestTask {
        step start("k1", asked("implementer", 500, 61), 1) refused(over-duration);
        step start("k1", asked("implementer", 500, 60), 1);
    }

    /// An order names its tools. One that the role does not have is refused before anything starts, also beside tools that it has.
    #[cases([{name: "two", params: {total: 100000, limits: [Limit {role: "implementer", tools: ["read_file", "edit_file"], ceiling: 500, duration: 99, writes: true}, Limit {role: "reviewer", tools: ["read_file"], ceiling: 500, duration: 99, writes: false}]}}])]
    scenario toolsOfTheRole {
        step start("k1", equipped("reviewer", ["edit_file"]), 1) refused(tool-not-allowed);
        step start("k1", equipped("reviewer", ["read_file", "edit_file"]), 1) refused(tool-not-allowed);
        step start("k1", equipped("implementer", ["read_file", "run_check"]), 1) refused(tool-not-allowed);
        step start("k1", equipped("implementer", ["read_file", "read_file"]), 1) refused(invalid);
        step start("k1", equipped("implementer", ["../read_file"]), 1) refused(invalid);
        step start("k1", equipped("reviewer", ["read_file"]), 1);
        step open() expect { result[0].task.tools == ["read_file"]; };
        expect { len(state.workers) == 1; len(filter(events, |e| e.event == "Started")) == 1; }
    }

    /// The tools belong to the content of the order. The same key with other tools is another order, also after the release.
    #[cases([{name: "two", params: {total: 100000, limits: [Limit {role: "implementer", tools: ["read_file", "edit_file"], ceiling: 500, duration: 99, writes: true}]}}])]
    scenario otherToolsUnderTheKey {
        step start("k1", equipped("implementer", ["read_file"]), 1);
        step start("k1", equipped("implementer", ["read_file"]), 2);
        step start("k1", equipped("implementer", ["read_file", "edit_file"]), 2) refused(conflict);
        step start("k1", equipped("implementer", []), 2) refused(conflict);
        step finished("k1", Reply.exited, null, 3);
        step release("k1");
        step start("k1", equipped("implementer", ["read_file"]), 4);
        step start("k1", equipped("implementer", []), 4) refused(conflict);
        expect { state.workers == []; len(filter(events, |e| e.event == "Started")) == 1; }
    }

    /// All runs together stay below the limit of the caller. A worker without a known cost counts with its whole ceiling, also after its release.
    #[cases([{name: "low", params: {total: 1000, held: 4}}])]
    scenario limitOfAllRuns {
        step start("k1", asked("implementer", 500, 9), 1);
        step finished("k1", Reply.exited, 300, 2);
        step start("k2", asked("implementer", 500, 9), 2);
        step finished("k2", Reply.exited, null, 3);
        step start("k3", asked("implementer", 201, 9), 3) refused(over-total);
        step release("k1");
        step release("k2");
        step start("k3", asked("implementer", 201, 9), 3) refused(over-total);
        step start("k3", asked("implementer", 200, 9), 3);
        step finished("k3", Reply.exited, 50, 4);
        step start("k4", asked("implementer", 151, 9), 4) refused(over-total);
        step start("k2", asked("implementer", 500, 9), 4);
        step start("k4", asked("implementer", 150, 9), 4);
    }

    /// A worker that runs and one that nobody sees any more have reserved their ceiling, whatever they reported so far.
    #[cases([{name: "low", params: {total: 1000, capacity: 2}}])]
    scenario reservedCeiling {
        step start("k1", asked("implementer", 500, 9), 1);
        step spent("k1", 100, 2);
        step start("k2", Task {role: "implementer", goal: "Read the change.", workspace: "copy-2", tools: [], fields: job("Read the change.").fields, ceiling: 501, duration: 9}, 2) refused(over-total);
        step lost("k1");
        step start("k2", Task {role: "implementer", goal: "Read the change.", workspace: "copy-2", tools: [], fields: job("Read the change.").fields, ceiling: 501, duration: 9}, 2) refused(over-total);
        step start("k2", placed("copy-2"), 2);
    }

    /// The turn that crosses the ceiling is paid in full. Then the cost counts, not the ceiling.
    #[cases([{name: "low", params: {total: 1000}}])]
    scenario costOverTheCeiling {
        step start("k1", asked("implementer", 500, 9), 1);
        step spent("k1", 600, 2);
        step finished("k1", Reply.exited, null, 2);
        step start("k2", asked("implementer", 401, 9), 2) refused(over-total);
        step start("k2", asked("implementer", 400, 9), 2);
    }

    /// Without the limit no worker starts.
    scenario noLimitOfAllRuns {
        step start("k1", asked("implementer", 1, 1), 1) refused(over-total);
        expect { state.workers == []; events == []; }
    }

    /// A user who does not say what the sandbox has to stop and to limit gets no supervised worker.
    #[cases([{name: "nothing", params: {total: 100000, mode: harness::Mode.supervised}}, {name: "no-limit", params: {total: 100000, mode: harness::Mode.supervised, hazards: ["write-outside-root"]}},
        {name: "no-hazard", params: {total: 100000, mode: harness::Mode.supervised, bounds: ["memory"]}}])]
    scenario nothingRequired {
        step start("k1", job("Fix the retry rule."), 1) refused(unavailable);
        expect { events == []; }
    }

    /// No answer counts before the sandbox is reported, and the report has to cover what the user requires.
    #[cases([{name: "supervised", params: {total: 100000, mode: harness::Mode.supervised, hazards: ["write-outside-root", "read-hidden"], bounds: ["memory", "running-time"]}}])]
    scenario sandboxBeforeTheAnswer {
        step confined("k1", sandbox(["write-outside-root", "read-hidden"], ["memory", "running-time"])) refused(unknown-key);
        step start("k1", job("Fix the retry rule."), 1);
        step open() expect { result[0].hazards == ["write-outside-root", "read-hidden"]; result[0].bounds == ["memory", "running-time"]; !result[0].confined; };
        step finished("k1", Reply.answered(done()), 300, 2) refused(unconfined);
        step confined("k1", sandbox(["write-outside-root"], ["memory", "running-time"])) refused(open-hazard);
        step confined("k1", sandbox(["write-outside-root", "read-hidden"], ["memory"])) refused(unset-limit);
        step confined("k1", sandbox(["environment-leak", "read-hidden", "write-outside-root"], ["running-time", "memory"]));
        step confined("k1", sandbox(["environment-leak", "read-hidden", "write-outside-root"], ["running-time", "memory"]));
        step confined("k1", sandbox(["read-hidden", "write-outside-root"], ["running-time", "memory"])) refused(conflict);
        step open() expect { result[0].confined; };
        step finished("k1", Reply.answered(done()), 300, 9);
        step result("k1") expect { result.end == End.completed(done()); };
        step confined("k1", sandbox(["write-outside-root", "read-hidden"], ["memory", "running-time"])) refused(ended);
    }

    /// The caller reads which limit ended the worker, also after the deadline and after the release.
    #[cases([{name: "memory", params: {total: 100000, mode: harness::Mode.supervised, hazards: ["write-outside-root"], bounds: ["memory"]}}])]
    scenario endedByALimit {
        step start("k1", job("Fix the retry rule."), 1);
        step finished("k1", Reply.limited("memory"), null, 2) refused(unset-limit);
        step confined("k1", sandbox(["write-outside-root"], ["memory"]));
        step finished("k1", Reply.limited("processes"), null, 2) refused(unset-limit);
        step finished("k1", Reply.limited("memory"), null, 100);
        step result("k1") expect { result == Status {key: "k1", goal: goalDigest("Fix the retry rule."), model: null, used: 0, measured: false, stopping: false, end: End.limited("memory"), late: null}; };
        step release("k1");
        step result("k1") expect { result.end == End.released(Ending.limited("memory")); };
    }

    /// A tick recorded the deadline and the worker was told to stop. That cause stays, whatever limit ends the worker later.
    #[cases([{name: "memory", params: {total: 100000, mode: harness::Mode.supervised, hazards: ["write-outside-root"], bounds: ["memory"]}}])]
    scenario limitAfterTheRecordedDeadline {
        step start("k1", job("Fix the retry rule."), 1);
        step confined("k1", sandbox(["write-outside-root"], ["memory"]));
        step tick(100);
        step open() expect { result[0].stop == Cause.deadline; };
        step finished("k1", Reply.limited("memory"), null, 101);
        step result("k1") expect { result.end == End.failed(harness::Failure.timeout); };
    }

    /// A worker that was told to stop before its sandbox was reported never starts.
    #[cases([{name: "supervised", params: {total: 100000, mode: harness::Mode.supervised, hazards: ["write-outside-root"], bounds: ["memory"]}}])]
    scenario stoppedBeforeTheSandbox {
        step start("k1", job("Fix the retry rule."), 1);
        step stop("k1");
        step confined("k1", sandbox(["write-outside-root"], ["memory"])) refused(stopping);
        step finished("k1", Reply.exited, null, 3);
        step result("k1") expect { result.end == End.stopped; };
    }

    /// A recorded reply has no process, so there is no sandbox to report.
    #[cases([{name: "paid", params: {total: 100000}}])]
    scenario recordedHasNoSandbox {
        step start("k1", job("Fix the retry rule."), 1);
        step confined("k1", sandbox(["write-outside-root"], ["memory"])) refused(unavailable);
        step finished("k1", Reply.limited("memory"), null, 2) refused(unset-limit);
        step open() expect { result[0].hazards == [] && result[0].bounds == [] && !result[0].confined; };
    }
}
