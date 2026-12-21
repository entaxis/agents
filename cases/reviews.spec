systems 2

package a2a;

use agents;

fn principal(subject: String) -> Peer {
    Peer {tenant: 8, subject: subject, revision: 3}
}

fn subject(revision: Int) -> Target {
    let patch = agents::PatchRef {id: "p7"};
    Target {patch: patch, revision: revision, digest: agents::retryTarget(patch, agents::RetryRule.first503).content}
}

fn grant(origin: Origin, depth: Int) -> Grant {
    Grant {caller: principal("caller"), reviewer: principal("reviewer"), target: subject(7), depth: depth, limit: 2, origin: origin}
}

fn card(version: Version, stream: Bool) -> Card {
    Card {agent: principal("reviewer"), version: version, protocol: Protocol.httpJson, skill: Skill.codeReview,
        input: Content.review, output: Content.review, security: Security.verified, streaming: stream, push: false, requiredExtensions: false}
}

fn key(taskId: String, context: String) -> Handle {
    Handle {taskId: taskId, contextId: context}
}

fn review(id: String) -> Command {
    Command.sendMessage(initial(id, Prompt.review, subject(7)))
}

fn completed(owner: String, revision: Int, verdict: Verdict) -> Task {
    let handle = key("t1", "c1");
    Task {handle: handle, phase: Phase.completed, artifact: artifact(principal(owner), handle, subject(revision), verdict)}
}

extend system Server {
    /// A2A 1.0 §3.3.1 Send Message idempotency, §3.1.3 Get Task and §3.4.1 context identity.
    scenario once {
        step receive(principal("caller"), review("m1")) refused(denied);
        step publish(grant(Origin.remote, 0), card(Version.v1, true), key("t1", "c1")) refused(denied);
        step publish(grant(Origin.local, 0), card(Version.v1, true), key("t1", "c1"));
        step discover(principal("other")) refused(denied);
        step receive(principal("caller"), review("m1"));
        step receive(principal("caller"), review("m1"));
        step receive(principal("caller"), Command.sendMessage(initial("m1", Prompt.question, subject(7)))) refused(conflict);
        step receive(principal("caller"), Command.getTask(key("foreign", "c1"))) refused(missing);
        step receive(principal("foreign"), Command.getTask(key("t1", "c1"))) refused(denied);
        step receive(principal("caller"), Command.cancelTask(key("t1", "c2"))) refused(missing);
        step progress(running(key("t1", "c1"), Phase.inputRequired));
        step receive(principal("caller"), Command.sendMessage(followUp("m2", key("t1", "c2"), subject(7), Clarification.checkBaseline))) refused(missing);
        step receive(principal("caller"), Command.sendMessage(followUp("m2", key("t1", "c1"), subject(7), Clarification.checkBaseline)));
        step receive(principal("caller"), Command.sendMessage(followUp("m2", key("t1", "c1"), subject(7), Clarification.checkBaseline)));
        step progress(completed("other", 7, Verdict.accept)) refused(invalid);
        step progress(completed("reviewer", 6, Verdict.accept)) refused(invalid);
        step progress(completed("reviewer", 7, Verdict.changes));
        step receive(principal("caller"), review("m1"));
        step receive(principal("caller"), Command.subscribe(key("t1", "c1"))) refused(terminal);
        step receive(principal("caller"), Command.cancelTask(key("t1", "c1"))) refused(terminal);
        expect { state.starts == 1; task.artifact.verdict == Verdict.changes; done; }
    }

    /// A2A 1.0 §3.1.5 Cancel Task and §3.3.1 cancellation idempotency.
    scenario cancel {
        step publish(grant(Origin.local, 0), card(Version.v1, false), key("t1", "c1"));
        step receive(principal("caller"), review("m1"));
        step receive(principal("caller"), Command.subscribe(key("t1", "c1"))) refused(unsupported);
        step receive(principal("caller"), Command.cancelTask(key("t1", "c1")));
        step receive(principal("caller"), Command.cancelTask(key("t1", "c1")));
        step progress(completed("reviewer", 7, Verdict.accept)) refused(missing);
        step revoke();
        step receive(principal("caller"), Command.getTask(key("t1", "c1"))) refused(denied);
        expect { task.phase == Phase.canceled; state.starts == 1; !state.streaming; }
    }

    /// A2A 1.0 §3.1.1 Send Message. Access checks are evaluated on every new request.
    scenario private {
        step publish(grant(Origin.local, 0), card(Version.v1, true), key("t1", "c1"));
        step receive(principal("caller"), Command.sendMessage(initial("m1", Prompt.review, subject(8)))) refused(denied);
        step receive(principal("caller"), review("m1"));
        step receive(principal("caller"), Command.subscribe(key("t1", "c1")));
        step revoke();
        step progress(completed("reviewer", 7, Verdict.accept)) refused(missing);
        step discover(principal("caller")) refused(denied);
        expect { !active; !state.streaming; }
    }
}

extend system Client {
    /// A2A 1.0 §§3.3.1, 3.3.4. An unanswered send carries no retry permission.
    scenario lost {
        step select(grant(Origin.remote, 2), card(Version.v1, true)) refused(denied);
        step select(grant(Origin.remote, 0), card(Version.unsupported, true)) refused(denied);
        step submit("m1", Prompt.review) refused(denied);
        step select(grant(Origin.remote, 1), card(Version.v1, true));
        step submit("m1", Prompt.review);
        step disconnect();
        step reconcile() refused(missing);
        step submit("m1", Prompt.review) refused(denied);
        step observe(principal("other"), Update.task(running(key("t1", "c1"), Phase.working))) refused(denied);
        step observe(principal("reviewer"), Update.task(running(key("t1", "c1"), Phase.working)));
        expect { known; idle; task.handle.taskId == "t1"; }
    }

    /// A2A 1.0 §3.1.5 cancellation may race completion. §4.1.1 Task.
    scenario race {
        step select(grant(Origin.remote, 0), card(Version.v1, false));
        step submit("m1", Prompt.review);
        step observe(principal("reviewer"), Update.task(running(key("t1", "c1"), Phase.working)));
        step subscribe() refused(denied);
        step cancel();
        step disconnect();
        step cancel() refused(denied);
        step reconcile();
        step observe(principal("reviewer"), Update.task(running(key("t2", "c1"), Phase.canceled))) refused(missing);
        step observe(principal("reviewer"), Update.task(completed("reviewer", 6, Verdict.accept))) refused(invalid);
        step observe(principal("reviewer"), Update.task(completed("reviewer", 7, Verdict.changes)));
        step observe(principal("reviewer"), Update.task(running(key("t1", "c1"), Phase.canceled))) refused(terminal);
        expect { done; !state.stopping; task.artifact.verdict == Verdict.changes; }
    }

    /// A2A 1.0 §4.1.2 TaskState. Authentication is a host concern.
    scenario auth {
        step select(grant(Origin.remote, 0), card(Version.v1, true));
        step submit("m1", Prompt.review);
        step observe(principal("reviewer"), Update.task(running(key("t1", "c1"), Phase.authRequired)));
        step clarify("m2", Clarification.checkRegression) refused(denied);
        step revoke();
        step result() refused(missing);
        step reconcile() refused(missing);
        expect { !active; state.additional == null; }
    }
}
