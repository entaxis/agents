systems 2

package native;

use agents;

enum SmallChange { none, otherPolicy, higherCeiling, otherCall }
enum SmallReply { answer, call, unsafe, partial, stale }

/// The first generation of a model binding expires at 2, the second at 4. The offer itself expires at 3.
fn smallTarget(number: agents::Attempt, generation: Int, provider: String) -> Binding {
    Binding {
        id: smallAttempt(number, number), generation: generation, usable: true,
        expires: if generation == 1 { 2 } else { 4 },
        purpose: Purpose.inference(Endpoint {
            offer: smallOffer(Route.primary, 2, 3), model: "fixture/assistant", provider: provider,
        }),
    }
}

/// The same policy, except that it allows a longer answer.
fn smallLimits(change: SmallChange) -> Requirements {
    Requirements {
        actor: Actor {tenant: 8, role: Role.support}, revision: 7, alias: "assist", region: Region.eu,
        classification: Classification.restricted, context: 8, maxOutput: if change == SmallChange.otherPolicy { 3 } else { 2 },
        structured: false, routes: [Route.primary], budget: 5, expires: 4,
    }
}

/// Counts what reaches the model provider and what comes back to the controller. It refuses nothing.
system SmallModel {
    port chat: offers ChatCompletions;
    port results: offers InferenceResults;

    state {
        requests: List<Chat> = [];
        returned: Int = 0;
        unsafe: Bool = false;
        spent: Units = 0;
        charges: List<Charge> = [];
    }

    operation request(chat: Chat) {
        update { requests: append(state.requests, chat) };
    }

    operation settle(charge: Charge) {
        update { spent: state.spent + charge.units, charges: append(state.charges, charge) };
    }

    operation missingCharge(id: AttemptId) {
        update {};
    }

    operation receive(reply: Completion, revision: Revision, at: Instant) {
        update {
            returned: state.returned + 1,
            unsafe: state.unsafe || reply.projection != Projection.accepted || !reply.complete || reply.id.number != len(state.charges),
        };
    }
}

