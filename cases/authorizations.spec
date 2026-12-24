systems 2

package native;

use agentic-sdk;
use openrouter;

/// Synthetic authority observations and normalized provider receipts.
/// The two providers share neither audiences nor binding revisions.
fn providerName(route: agentic-sdk::RouteTier) -> String {
    match route {
        agentic-sdk::RouteTier.primary => "fixture/first",
        agentic-sdk::RouteTier.secondary => "fixture/second",
    }
}

fn modelFor(id: agentic-sdk::AttemptId, route: agentic-sdk::RouteTier, generation: Int) -> agentic-sdk::EndpointBinding {
    let target = agentic-sdk::Endpoint {
        offer: if route == agentic-sdk::RouteTier.primary { routes()[1] } else { routes()[0] },
        model: "fixture/assistant",
        provider: providerName(route),
    };
    agentic-sdk::EndpointBinding {id: id, generation: generation, expires: 30, usable: true, purpose: agentic-sdk::BindingPurpose.inference(target)}
}

fn primary(generation: Int) -> agentic-sdk::EndpointBinding {
    modelFor(attempt(1, 1), agentic-sdk::RouteTier.primary, generation)
}

fn toolAccess(grant: agentic-sdk::AccessGrant, generation: Int) -> agentic-sdk::EndpointBinding {
    agentic-sdk::EndpointBinding {id: attempt(1, 1), generation: generation, expires: 30, usable: true, purpose: agentic-sdk::BindingPurpose.read(grant)}
}

/// Independent recorded recipients see exactly the argument records declared
/// on the three public provider ports. They receive no private host state.
system ChatPeer {
    port incoming: offers openrouter::chat-completions-channel;
    state {
        received: List<openrouter::Chat> = [];
    }
    operation request(chat: openrouter::Chat) {
        let options = chat.provider;
        require chat.model == "fixture/assistant" && len(options.only) == 1 && options.order == options.only
            && options.requireParameters && !options.allowFallbacks && options.dataCollection == openrouter::DataCollection.deny
            && options.zdr && !chat.parallelToolCalls && chat.maxTokens == 400 else unsupported;
        require contains(map(routes(), |o| providerName(o.route)), options.only[0]) else unsupported;
        require (len(chat.tools) == 0) == (chat.toolChoice == openrouter::ToolChoice.none)
            && all(chat.history, |e| e.call.id == e.reply.id) else unsupported;
        update { received: append(state.received, chat) };
    }
}

system IssuePeer {
    port incoming: offers agentic-sdk::issue-lookup-channel;
    state { issues: List<agentic-sdk::IssueNumber> = []; }
    operation issue_status(issue: agentic-sdk::IssueNumber) {
        require issue == 42 else unavailable;
        update { issues: append(state.issues, issue) };
    }
}

system OrderPeer {
    port incoming: offers agentic-sdk::order-lookup-channel;
    state { orders: List<agentic-sdk::OrderNumber> = []; }
    operation lookup(order: agentic-sdk::OrderNumber) {
        require order == 9 else unavailable;
        update { orders: append(state.orders, order) };
    }
}

struct PublicSummary {
    requests: Int;
    issues: Int;
    orders: Int;
    matched: Bool;
    finalOnly: Bool;
    sameProvider: Bool;
}

