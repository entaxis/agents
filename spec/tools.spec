systems 2

package agents;

/// The closed set of operations in this SDK build. A deployment can bind or omit each one.
enum Tool { lookup, proposePatch, retryMatrix, issueStatus, list_files, read_file, search, edit_file, write_file, run_check, delete_file, outline, delegate }

type OrderNumber = Int;
type IssueNumber = Int;

enum OrderStatus { pending, shipped }
enum IssueStatus { open, closed }

struct Patch {
    file: String;
    before: String;
    after: String;
}

struct PatchRef {
    id: String;
}

/// Paths are relative to the workspace bound by the caller. The host checks
/// the resolved path and runs checks in the sandbox of that workspace.
struct ListFiles {
    path: String;
}

/// Offset counts lines from zero.
struct ReadFile {
    path: String;
    offset: Int;
    limit: Int;
}

/// The structure of one file, each item with its first and last line. The
/// lines count like the offset of a read.
struct Outline {
    path: String;
}

struct Search {
    path: String;
    query: String;
}

struct EditFile {
    path: String;
    before: String;
    after: String;
}

struct WriteFile {
    path: String;
    content: String;
}

/// Named programs only. No shell text, executable path or argument list crosses this boundary.
enum CheckTask { check, test, build, validate }

struct RunCheck {
    task: CheckTask;
}

/// Only a file from this chat can go. `OwnFiles` holds that rule.
struct DeleteFile {
    path: String;
}

/// One part of the work, for a sub-agent that sees nothing of the chat. The
/// title names it for the person, and the instruction holds all that it needs.
struct DelegatedTask {
    title: String;
    instruction: String;
}

struct Delegate {
    tasks: List<DelegatedTask>;
}

enum WorkspaceAction {
    list_files(ListFiles), read_file(ReadFile), search(Search), edit_file(EditFile), write_file(WriteFile), run_check(RunCheck),
    delete_file(DeleteFile), outline(Outline), delegate(Delegate)
}

struct WorkspaceCall {
    id: String;
    action: WorkspaceAction;
}

struct WorkspaceResult {
    ok: Bool;
    output: String;
}

struct WorkspaceReport {
    tool: Tool;
    result: WorkspaceResult;
}

/// Keep every result bound to the exact action and provider ID it answered.
struct WorkspaceObservation {
    call: WorkspaceCall;
    result: WorkspaceResult;
}

fn readTools() -> ToolGrants {
    [Tool.list_files, Tool.read_file, Tool.search, Tool.outline]
}

fn readBatch(calls: List<WorkspaceCall>) -> Bool {
    len(calls) >= 2 && len(calls) <= 8
        && len(set(map(calls, |c| c.id))) == len(calls)
        && all(calls, |c| validWorkspaceCall(c) && contains(readTools(), workspaceTool(c.action)))
}

fn matchingReads(calls: List<WorkspaceCall>, observations: List<WorkspaceObservation>) -> Bool {
    map(observations, |item| item.call) == calls
        && all(observations, |item| type_problems(item, WorkspaceObservation) == [])
}

fn workspaceTool(action: WorkspaceAction) -> Tool {
    match action {
        WorkspaceAction.list_files(details) => Tool.list_files,
        WorkspaceAction.read_file(details) => Tool.read_file,
        WorkspaceAction.search(details) => Tool.search,
        WorkspaceAction.edit_file(details) => Tool.edit_file,
        WorkspaceAction.write_file(details) => Tool.write_file,
        WorkspaceAction.run_check(details) => Tool.run_check,
        WorkspaceAction.delete_file(details) => Tool.delete_file,
        WorkspaceAction.outline(details) => Tool.outline,
        WorkspaceAction.delegate(details) => Tool.delegate,
    }
}

fn workspacePath(path: String) -> Bool {
    let segments = split(path, "/");
    trim(path) != "" && !contains(segments, "") && !contains(segments, "..") && !contains(segments, ".git")
}

/// The parts of one `delegate` call. A person can follow this many rows, and
/// each answer still has room for a page of text.
fn mostTasks() -> Int { 6 }

