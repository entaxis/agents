systems 2

package native;

use agents;

/// Small limits, so that a search reaches every state. Time runs from 0 to 3.
fn smallPolicy(routes: List<Route>, expires: Instant) -> Requirements {
    Requirements {
        actor: Actor {tenant: 8, role: Role.support}, revision: 7, alias: "assist", region: Region.eu,
        classification: Classification.restricted, context: 8, maxOutput: 2, structured: false,
        routes: routes, budget: 5, expires: expires,
    }
}

fn smallGrant(revision: Revision) -> Grant {
    Grant {
        actor: Actor {tenant: 8, role: Role.support}, revision: revision, resource: Read.issue(42),
        destination: Destination.issues, expires: 3,
    }
}

fn smallOffer(route: Route, ceiling: Units, expires: Instant) -> Offer {
    Offer {
        actor: Actor {tenant: 8, role: Role.support}, revision: 7, alias: "assist", route: route, region: Region.eu,
        restricted: true, tools: true, structured: false, pinned: true, context: 8, output: 3,
        ceiling: Ceiling.guaranteed(ceiling), expires: expires,
    }
}

fn smallAttempt(turn: agents::Turn, number: agents::Attempt) -> AttemptId {
    AttemptId {run: "r", turn: turn, number: number}
}

/// The attempt itself for 0, a stale one for 1.
fn previous(id: AttemptId, back: Int) -> AttemptId {
    AttemptId {run: id.run, turn: id.turn, number: id.number - back}
}

fn smallCall(id: AttemptId, call: FunctionId, issue: agents::IssueNumber) -> Completion {
    Completion {
        id: id, complete: true, projection: Projection.accepted,
        calls: [FunctionCall {id: call, read: Read.issue(issue)}], answer: null,
    }
}

/// Records what really leaves the controller. It refuses nothing, so a repeated or late request stays visible.
system SmallProvider {
    port model: offers Inference;
    port tools: offers ReadTools;

    state {
        requests: List<Reservation> = [];
        reads: List<FunctionCall> = [];
        closed: Bool = false;
        late: Bool = false;
        afterClose: Bool = false;
        otherGrant: Bool = false;
        binding: Binding? = null;
        pending: Reservation? = null;
        sent: Int = 0;
        billed: Int = 0;
    }

    operation infer(needs: Requirements, at: Instant, reservation: Reservation, request: agents::ModelRequest, messages: List<ToolMessage>) {
        let needsGrant = len(request.tools) > 0 || len(messages) > 0;
        update {
            requests: append(state.requests, reservation),
            late: state.late || at >= reservation.expires || at >= needs.expires || needsGrant && at >= smallGrant(7).expires,
            afterClose: state.afterClose || state.closed,
        };
    }

    operation invoke(id: AttemptId, call: FunctionCall, grant: Grant, at: Instant) {
        update {
            reads: append(state.reads, call), late: state.late || at >= grant.expires,
            afterClose: state.afterClose || state.closed,
            otherGrant: state.otherGrant || grant.resource != call.read,
        };
    }

    operation stop(run: agents::RunId) {
        update { closed: true };
    }
}

