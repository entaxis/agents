systems 2

package native;

use agents;

fn testActor() -> Actor {
    Actor {tenant: 8, role: Role.support}
}

fn testPolicy() -> Requirements {
    Requirements {
        actor: testActor(), revision: 7, alias: "assist", region: Region.eu,
        classification: Classification.restricted, context: 2400, maxOutput: 400,
        structured: true, routes: [Route.primary, Route.secondary], budget: 10, expires: 60,
    }
}

fn issueGrant(revision: Revision) -> Grant {
    Grant {actor: testActor(), revision: revision, resource: Read.issue(42), destination: Destination.issues, expires: 49}
}

fn orderGrant() -> Grant {
    Grant {actor: testActor(), revision: 7, resource: Read.order(9), destination: Destination.orders, expires: 49}
}

fn offer(route: Route, ceiling: Ceiling, restricted: Bool) -> Offer {
    Offer {
        actor: testActor(), revision: 7, alias: "assist", route: route, region: Region.eu,
        restricted: restricted, tools: true, structured: true, pinned: true, context: 4096,
        output: 512, ceiling: ceiling, expires: 40,
    }
}

fn routes() -> List<Offer> {
    [offer(Route.secondary, Ceiling.guaranteed(4), true), offer(Route.primary, Ceiling.guaranteed(6), true)]
}

fn attempt(turn: agents::Turn, number: agents::Attempt) -> AttemptId {
    AttemptId {run: "r", turn: turn, number: number}
}

fn charge(id: AttemptId, route: Route, units: Units) -> Charge {
    Charge {id: id, route: route, input: 700, output: 100, units: units}
}

fn proposal(id: AttemptId, call: FunctionId, read: Read) -> Completion {
    Completion {
        id: id, complete: true, projection: Projection.accepted,
        calls: [FunctionCall {id: call, read: read}], answer: null,
    }
}

fn answer(id: AttemptId, text: agents::Answer) -> Completion {
    Completion {id: id, complete: true, projection: Projection.accepted, calls: [], answer: text}
}

fn observed(id: AttemptId, call: FunctionId, grant: Grant, projection: Projection, value: Result) -> ToolReceipt {
    ToolReceipt {id: id, call: call, grant: grant, projection: projection, value: value}
}