/// The title stands in a row, in an approval and in the report.
fn validTasks(tasks: List<DelegatedTask>) -> Bool {
    len(tasks) >= 1 && len(tasks) <= mostTasks()
        && all(tasks, |t| trim(t.instruction) != "" && trim(t.title) == t.title
            && matches_regex(t.title, "^[^\\p{Cc}\\p{Cf}\\p{Zl}\\p{Zp}]{1,80}$"))
        && len(set(map(tasks, |t| t.title))) == len(tasks)
}

fn validWorkspaceCall(call: WorkspaceCall) -> Bool {
    type_problems(call, WorkspaceCall) == []
        && matches_regex(call.id, "^[a-zA-Z0-9][a-zA-Z0-9_.:-]{0,127}$")
        && match call.action {
            WorkspaceAction.list_files(details) => type_problems(details, ListFiles) == [] && workspacePath(details.path),
            WorkspaceAction.read_file(details) => type_problems(details, ReadFile) == [] && workspacePath(details.path)
                && details.offset >= 0 && details.limit > 0 && details.limit <= 1000,
            WorkspaceAction.search(details) => type_problems(details, Search) == [] && workspacePath(details.path) && trim(details.query) != "",
            WorkspaceAction.edit_file(details) => type_problems(details, EditFile) == [] && workspacePath(details.path)
                && details.before != "" && details.before != details.after,
            WorkspaceAction.write_file(details) => type_problems(details, WriteFile) == [] && workspacePath(details.path),
            WorkspaceAction.run_check(details) => type_problems(details, RunCheck) == []
                && contains([CheckTask.check, CheckTask.test, CheckTask.build, CheckTask.validate], details.task),
            WorkspaceAction.delete_file(details) => type_problems(details, DeleteFile) == [] && workspacePath(details.path),
            WorkspaceAction.outline(details) => type_problems(details, Outline) == [] && workspacePath(details.path),
            WorkspaceAction.delegate(details) => type_problems(details, Delegate) == [] && validTasks(details.tasks),
        }
}

/// A lookup takes an order number. An issue query takes an issue number.
enum Call {
    lookup(OrderNumber), proposePatch(Patch), retryMatrix(CheckInvocation), issueStatus(IssueNumber),
    workspace(WorkspaceCall), reads(List<WorkspaceCall>)
}

enum ToolReply {
    lookup(OrderStatus), proposePatch(PatchRef), retryMatrix(CheckResult), issueStatus(IssueStatus),
    workspace(WorkspaceReport), reads(List<WorkspaceObservation>)
}

fn workspaceCall(call: Call) -> WorkspaceCall? {
    match call { Call.workspace(value) => value, _ => null }
}

fn workspaceIds(history: List<Exchange>) -> List<String> {
    flatten(map(history, |e| match e.call {
        Call.workspace(call) => [call.id],
        Call.reads(calls) => map(calls, |c| c.id),
        _ => [],
    }))
}

/// Single-tool operations must never match one member of a batch.
fn requested(call: Call) -> Tool? {
    match call {
        Call.lookup(order) => Tool.lookup,
        Call.proposePatch(change) => Tool.proposePatch,
        Call.retryMatrix(patch) => Tool.retryMatrix,
        Call.issueStatus(issue) => Tool.issueStatus,
        Call.workspace(call) => workspaceTool(call.action),
        Call.reads(calls) => null,
    }
}

fn answered(reply: ToolReply) -> Tool? {
    match reply {
        ToolReply.lookup(status) => Tool.lookup,
        ToolReply.proposePatch(patch) => Tool.proposePatch,
        ToolReply.retryMatrix(result) => Tool.retryMatrix,
        ToolReply.issueStatus(status) => Tool.issueStatus,
        ToolReply.workspace(report) => report.tool,
        ToolReply.reads(observations) => null,
    }
}