/// A host that may repeat, lose or delay every step of one run, and withdraw the policy.
/// The primary route costs up to 3 and expires at 2. The secondary route costs up to 2.
/// A released route is not tried again in the same turn. After both are released, the run can only be cancelled.
system NativeSearch {
    params {
        turns: agents::Turn = 2;
        routes: List<Route> = [Route.primary, Route.secondary];
        expires: Instant = 4;
    }

    part session: NativeSession {
        needs: smallPolicy(params.routes, params.expires), maxTurns: params.turns,
        grants: if params.turns > 1 { [smallGrant(7)] } else { [] },
    };
    part provider: SmallProvider {};

    link requests: session.inference -> provider.model {
        deliver session.ModelSent => provider.infer;
        deliver session.Stopped => provider.stop;
    };

    link reads: session.tools -> provider.tools {
        deliver session.ReadSent => provider.invoke;
    };

    state {
        revision: Revision = 7;
    }

    let turn: agents::Turn = parts.session.let.turn;
    let current: AttemptId = smallAttempt(turn, parts.session.attempts);
    let pendingCall: FunctionId = if parts.session.pending == null { "c1" } else { parts.session.pending.call.id };
    let active: Bool = parts.session.let.active;
    let answered: Bool = parts.session.answered;
    let stage: ModelStage = parts.session.stage;
    let spent: Units = parts.session.spent;
    let charges: List<Charge> = parts.session.charges;
    let requests: List<Reservation> = parts.provider.requests;
    let reads: List<FunctionCall> = parts.provider.reads;
    let results: Int = len(parts.session.messages);
    let now: Instant = parts.session.clock;
    /// The most that the provider can still ask for, from its own requests.
    let exposure: Units = spent + sum(map(filter(requests, |r| !contains(map(charges, |c| c.id), r.id)), |r| r.ceiling));

    event Started { run: agents::RunId; prompt: agents::Prompt; at: Instant; }
    event Offered { run: agents::RunId; forTurn: agents::Turn; offers: List<Offer>; at: Instant; }
    event Released { id: AttemptId; }
    event Sent { id: AttemptId; revision: Revision; at: Instant; }
    event ChargeLost { id: AttemptId; }
    event Charged { charge: Charge; }
    event Replied { reply: Completion; revision: Revision; at: Instant; }
    event ReadStarted { id: AttemptId; call: FunctionId; current: Grant; at: Instant; }
    event ReadLost { id: AttemptId; call: FunctionId; }
    event ReadDone { receipt: ToolReceipt; at: Instant; }
    event Cancelled { run: agents::RunId; }
    event Revoked { run: agents::RunId; }

    deliver {
        Started: [session.start];
        Offered: [session.reserve];
        Released: [session.releaseUnsent];
        Sent: [session.sendModel];
        ChargeLost: [session.missingCharge];
        Charged: [session.settle];
        Replied: [session.receive];
        ReadStarted: [session.sendRead];
        ReadLost: [session.missingRead];
        ReadDone: [session.observe];
        Cancelled: [session.cancel];
        Revoked: [provider.stop];
    }

    operation start() {
        emit Started {run: "r", prompt: "Question", at: 0};
        update {};
    }

    operation reserve(at: Instant) {
        emit Offered {
            run: "r", forTurn: turn, at: at,
            offers: [smallOffer(Route.secondary, 2, 9), smallOffer(Route.primary, 3, 2)],
        };
        update {};
    }

    operation release(back: Int) {
        emit Released {id: previous(current, back)};
        update {};
    }

    operation send(back: Int, at: Instant) {
        emit Sent {id: previous(current, back), revision: state.revision, at: at};
        update {};
    }

    operation loseCharge(back: Int) {
        emit ChargeLost {id: previous(current, back)};
        update {};
    }

    operation charge(route: Route, units: Units) {
        emit Charged {charge: Charge {id: current, route: route, input: 1, output: 1, units: units}};
        update {};
    }

    operation chargeStale() {
        let held: Reservation? = parts.session.reservation;
        emit Charged {
            charge: Charge {id: previous(current, 1), route: if held == null { Route.primary } else { held.route }, input: 1, output: 1, units: 2},
        };
        update {};
    }

    operation answer(back: Int, at: Instant) {
        emit Replied {
            reply: Completion {id: previous(current, back), complete: true, projection: Projection.accepted, calls: [], answer: "Done."},
            revision: state.revision, at: at,
        };
        update {};
    }

    /// A second call takes a new id, or repeats the first one.
    operation propose(repeat: Bool, at: Instant) {
        let call = if results == 0 || repeat { "c1" } else { "c2" };
        emit Replied {reply: smallCall(current, call, 42), revision: state.revision, at: at};
        update {};
    }

    operation overreach(at: Instant) {
        emit Replied {reply: smallCall(current, "c3", 43), revision: state.revision, at: at};
        update {};
    }

    operation lookup(wrong: Bool, at: Instant) {
        emit ReadStarted {id: current, call: if wrong { "c9" } else { pendingCall }, current: smallGrant(state.revision), at: at};
        update {};
    }

    /// A valid grant of the same actor, but for another issue.
    operation lookupOther() {
        emit ReadStarted {
            id: current, call: pendingCall, at: now,
            current: Grant {
                actor: Actor {tenant: 8, role: Role.support}, revision: 7, resource: Read.issue(43),
                destination: Destination.issues, expires: 3,
            },
        };
        update {};
    }

    operation loseRead() {
        emit ReadLost {id: current, call: pendingCall};
        update {};
    }

    operation observe(wrong: Bool, at: Instant) {
        emit ReadDone {
            receipt: ToolReceipt {
                id: current, call: if wrong { "c9" } else { pendingCall }, grant: smallGrant(state.revision),
                projection: Projection.accepted, value: Result.issue(agents::IssueStatus.open),
            },
            at: at,
        };
        update {};
    }

    operation cancel() {
        emit Cancelled {run: "r"};
        update {};
    }

    operation revoke() {
        require state.revision == 7 else done;
        emit Revoked {run: "r"};
        update { revision: 8 };
    }

    explore {
        actions: ["start", "reserve", "release", "send", "loseCharge", "charge", "chargeStale", "answer", "propose", "overreach", "lookup", "lookupOther", "loseRead", "observe", "cancel", "revoke"];
        inputs: {
            reserve: {at: [1, 2, 3]},
            release: {back: [0, 1]},
            send: {back: [0, 1], at: [1, 2, 3]},
            loseCharge: {back: [0, 1]},
            charge: {route: ["primary", "secondary"], units: [0, 3, 4]},
            answer: {back: [0, 1], at: [1, 2, 3]},
            propose: {repeat: [false, true], at: [1, 2, 3]},
            overreach: {at: [1, 2, 3]},
            lookup: {wrong: [false, true], at: [1, 2, 3]},
            observe: {wrong: [false, true], at: [1, 2, 3]},
        };
    }

    property run-stays-valid {
        formula: "AG invariants";
    }

    property can-answer-after-a-read {
        formula: "EF {let.answered && let.results == 1 && len(let.charges) == 2}";
    }

    property provider-cannot-ask-for-more-than-the-budget {
        formula: "AG {let.exposure <= 5}";
    }

    property a-turn-is-sent-once {
        formula: "AG {len(set(map(let.requests, |r| r.id.turn))) == len(let.requests)}";
    }

    property a-turn-is-charged-once {
        formula: "AG {len(set(map(let.charges, |c| c.id.turn))) == len(let.charges)}";
    }

    property a-released-route-gives-way-to-the-next {
        formula: "EF {let.turn == 1 && let.answered && parts.session.attempts == 2}";
    }

    property a-turn-tries-each-route-once {
        formula: "AG {parts.session.attempts <= 2 * let.turn}";
    }

    property only-a-sent-request-is-charged {
        formula: "AG {all(let.charges, |c| contains(map(let.requests, |r| r.id), c.id) && filter(let.requests, |r| r.id == c.id)[0].route == c.route)}";
    }

    property nothing-is-sent-late {
        formula: "AG {!parts.provider.late}";
    }

    property nothing-is-sent-after-a-stop {
        formula: "AG {!parts.provider.afterClose}";
    }

    property a-lost-bill-can-still-arrive {
        formula: "AG ({let.exposure > let.spent} -> EF {let.exposure == let.spent})";
    }

    property a-lost-bill-does-not-end-the-run {
        formula: "AG ({let.active && let.stage == \"uncertain\" && let.now == 1 && state.revision == 7} -> EF {let.answered})";
    }

    property a-lost-read-does-not-end-the-run {
        formula: "AG ({parts.session.pending != null && parts.session.pending.stage == \"uncertain\" && let.now == 1 && state.revision == 7} -> EF {let.answered})";
    }

    property an-open-run-can-be-ended {
        formula: "AG ({let.active} -> EX {!let.active})";
    }

    property a-stop-is-final {
        formula: "AG ({parts.session.cancelled} -> AG {!let.active && !let.answered && parts.session.pending == null})";
    }

    property a-withdrawn-policy-releases-no-answer {
        formula: "AG ({state.revision == 8 && !let.answered} -> AG {!let.answered})";
    }

    property only-the-granted-issue-is-read {
        formula: "AG {all(let.reads, |c| c.read == Read.issue(42))}";
    }

    property a-read-uses-its-own-grant {
        formula: "AG {!parts.provider.otherGrant}";
    }

    property time-never-runs-back {
        formula: "AG ({let.now == 2} -> AG {let.now >= 2})";
    }

    property a-read-runs-once {
        formula: "AG {len(set(map(let.reads, |c| c.id))) == len(let.reads)}";
    }

    property an-expired-result-is-not-used {
        formula: "AG ({let.results == 1 && !let.answered} -> AX {!let.answered || let.now < 3})";
    }

    property an-expired-offer-gives-no-answer {
        formula: "AG ({let.stage == \"settled\" && parts.session.reservation.route == \"primary\"} -> AX {!let.answered || let.now < 2})";
    }

    property an-expired-result-is-not-kept {
        formula: "AG ({let.results == 0} -> AX {let.results == 0 || let.now < 3})";
    }

    property an-unsent-run-can-answer-while-a-route-is-left {
        formula: "AG ({let.active && let.requests == [] && let.now == 1 && state.revision == 7 && len(parts.session.tried) < 2} -> EF {let.answered})";
    }

    property three-turns-stay-valid {
        params: {turns: 3, routes: [Route.secondary]};
        formula: "AG invariants";
    }

    property three-turns-can-read-twice {
        params: {turns: 3, routes: [Route.secondary]};
        formula: "EF {len(let.reads) == 2 && let.results == 2}";
    }

    property a-call-id-is-never-used-again {
        params: {turns: 3, routes: [Route.secondary]};
        formula: "AG {len(set(map(let.reads, |c| c.id))) == len(let.reads)}";
    }

    property three-turns-stay-in-the-budget {
        params: {turns: 3, routes: [Route.secondary]};
        formula: "AG {let.exposure <= 5}";
    }

    property one-turn-sends-nothing-late {
        params: {turns: 1, expires: 3};
        formula: "AG {!parts.provider.late}";
    }

    property one-turn-answers-in-time {
        params: {turns: 1, expires: 3};
        formula: "AG ({!let.answered} -> AX {!let.answered || let.now < 3})";
    }

    property one-turn-can-answer {
        params: {turns: 1, expires: 3};
        formula: "EF {let.answered}";
    }
}