extend system NativeSession {
    /// Interim recovery case for the issue lookup recorded in cases/native.json.
    scenario issue {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Is issue 42 open?", 1);
        step reserve("r", 1, routes(), 2);
        step expect { state.reservation.route == Route.primary; reserved == 6; };
        step sendModel(attempt(1, 1), 7, 3);
        step missingCharge(attempt(1, 1));
        step usage() expect { result.reserved == 6; result.uncertain; };
        step reserve("r", 1, routes(), 4) refused(outstanding);
        step settle(charge(attempt(1, 1), Route.primary, 5));
        step receive(proposal(attempt(1, 1), "c1", Read.issue(43)), 7, 4) refused(tool-denied);
        step receive(proposal(attempt(1, 1), "c1", Read.issue(42)), 7, 4);
        step expect { phase == agents::Phase.waitingTool; state.pending.call.id == "c1"; reserved == 0; };
        step sendRead(attempt(1, 1), "c1", issueGrant(7), 5);
        step observe(observed(attempt(1, 1), "wrong", issueGrant(7), Projection.accepted, Result.issue(agents::IssueStatus.open)), 6) refused(wrong-call);
        step observe(observed(attempt(1, 1), "c1", issueGrant(8), Projection.accepted, Result.issue(agents::IssueStatus.open)), 6) refused(revoked);
        step observe(observed(attempt(1, 1), "c1", issueGrant(7), Projection.accepted, Result.issue(agents::IssueStatus.open)), 6);
        step observe(observed(attempt(1, 1), "c1", issueGrant(7), Projection.accepted, Result.issue(agents::IssueStatus.closed)), 6) refused(not-sent);
        step reserve("r", 2, routes(), 7);
        step expect { state.reservation.route == Route.secondary; reserved == 4; };
        step sendModel(attempt(2, 2), 7, 8);
        step settle(charge(attempt(2, 2), Route.secondary, 3));
        step receive(answer(attempt(2, 2), "Issue 42 is open."), 7, 9);
        step usage() expect { result.spent == 8; result.reserved == 0; !result.uncertain; len(result.charges) == 2; };
        step measurements() expect {
            result == agents::RunMetrics {phase: agents::Phase.completed, modelTurns: 2, toolReplies: 1, waitingTools: 0};
        };
        expect {
            parts.agent.answer == "Issue 42 is open.";
            len(state.messages) == 1; state.messages[0].id == "c1";
            state.messages[0].value == Result.issue(agents::IssueStatus.open);
        }
    }

    scenario policy {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Check my order.", 1);
        step reserve("other", 1, routes(), 2) refused(wrong-turn);
        step reserve("r", 2, routes(), 2) refused(wrong-turn);
        step reserve("r", 1, [offer(Route.primary, Ceiling.guaranteed(11), true)], 2) refused(no-route);
        step reserve("r", 1, [offer(Route.primary, Ceiling.estimate(1), true)], 2) refused(no-route);
        step reserve("r", 1, [offer(Route.primary, Ceiling.unknown, true)], 2) refused(no-route);
        step reserve("r", 1, [offer(Route.primary, Ceiling.guaranteed(1), false)], 2) refused(no-route);
        step reserve("r", 1, [offer(Route.primary, Ceiling.guaranteed(1), true), offer(Route.primary, Ceiling.guaranteed(2), true)], 2) refused(conflicting-offer);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 8, 3) refused(revoked);
        step sendModel(attempt(1, 1), 7, 1) refused(expired);
        step sendModel(attempt(1, 1), 7, 40) refused(expired);
        step releaseUnsent(attempt(1, 1));
        step reserve("r", 1, [offer(Route.primary, Ceiling.guaranteed(1), true)], 3) refused(no-route);
        step reserve("r", 1, [offer(Route.secondary, Ceiling.guaranteed(1), false)], 3) refused(no-route);
        step reserve("r", 1, routes(), 3);
        step sendModel(attempt(1, 2), 7, 4);
        step releaseUnsent(attempt(1, 2)) refused(not-reserved);
        step settle(charge(attempt(1, 1), Route.primary, 4)) refused(wrong-attempt);
        step settle(charge(attempt(1, 2), Route.primary, 4)) refused(wrong-attempt);
        step settle(charge(attempt(1, 2), Route.secondary, 5)) refused(invalid-charge);
        step settle(Charge {id: attempt(1, 2), route: Route.secondary, input: 2301, output: 100, units: 3}) refused(invalid-usage);
        step settle(charge(attempt(1, 2), Route.secondary, 4));
        step settle(charge(attempt(1, 2), Route.secondary, 4)) refused(not-sent);
        expect { state.attempts == 2; state.spent == 4; reserved == 0; state.stage == ModelStage.settled; }
    }

    scenario uncertain {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Check my order.", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step missingCharge(attempt(1, 1));
        step reserve("r", 1, routes(), 4) refused(outstanding);
        step receive(answer(attempt(1, 1), "Unknown"), 7, 4) refused(not-settled);
        step releaseUnsent(attempt(1, 1)) refused(not-reserved);
        step sendModel(attempt(1, 1), 7, 4) refused(not-reserved);
        step cancel("r");
        step expect { reserved == 6; accounting.uncertain; };
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receive(answer(attempt(1, 1), "Unknown"), 7, 4) refused(not-settled);
        step reserve("r", 1, routes(), 4) refused(not-waiting);
        expect { state.spent == 3; reserved == 0; phase == agents::Phase.cancelled; parts.agent.answer == null; }
    }

    scenario decoder {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Check my order.", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receive(proposal(attempt(2, 1), "c1", Read.order(9)), 7, 4) refused(wrong-attempt);
        step receive(proposal(attempt(1, 1), "c1", Read.order(9)), 8, 4) refused(revoked);
        step receive(proposal(attempt(1, 1), "c1", Read.order(10)), 7, 4) refused(tool-denied);
        step receive(proposal(attempt(1, 1), "c1", Read.issue(41)), 7, 4) refused(tool-denied);
        step receive(proposal(attempt(1, 1), "", Read.issue(42)), 7, 4) refused(invalid-id);
        step receive(Completion {id: attempt(1, 1), complete: false, projection: Projection.accepted, calls: [FunctionCall {id: "c1", read: Read.order(9)}], answer: null}, 7, 4) refused(partial);
        step receive(Completion {id: attempt(1, 1), complete: true, projection: Projection.accepted, calls: [FunctionCall {id: "c1", read: Read.order(9)}, FunctionCall {id: "c2", read: Read.issue(42)}], answer: null}, 7, 4) refused(multiple-calls);
        step receive(Completion {id: attempt(1, 1), complete: true, projection: Projection.accepted, calls: [FunctionCall {id: "c1", read: Read.order(9)}], answer: "Done"}, 7, 4) refused(ambiguous);
        step receive(Completion {id: attempt(1, 1), complete: true, projection: Projection.unsafe, calls: [], answer: "Rejected"}, 7, 4) refused(unsafe-reply);
        step receive(answer(attempt(1, 1), " "), 7, 4) refused(invalid-answer);
        step reserve("r", 1, routes(), 4) refused(outstanding);
        expect { phase == agents::Phase.waitingModel; state.pending == null; len(state.messages) == 0; state.spent == 3; }
    }

    scenario wrong-role {
        given { params: {needs: testPolicy(), grants: [Grant {actor: Actor {tenant: 8, role: Role.reviewer}, revision: 7, resource: Read.issue(42), destination: Destination.issues, expires: 40}], maxTurns: 3} }
        step start("r", "Question", 1) refused(invalid-grant);
        expect { phase == agents::Phase.idle; state.attempts == 0; }
    }

    scenario wrong-destination {
        given { params: {needs: testPolicy(), grants: [Grant {actor: testActor(), revision: 7, resource: Read.issue(42), destination: Destination.orders, expires: 40}], maxTurns: 3} }
        step start("r", "Question", 1) refused(invalid-grant);
        expect { phase == agents::Phase.idle; state.attempts == 0; }
    }

    scenario stale-grant {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Check my order.", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receive(proposal(attempt(1, 1), "c1", Read.order(9)), 7, 4);
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 5) refused(not-sent);
        step sendRead(attempt(1, 1), "c1", issueGrant(7), 5) refused(revoked);
        step sendRead(attempt(1, 1), "c2", orderGrant(), 5) refused(wrong-call);
        step sendRead(attempt(1, 1), "c1", orderGrant(), 49) refused(revoked);
        step cancel("r");
        step sendRead(attempt(1, 1), "c1", orderGrant(), 50) refused(not-prepared);
        expect { phase == agents::Phase.cancelled; len(state.messages) == 0; state.stoppedRead == null; }
    }

    scenario recall {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Check my order.", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receive(proposal(attempt(1, 1), "c1", Read.order(9)), 7, 4);
        step sendRead(attempt(1, 1), "c1", orderGrant(), 5);
        step sendRead(attempt(1, 1), "c1", orderGrant(), 5) refused(not-prepared);
        step observe(observed(attempt(1, 1), "c2", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 6) refused(wrong-call);
        step observe(observed(attempt(1, 1), "c1", issueGrant(8), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 6) refused(revoked);
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.unsafe, Result.order(agents::OrderStatus.shipped)), 6) refused(unsafe-reply);
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.issue(agents::IssueStatus.open)), 6) refused(wrong-result);
        step missingRead(attempt(1, 1), "c1");
        step sendRead(attempt(1, 1), "c1", orderGrant(), 6) refused(not-prepared);
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 7);
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 7) refused(not-sent);
        step reserve("r", 2, routes(), 8);
        step sendModel(attempt(2, 2), 7, 9);
        step settle(charge(attempt(2, 2), Route.primary, 3));
        step receive(proposal(attempt(2, 2), "c1", Read.order(9)), 7, 10) refused(reused-id);
        step receive(answer(attempt(2, 2), "Shipped."), 7, 11);
        expect { phase == agents::Phase.completed; len(state.messages) == 1; state.messages[0].value == Result.order(agents::OrderStatus.shipped); }
    }

    scenario revoked-after-send {
        given { params: {needs: testPolicy(), grants: [issueGrant(7), orderGrant()], maxTurns: 3} }
        step start("r", "Check my order.", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receive(proposal(attempt(1, 1), "c1", Read.order(9)), 7, 4);
        step sendRead(attempt(1, 1), "c1", orderGrant(), 5);
        step observe(observed(attempt(1, 1), "c1", Grant {actor: testActor(), revision: 8, resource: Read.order(9), destination: Destination.orders, expires: 49}, Projection.accepted, Result.order(agents::OrderStatus.shipped)), 6) refused(revoked);
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 50) refused(revoked);
        step missingRead(attempt(1, 1), "c1");
        step cancel("r");
        step observe(observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)), 51) refused(not-sent);
        expect { state.stoppedRead.stage == ToolStage.uncertain; phase == agents::Phase.cancelled; len(state.messages) == 0; }
    }
}