/// Each operation accepts its own input and reply type. The session owns ordering and grants.
extend system AgentSession {
    invariant len(set(workspaceIds(state.history))) == len(workspaceIds(state.history));

    /// One model exchange can contain independent reads. No member becomes
    /// executable until the entire list is validated and granted.
    operation requestReads(run: RunId, turn: Turn, calls: List<WorkspaceCall>) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require turn < params.maxTurns else turn-limit;
        require readBatch(calls) else invalid-batch;
        require all(calls, |c| contains(params.tools, workspaceTool(c.action))) else tool-denied;
        let prior = workspaceIds(state.history);
        require !any(calls, |c| contains(prior, c.id)) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.reads(calls) };
    }

    operation reportReads(run: RunId, turn: Turn, observations: List<WorkspaceObservation>) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        let calls = match state.pending { Call.reads(items) => items, _ => null };
        require calls != null else wrong-tool;
        require matchingReads(calls, observations) else wrong-results;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.reads(observations)}),
            pending: null,
        };
    }

    operation requestListFiles(run: RunId, turn: Turn, id: String, details: ListFiles) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.list_files) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.list_files(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestReadFile(run: RunId, turn: Turn, id: String, details: ReadFile) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.read_file) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.read_file(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestSearch(run: RunId, turn: Turn, id: String, details: Search) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.search) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.search(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestEditFile(run: RunId, turn: Turn, id: String, details: EditFile) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.edit_file) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.edit_file(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestWriteFile(run: RunId, turn: Turn, id: String, details: WriteFile) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.write_file) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.write_file(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestRunCheck(run: RunId, turn: Turn, id: String, details: RunCheck) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.run_check) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.run_check(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestDeleteFile(run: RunId, turn: Turn, id: String, details: DeleteFile) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.delete_file) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.delete_file(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestOutline(run: RunId, turn: Turn, id: String, details: Outline) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.outline) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.outline(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation requestDelegate(run: RunId, turn: Turn, id: String, details: Delegate) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.delegate) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        let call = WorkspaceCall {id: id, action: WorkspaceAction.delegate(details)};
        require validWorkspaceCall(call) else invalid-call;
        require !contains(workspaceIds(state.history), id) else reused-id;
        update { phase: Phase.waitingTool, pending: Call.workspace(call) };
    }

    operation reportWorkspace(run: RunId, turn: Turn, id: String, report: WorkspaceReport) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        let call = workspaceCall(state.pending);
        require call != null, requested(state.pending) == report.tool else wrong-tool;
        require call.id == id else wrong-call;
        require type_problems(report, WorkspaceReport) == [] else invalid-reply;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.workspace(report)}),
            pending: null,
        };
    }

    scenario named-checks {
        given { params: {tools: [Tool.run_check], maxTurns: 3} }
        step start("r", "Validate and build the project.");
        step requestRunCheck("r", 1, "v", RunCheck {task: CheckTask.validate});
        step reportWorkspace("r", 1, "v", WorkspaceReport {tool: Tool.run_check, result: WorkspaceResult {ok: true, output: "valid"}});
        step requestRunCheck("r", 2, "v", RunCheck {task: CheckTask.build}) refused(reused-id);
        step requestRunCheck("r", 2, "b", RunCheck {task: CheckTask.build});
        step reportWorkspace("r", 2, "b", WorkspaceReport {tool: Tool.run_check, result: WorkspaceResult {ok: true, output: "built"}});
        step finish("r", 3, "The project validated and built.");
        expect { workspaceIds(state.history) == ["v", "b"]; }
    }

    scenario named-checks-need-grant {
        given { params: {tools: [Tool.read_file], maxTurns: 3} }
        step start("r", "Review the project.");
        step requestRunCheck("r", 1, "v", RunCheck {task: CheckTask.validate}) refused(tool-denied);
        step requestRunCheck("r", 1, "b", RunCheck {task: CheckTask.build}) refused(tool-denied);
        expect { state.phase == Phase.waitingModel; }
    }

    scenario delete-inputs {
        given { params: {tools: [Tool.write_file, Tool.delete_file], maxTurns: 3} }
        step start("r", "Undo the new file.");
        step requestDeleteFile("r", 1, "d", DeleteFile {path: "/etc/hosts"}) refused(invalid-call);
        step requestDeleteFile("r", 1, "d", DeleteFile {path: "../other"}) refused(invalid-call);
        step requestDeleteFile("r", 1, "d", DeleteFile {path: ".git/config"}) refused(invalid-call);
        step requestDeleteFile("r", 1, "d", DeleteFile {path: "new.toml"});
        step reportWorkspace("r", 1, "d", WorkspaceReport {tool: Tool.write_file, result: WorkspaceResult {ok: true, output: "deleted"}}) refused(wrong-tool);
        step reportWorkspace("r", 1, "d", WorkspaceReport {tool: Tool.delete_file, result: WorkspaceResult {ok: true, output: "deleted"}});
        step requestDeleteFile("r", 2, "d", DeleteFile {path: "new.toml"}) refused(reused-id);
        step finish("r", 2, "The file is gone.");
        expect { workspaceIds(state.history) == ["d"]; }
    }

    scenario delete-needs-grant {
        given { params: {tools: [Tool.write_file, Tool.edit_file], maxTurns: 3} }
        step start("r", "Undo the new file.");
        step requestDeleteFile("r", 1, "d", DeleteFile {path: "new.toml"}) refused(tool-denied);
        expect { state.phase == Phase.waitingModel; }
    }

    scenario outline-inputs {
        given { params: {tools: readTools(), maxTurns: 3} }
        step start("r", "What is in the file?");
        step requestOutline("r", 1, "o", Outline {path: "/etc/hosts"}) refused(invalid-call);
        step requestOutline("r", 1, "o", Outline {path: "../other"}) refused(invalid-call);
        step requestOutline("r", 1, "o", Outline {path: ".git/config"}) refused(invalid-call);
        step requestOutline("r", 1, "o", Outline {path: "src/main.rs"});
        step reportWorkspace("r", 1, "o", WorkspaceReport {tool: Tool.read_file, result: WorkspaceResult {ok: true, output: "0-3  fn main()"}}) refused(wrong-tool);
        step reportWorkspace("r", 1, "o", WorkspaceReport {tool: Tool.outline, result: WorkspaceResult {ok: true, output: "0-3  fn main()"}});
        step requestOutline("r", 2, "o", Outline {path: "src/main.rs"}) refused(reused-id);
        step finish("r", 2, "One function.");
        expect { workspaceIds(state.history) == ["o"]; }
    }

    scenario outline-needs-grant {
        given { params: {tools: [Tool.list_files, Tool.read_file], maxTurns: 3} }
        step start("r", "What is in the file?");
        step requestOutline("r", 1, "o", Outline {path: "src/main.rs"}) refused(tool-denied);
        expect { state.phase == Phase.waitingModel; }
    }

    scenario delegate-inputs {
        given { params: {tools: append(readTools(), Tool.delegate), maxTurns: 3} }
        step start("r", "Write the documentation.");
        step requestDelegate("r", 1, "d", Delegate {tasks: []}) refused(invalid-call);
        step requestDelegate("r", 1, "d", Delegate {tasks: [DelegatedTask {title: "Start", instruction: " "}]}) refused(invalid-call);
        step requestDelegate("r", 1, "d", Delegate {tasks: [DelegatedTask {title: "", instruction: "Read."}]}) refused(invalid-call);
        step requestDelegate("r", 1, "d", Delegate {tasks: [DelegatedTask {title: "Two\nlines", instruction: "Read."}]}) refused(invalid-call);
        step requestDelegate("r", 1, "d", Delegate {tasks: [
            DelegatedTask {title: "Start", instruction: "Read."}, DelegatedTask {title: "Start", instruction: "Write."},
        ]}) refused(invalid-call);
        step requestDelegate("r", 1, "d", Delegate {
            tasks: map(range(mostTasks() + 1), |i| DelegatedTask {title: "Part " + str(i), instruction: "Read."}),
        }) refused(invalid-call);
        step requestDelegate("r", 1, "d", Delegate {
            tasks: map(range(mostTasks()), |i| DelegatedTask {title: "Part " + str(i), instruction: "Read."}),
        });
        step reportWorkspace("r", 1, "d", WorkspaceReport {tool: Tool.delegate, result: WorkspaceResult {ok: true, output: "Six answers."}});
        step finish("r", 2, "Written.");
        expect { workspaceIds(state.history) == ["d"]; }
    }

    scenario delegate-needs-grant {
        given { params: {tools: readTools(), maxTurns: 3} }
        step start("r", "Write the documentation.");
        step requestDelegate("r", 1, "d", Delegate {tasks: [DelegatedTask {title: "Start", instruction: "Read."}]}) refused(tool-denied);
        expect { state.phase == Phase.waitingModel; }
    }

    scenario workspace-inputs {
        given { params: {tools: [Tool.list_files, Tool.read_file, Tool.search, Tool.edit_file, Tool.write_file, Tool.run_check], maxTurns: 3} }
        step start("r", "Check the change.");
        step requestListFiles("r", 1, "c1", ListFiles {path: "/root"}) refused(invalid-call);
        step requestReadFile("r", 1, "c1", ReadFile {path: "a/../file", offset: 0, limit: 1}) refused(invalid-call);
        step requestReadFile("r", 1, "c1", ReadFile {path: "file", offset: -1, limit: 1}) refused(invalid-call);
        step requestReadFile("r", 1, "c1", ReadFile {path: "file", offset: 0, limit: 1001}) refused(invalid-call);
        step requestSearch("r", 1, "c1", Search {path: ".", query: ""}) refused(invalid-call);
        step requestWriteFile("r", 1, "c1", WriteFile {path: ".git/config", content: ""}) refused(invalid-call);
        step requestEditFile("r", 1, "c1", EditFile {path: "file", before: "a", after: "a"}) refused(invalid-call);
        step requestEditFile("r", 1, "c1", EditFile {path: "file", before: "a", after: "b"});
        step reportWorkspace("other", 1, "c1", WorkspaceReport {tool: Tool.edit_file, result: WorkspaceResult {ok: true, output: "updated"}}) refused(wrong-run);
        step reportWorkspace("r", 2, "c1", WorkspaceReport {tool: Tool.edit_file, result: WorkspaceResult {ok: true, output: "updated"}}) refused(wrong-turn);
        step reportWorkspace("r", 1, "c2", WorkspaceReport {tool: Tool.edit_file, result: WorkspaceResult {ok: true, output: "updated"}}) refused(wrong-call);
        step reportWorkspace("r", 1, "c1", WorkspaceReport {tool: Tool.write_file, result: WorkspaceResult {ok: true, output: "updated"}}) refused(wrong-tool);
        step reportWorkspace("r", 1, "c1", WorkspaceReport {tool: Tool.edit_file, result: WorkspaceResult {ok: true, output: "updated"}});
        step requestRunCheck("r", 2, "c1", RunCheck {task: CheckTask.test}) refused(reused-id);
        step requestRunCheck("r", 2, "c2", RunCheck {task: CheckTask.test});
        step reportWorkspace("r", 2, "c2", WorkspaceReport {tool: Tool.run_check, result: WorkspaceResult {ok: false, output: "failed"}});
        step requestListFiles("r", 3, "c3", ListFiles {path: "."}) refused(turn-limit);
        step finish("r", 3, "The check failed.");
        expect {
            state.phase == Phase.completed;
            workspaceIds(state.history) == ["c1", "c2"];
            state.history[1].reply == ToolReply.workspace(WorkspaceReport {tool: Tool.run_check, result: WorkspaceResult {ok: false, output: "failed"}});
        }
    }

    operation requestLookup(run: RunId, turn: Turn, order: OrderNumber) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.lookup) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require order > 0 else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.lookup(order) };
    }

    operation reportLookup(run: RunId, turn: Turn, status: OrderStatus) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.lookup else wrong-tool;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.lookup(status)}),
            pending: null,
        };
    }

    operation requestPatch(run: RunId, turn: Turn, change: Patch) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.proposePatch) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require trim(change.file) != "", change.before != change.after else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.proposePatch(change) };
    }

    operation reportPatch(run: RunId, turn: Turn, patch: PatchRef) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.proposePatch else wrong-tool;
        require trim(patch.id) != "", trim(patch.id) == patch.id else invalid-reply;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.proposePatch(patch)}),
            pending: null,
        };
    }

    operation requestChecks(run: RunId, turn: Turn, patch: PatchRef, rule: RetryRule) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.retryMatrix) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require trim(patch.id) != "", trim(patch.id) == patch.id else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.retryMatrix(retryInvocation(run, turn, patch, rule)) };
    }

    operation reportChecks(receipt: CheckReceipt) {
        require type_problems(receipt, CheckReceipt) == [] else invalid-reply;
        require receipt.invocation.run == state.run else wrong-run;
        require contains(state.checks, receipt) || state.phase == Phase.waitingTool else not-waiting-tool;
        require contains(state.checks, receipt) || receipt.invocation.turn == currentTurn else wrong-turn;
        require contains(state.checks, receipt) || state.pending == Call.retryMatrix(receipt.invocation) else wrong-invocation;
        require validReceipt(receipt) else invalid-evidence;
        update {
            phase: if contains(state.checks, receipt) { state.phase } else { Phase.waitingModel },
            history: if contains(state.checks, receipt) { state.history } else {
                append(state.history, Exchange {call: state.pending, reply: ToolReply.retryMatrix(grade(receipt.results))})
            },
            pending: if contains(state.checks, receipt) { state.pending } else { null },
            checks: if contains(state.checks, receipt) { state.checks } else { append(state.checks, receipt) },
        };
    }

    query receipt(turn: Turn) -> CheckReceipt {
        let saved = filter(state.checks, |item| item.invocation.turn == turn);
        require len(saved) == 1 else no-receipt;
        saved[0]
    }

    operation requestIssue(run: RunId, turn: Turn, issue: IssueNumber) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, Tool.issueStatus) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        require issue > 0 else invalid-call;
        update { phase: Phase.waitingTool, pending: Call.issueStatus(issue) };
    }

    operation reportIssue(run: RunId, turn: Turn, status: IssueStatus) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require requested(state.pending) == Tool.issueStatus else wrong-tool;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, reply: ToolReply.issueStatus(status)}),
            pending: null,
        };
    }
    scenario retry-proof {
        given { params: {tools: [Tool.retryMatrix], maxTurns: 3} }
        step start("r", "Retry a 503 once. Never retry a 404.");
        step requestChecks("r", 1, PatchRef {id: " "}, RetryRule.httpError) refused(invalid-call);
        step requestChecks("r", 1, PatchRef {id: "base"}, RetryRule.httpError);
        step reportChecks(CheckReceipt {
            invocation: retryInvocation("r", 1, PatchRef {id: "base"}, RetryRule.httpError),
            results: retryResults(RetryRule.first503),
        }) refused(invalid-evidence);
        step receipt(1) refused(no-receipt);
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "base"}, RetryRule.httpError)));
        step receipt(1) expect {
            result.results.first503 == RetryDecision.retry;
            result.results.second503 == RetryDecision.stop;
            result.results.first404 == RetryDecision.retry;
            grade(result.results) == CheckResult.fail;
        };
        step requestChecks("r", 2, PatchRef {id: "p"}, RetryRule.first503);
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "base"}, RetryRule.httpError)));
        step expect { len(state.history) == 1; state.phase == Phase.waitingTool; };
        step reportChecks(runChecks(retryInvocation("other", 2, PatchRef {id: "p"}, RetryRule.first503))) refused(wrong-run);
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503))) refused(wrong-turn);
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "old"}, RetryRule.first503))) refused(wrong-invocation);
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "p"}, RetryRule.every503))) refused(wrong-invocation);
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "p"}, RetryRule.first503)));
        step reportChecks(runChecks(retryInvocation("r", 2, PatchRef {id: "p"}, RetryRule.first503)));
        step receipt(2) expect {
            result.results == RetryResults {first503: RetryDecision.retry, second503: RetryDecision.stop, first404: RetryDecision.stop};
            grade(result.results) == CheckResult.pass;
        };
        step finish("r", 3, "Checked.");
        expect {
            len(state.checks) == 2;
            len(state.history) == 2;
            state.history[0].reply == ToolReply.retryMatrix(CheckResult.fail);
            state.history[1].reply == ToolReply.retryMatrix(CheckResult.pass);
            grade(retryResults(RetryRule.every503)) == CheckResult.fail;
            grade(retryResults(RetryRule.never)) == CheckResult.fail;
        }
    }

    scenario late-proof {
        given { params: {tools: [Tool.retryMatrix]} }
        step start("r", "Check p");
        step requestChecks("r", 1, PatchRef {id: "p"}, RetryRule.first503);
        step cancel("r");
        step reportChecks(runChecks(retryInvocation("r", 1, PatchRef {id: "p"}, RetryRule.first503))) refused(not-waiting-tool);
        expect { len(state.checks) == 0; state.phase == Phase.cancelled; }
    }
}

