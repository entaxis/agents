systems 2

package native;

use agents;

/// Synthetic authority observations and normalized provider receipts.
/// The two providers share neither audiences nor binding revisions.
fn providerName(route: Route) -> String {
    match route {
        Route.primary => "fixture/first",
        Route.secondary => "fixture/second",
    }
}

fn modelFor(id: AttemptId, route: Route, generation: Int) -> Binding {
    let target = Endpoint {
        offer: if route == Route.primary { routes()[1] } else { routes()[0] },
        model: "fixture/assistant",
        provider: providerName(route),
    };
    Binding {id: id, generation: generation, expires: 30, usable: true, purpose: Purpose.inference(target)}
}

fn primary(generation: Int) -> Binding {
    modelFor(attempt(1, 1), Route.primary, generation)
}

fn toolAccess(grant: Grant, generation: Int) -> Binding {
    Binding {id: attempt(1, 1), generation: generation, expires: 30, usable: true, purpose: Purpose.read(grant)}
}

/// Independent recorded recipients see exactly the argument records declared
/// on the three public provider ports. They receive no private host state.
system ChatPeer {
    port incoming: offers ChatCompletions;
    state {
        received: List<Chat> = [];
    }
    operation request(chat: Chat) {
        let options = chat.provider;
        require chat.model == "fixture/assistant" && len(options.only) == 1 && options.order == options.only
            && options.requireParameters && !options.allowFallbacks && options.dataCollection == DataCollection.deny
            && options.zdr && !chat.parallelToolCalls && chat.maxTokens == 400 else unsupported;
        require contains(map(routes(), |o| providerName(o.route)), options.only[0]) else unsupported;
        require (len(chat.tools) == 0) == (chat.toolChoice == ToolChoice.none)
            && all(chat.history, |e| e.call.id == e.reply.id) else unsupported;
        update { received: append(state.received, chat) };
    }
}

system IssuePeer {
    port incoming: offers IssueLookup;
    state { issues: List<agents::IssueNumber> = []; }
    operation issue_status(issue: agents::IssueNumber) {
        require issue == 42 else unavailable;
        update { issues: append(state.issues, issue) };
    }
}