#[extends(openrouter::NativeLoop)]
system NativeLoop {
    part chats: ChatPeer {};
    part issues: IssuePeer {};
    part orders: OrderPeer {};

    #[atomic(true)]
    link modelApi: router.chat -> chats.incoming {
        deliver router.ChatRequested => chats.request;
    };

    #[atomic(true)]
    link issueApi: broker.issues -> issues.incoming {
        deliver broker.IssueLookup => issues.issue_status;
    };

    #[atomic(true)]
    link orderApi: broker.orders -> orders.incoming {
        deliver broker.OrderLookup => orders.lookup;
    };

    query prompts() -> List<agentic-sdk::UserPrompt> {
        map(parts.chats.received, |chat| chat.prompt)
    }

    query transmitted() -> PublicSummary {
        let history: List<openrouter::Chat> = parts.chats.received;
        let matched = len(history) == 2 && history[0].history == [] && history[0].tools == [openrouter::Function.issue_status]
            && history[0].toolChoice == openrouter::ToolChoice.auto
            && history[0].instructions == history[1].instructions && history[0].prompt == history[1].prompt
            && history[1].history == [openrouter::RouterExchange {
                call: agentic-sdk::FunctionCall {id: "c1", read: agentic-sdk::Read.issue(42)},
                reply: agentic-sdk::ToolMessage {id: "c1", value: agentic-sdk::LookupResult.issue(agentic-sdk::IssueStatus.open)},
            }];
        PublicSummary {
            requests: len(history), issues: len(parts.issues.issues), orders: len(parts.orders.orders),
            sameProvider: len(history) == 2 && history[0].provider.only == history[1].provider.only,
            matched: matched, finalOnly: len(history) == 2 && history[1].tools == [] && history[1].toolChoice == openrouter::ToolChoice.none,
        }
    }

    operation order() {
        emit Reply {binding: primary(11), at: 4, reply: proposal(attempt(1, 1), "c1", agentic-sdk::Read.order(9))};
        update {};
    }

    operation orderLookup() {
        emit Checked {binding: toolAccess(orderGrant(), 25), at: 4};
        emit ReadRequested {id: attempt(1, 1), call: "c1", current: orderGrant(), at: 5};
        update {};
    }

    operation orderComplete() {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == 2 else closed;
        emit Reply {binding: modelFor(reservation.id, reservation.route, 11), at: 9, reply: answer(reservation.id, "Order 9 has shipped.")};
        update {};
    }

    operation orderResult() {
        emit Answered {
            binding: toolAccess(orderGrant(), 25), at: 6,
            receipt: observed(attempt(1, 1), "c1", orderGrant(), agentic-sdk::Projection.accepted, agentic-sdk::LookupResult.order(agentic-sdk::OrderStatus.shipped)),
        };
        update {};
    }

    event Begin { run: agentic-sdk::RunId; prompt: agentic-sdk::UserPrompt; at: agentic-sdk::TimePoint; }
    event Reserved { run: agentic-sdk::RunId; forTurn: agentic-sdk::Turn; offers: List<agentic-sdk::Offer>; at: agentic-sdk::TimePoint; }
    event Prepared { binding: agentic-sdk::EndpointBinding; at: agentic-sdk::TimePoint; }
    event Sent { id: agentic-sdk::AttemptId; revision: agentic-sdk::PolicyRevision; at: agentic-sdk::TimePoint; }
    event Absent { id: agentic-sdk::AttemptId; }
    event Usage { binding: agentic-sdk::EndpointBinding; provider: String; charge: agentic-sdk::Charge; }
    event Reply { binding: agentic-sdk::EndpointBinding; at: agentic-sdk::TimePoint; reply: agentic-sdk::ModelCompletion; }
    event Checked { binding: agentic-sdk::EndpointBinding; at: agentic-sdk::TimePoint; }
    event ReadRequested { id: agentic-sdk::AttemptId; call: agentic-sdk::FunctionId; current: agentic-sdk::AccessGrant; at: agentic-sdk::TimePoint; }
    event Lost { id: agentic-sdk::AttemptId; call: agentic-sdk::FunctionId; }
    event Answered { binding: agentic-sdk::EndpointBinding; at: agentic-sdk::TimePoint; receipt: agentic-sdk::ToolReceipt; }
    event Withdrawn {}
    event Halted { run: agentic-sdk::RunId; }

    deliver {
        Begin: [session.start];
        Reserved: [session.reserve];
        Prepared: [router.prepare];
        Sent: [session.sendModel];
        Absent: [router.missing];
        Usage: [router.bill];
        Reply: [router.complete];
        Checked: [broker.prepare];
        ReadRequested: [session.sendRead];
        Lost: [broker.missing];
        Answered: [broker.complete];
        Withdrawn: [router.revoke, broker.revoke];
        Halted: [session.cancel];
    }

    operation toolAsModel() {
        emit Prepared {binding: toolAccess(issueGrant(7), 23), at: 2};
        update {};
    }

    operation modelAsTool() {
        emit Checked {binding: primary(11), at: 4};
        update {};
    }

    operation foreignBill() {
        let other = agentic-sdk::Offer {
            actor: agentic-sdk::Actor {tenant: 9, role: agentic-sdk::ActorRole.support}, revision: 7, alias: "assist", route: agentic-sdk::RouteTier.primary, region: agentic-sdk::ServiceRegion.eu,
            restricted: true, tools: true, structured: true, pinned: true, context: 4096,
            output: 512, ceiling: agentic-sdk::Ceiling.guaranteed(6), expires: 40,
        };
        let target = agentic-sdk::Endpoint {offer: other, provider: "fixture/first", model: "fixture/assistant"};
        let binding = agentic-sdk::EndpointBinding {
            id: attempt(1, 1), generation: 11, expires: 30, usable: true, purpose: agentic-sdk::BindingPurpose.inference(target),
        };
        emit Usage {binding: binding, provider: target.provider, charge: charge(binding.id, agentic-sdk::RouteTier.primary, 1)};
        update {};
    }

    operation staleModel() {
        emit Prepared {binding: primary(10), at: 3};
        update {};
    }

    operation staleTool() {
        emit Checked {binding: toolAccess(issueGrant(7), 22), at: 5};
        update {};
    }

    operation differentProvider() {
        emit Usage {binding: primary(11), provider: "fixture/second", charge: charge(attempt(1, 1), agentic-sdk::RouteTier.primary, 5)};
        update {};
    }

    operation partial() {
        emit Reply {
            binding: primary(11), at: 4,
            reply: agentic-sdk::ModelCompletion {id: attempt(1, 1), complete: false, projection: agentic-sdk::Projection.accepted, calls: [], answer: null},
        };
        update {};
    }

    operation multiple() {
        emit Reply {
            binding: primary(11), at: 4,
            reply: agentic-sdk::ModelCompletion {
                id: attempt(1, 1), complete: true, projection: agentic-sdk::Projection.accepted,
                calls: [agentic-sdk::FunctionCall {id: "c1", read: agentic-sdk::Read.issue(42)}, agentic-sdk::FunctionCall {id: "c2", read: agentic-sdk::Read.issue(42)}],
                answer: null,
            },
        };
        update {};
    }

    operation finalCall() {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == 2 else closed;
        emit Reply {binding: modelFor(reservation.id, reservation.route, 11), at: 9, reply: proposal(reservation.id, "c2", agentic-sdk::Read.issue(42))};
        update {};
    }

    operation begin() {
        emit Begin {run: "r", prompt: "Is issue 42 open?", at: 1};
        update {};
    }

    operation offerRoutes() {
        emit Reserved {run: "r", forTurn: 1, offers: routes(), at: 2};
        update {};
    }

    operation allowModel(turn: agentic-sdk::Turn) {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == turn else closed;
        emit Prepared {binding: modelFor(reservation.id, reservation.route, 11), at: if turn == 1 { 2 } else { 7 }};
        update {};
    }

    operation send(turn: agentic-sdk::Turn) {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == turn else closed;
        emit Sent {id: reservation.id, revision: 7, at: if turn == 1 { 3 } else { 8 }};
        update {};
    }

    operation noCharge() {
        emit Absent {id: attempt(1, 1)};
        update {};
    }

    operation bill(turn: agentic-sdk::Turn, units: agentic-sdk::CostUnits) {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == turn else closed;
        emit Usage {
            binding: modelFor(reservation.id, reservation.route, 11),
            provider: providerName(reservation.route),
            charge: charge(reservation.id, reservation.route, units),
        };
        update {};
    }

    operation call(issue: agentic-sdk::IssueNumber) {
        emit Reply {binding: primary(11), at: 4, reply: proposal(attempt(1, 1), "c1", agentic-sdk::Read.issue(issue))};
        update {};
    }

    operation allowRead() {
        emit Checked {binding: toolAccess(issueGrant(7), 23), at: 4};
        update {};
    }

    operation lookup() {
        emit ReadRequested {id: attempt(1, 1), call: "c1", current: issueGrant(7), at: 5};
        update {};
    }

    operation missing() {
        emit Lost {id: attempt(1, 1), call: "c1"};
        update {};
    }

    operation observe(generation: Int, projection: agentic-sdk::Projection) {
        emit Answered {
            binding: toolAccess(issueGrant(7), generation), at: 6,
            receipt: observed(attempt(1, 1), "c1", issueGrant(7), projection, agentic-sdk::LookupResult.issue(agentic-sdk::IssueStatus.open)),
        };
        update {};
    }

    operation resume() {
        emit Reserved {run: "r", forTurn: 2, offers: routes(), at: 7};
        update {};
    }

    operation finish() {
        let reservation: agentic-sdk::BudgetReservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == 2 else closed;
        emit Reply {binding: modelFor(reservation.id, reservation.route, 11), at: 9, reply: answer(reservation.id, "Issue 42 is open.")};
        update {};
    }

    operation withdraw() {
        emit Withdrawn;
        update {};
    }

    operation cancel() {
        emit Halted {run: "r"};
        update {};
    }
}
