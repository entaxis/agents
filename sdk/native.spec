systems 2

package native;

use agents;

fn offered(grants: List<Grant>) -> agents::ToolGrants {
    let allowed = map(grants, |g| tool(g.resource));
    filter([agents::Tool.lookup, agents::Tool.issueStatus], |t| contains(allowed, t))
}

struct WorkspaceToolCount {
    tool: agents::Tool;
    dispatched: Int;
    failed: Int;
}

struct WorkspaceOutcome {
    tool: agents::Tool;
    failed: Bool;
}

/// A grouped read has one outcome for each of its calls.
fn workspaceOutcomes(exchange: agents::Exchange) -> List<WorkspaceOutcome> {
    match exchange.reply {
        agents::ToolReply.workspace(report) => [WorkspaceOutcome {tool: report.tool, failed: !report.result.ok}],
        agents::ToolReply.reads(items) => map(items, |item| WorkspaceOutcome {
            tool: agents::workspaceTool(item.call.action), failed: !item.result.ok,
        }),
        _ => [],
    }
}

fn countedDispatch(intent: WorkspaceIntent?, tool: agents::Tool) -> Int {
    if intent != null && intent.stage != ToolStage.prepared
        && agents::workspaceTool(intent.call.action) == tool { 1 } else { 0 }
}

fn countedReads(intent: ReadsIntent?, tool: agents::Tool) -> Int {
    if intent != null && intent.stage != ToolStage.prepared {
        len(filter(intent.calls, |c| agents::workspaceTool(c.action) == tool))
    } else { 0 }
}

/// A grant that names its tools belongs to a task. Each of its calls offers
/// them, also the last one: a request with nothing but the finish would force
/// a premature result. The turn after the last call is refused unsent.
fn dialogueTurns(limit: agents::Turn, workspace: WorkspaceAccess, allowed: agents::ToolGrants?) -> agents::Turn {
    if workspace != WorkspaceAccess.disabled && allowed != null { limit + 1 } else { limit }
}

struct TokenUsage {
    input: Tokens;
    output: Tokens;
    settled: Int;
    pending: Bool;
    uncertain: Bool;
}

