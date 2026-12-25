systems 2

/// Interim private owner checks. Only the test caller supplies synthetic references.
fn keychain() -> native::Source {
    native::Source {store: native::Store.osKeychain, generation: 11, expires: 30}
}

fn mounted() -> native::Source {
    native::Source {store: native::Store.mountedFile, generation: 23, expires: 30}
}

fn attested(binding: agentic-sdk::EndpointBinding, store: native::Store, status: native::Connection, at: agentic-sdk::TimePoint) -> native::Attestation {
    native::Attestation {
        id: binding.id, purpose: binding.purpose, status: status, at: at,
        source: native::Source {store: store, generation: binding.generation, expires: binding.expires},
    }
}

fn inferenceAt(turn: agentic-sdk::Turn, at: agentic-sdk::TimePoint) -> native::Attestation {
    attested(native::modelFor(native::attempt(turn, turn), agentic-sdk::RouteTier.primary, 11),
        native::Store.osKeychain, native::Connection.connected, at)
}

fn readAt(grant: agentic-sdk::AccessGrant, generation: Int, at: agentic-sdk::TimePoint) -> native::Attestation {
    attested(native::toolAccess(grant, generation), native::Store.mountedFile, native::Connection.connected, at)
}

fn projected(requests: Int, issues: Int, orders: Int) -> native::PublicSummary {
    native::PublicSummary {
        requests: requests, issues: issues, orders: orders, matched: requests == 2 && issues == 1,
        finalOnly: requests == 2, sameProvider: requests == 2,
    }
}

fn settled(usage: agentic-sdk::Accounting, spent: agentic-sdk::CostUnits) -> Bool {
    usage.spent == spent && usage.reserved == 0 && !usage.uncertain
}

enum Fault { swapped, storeChanged, locked, expired, wrongPurpose, rotated, stale, modelEcho, toolEcho }

