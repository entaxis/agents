systems 2

package native;

use agents;

fn selected(name: String, model: String, validUntil: Instant, available: Bool) -> Binding {
    let target = Endpoint {offer: routes()[1], model: model, provider: name};
    Binding {
        id: attempt(1, 1), generation: 11, expires: validUntil,
        usable: available, purpose: Purpose.inference(target),
    }
}

fn forgedGrant() -> Grant {
    Grant {actor: Actor {tenant: 9, role: Role.support}, revision: 7, resource: Read.issue(42), destination: Destination.issues, expires: 49}
}

fn shortGrant() -> Grant {
    Grant {actor: testActor(), revision: 7, resource: Read.issue(42), destination: Destination.issues, expires: 8}
}

extend system NativeSession {
    scenario lateAnswer {
        given { params: {needs: testPolicy()} }
        step start("r", "Question", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 5));
        step receive(answer(attempt(1, 1), "Too late."), 7, 40) refused(expired);
        step cancel("r");
        expect { state.spent == 5; !state.answered; reserved == 0; }
    }

    scenario expiredHistory {
        given { params: {needs: testPolicy(), grants: [shortGrant()], maxTurns: 2} }
        step start("r", "Question", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 5));
        step receive(proposal(attempt(1, 1), "c1", Read.issue(42)), 7, 4);
        step sendRead(attempt(1, 1), "c1", shortGrant(), 5);
        step observe(observed(attempt(1, 1), "c1", shortGrant(), Projection.accepted, Result.issue(agents::IssueStatus.open)), 6);
        step reserve("r", 2, routes(), 7);
        step sendModel(attempt(2, 2), 7, 8) refused(expired);
        step releaseUnsent(attempt(2, 2));
        step reserve("r", 2, routes(), 8) refused(expired);
        step cancel("r");
        expect { state.spent == 5; len(state.charges) == 1; reserved == 0; }
    }
}

extend system OpenRouter {
    scenario orderedModel {
        given { params: {policy: testPolicy()} }
        step prepare(primary(11), 1);
        step prepare(primary(12), 2);
        step prepare(primary(11), 3) refused(denied);
        step prepare(selected("fixture/other", "fixture/assistant", 50, true), 3) refused(denied);
        expect { state.binding == primary(12); state.sent == 0; }
    }

    scenario foreignStop {
        given { params: {policy: testPolicy()} }
        step prepare(primary(11), 2);
        step stop("other");
        step expect { !state.stopped; };
        step stop("r");
        expect { state.stopped; }
    }

    scenario noAmbientAuthority {
        step prepare(primary(11), 1) refused(unavailable);
        expect { state.sent == 0; state.binding == null; }
    }

    scenario exactEndpoint {
        given { params: {policy: testPolicy()} }
        step prepare(toolAccess(issueGrant(7), 23), 2) refused(denied);
        step prepare(primary(0), 2) refused(unavailable);
        step prepare(selected("fixture/first", "fixture/assistant", 2, true), 2) refused(unavailable);
        step prepare(selected("fixture/first", "fixture/assistant", 10, false), 2) refused(unavailable);
        step prepare(selected("fixture", "fixture/assistant", 10, true), 2) refused(denied);
        step prepare(selected("fixture/first", "fixture/assistant:free", 10, true), 2) refused(denied);
        step prepare(primary(11), 2);
        step revoke();
        step prepare(primary(11), 3) refused(closed);
        expect { state.stopped; state.sent == 0; }
    }
}

extend system ReadBroker {
    scenario orderedRead {
        given { params: {policy: testPolicy()} }
        step prepare(toolAccess(issueGrant(7), 24), 4);
        step prepare(toolAccess(issueGrant(7), 23), 5) refused(denied);
        step prepare(toolAccess(orderGrant(), 25), 5) refused(denied);
        step prepare(toolAccess(issueGrant(7), 24), 5);
        expect { state.binding == toolAccess(issueGrant(7), 24); state.pending == null; }
    }

    scenario foreignStop {
        given { params: {policy: testPolicy()} }
        step prepare(toolAccess(issueGrant(7), 23), 4);
        step stop("other");
        step expect { !state.stopped; };
        step stop("r");
        expect { state.stopped; }
    }

    scenario purposeAndOwnership {
        given { params: {policy: testPolicy()} }
        step prepare(primary(11), 2) refused(denied);
        step prepare(toolAccess(forgedGrant(), 23), 3) refused(denied);
        step prepare(toolAccess(issueGrant(6), 23), 3) refused(denied);
        step prepare(toolAccess(issueGrant(7), 23), 3);
        step invoke(attempt(1, 1), FunctionCall {id: "c1", read: Read.order(9)}, orderGrant(), 4) refused(mismatch);
        step invoke(attempt(1, 1), FunctionCall {id: "c1", read: Read.issue(43)}, issueGrant(7), 4) refused(denied);
        step invoke(attempt(1, 2), FunctionCall {id: "c1", read: Read.issue(42)}, issueGrant(7), 4) refused(mismatch);
        step invoke(attempt(1, 1), FunctionCall {id: "c1", read: Read.issue(42)}, issueGrant(7), 30) refused(unavailable);
        step invoke(attempt(1, 1), FunctionCall {id: "c1", read: Read.issue(42)}, issueGrant(7), 4);
        step complete(toolAccess(issueGrant(7), 23), 5, observed(attempt(1, 1), "c2", issueGrant(7),
            Projection.accepted, Result.issue(agents::IssueStatus.open))) refused(mismatch);
        step revoke();
        step complete(toolAccess(issueGrant(7), 23), 6, observed(attempt(1, 1), "c1", issueGrant(7),
            Projection.accepted, Result.issue(agents::IssueStatus.open))) refused(closed);
        expect { len(state.calls) == 1; state.stopped; }
    }
}