/// A file that the agent created in this chat, with the text it last wrote.
struct OwnFile {
    path: String;
    content: String;
}

/// `./a` and `a` name the same file.
fn place(path: String) -> List<String> {
    filter(split(path, "/"), |part| part != ".")
}

/// The known text after an edit. Nothing when the text cannot give this edit.
fn afterEdit(file: OwnFile, before: String, after: String) -> List<OwnFile> {
    let parts = split(file.content, before);
    if len(parts) == 2 { [OwnFile {path: file.path, content: parts[0] + after + parts[1]}] } else { [] }
}

/// What the agent of one chat may take back. An agent can delete a file only
/// when it created the file in the same chat and nobody changed it since. The
/// host reports each change that succeeded, asks the user before it deletes,
/// and compares the file with the text from `written`.
system OwnFiles {
    state { files: List<OwnFile> = []; }

    invariant len(set(map(state.files, |f| place(f.path)))) == len(state.files);

    operation wrote(path: String, content: String) {
        require workspacePath(path) else invalid-path;
        update { files: append(filter(state.files, |f| place(f.path) != place(path)), OwnFile {path: path, content: content}) };
    }

    /// An edit keeps an own file and changes nothing for any other file. When
    /// the known text cannot give the same edit, someone else changed the file.
    operation edited(path: String, before: String, after: String) {
        require before != "" else invalid-edit;
        update {
            files: flatten(map(state.files, |f| if place(f.path) == place(path) { afterEdit(f, before, after) } else { [f] })),
        };
    }

    operation deleted(path: String) {
        require any(state.files, |f| place(f.path) == place(path)) else not-created;
        update { files: filter(state.files, |f| place(f.path) != place(path)) };
    }

    query written(path: String) -> String {
        let own = filter(state.files, |f| place(f.path) == place(path));
        require len(own) == 1 else not-created;
        own[0].content
    }

    scenario only-own-files {
        step written("README.md") refused(not-created);
        step wrote("rust-toolchain.toml", "[toolchain]");
        step written("./rust-toolchain.toml") expect { result == "[toolchain]"; };
        step written("README.md") refused(not-created);
        step edited("README.md", "a", "b");
        step written("README.md") refused(not-created);
        step deleted("README.md") refused(not-created);
        step deleted("./rust-toolchain.toml");
        step written("rust-toolchain.toml") refused(not-created);
        step wrote(".git/config", "") refused(invalid-path);
        expect { state.files == []; }
    }

    /// The version to compare follows the agent's own edits, down to an empty file.
    scenario own-edits {
        step wrote("a/new.txt", "one two");
        step edited("a/new.txt", "two", "three");
        step written("a/new.txt") expect { result == "one three"; };
        step edited("a/new.txt", "one three", "");
        step written("a/new.txt") expect { result == ""; };
        step edited("a/new.txt", "", "x") refused(invalid-edit);
        expect { len(state.files) == 1; }
    }

    /// The edit worked on the disk but cannot work on the known text.
    scenario changed-by-others {
        step wrote("new.txt", "one");
        step edited("new.txt", "added by the user", "x");
        step written("new.txt") refused(not-created);
        step wrote("new.txt", "a b a");
        step edited("new.txt", "a", "c");
        expect { state.files == []; }
    }
}