extend system AccessCase {
    params { fault: Fault = Fault.swapped; direct: Bool = false; }

    let read: agentic-sdk::AccessGrant = if params.orders { native::orderGrant() } else { native::issueGrant(7) };
    let question: agentic-sdk::UserPrompt = if params.orders { "Has order 9 shipped?" } else { "Is issue 42 open?" };
    let reply: agentic-sdk::ModelCompletion = native::proposal(native::attempt(1, 1), "c1", read.resource);
    let receipt: agentic-sdk::ToolReceipt = native::observed(native::attempt(1, 1), "c1", read, agentic-sdk::Projection.accepted,
        if params.orders { agentic-sdk::LookupResult.order(agentic-sdk::OrderStatus.shipped) } else { agentic-sdk::LookupResult.issue(agentic-sdk::IssueStatus.open) });
    let repeated: String = if params.fault == Fault.modelEcho { "sample-A" } else { "sample-B" };
    let echo: agentic-sdk::ModelCompletion = if params.direct { native::proposal(native::attempt(1, 1), repeated, read.resource) }
        else { native::answer(native::attempt(1, 1), "Use " + repeated + ".") };
    let closed: Bool = parts.guard.let.released && !parts.guard.let.active;

    scenario withdrawBeforeOpen {
        step clean("Echo sample-A", "sample-A", "sample-B") expect { !result; };
        step clean("Echo sample-B", "sample-A", "sample-B") expect { !result; };
        step clean("Only the status", "sample-A", "sample-B") expect { result; };
        step guard.refs.clean(text: "Only the status") expect { !result; };
        step guard.open(run: "r", prompt: question, at: 1) refused(closed);
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-A", at: 1) refused(unavailable);
        step guard.refs.bind(model: keychain(), modelPath: "", tool: mounted(), toolPath: "sample-B", at: 1) refused(unavailable);
        step guard.refs.bind(model: keychain(), modelPath: "assistant", tool: mounted(), toolPath: "sample-B", at: 1) refused(unsafe);
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "Check the issue", at: 1) refused(unsafe);
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.refs.clean(text: "Only the status") expect { result; };
        step guard.open(run: "r", prompt: "Echo sample-A", at: 1) refused(unsafe);
        step guard.open(run: "r", prompt: "Echo sample-B", at: 1) refused(unsafe);
        step guard.open(run: "r", prompt: question, at: 30) refused(revoked);
        step guard.revoke();
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 2) refused(closed);
        step guard.bot.transmitted() expect { result == projected(0, 0, 0); };
        step guard.bot.usage() expect { settled(result, 0); };
        expect { closed; parts.guard.denials == 0; }
    }

    #[cases([{name: "issue"}, {name: "order", params: {orders: true}}])]
    scenario privateRead {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.bill(turn: 1, units: 4);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply);
        step guard.send(fact: readAt(read, 23, 5), path: "sample-B");
        step guard.result(fact: readAt(read, 23, 6), path: "sample-B", receipt: receipt);
        step guard.reserve(forTurn: 2, at: 7);
        step guard.send(fact: inferenceAt(2, 8), path: "sample-A");
        step guard.bot.bill(turn: 2, units: 2);
        step guard.completion(fact: inferenceAt(2, 9), path: "sample-A", reply: native::answer(native::attempt(2, 2), "Confirmed."));
        step guard.bot.transmitted() expect { result == if params.orders { projected(2, 0, 1) } else { projected(2, 1, 0) }; };
        step guard.bot.usage() expect { settled(result, 6); };
        step guard.bot.session.measurements() expect { result.phase == agentic-sdk::AgentRunPhase.completed; };
        expect { closed; parts.guard.denials == 0; }
    }

    #[cases([
        {name: "wrongReference"}, {name: "changedStore", params: {fault: Fault.storeChanged}},
        {name: "locked", params: {fault: Fault.locked}}, {name: "expired", params: {fault: Fault.expired}},
    ])]
    scenario deniedBeforeSend {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-B") when params.fault == Fault.swapped;
        step guard.send(fact: attested(native::primary(11), native::Store.mountedFile, native::Connection.connected, 3),
            path: "sample-A") when params.fault == Fault.storeChanged;
        step guard.send(fact: attested(native::primary(11), native::Store.osKeychain, native::Connection.configured, 3),
            path: "sample-A") when params.fault == Fault.locked;
        step guard.send(fact: inferenceAt(1, 30), path: "sample-A") when params.fault == Fault.expired;
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A") refused(closed);
        step guard.bot.transmitted() expect { result == projected(0, 0, 0); };
        step guard.bot.usage() expect { settled(result, 0); };
        expect { closed; parts.guard.denials == 1; }
    }

    scenario cancelReserved {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.bot.session.cancel(run: "r");
        step guard.revoke() refused(closed);
        step guard.bot.transmitted() expect { result == projected(0, 0, 0); };
        step guard.bot.usage() expect { settled(result, 0); };
        expect { closed; parts.guard.denials == 0; }
    }

    #[cases([{name: "withdraw"}, {name: "operatorStop", params: {direct: true}}])]
    scenario cancelAfterSend {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.cancelRun(run: "r") when params.direct;
        step guard.revoke() when !params.direct;
        step guard.revoke() refused(closed);
        step guard.bot.usage() expect { closed; result.spent == 0; result.reserved == 6; result.uncertain; };
        step guard.bot.bill(turn: 1, units: 4);
        step guard.bot.bill(turn: 1, units: 4) refused(closed);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply) refused(closed);
        step guard.bot.transmitted() expect { result == projected(1, 0, 0); };
        step guard.bot.usage() expect { settled(result, 4); len(result.charges) == 1; };
        expect { closed; parts.guard.denials == 0; }
    }

    scenario completionBeforeBill {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply) refused(closed);
        step guard.bot.bill(turn: 1, units: 4);
        step guard.bot.bill(turn: 1, units: 4) refused(closed);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply);
        step guard.revoke();
        step guard.bot.transmitted() expect { result == projected(1, 0, 0); };
        step guard.bot.usage() expect { settled(result, 4); };
        expect { closed; parts.guard.denials == 0; }
    }

    #[cases([
        {name: "rotated", params: {fault: Fault.rotated}}, {name: "stale", params: {fault: Fault.stale}}, {name: "wrongReference"},
    ])]
    scenario deniedOnCompletion {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.bill(turn: 1, units: 4);
        step guard.completion(fact: attested(native::primary(12), native::Store.osKeychain, native::Connection.connected, 4),
            path: "sample-A", reply: reply) when params.fault == Fault.rotated;
        step guard.completion(fact: attested(native::primary(11), native::Store.osKeychain, native::Connection.stale, 4),
            path: "sample-A", reply: reply) when params.fault == Fault.stale;
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-B", reply: reply) when params.fault == Fault.swapped;
        step guard.send(fact: readAt(read, 23, 5), path: "sample-B") refused(closed);
        step guard.bot.transmitted() expect { result == projected(1, 0, 0); };
        step guard.bot.usage() expect { settled(result, 4); };
        expect { closed; parts.guard.denials == 1; }
    }

    /// A billed reply that repeats a reference ends the run. The session never sees it.
    #[cases([
        {name: "modelInAnswer", params: {fault: Fault.modelEcho}}, {name: "toolInAnswer", params: {fault: Fault.toolEcho}},
        {name: "modelInCall", params: {fault: Fault.modelEcho, direct: true}}, {name: "toolInCall", params: {fault: Fault.toolEcho, direct: true}},
    ])]
    scenario echoedReply {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.bill(turn: 1, units: 4);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: echo);
        step guard.send(fact: readAt(read, 23, 5), path: "sample-B") refused(closed);
        step guard.reserve(forTurn: 2, at: 5) refused(closed);
        step guard.bot.transmitted() expect { result == projected(1, 0, 0); };
        step guard.bot.usage() expect { settled(result, 4); };
        step guard.bot.session.measurements() expect { result.phase == agentic-sdk::AgentRunPhase.cancelled; };
        expect { closed; parts.guard.denials == 1; }
    }

    #[cases([{name: "wrongReference"}, {name: "wrongPurpose", params: {fault: Fault.wrongPurpose}}])]
    scenario deniedBeforeRead {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.bill(turn: 1, units: 4);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply);
        step guard.send(fact: readAt(read, 23, 5), path: "sample-A") when params.fault == Fault.swapped;
        step guard.send(fact: readAt(native::orderGrant(), 23, 5), path: "sample-B") when params.fault == Fault.wrongPurpose;
        step guard.send(fact: readAt(read, 23, 5), path: "sample-B") refused(closed);
        step guard.bot.transmitted() expect { result == projected(1, 0, 0); };
        step guard.bot.usage() expect { settled(result, 4); };
        expect { closed; parts.guard.denials == 1; }
    }

    #[cases([
        {name: "rotated", params: {fault: Fault.rotated}}, {name: "operatorStop", params: {direct: true}}, {name: "wrongReference"},
    ])]
    scenario stoppedRead {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.bill(turn: 1, units: 4);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply);
        step guard.send(fact: readAt(read, 23, 5), path: "sample-B");
        step guard.bot.cancelRun(run: "r") when params.direct;
        step guard.result(fact: readAt(read, 24, 6), path: "sample-B", receipt: receipt) when params.fault == Fault.rotated;
        step guard.result(fact: readAt(read, 23, 6), path: "sample-A", receipt: receipt) when !params.direct && params.fault == Fault.swapped;
        step guard.result(fact: readAt(read, 23, 6), path: "sample-B", receipt: receipt) refused(closed);
        step guard.reserve(forTurn: 2, at: 7) refused(closed);
        step guard.bot.transmitted() expect { result == projected(1, 1, 0); };
        step guard.bot.usage() expect { settled(result, 4); };
        expect { closed; parts.guard.denials == if params.direct { 0 } else { 1 }; }
    }

    scenario pinnedBudget {
        step guard.refs.bind(model: keychain(), modelPath: "sample-A", tool: mounted(), toolPath: "sample-B", at: 1);
        step guard.open(run: "r", prompt: question, at: 1);
        step guard.reserve(forTurn: 1, at: 2);
        step guard.send(fact: inferenceAt(1, 3), path: "sample-A");
        step guard.bot.bill(turn: 1, units: 5);
        step guard.completion(fact: inferenceAt(1, 4), path: "sample-A", reply: reply);
        step guard.send(fact: readAt(read, 23, 5), path: "sample-B");
        step guard.result(fact: readAt(read, 23, 6), path: "sample-B", receipt: receipt);
        step guard.reserve(forTurn: 2, at: 7) refused(no-route);
        step guard.bot.usage() expect { settled(result, 5); result.attempts == 1; };
        step guard.revoke();
        step guard.bot.transmitted() expect { result == projected(1, 1, 0); };
        expect { closed; parts.guard.denials == 0; }
    }
}
