systems 2

package native;

use agents;

fn offered(grants: List<Grant>) -> agents::ToolGrants {
    let allowed = map(grants, |g| tool(g.resource));
    filter([agents::Tool.lookup, agents::Tool.issueStatus], |t| contains(allowed, t))
}

/// Host-side controller. A provider receives one outbound event. Only its trusted decoder reports results.
system NativeSession {
    params {
        needs: Requirements = disabled();
        instructions: agents::Instructions = "";
        maxTurns: agents::Turn = 1;
        grants: List<Grant> = [];
    }

    part agent: agents::AgentSession {
        model: params.needs.alias,
        instructions: params.instructions,
        tools: offered(params.grants),
        maxTurns: params.maxTurns,
    };

    state {
        run: agents::RunId? = null;
        answered: Bool = false;
        cancelled: Bool = false;
        clock: Instant = 0;
        tried: List<Route> = [];
        attempts: Int = 0;
        reservation: Reservation? = null;
        stage: ModelStage = ModelStage.idle;
        spent: Units = 0;
        charges: List<Charge> = [];
        pending: ToolIntent? = null;
        messages: List<ToolMessage> = [];
        stoppedRead: ToolIntent? = null;
    }

    let phase: agents::Phase = parts.agent.phase;
    let active: Bool = phase == agents::Phase.waitingModel || phase == agents::Phase.waitingTool;
    let turn: agents::Turn = len(parts.agent.history) + 1;
    let offering: Bool = turn < params.maxTurns && len(params.grants) > 0;
    let reserved: Units = if state.reservation != null && state.stage != ModelStage.settled {
        state.reservation.ceiling
    } else { 0 };
    let accounting: Accounting = Accounting {
        spent: state.spent, reserved: reserved, attempts: state.attempts,
        uncertain: state.stage == ModelStage.uncertain, charges: state.charges,
    };
    let sent: Bool = state.stage == ModelStage.sent || state.stage == ModelStage.uncertain;

    invariant parts.agent.run == state.run;
    invariant (phase == agents::Phase.completed) == state.answered;
    invariant (phase == agents::Phase.cancelled) == state.cancelled;
    invariant phase != agents::Phase.failed;
    invariant state.spent == sum(map(state.charges, |c| c.units));
    invariant all(state.charges, |c| c.units >= 0 && c.id.run == state.run && c.id.number <= state.attempts && c.id.number > 0);
    invariant len(state.charges) <= state.attempts;
    invariant len(set(map(state.charges, |c| c.id.turn))) == len(state.charges);
    invariant state.pending == null || state.pending.id.run == state.run && state.pending.id.turn == turn
        && state.pending.grant.resource == state.pending.call.read && state.pending.grant.actor == params.needs.actor
        && state.pending.grant.revision == params.needs.revision;
    invariant (state.stage == ModelStage.idle) == (state.reservation == null);
    invariant phase == agents::Phase.idle || (state.spent >= 0 && state.spent + reserved <= params.needs.budget);
    invariant len(set(state.tried)) == len(state.tried);
    invariant len(set(map(state.charges, |c| c.id))) == len(state.charges);
    invariant len(set(map(state.messages, |m| m.id))) == len(state.messages);
    invariant len(state.messages) == len(parts.agent.history);
    invariant phase != agents::Phase.waitingTool || state.pending != null;
    invariant state.pending == null || phase == agents::Phase.waitingTool && state.reservation == null;
    invariant state.stoppedRead == null || phase == agents::Phase.cancelled;
    invariant state.reservation == null || state.reservation.id.run == parts.agent.run && state.reservation.id.turn == turn;
    invariant active || state.stage == ModelStage.idle || state.stage == ModelStage.uncertain;

    event Opened { run: agents::RunId; prompt: agents::Prompt; }
    event IssueRequested { run: agents::RunId; turn: agents::Turn; issue: agents::IssueNumber; }
    event OrderRequested { run: agents::RunId; turn: agents::Turn; order: agents::OrderNumber; }
    event IssueReported { run: agents::RunId; turn: agents::Turn; status: agents::IssueStatus; }
    event OrderReported { run: agents::RunId; turn: agents::Turn; status: agents::OrderStatus; }
    event Completed { run: agents::RunId; turn: agents::Turn; text: agents::Answer; }
    event Stopped { run: agents::RunId; }

    deliver {
        Opened: [agent.start];
        IssueRequested: [agent.requestIssue];
        OrderRequested: [agent.requestLookup];
        IssueReported: [agent.reportIssue];
        OrderReported: [agent.reportLookup];
        Completed: [agent.finish];
        Stopped: [agent.cancel];
    }

    /// Internal controller events go only to trusted host ports. The outbound
    /// model and tool projections are assembled after the binding check.
    event ModelSent {
        needs: Requirements;
        at: Instant;
        reservation: Reservation;
        request: agents::ModelRequest;
        messages: List<ToolMessage>;
    }

    event ReadSent { id: AttemptId; call: FunctionCall; grant: Grant; at: Instant; }

    operation start(run: agents::RunId, prompt: agents::Prompt, at: Instant) {
        require phase == agents::Phase.idle else already-started;
        require type_problems(params.needs, Requirements) == [], configured(params.needs, at) else no-policy;
        require params.maxTurns > 0, len(params.grants) == 0 || params.maxTurns > 1 else invalid-limit;
        require all(params.grants, |g| validGrant(g, params.needs, at)) else invalid-grant;
        require len(set(map(params.grants, |g| g.resource))) == len(params.grants) else duplicate-grant;
        require matches_regex(run, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$"), trim(prompt) != "" else invalid-start;
        emit Opened {run: run, prompt: prompt};
        update { run: run, clock: at };
    }

    operation reserve(run: agents::RunId, forTurn: agents::Turn, offers: List<Offer>, at: Instant) {
        require phase == agents::Phase.waitingModel else not-waiting;
        require run == parts.agent.run, forTurn == turn else wrong-turn;
        require state.stage == ModelStage.idle else outstanding;
        require at >= state.clock, at < params.needs.expires else expired;
        require !offering || all(params.grants, |g| validGrant(g, params.needs, at)) else expired;
        require reusable(parts.agent.history, params.grants, params.needs, at) else expired;
        require len(set(map(offers, |o| o.route))) == len(offers) else conflicting-offer;
        let choice = selectRoute(params.needs, offers, state.tried, offering, params.needs.budget - state.spent, at);
        require choice != null else no-route;
        update {
            stage: ModelStage.reserved, clock: at, attempts: state.attempts + 1,
            tried: append(state.tried, choice.route),
            reservation: Reservation {
                id: AttemptId {run: run, turn: turn, number: state.attempts + 1},
                route: choice.route, ceiling: bound(choice.ceiling), expires: choice.expires,
            },
        };
    }

    operation releaseUnsent(id: AttemptId) {
        require state.stage == ModelStage.reserved, state.reservation.id == id else not-reserved;
        update { reservation: null, stage: ModelStage.idle };
    }

    operation sendModel(id: AttemptId, revision: Revision, at: Instant) {
        require phase == agents::Phase.waitingModel, state.stage == ModelStage.reserved else not-reserved;
        require state.reservation.id == id else wrong-attempt;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < state.reservation.expires, at < params.needs.expires else expired;
        require !offering || all(params.grants, |g| validGrant(g, params.needs, at)) else expired;
        require reusable(parts.agent.history, params.grants, params.needs, at) else expired;
        let request = match parts.agent.let.nextRequest { agents::Dispatch.model(input) => input, _ => null };
        require request != null else not-waiting;
        emit ModelSent {needs: params.needs, at: at, reservation: state.reservation, request: request, messages: state.messages};
        update { clock: at, stage: ModelStage.sent };
    }

    operation missingCharge(id: AttemptId) {
        require state.stage == ModelStage.sent, state.reservation.id == id else not-sent;
        update { stage: ModelStage.uncertain };
    }

    operation settle(charge: Charge) {
        require sent else not-sent;
        require state.reservation.id == charge.id, state.reservation.route == charge.route else wrong-attempt;
        require charge.units >= 0, charge.units <= reserved else invalid-charge;
        require charge.output >= 0, charge.output <= params.needs.maxOutput else invalid-usage;
        require charge.input >= 0, charge.input <= params.needs.context - charge.output else invalid-usage;
        update {
            spent: state.spent + charge.units, charges: append(state.charges, charge),
            stage: if active { ModelStage.settled } else { ModelStage.idle },
            reservation: if active { state.reservation } else { null },
        };
    }

    operation receive(reply: Completion, revision: Revision, at: Instant) {
        require phase == agents::Phase.waitingModel, state.stage == ModelStage.settled else not-settled;
        require state.reservation.id == reply.id else wrong-attempt;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < params.needs.expires else expired;
        require at < state.reservation.expires, reusable(parts.agent.history, params.grants, params.needs, at) else expired;
        require reply.projection == Projection.accepted else unsafe-reply;
        require reply.complete else partial;
        require len(reply.calls) <= 1 else multiple-calls;
        require (len(reply.calls) == 1) == (reply.answer == null) else ambiguous;
        require reply.answer == null || trim(reply.answer) != "" else invalid-answer;
        let call = if len(reply.calls) == 1 { reply.calls[0] } else { null };
        require call == null || offering else tool-denied;
        require call == null || matches_regex(call.id, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,127}$") else invalid-id;
        require call == null || !contains(map(state.messages, |m| m.id), call.id) else reused-id;
        let grant = if call != null { authorized(params.grants, params.needs, call.read, at) } else { null };
        require call == null || grant != null else tool-denied;
        let issue = if call == null { null } else { match call.read { Read.issue(n) => n, _ => null } };
        let order = if call == null { null } else { match call.read { Read.order(n) => n, _ => null } };
        emit IssueRequested {run: reply.id.run, turn: turn, issue: issue} when issue != null;
        emit OrderRequested {run: reply.id.run, turn: turn, order: order} when order != null;
        emit Completed {run: reply.id.run, turn: turn, text: reply.answer} when reply.answer != null;
        update {
            stage: ModelStage.idle, reservation: null, clock: at, answered: reply.answer != null,
            pending: if call != null {
                ToolIntent {id: reply.id, call: call, grant: grant, stage: ToolStage.prepared}
            } else { null },
        };
    }

    operation sendRead(id: AttemptId, call: FunctionId, current: Grant, at: Instant) {
        require state.pending != null, state.pending.stage == ToolStage.prepared else not-prepared;
        require state.pending.id == id, state.pending.call.id == call else wrong-call;
        require at >= state.clock, validGrant(current, params.needs, at), current == state.pending.grant else revoked;
        emit ReadSent {id: id, call: state.pending.call, grant: current, at: at};
        update {
            pending: ToolIntent {id: id, call: state.pending.call, grant: current, stage: ToolStage.sent},
            clock: at,
        };
    }

    operation missingRead(id: AttemptId, call: FunctionId) {
        require state.pending != null, state.pending.stage == ToolStage.sent else not-sent;
        require state.pending.id == id, state.pending.call.id == call else wrong-call;
        update {
            pending: ToolIntent {id: id, call: state.pending.call, grant: state.pending.grant, stage: ToolStage.uncertain},
        };
    }

    operation observe(receipt: ToolReceipt, at: Instant) {
        require state.pending != null, state.pending.stage != ToolStage.prepared else not-sent;
        require state.pending.id == receipt.id, state.pending.call.id == receipt.call else wrong-call;
        require at >= state.clock, validGrant(receipt.grant, params.needs, at), receipt.grant == state.pending.grant else revoked;
        require receipt.projection == Projection.accepted else unsafe-reply;
        require matchesResult(receipt.grant, receipt.value) else wrong-result;
        let issue = match receipt.value { Result.issue(value) => value, _ => null };
        let order = match receipt.value { Result.order(value) => value, _ => null };
        emit IssueReported {run: receipt.id.run, turn: turn, status: issue} when issue != null;
        emit OrderReported {run: receipt.id.run, turn: turn, status: order} when order != null;
        update {
            pending: null, tried: [], clock: at,
            messages: append(state.messages, ToolMessage {id: receipt.call, value: receipt.value}),
        };
    }

    operation cancel(run: agents::RunId) {
        require active, parts.agent.run == run else inactive;
        emit Stopped {run: run};
        update {
            cancelled: true, reservation: if sent { state.reservation } else { null },
            stage: if sent { ModelStage.uncertain } else { ModelStage.idle },
            stoppedRead: if state.pending != null && state.pending.stage != ToolStage.prepared { state.pending } else { null },
            pending: null,
        };
    }

    query usage() -> Accounting {
        accounting
    }

    query measurements() -> agents::RunMetrics {
        parts.agent.let.metrics
    }

    scenario deny-by-default {
        step start("r", "Question", 1) refused(no-policy);
        expect { phase == agents::Phase.idle; reserved == 0; }
    }
}
