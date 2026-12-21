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

extend system OpenRouter {
    scenario noAmbientAuthority {
        step prepare(modelAccess(1, 11), 1) refused(unavailable);
        expect { state.sent == 0; state.binding == null; }
    }

    scenario exactEndpoint {
        given { params: {policy: testPolicy()} }
        step prepare(toolAccess(issueGrant(7), 23), 2) refused(denied);
        step prepare(modelAccess(1, 0), 2) refused(unavailable);
        step prepare(selected("fixture/first", "fixture/assistant", 2, true), 2) refused(unavailable);
        step prepare(selected("fixture/first", "fixture/assistant", 10, false), 2) refused(unavailable);
        step prepare(selected("fixture", "fixture/assistant", 10, true), 2) refused(denied);
        step prepare(selected("fixture/first", "fixture/assistant:free", 10, true), 2) refused(denied);
        step prepare(modelAccess(1, 11), 2);
        step revoke();
        step prepare(modelAccess(1, 11), 3) refused(closed);
        expect { state.stopped; state.sent == 0; }
    }
}

extend system ReadBroker {
    scenario purposeAndOwnership {
        given { params: {policy: testPolicy()} }
        step prepare(modelAccess(1, 11), 2) refused(denied);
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

extend system NativeLoop {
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
        step expect { parts.session.let.accounting.uncertain; parts.router.billed == 0; };
        step bill(1, 5);
        step partial() refused(malformed);
        step multiple() refused(malformed);
        step call(43) refused(tool-denied);
        step call(42);
        step modelAsTool() refused(denied);
        step lookup() refused(unavailable);
        expect { parts.session.spent == 5; parts.router.sent == 1; parts.router.billed == 1; len(parts.broker.calls) == 0; }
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