/// Interim normalized exchanges from cases/egress.json. See sdk/bindings.md for provider sources.
extend system NativeLoop {
    scenario stillAffordable {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], maxTurns: 2} }
        step begin();
        step offerRoutes();
        step allowModel(1);
        step staleModel() refused(denied);
        step send(1);
        step foreignBill() refused(mismatch);
        step usage() expect { result.reserved == 6; result.spent == 0; !result.uncertain; };
        step bill(1, 4);
        step call(42);
        step allowRead();
        step staleTool() refused(denied);
        step lookup();
        step observe(23, Projection.accepted);
        step resume();
        step expect { parts.session.reservation.route == Route.primary; };
        step allowModel(2);
        step send(2);
        step bill(2, 4);
        step finish();
        step transmitted() expect {
            result == PublicSummary {requests: 2, issues: 1, orders: 0, matched: true, finalOnly: true, sameProvider: true};
        };
        step usage() expect { result.reserved == 0; result.spent == 8; !result.uncertain; };
        expect { parts.session.answered; parts.chats.received[1].provider.only == ["fixture/first"]; }
    }

    scenario otherDomain {
        given { params: {needs: testPolicy(), grants: [orderGrant()], maxTurns: 2} }
        step begin();
        step offerRoutes();
        step allowModel(1);
        step send(1);
        step bill(1, 5);
        step call(42) refused(tool-denied);
        step order();
        step orderLookup();
        step orderResult();
        step resume();
        step allowModel(2);
        step send(2);
        step bill(2, 3);
        step orderComplete();
        expect {
            parts.orders.orders == [9];
            len(parts.issues.issues) == 0;
            parts.chats.received[0].tools == [Function.lookup];
            parts.chats.received[1].history[0].reply.value == Result.order(agents::OrderStatus.shipped);
            parts.session.answered;
        }
    }

    scenario crossedPurposes {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], maxTurns: 2} }
        step begin();
        step offerRoutes();
        step toolAsModel() refused(denied);
        step send(1) refused(unavailable);
        step expect { parts.session.stage == ModelStage.reserved; parts.router.sent == 0; };
        step allowModel(1);
        step send(1);
        step noCharge();
        step differentProvider() refused(mismatch);
        step bill(1, 7) refused(invalid-charge);
        step usage() expect { result.reserved == 6; result.spent == 0; result.uncertain; parts.router.billed == 0; };
        step bill(1, 5);
        step bill(1, 5) refused(closed);
        step partial() refused(malformed);
        step multiple() refused(malformed);
        step call(43) refused(tool-denied);
        step call(42);
        step modelAsTool() refused(denied);
        step lookup() refused(unavailable);
        step expect { parts.session.spent == 5; parts.router.sent == 1; parts.router.billed == 1; len(parts.broker.calls) == 0; };
        step allowRead();
        step lookup();
        step missing();
        step observe(22, Projection.accepted) refused(revoked);
        step observe(23, Projection.unsafe) refused(unsafe);
        step observe(23, Projection.accepted);
        step observe(23, Projection.accepted) refused(closed);
        step resume();
        step allowModel(2);
        step send(2);
        step bill(2, 3);
        step finalCall() refused(tool-denied);
        step finish();
        step transmitted() expect {
            result == PublicSummary {requests: 2, issues: 1, orders: 0, matched: true, finalOnly: true, sameProvider: false};
        };
        step usage() expect { result.reserved == 0; result.spent == 8; !result.uncertain; };
        step session.measurements() expect {
            result == agents::RunMetrics {phase: agents::Phase.completed, modelTurns: 2, toolReplies: 1, waitingTools: 0};
        };
        expect { parts.issues.issues == [42]; }
    }

    scenario cancelBeforeBill {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], maxTurns: 2} }
        step begin();
        step offerRoutes();
        step allowModel(1);
        step send(1);
        step cancel();
        step usage() expect { result.reserved == 6; result.spent == 0; result.uncertain; };
        step bill(1, 5);
        step call(42) refused(closed);
        step usage() expect { result.reserved == 0; result.spent == 5; !result.uncertain; };
        step session.measurements() expect {
            result == agents::RunMetrics {phase: agents::Phase.cancelled, modelTurns: 1, toolReplies: 0, waitingTools: 0};
        };
        step transmitted() expect {
            result == PublicSummary {requests: 1, issues: 0, orders: 0, matched: false, finalOnly: false, sameProvider: false};
        };
        expect { parts.router.stopped; parts.broker.stopped; }
    }

    scenario revokedDuringCall {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], maxTurns: 2} }
        step begin();
        step offerRoutes();
        step allowModel(1);
        step send(1);
        step withdraw();
        step bill(1, 5);
        step call(42) refused(closed);
        step cancel();
        expect { parts.session.cancelled; parts.session.spent == 5; parts.session.let.reserved == 0; len(parts.broker.calls) == 0; }
    }

    scenario cancelDuringRead {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], maxTurns: 2} }
        step begin();
        step offerRoutes();
        step allowModel(1);
        step send(1);
        step bill(1, 5);
        step call(42);
        step allowRead();
        step lookup();
        step missing();
        step cancel();
        step observe(23, Projection.accepted) refused(closed);
        expect {
            parts.session.cancelled; parts.router.stopped; parts.broker.stopped;
            len(parts.session.messages) == 0; parts.session.stoppedRead != null;
        }
    }
}