/// Two model turns of one run, with one tool call between them. The host may repeat, lose, delay or falsify every step.
system RouterSearch {
    part router: OpenRouter { policy: smallPolicy([Route.primary], 4) };
    part model: SmallModel {};

    link requests: router.chat -> model.chat {
        deliver router.ChatRequested => model.request;
    };

    link results: router.client -> model.results {
        deliver router.Billed => model.settle;
        deliver router.Uncertain => model.missingCharge;
        deliver router.Returned => model.receive;
    };

    state {
        ended: Bool = false;
    }

    let binding: Binding? = parts.router.binding;
    let latest: AttemptId? = parts.router.latest;
    let stage: ModelStage = parts.router.stage;
    let stopped: Bool = parts.router.stopped;
    let now: Instant = parts.router.clock;
    let requests: List<Chat> = parts.model.requests;
    let charges: List<Charge> = parts.model.charges;
    let returned: Int = parts.model.returned;
    let number: agents::Attempt = if latest == null { 1 } else { latest.number };

    event Bound { binding: Binding; at: Instant; }
    event Asked { needs: Requirements; at: Instant; reservation: Reservation; request: agents::ModelRequest; messages: List<ToolMessage>; }
    event Lost { id: AttemptId; }
    event Charged { binding: Binding; provider: String; charge: Charge; }
    event Replied { binding: Binding; at: Instant; reply: Completion; }
    event Revoked {}
    event Stopped { run: agents::RunId; }

    deliver {
        Bound: [router.prepare];
        Asked: [router.infer];
        Lost: [router.missing];
        Charged: [router.bill];
        Replied: [router.complete];
        Revoked: [router.revoke];
        Stopped: [router.stop];
    }

    operation prepare(number: agents::Attempt, generation: Int, at: Instant) {
        emit Bound {binding: smallTarget(number, generation, "fixture/first"), at: at};
        update {};
    }

    /// The name of a provider without its endpoint could be served by any of its hosts.
    operation prepareUnpinned() {
        emit Bound {binding: smallTarget(1, 1, "fixture"), at: 1};
        update {};
    }

    operation infer(number: agents::Attempt, change: SmallChange, at: Instant) {
        let status = agents::IssueStatus.open;
        emit Asked {
            needs: smallLimits(change), at: at,
            reservation: Reservation {
                id: smallAttempt(number, number), route: Route.primary, ceiling: if change == SmallChange.higherCeiling { 3 } else { 2 }, expires: 3,
            },
            request: agents::ModelRequest {
                run: "r", turn: number, model: "assist", instructions: "", prompt: "Question",
                tools: if number == 1 { [agents::Tool.issueStatus] } else { [] },
                history: if number == 1 { [] } else {
                    [agents::Exchange {call: agents::Call.issueStatus(42), reply: agents::ToolReply.issueStatus(status)}]
                },
            },
            messages: if number == 1 { [] } else {
                [ToolMessage {id: if change == SmallChange.otherCall { "c9" } else { "c1" }, value: Result.issue(status)}]
            },
        };
        update {};
    }

    operation lose(number: agents::Attempt) {
        emit Lost {id: smallAttempt(number, number)};
        update {};
    }

    operation bill(generation: Int, provider: String, stale: Bool) {
        let charged = if stale { number - 1 } else { number };
        emit Charged {
            binding: smallTarget(number, generation, "fixture/first"), provider: provider,
            charge: Charge {id: smallAttempt(charged, charged), route: Route.primary, input: 1, output: 1, units: if provider == "fixture/first" { 2 } else { 1 }},
        };
        update {};
    }

    operation complete(generation: Int, kind: SmallReply, at: Instant) {
        let calls: List<FunctionCall> = if kind == SmallReply.call { [FunctionCall {id: "c1", read: Read.issue(42)}] } else { [] };
        emit Replied {
            binding: smallTarget(number, generation, "fixture/first"), at: at,
            reply: Completion {
                id: if kind == SmallReply.stale { smallAttempt(number - 1, number - 1) } else { smallAttempt(number, number) },
                complete: kind != SmallReply.partial, projection: if kind == SmallReply.unsafe { Projection.unsafe } else { Projection.accepted },
                calls: calls, answer: if kind == SmallReply.call { null } else { "Done." },
            },
        };
        update {};
    }

    operation revoke() {
        emit Revoked {};
        update { ended: true };
    }

    operation stop(run: agents::RunId) {
        emit Stopped {run: run};
        update { ended: state.ended || run == "r" };
    }

    explore {
        actions: ["prepare", "prepareUnpinned", "infer", "lose", "bill", "complete", "revoke", "stop"];
        inputs: {
            prepare: {number: [1, 2], generation: [1, 2], at: [1, 2, 3]},
            infer: {number: [1, 2], change: ["none", "otherPolicy", "higherCeiling", "otherCall"], at: [1, 2, 3]},
            lose: {number: [1, 2]},
            bill: {generation: [1, 2], provider: ["fixture/first", "fixture/second"], stale: [false, true]},
            complete: {generation: [1, 2], kind: ["answer", "call", "unsafe", "partial", "stale"], at: [1, 2, 3]},
            stop: {run: ["r", "other"]},
        };
    }

    property router-stays-valid {
        formula: "AG invariants";
    }

    property two-turns-can-return {
        formula: "EF {let.returned == 2 && len(let.charges) == 2}";
    }

    property a-turn-is-sent-once {
        formula: "AG {len(let.requests) == 0 || len(let.requests) <= let.latest.turn}";
    }

    property a-request-is-charged-once {
        formula: "AG {len(set(map(let.charges, |c| c.id))) == len(let.charges) && len(let.charges) <= len(let.requests)}";
    }

    property a-lost-bill-can-still-arrive {
        formula: "AG ({len(let.charges) < len(let.requests)} -> EF {len(let.charges) == len(let.requests)})";
    }

    property no-second-request-before-the-bill {
        formula: "AG {len(let.requests) <= len(let.charges) + 1}";
    }

    property only-the-asked-provider-bills {
        formula: "AG {all(let.charges, |c| c.units == 2)}";
    }

    property a-request-keeps-the-offered-price {
        formula: "AG ({parts.router.pending != null} -> {parts.router.pending.ceiling == 2})";
    }

    property nothing-is-sent-late {
        formula: "AG ({let.stage == \"sent\"} -> {let.now < 3 && let.now < let.binding.expires})";
    }

    property nothing-is-sent-after-the-end {
        formula: "AG ({state.ended && let.requests == []} -> AG {let.requests == []}) && AG ({state.ended && len(let.requests) == 1} -> AG {len(let.requests) == 1})";
    }

    property nothing-returns-after-the-end {
        formula: "AG ({state.ended && let.returned == 0} -> AG {let.returned == 0}) && AG ({state.ended && let.returned == 1} -> AG {let.returned == 1})";
    }

    property nothing-returns-late {
        formula: "AG ({let.returned == 0} -> AX {let.returned == 0 || let.now < 3}) && AG ({let.returned == 0 && let.binding != null && let.binding.generation == 1} -> AX {let.returned == 0 || let.now < 2})";
    }

    property nothing-returns-before-its-bill {
        formula: "AG {let.returned <= len(let.charges)}";
    }

    property only-a-safe-reply-returns {
        formula: "AG {!parts.model.unsafe}";
    }

    property only-the-pinned-provider-is-asked {
        formula: "AG {all(let.requests, |c| c.model == \"fixture/assistant\" && c.provider.only == [\"fixture/first\"] && !c.provider.allowFallbacks && c.maxTokens == 2)}";
    }

    property the-last-turn-offers-no-tool-and-keeps-its-result {
        formula: "AG {len(let.requests) < 2 || let.requests[1].tools == [] && let.requests[1].history[0].reply.id == \"c1\"}";
    }

    property a-stopped-router-takes-no-binding {
        formula: "AG ({let.stopped && let.binding == null} -> AG {let.binding == null})";
    }

    property time-never-runs-back {
        formula: "AG ({let.now == 2} -> AG {let.now >= 2})";
    }

    property a-lost-bill-does-not-end-the-run {
        formula: "AG ({let.stage == \"uncertain\" && let.now == 1 && !let.stopped && let.returned == 0} -> EF {let.returned == 1})";
    }

    property another-run-cannot-stop-a-bound-request {
        formula: "AG ({let.binding != null && !let.stopped} -> AX {!let.stopped || state.ended || let.returned > 0})";
    }
}