/// Host-side controller. A provider receives one outbound event. Only its trusted decoder reports results.
system NativeSession {
    params {
        needs: Requirements = disabled();
        instructions: agents::Instructions = "";
        maxTurns: agents::Turn = 1;
        grants: List<Grant> = [];
        workspace: WorkspaceAccess = WorkspaceAccess.disabled;
        allowedWorkspace: agents::ToolGrants? = null;
        /// What the gateway serves. Null when it cannot say.
        served: agents::ToolGrants? = null;
        /// This run can hand work to sub-agents.
        delegates: Bool = false;
        /// How often one run may ask again after a reply it cannot use.
        repairs: Int = 0;
    }

    part agent: agents::AgentSession {
        model: params.needs.alias,
        instructions: params.instructions,
        tools: offered(params.grants)
            + servedTools(chatTools(params.workspace, params.needs.actor.role, params.allowedWorkspace, params.delegates), params.served),
        maxTurns: dialogueTurns(params.maxTurns, params.workspace, params.allowedWorkspace),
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
        /// What the sub-agents of this run cost, out of the same budget.
        delegated: Units = 0;
        charges: List<Charge> = [];
        pending: ToolIntent? = null;
        messages: List<ToolMessage> = [];
        stoppedRead: ToolIntent? = null;
        workspacePending: WorkspaceIntent? = null;
        stoppedWorkspace: WorkspaceIntent? = null;
        readsPending: ReadsIntent? = null;
        stoppedReads: ReadsIntent? = null;
        discarded: Int = 0;
    }

    let phase: agents::Phase = parts.agent.phase;
    let active: Bool = phase == agents::Phase.waitingModel || phase == agents::Phase.waitingTool;
    let turn: agents::Turn = len(parts.agent.history) + 1;
    /// The number of the next model call. A task counts a discarded reply too.
    let modelCall: Int = if params.workspace != WorkspaceAccess.disabled && params.allowedWorkspace != null { turn + state.discarded } else { turn };
    let selected: agents::ToolGrants = servedTools(chatTools(params.workspace, params.needs.actor.role, params.allowedWorkspace, params.delegates), params.served);
    let workspaceEnabled: Bool = params.workspace != WorkspaceAccess.disabled;
    let offering: Bool = turn < dialogueTurns(params.maxTurns, params.workspace, params.allowedWorkspace)
        && (len(params.grants) > 0 || len(selected) > 0);
    let modelRequest: agents::ModelRequest? = if state.stage == ModelStage.sent {
        match parts.agent.let.nextRequest { agents::Dispatch.model(input) => input, _ => null }
    } else { null };
    let answer: agents::Answer? = parts.agent.answer;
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
    /// One charge for each turn, and one more for each discarded reply.
    invariant len(state.charges) - len(set(map(state.charges, |c| c.id.turn))) <= state.discarded;
    invariant state.discarded == 0 || state.discarded > 0 && state.discarded <= params.repairs;
    invariant state.pending == null || state.pending.id.run == state.run && state.pending.id.turn == turn
        && state.pending.grant.resource == state.pending.call.read && state.pending.grant.actor == params.needs.actor
        && state.pending.grant.revision == params.needs.revision;
    invariant (state.stage == ModelStage.idle) == (state.reservation == null);
    invariant phase == agents::Phase.idle || (state.spent >= 0 && state.delegated >= 0 && state.spent + state.delegated + reserved <= params.needs.budget);
    invariant len(set(state.tried)) == len(state.tried);
    invariant len(set(map(state.charges, |c| c.id))) == len(state.charges);
    invariant len(set(map(state.messages, |m| m.id))) == len(state.messages);
    invariant len(state.messages) == if workspaceEnabled { 0 } else { len(parts.agent.history) };
    invariant len(agents::workspaceIds(parts.agent.history)) == if workspaceEnabled { parts.agent.let.metrics.toolReplies } else { 0 };
    invariant !workspaceEnabled || state.pending == null;
    invariant phase != agents::Phase.waitingTool || state.pending != null || state.workspacePending != null || state.readsPending != null;
    invariant state.pending == null || phase == agents::Phase.waitingTool && state.reservation == null;
    invariant state.stoppedRead == null || phase == agents::Phase.cancelled;
    invariant state.workspacePending == null || workspaceEnabled && phase == agents::Phase.waitingTool && state.reservation == null
        && state.workspacePending.id.run == state.run && state.workspacePending.id.turn == turn
        && parts.agent.pending == agents::Call.workspace(state.workspacePending.call)
        && !contains(agents::workspaceIds(parts.agent.history), state.workspacePending.call.id)
        && contains(map(state.charges, |c| c.id), state.workspacePending.id);
    invariant state.stoppedWorkspace == null || phase == agents::Phase.cancelled && state.stoppedWorkspace.stage != ToolStage.prepared;
    invariant state.readsPending == null || workspaceEnabled && phase == agents::Phase.waitingTool && state.reservation == null
        && state.readsPending.id.run == state.run && state.readsPending.id.turn == turn
        && parts.agent.pending == agents::Call.reads(state.readsPending.calls)
        && contains(map(state.charges, |c| c.id), state.readsPending.id);
    invariant state.stoppedReads == null || phase == agents::Phase.cancelled && state.stoppedReads.stage != ToolStage.prepared;
    invariant state.reservation == null || state.reservation.id.run == parts.agent.run && state.reservation.id.turn == turn;
    invariant active || state.stage == ModelStage.idle || state.stage == ModelStage.uncertain;

    event Opened { run: agents::RunId; prompt: agents::Prompt; }
    event IssueRequested { run: agents::RunId; turn: agents::Turn; issue: agents::IssueNumber; }
    event OrderRequested { run: agents::RunId; turn: agents::Turn; order: agents::OrderNumber; }
    event IssueReported { run: agents::RunId; turn: agents::Turn; status: agents::IssueStatus; }
    event OrderReported { run: agents::RunId; turn: agents::Turn; status: agents::OrderStatus; }
    event ListFilesRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::ListFiles; }
    event ReadFileRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::ReadFile; }
    event SearchRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::Search; }
    event EditFileRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::EditFile; }
    event WriteFileRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::WriteFile; }
    event RunCheckRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::RunCheck; }
    event DeleteFileRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::DeleteFile; }
    event OutlineRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::Outline; }
    event CreateFolderRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::CreateFolder; }
    event DeleteFolderRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::DeleteFolder; }
    event MoveFileRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::MoveFile; }
    event DelegateRequested { run: agents::RunId; turn: agents::Turn; id: FunctionId; details: agents::Delegate; }
    event WorkspaceReported { run: agents::RunId; turn: agents::Turn; id: FunctionId; report: agents::WorkspaceReport; }
    event ReadsRequested { run: agents::RunId; turn: agents::Turn; calls: List<agents::WorkspaceCall>; }
    event ReadsReported { run: agents::RunId; turn: agents::Turn; observations: List<agents::WorkspaceObservation>; }
    event Completed { run: agents::RunId; turn: agents::Turn; text: agents::Answer; }
    event Stopped { run: agents::RunId; }

    deliver {
        Opened: [agent.start];
        IssueRequested: [agent.requestIssue];
        OrderRequested: [agent.requestLookup];
        IssueReported: [agent.reportIssue];
        OrderReported: [agent.reportLookup];
        ListFilesRequested: [agent.requestListFiles];
        ReadFileRequested: [agent.requestReadFile];
        SearchRequested: [agent.requestSearch];
        EditFileRequested: [agent.requestEditFile];
        WriteFileRequested: [agent.requestWriteFile];
        RunCheckRequested: [agent.requestRunCheck];
        DeleteFileRequested: [agent.requestDeleteFile];
        OutlineRequested: [agent.requestOutline];
        CreateFolderRequested: [agent.requestCreateFolder];
        DeleteFolderRequested: [agent.requestDeleteFolder];
        MoveFileRequested: [agent.requestMoveFile];
        DelegateRequested: [agent.requestDelegate];
        WorkspaceReported: [agent.reportWorkspace];
        ReadsRequested: [agent.requestReads];
        ReadsReported: [agent.reportReads];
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
        require params.maxTurns > 0, len(params.grants) == 0 && !workspaceEnabled || params.maxTurns > 1 else invalid-limit;
        require !workspaceEnabled || len(params.grants) == 0 && len(workspaceTools(params.workspace, params.needs.actor.role)) > 0 else invalid-grant;
        require params.allowedWorkspace == null || len(params.allowedWorkspace) == len(selected) else invalid-grant;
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
        require reusable(parts.agent.history, params.grants, params.needs, selected, at) else expired;
        require len(set(map(offers, |o| o.route))) == len(offers) else conflicting-offer;
        require modelCall <= params.maxTurns else turn-limit;
        let choice = selectRoute(params.needs, offers, state.tried, offering, params.needs.budget - state.spent - state.delegated, at);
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
        require reusable(parts.agent.history, params.grants, params.needs, selected, at) else expired;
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
        require at < state.reservation.expires, reusable(parts.agent.history, params.grants, params.needs, selected, at) else expired;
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

    /// Only a complete and billed answer can request an effect. The provider
    /// has no operation to dispatch it or assert that it succeeded.
    operation receiveWorkspace(reply: WorkspaceCompletion, revision: Revision, at: Instant) {
        require phase == agents::Phase.waitingModel, state.stage == ModelStage.settled else not-settled;
        require state.reservation.id == reply.id else wrong-attempt;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < state.reservation.expires, at < params.needs.expires else expired;
        require reusable(parts.agent.history, params.grants, params.needs, selected, at) else expired;
        require reply.projection == Projection.accepted else unsafe-reply;
        require reply.complete else partial;
        require len(reply.calls) == 1 else invalid-count;
        let call = reply.calls[0];
        require offering, contains(selected, agents::workspaceTool(call.action)) else tool-denied;
        require agents::validWorkspaceCall(call) else invalid-call;
        require !contains(agents::workspaceIds(parts.agent.history), call.id) else reused-id;
        let list_files = match call.action { agents::WorkspaceAction.list_files(details) => details, _ => null };
        let read_file = match call.action { agents::WorkspaceAction.read_file(details) => details, _ => null };
        let search = match call.action { agents::WorkspaceAction.search(details) => details, _ => null };
        let edit_file = match call.action { agents::WorkspaceAction.edit_file(details) => details, _ => null };
        let write_file = match call.action { agents::WorkspaceAction.write_file(details) => details, _ => null };
        let run_check = match call.action { agents::WorkspaceAction.run_check(details) => details, _ => null };
        let delete_file = match call.action { agents::WorkspaceAction.delete_file(details) => details, _ => null };
        let outline = match call.action { agents::WorkspaceAction.outline(details) => details, _ => null };
        let create_folder = match call.action { agents::WorkspaceAction.create_folder(details) => details, _ => null };
        let delete_folder = match call.action { agents::WorkspaceAction.delete_folder(details) => details, _ => null };
        let move_file = match call.action { agents::WorkspaceAction.move_file(details) => details, _ => null };
        let delegate = match call.action { agents::WorkspaceAction.delegate(details) => details, _ => null };
        emit ListFilesRequested {run: reply.id.run, turn: turn, id: call.id, details: list_files} when list_files != null;
        emit ReadFileRequested {run: reply.id.run, turn: turn, id: call.id, details: read_file} when read_file != null;
        emit SearchRequested {run: reply.id.run, turn: turn, id: call.id, details: search} when search != null;
        emit EditFileRequested {run: reply.id.run, turn: turn, id: call.id, details: edit_file} when edit_file != null;
        emit WriteFileRequested {run: reply.id.run, turn: turn, id: call.id, details: write_file} when write_file != null;
        emit RunCheckRequested {run: reply.id.run, turn: turn, id: call.id, details: run_check} when run_check != null;
        emit DeleteFileRequested {run: reply.id.run, turn: turn, id: call.id, details: delete_file} when delete_file != null;
        emit OutlineRequested {run: reply.id.run, turn: turn, id: call.id, details: outline} when outline != null;
        emit CreateFolderRequested {run: reply.id.run, turn: turn, id: call.id, details: create_folder} when create_folder != null;
        emit DeleteFolderRequested {run: reply.id.run, turn: turn, id: call.id, details: delete_folder} when delete_folder != null;
        emit MoveFileRequested {run: reply.id.run, turn: turn, id: call.id, details: move_file} when move_file != null;
        emit DelegateRequested {run: reply.id.run, turn: turn, id: call.id, details: delegate} when delegate != null;
        update {
            stage: ModelStage.idle, reservation: null, clock: at,
            workspacePending: WorkspaceIntent {id: reply.id, call: call, stage: ToolStage.prepared},
        };
    }

    operation sendWorkspace(id: AttemptId, call: FunctionId, revision: Revision, at: Instant) {
        require state.workspacePending != null, state.workspacePending.stage == ToolStage.prepared else not-prepared;
        require state.workspacePending.id == id, state.workspacePending.call.id == call else wrong-call;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < params.needs.expires else expired;
        update {
            workspacePending: WorkspaceIntent {id: id, call: state.workspacePending.call, stage: ToolStage.sent},
            clock: at,
        };
    }

    /// Take the cost of the sub-agents out of the budget of this run, before
    /// the result of the call lets it ask the model again.
    operation bookDelegated(id: AttemptId, call: FunctionId, units: Units) {
        require state.workspacePending != null, state.workspacePending.stage == ToolStage.sent else not-sent;
        require state.workspacePending.id == id, state.workspacePending.call.id == call else wrong-call;
        require agents::workspaceTool(state.workspacePending.call.action) == agents::Tool.delegate else wrong-tool;
        require units >= 0, state.spent + state.delegated + units <= params.needs.budget else invalid-charge;
        update { delegated: state.delegated + units };
    }

    operation missingWorkspace(id: AttemptId, call: FunctionId) {
        require state.workspacePending != null, state.workspacePending.stage == ToolStage.sent else not-sent;
        require state.workspacePending.id == id, state.workspacePending.call.id == call else wrong-call;
        update { workspacePending: WorkspaceIntent {id: id, call: state.workspacePending.call, stage: ToolStage.uncertain} };
    }

    operation observeWorkspace(id: AttemptId, call: FunctionId, tool: agents::Tool, result: agents::WorkspaceResult, revision: Revision, at: Instant) {
        require state.workspacePending != null, state.workspacePending.stage != ToolStage.prepared else not-sent;
        require state.workspacePending.id == id, state.workspacePending.call.id == call else wrong-call;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < params.needs.expires else expired;
        require tool == agents::workspaceTool(state.workspacePending.call.action) else wrong-tool;
        emit WorkspaceReported {run: id.run, turn: turn, id: call, report: agents::WorkspaceReport {tool: tool, result: result}};
        update { workspacePending: null, tried: [], clock: at };
    }

    /// The complete ordered list is a single dispatch bound to one settled
    /// attempt. Neither individual reads nor partial observations may advance it.
    operation receiveReads(reply: WorkspaceCompletion, revision: Revision, at: Instant) {
        require phase == agents::Phase.waitingModel, state.stage == ModelStage.settled else not-settled;
        require state.reservation.id == reply.id else wrong-attempt;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < state.reservation.expires, at < params.needs.expires else expired;
        require reusable(parts.agent.history, params.grants, params.needs, selected, at) else expired;
        require reply.projection == Projection.accepted else unsafe-reply;
        require reply.complete else partial;
        require agents::readBatch(reply.calls) else invalid-batch;
        require offering, all(reply.calls, |c| contains(selected, agents::workspaceTool(c.action))) else tool-denied;
        let prior = agents::workspaceIds(parts.agent.history);
        require !any(reply.calls, |c| contains(prior, c.id)) else reused-id;
        emit ReadsRequested {run: reply.id.run, turn: turn, calls: reply.calls};
        update {
            stage: ModelStage.idle, reservation: null, clock: at,
            readsPending: ReadsIntent {id: reply.id, calls: reply.calls, stage: ToolStage.prepared},
        };
    }

    /// Give up a billed reply that no receive operation accepts. It runs
    /// nothing and leaves no trace in the history. The same turn may reserve
    /// a new attempt, inside the same budget. The host tells the model why.
    operation discard(id: AttemptId, revision: Revision, at: Instant) {
        require phase == agents::Phase.waitingModel, state.stage == ModelStage.settled else not-settled;
        require state.reservation.id == id else wrong-attempt;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < params.needs.expires else expired;
        require state.discarded < params.repairs else repair-limit;
        update {
            stage: ModelStage.idle, reservation: null, tried: [], clock: at,
            discarded: state.discarded + 1,
        };
    }

    operation sendReads(id: AttemptId, calls: List<agents::WorkspaceCall>, revision: Revision, at: Instant) {
        require state.readsPending != null, state.readsPending.stage == ToolStage.prepared else not-prepared;
        require state.readsPending.id == id, state.readsPending.calls == calls else wrong-call;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < params.needs.expires else expired;
        update { readsPending: ReadsIntent {id: id, calls: calls, stage: ToolStage.sent}, clock: at };
    }

    operation missingReads(id: AttemptId) {
        require state.readsPending != null, state.readsPending.stage == ToolStage.sent else not-sent;
        require state.readsPending.id == id else wrong-call;
        update { readsPending: ReadsIntent {id: id, calls: state.readsPending.calls, stage: ToolStage.uncertain} };
    }

    operation observeReads(id: AttemptId, observations: List<agents::WorkspaceObservation>, revision: Revision, at: Instant) {
        require state.readsPending != null, state.readsPending.stage != ToolStage.prepared else not-sent;
        require state.readsPending.id == id else wrong-call;
        require revision == params.needs.revision else revoked;
        require at >= state.clock, at < params.needs.expires else expired;
        require agents::matchingReads(state.readsPending.calls, observations) else wrong-results;
        emit ReadsReported {run: id.run, turn: turn, observations: observations};
        update { readsPending: null, tried: [], clock: at };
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
            stoppedWorkspace: if state.workspacePending != null && state.workspacePending.stage != ToolStage.prepared { state.workspacePending } else { null },
            stoppedReads: if state.readsPending != null && state.readsPending.stage != ToolStage.prepared { state.readsPending } else { null },
            pending: null, workspacePending: null, readsPending: null,
        };
    }

    query tokenUsage() -> TokenUsage {
        TokenUsage {
            input: sum(map(state.charges, |c| c.input)),
            output: sum(map(state.charges, |c| c.output)),
            settled: len(state.charges),
            pending: state.stage == ModelStage.sent,
            uncertain: state.stage == ModelStage.uncertain,
        }
    }

    query usage() -> Accounting {
        accounting
    }

    query measurements() -> agents::RunMetrics {
        parts.agent.let.metrics
    }

    query workspaceCounts() -> List<WorkspaceToolCount> {
        map([agents::Tool.list_files, agents::Tool.read_file, agents::Tool.search,
             agents::Tool.edit_file, agents::Tool.write_file, agents::Tool.run_check, agents::Tool.delete_file, agents::Tool.outline,
             agents::Tool.create_folder,
             agents::Tool.delete_folder,
             agents::Tool.move_file,
             agents::Tool.delegate], |tool| WorkspaceToolCount {
            tool: tool,
            dispatched: len(filter(flatten(map(parts.agent.history, |e| workspaceOutcomes(e))), |o| o.tool == tool))
                + countedDispatch(state.workspacePending, tool)
                + countedDispatch(state.stoppedWorkspace, tool)
                + countedReads(state.readsPending, tool)
                + countedReads(state.stoppedReads, tool),
            failed: len(filter(flatten(map(parts.agent.history, |e| workspaceOutcomes(e))), |o| o.tool == tool && o.failed)),
        })
    }

    scenario deny-by-default {
        step start("r", "Question", 1) refused(no-policy);
        expect { phase == agents::Phase.idle; reserved == 0; }
    }
}
