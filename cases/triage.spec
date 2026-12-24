systems 2

package support;

use native;
use inbound;
use agentic-sdk;
use openrouter;

fn bounded(expires: agentic-sdk::InboundInstant) -> agentic-sdk::Requirements {
    let policy = native::testPolicy();
    agentic-sdk::Requirements {
        actor: policy.actor, revision: policy.revision, alias: policy.alias, region: policy.region,
        classification: policy.classification, context: policy.context, maxOutput: policy.maxOutput,
        structured: policy.structured, routes: policy.routes, budget: policy.budget, expires: expires,
    }
}

/// A receive-only consumer. No provider receives a thread, installation or author.
system SupportConsumer {
    params { expires: agentic-sdk::InboundInstant = 6; readExpiry: agentic-sdk::TimePoint = 49; }
    part inbox: agentic-sdk::MentionInbox { notify: true };
    part worker: inbound::Responder {
        subscription: inbound::support(), policy: bounded(params.expires), grants: [agentic-sdk::AccessGrant {actor: native::testActor(), revision: 7, resource: agentic-sdk::Read.issue(42), destination: agentic-sdk::LookupDestination.issues, expires: params.readExpiry}],
    };

    #[atomic(true)]
    link authority: inbox.changes -> worker.changes {
        deliver inbox.Changed => worker.invalidate;
    };

    #[atomic(true)]
    link settlement: worker.completion -> inbox.settlements {
        deliver worker.Completed => inbox.finish;
    };

    event Begin { snapshot: agentic-sdk::Snapshot; event: agentic-sdk::EventId; worker: agentic-sdk::InboundWorker; at: agentic-sdk::InboundInstant; }
    event Finish { snapshot: agentic-sdk::Snapshot; at: agentic-sdk::InboundInstant; }

    deliver { Begin: [worker.dispatch]; Finish: [worker.close]; }

    event Earlier { run: agentic-sdk::RunId; }
    event Installed { subscription: agentic-sdk::Subscription; }
    event Delivered { tenant: agentic-sdk::InboundTenant; app: String; installation: String; revision: agentic-sdk::InboundRevision; message: agentic-sdk::Mention; }

    deliver {
        Installed: [inbox.install];
        Earlier: [worker.previous];
        Delivered: [inbox.receive];
    }

    operation wrongBill() {
        require parts.worker.job != null else unclaimed;
        emit Earlier {run: agentic-sdk::responder_session_for(parts.worker.job.run, 1)};
        update {};
    }

    operation install() {
        emit Installed {subscription: inbound::support()};
        update {};
    }

    operation redeliver() {
        emit Delivered {
            tenant: 8, app: "A1", installation: "I1", revision: 7,
            message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null),
        };
        update {};
    }

    operation dispatch(event: agentic-sdk::EventId, worker: agentic-sdk::InboundWorker, revision: agentic-sdk::InboundRevision, at: agentic-sdk::InboundInstant) {
        require parts.inbox.subscription != null && parts.inbox.subscription.revision == revision else disabled;
        emit Begin {snapshot: parts.inbox.let.snapshot, event: event, worker: worker, at: at};
        update {};
    }

    operation close(worker: agentic-sdk::InboundWorker, revision: agentic-sdk::InboundRevision, at: agentic-sdk::InboundInstant) {
        require parts.worker.claim != null && parts.worker.claim.worker == worker
            && parts.inbox.subscription != null && parts.inbox.subscription.revision == revision else stale;
        emit Finish {snapshot: parts.inbox.let.snapshot, at: at};
        update {};
    }

    scenario revokedAfterReserve {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step worker.bot.reserveFor(turn: 1, at: 2);
        step worker.bot.prepareFor(at: 2);
        step inbox.revoke(revision: 7);
        step expect { parts.worker.let.phase == agentic-sdk::AgentRunPhase.cancelled; parts.worker.let.usage.reserved == 0; };
        expect { parts.worker.let.usage.reserved == 0; }
    }

    scenario leaseAtSend {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step worker.bot.reserveFor(turn: 1, at: 2);
        step worker.bot.prepareFor(at: 2);
        step worker.bot.sendAt(at: 6) refused(expired);
        expect { parts.worker.let.usage.reserved == 6; }
    }

    scenario foreignGeneration {
        given { params: {expires: 11} }
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "two", at: 6);
        step dispatch("E1", "two", 7, 6);
        step worker.bot.reserveFor(turn: 1, at: 7);
        step worker.bot.prepareFor(at: 7);
        step worker.bot.sendAt(at: 8);
        step wrongBill() refused(mismatch);
        step expect { parts.worker.let.usage.reserved == 6; parts.worker.let.usage.spent == 0; };
        step worker.bot.bill(turn: 1, units: 2);
        expect { parts.worker.let.usage.spent == 2; parts.worker.claim.generation == 2; }
    }

    scenario shortToolGrant {
        given { params: {readExpiry: 5} }
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1) refused(denied);
        expect { parts.worker.job == null; parts.worker.let.usage.attempts == 0; }
    }

    scenario excessiveAuthority {
        given { params: {expires: 7} }
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1) refused(denied);
        expect { parts.worker.job == null; parts.worker.let.usage.attempts == 0; }
    }

    scenario reclaimedAfterSend {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step worker.bot.reserveFor(turn: 1, at: 2);
        step worker.bot.prepareFor(at: 2);
        step worker.bot.sendAt(at: 2);
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "two", at: 6);
        step expect { parts.worker.let.phase == agentic-sdk::AgentRunPhase.cancelled; parts.worker.let.usage.reserved == 6; };
        step worker.bot.bill(turn: 1, units: 3);
        step worker.bot.requestIssue(at: 6) refused(closed);
        step close("one", 7, 6) refused(stale);
        expect {
            parts.worker.let.usage.reserved == 0; parts.worker.let.usage.spent == 3;
            len(parts.inbox.results) == 0; parts.inbox.claims[0].generation == 2;
        }
    }

    scenario revokedDuringRead {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step worker.bot.reserveFor(turn: 1, at: 2);
        step worker.bot.prepareFor(at: 2);
        step worker.bot.sendAt(at: 2);
        step worker.bot.bill(turn: 1, units: 3);
        step worker.bot.requestIssue(at: 2);
        step worker.bot.inspectIssue(at: 3);
        step inbox.revoke(revision: 7);
        step worker.bot.statusReceived(at: 3) refused(closed);
        step worker.bot.reserveFor(turn: 2, at: 4) refused(not-waiting);
        expect {
            parts.worker.let.phase == agentic-sdk::AgentRunPhase.cancelled; parts.worker.let.result == null;
            parts.worker.let.usage.spent == 3; len(parts.inbox.results) == 0;
        }
    }

    scenario proseOnly {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step worker.bot.reserveFor(turn: 1, at: 2);
        step worker.bot.prepareFor(at: 2);
        step worker.bot.sendAt(at: 2);
        step worker.bot.bill(turn: 1, units: 3);
        step worker.bot.answerAt(at: 2);
        step close("one", 7, 3) refused(missing-evidence);
        expect {
            parts.worker.let.phase == agentic-sdk::AgentRunPhase.completed; !parts.worker.closed;
            parts.worker.let.result == null; len(parts.inbox.results) == 0;
        }
    }

    scenario exhausted {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "two", at: 6);
        step inbox.exhaust(event: "E1", worker: "two", generation: 2, revision: 7, at: 11) as owner;
        step dispatch("E1", "two", 7, 11) refused(unclaimed);
        expect { parts.worker.job == null; parts.inbox.let.progress.exhausted == 1; len(parts.inbox.results) == 0; }
    }

    scenario receive-only {
        step inbox.install(subscription: inbound::support());
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step inbox.decision(event: "E1");
        step dispatch("E1", "one", 7, 1) refused(unclaimed);
        step inbox.claim(event: "E1", root: "10.200", revision: 7, worker: "one", at: 1);
        step dispatch("E1", "one", 7, 1);
        step inbox.receive(tenant: 8, app: "A1", installation: "I1", revision: 7, message: inbound::mention("E1", "U1", agentic-sdk::InboundOrigin.member, "10.200", null));
        step dispatch("E1", "one", 7, 1) refused(used);
        step close("one", 7, 1) refused(pending);
        step worker.bot.reserveFor(turn: 1, at: 1);
        step worker.bot.prepareFor(at: 2);
        step worker.bot.sendAt(at: 2);
        step worker.bot.bill(turn: 1, units: 3);
        step worker.bot.requestIssue(at: 2);
        step worker.bot.inspectIssue(at: 3);
        step worker.bot.statusReceived(at: 3);
        step worker.bot.reserveFor(turn: 2, at: 4);
        step worker.bot.prepareFor(at: 4);
        step worker.bot.sendAt(at: 4);
        step worker.bot.bill(turn: 2, units: 2);
        step worker.bot.answerAt(at: 4);
        step close("one", 7, 3) refused(stale);
        step close("two", 7, 5) refused(stale);
        step close("one", 7, 5);
        step close("one", 7, 5) refused(stale);
        step inbox.counts() expect {
            result.completed == 1; result.claimed == 0; result.expired == 0; !result.revoked;
        };
        step worker.progress() expect {
            result.generation == 1; result.closed; result.withdrawn; result.phase == agentic-sdk::AgentRunPhase.completed;
            result.attempts == 2; result.spent == 5; result.reserved == 0; result.toolReplies == 1;
        };
        step worker.bot.transmitted() expect {
            result.requests == 2; result.issues == 1; result.orders == 0; result.matched;
        };
        step worker.bot.prompts() expect { result == ["Is issue 42 open?", "Is issue 42 open?"]; };
        expect { parts.inbox.let.progress.completed == 1; len(parts.inbox.entries) == 1; parts.inbox.results[0].status == agentic-sdk::IssueStatus.open; }
    }
}