system OrderPeer {
    port incoming: offers OrderLookup;
    state { orders: List<agents::OrderNumber> = []; }
    operation lookup(order: agents::OrderNumber) {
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

extend system NativeLoop {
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

    query prompts() -> List<agents::Prompt> {
        map(parts.chats.received, |chat| chat.prompt)
    }

    query transmitted() -> PublicSummary {
        let history: List<Chat> = parts.chats.received;
        let matched = len(history) == 2 && history[0].history == [] && history[0].tools == [Function.issue_status]
            && history[0].toolChoice == ToolChoice.auto
            && history[0].instructions == history[1].instructions && history[0].prompt == history[1].prompt
            && history[1].history == [Exchange {
                call: FunctionCall {id: "c1", read: Read.issue(42)},
                reply: ToolMessage {id: "c1", value: Result.issue(agents::IssueStatus.open)},
            }];
        PublicSummary {
            requests: len(history), issues: len(parts.issues.issues), orders: len(parts.orders.orders),
            sameProvider: len(history) == 2 && history[0].provider.only == history[1].provider.only,
            matched: matched, finalOnly: len(history) == 2 && history[1].tools == [] && history[1].toolChoice == ToolChoice.none,
        }
    }

    operation order() {
        emit Reply {binding: primary(11), at: 4, reply: proposal(attempt(1, 1), "c1", Read.order(9))};
        update {};
    }

    operation orderLookup() {
        emit Checked {binding: toolAccess(orderGrant(), 25), at: 4};
        emit ReadRequested {id: attempt(1, 1), call: "c1", current: orderGrant(), at: 5};
        update {};
    }

    operation orderComplete() {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == 2 else closed;
        emit Reply {binding: modelFor(reservation.id, reservation.route, 11), at: 9, reply: answer(reservation.id, "Order 9 has shipped.")};
        update {};
    }

    operation orderResult() {
        emit Answered {
            binding: toolAccess(orderGrant(), 25), at: 6,
            receipt: observed(attempt(1, 1), "c1", orderGrant(), Projection.accepted, Result.order(agents::OrderStatus.shipped)),
        };
        update {};
    }

    event Begin { run: agents::RunId; prompt: agents::Prompt; at: Instant; }
    event Reserved { run: agents::RunId; forTurn: agents::Turn; offers: List<Offer>; at: Instant; }
    event Prepared { binding: Binding; at: Instant; }
    event Sent { id: AttemptId; revision: Revision; at: Instant; }
    event Absent { id: AttemptId; }
    event Usage { binding: Binding; provider: String; charge: Charge; }
    event Reply { binding: Binding; at: Instant; reply: Completion; }
    event Checked { binding: Binding; at: Instant; }
    event ReadRequested { id: AttemptId; call: FunctionId; current: Grant; at: Instant; }
    event Lost { id: AttemptId; call: FunctionId; }
    event Answered { binding: Binding; at: Instant; receipt: ToolReceipt; }
    event Withdrawn {}
    event Halted { run: agents::RunId; }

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
        let other = Offer {
            actor: Actor {tenant: 9, role: Role.support}, revision: 7, alias: "assist", route: Route.primary, region: Region.eu,
            restricted: true, tools: true, structured: true, pinned: true, context: 4096,
            output: 512, ceiling: Ceiling.guaranteed(6), expires: 40,
        };
        let target = Endpoint {offer: other, provider: "fixture/first", model: "fixture/assistant"};
        let binding = Binding {
            id: attempt(1, 1), generation: 11, expires: 30, usable: true, purpose: Purpose.inference(target),
        };
        emit Usage {binding: binding, provider: target.provider, charge: charge(binding.id, Route.primary, 1)};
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
        emit Usage {binding: primary(11), provider: "fixture/second", charge: charge(attempt(1, 1), Route.primary, 5)};
        update {};
    }

    operation partial() {
        emit Reply {
            binding: primary(11), at: 4,
            reply: Completion {id: attempt(1, 1), complete: false, projection: Projection.accepted, calls: [], answer: null},
        };
        update {};
    }

    operation multiple() {
        emit Reply {
            binding: primary(11), at: 4,
            reply: Completion {
                id: attempt(1, 1), complete: true, projection: Projection.accepted,
                calls: [FunctionCall {id: "c1", read: Read.issue(42)}, FunctionCall {id: "c2", read: Read.issue(42)}],
                answer: null,
            },
        };
        update {};
    }

    operation finalCall() {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == 2 else closed;
        emit Reply {binding: modelFor(reservation.id, reservation.route, 11), at: 9, reply: proposal(reservation.id, "c2", Read.issue(42))};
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

    operation allowModel(turn: agents::Turn) {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == turn else closed;
        emit Prepared {binding: modelFor(reservation.id, reservation.route, 11), at: if turn == 1 { 2 } else { 7 }};
        update {};
    }

    operation send(turn: agents::Turn) {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == turn else closed;
        emit Sent {id: reservation.id, revision: 7, at: if turn == 1 { 3 } else { 8 }};
        update {};
    }

    operation noCharge() {
        emit Absent {id: attempt(1, 1)};
        update {};
    }

    operation bill(turn: agents::Turn, units: Units) {
        let reservation: Reservation? = parts.session.reservation;
        require reservation != null && reservation.id.turn == turn else closed;
        emit Usage {
            binding: modelFor(reservation.id, reservation.route, 11),
            provider: providerName(reservation.route),
            charge: charge(reservation.id, reservation.route, units),
        };
        update {};
    }

    operation call(issue: agents::IssueNumber) {
        emit Reply {binding: primary(11), at: 4, reply: proposal(attempt(1, 1), "c1", Read.issue(issue))};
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

    operation observe(generation: Int, projection: Projection) {
        emit Answered {
            binding: toolAccess(issueGrant(7), generation), at: 6,
            receipt: observed(attempt(1, 1), "c1", issueGrant(7), projection, Result.issue(agents::IssueStatus.open)),
        };
        update {};
    }

    operation resume() {
        emit Reserved {run: "r", forTurn: 2, offers: routes(), at: 7};
        update {};
    }

    operation finish() {
        let reservation: Reservation? = parts.session.reservation;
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
