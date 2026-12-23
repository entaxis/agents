systems 2

package native;

use agents;

enum Read { issue(agents::IssueNumber), order(agents::OrderNumber) }
enum Destination { issues, orders }
enum Result { issue(agents::IssueStatus), order(agents::OrderStatus) }
enum WorkspaceAccess { disabled, read, write }

/// One workspace chosen by the trusted caller for the lifetime of a run.
/// The model sees only the allowed tool names and paths inside that root.
fn workspaceTools(access: WorkspaceAccess, role: Role) -> agents::ToolGrants {
    let reads = agents::readTools();
    if access == WorkspaceAccess.write && role == Role.coder {
        reads + [agents::Tool.edit_file, agents::Tool.write_file, agents::Tool.run_check]
    } else if access == WorkspaceAccess.read && contains([Role.coder, Role.reviewer], role) {
        reads
    } else {
        []
    }
}

/// A caller can narrow a workspace to individual tools. Null selects the
/// whole profile. An explicit empty list grants no workspace operations.
fn selectedTools(access: WorkspaceAccess, role: Role, allowed: agents::ToolGrants?) -> agents::ToolGrants {
    let tools = workspaceTools(access, role);
    if allowed == null { tools } else { filter(tools, |t| contains(allowed, t)) }
}

struct Grant {
    actor: Actor;
    revision: Revision;
    resource: Read;
    destination: Destination;
    expires: Instant;
}

struct FunctionCall {
    id: FunctionId;
    read: Read;
}

struct Completion {
    id: AttemptId;
    complete: Bool;
    projection: Projection;
    calls: List<FunctionCall>;
    answer: agents::Answer?;
}

struct WorkspaceCompletion {
    id: AttemptId;
    complete: Bool;
    projection: Projection;
    calls: List<agents::WorkspaceCall>;
}

struct WorkspaceIntent {
    id: AttemptId;
    call: agents::WorkspaceCall;
    stage: ToolStage;
}

struct ReadsIntent {
    id: AttemptId;
    calls: List<agents::WorkspaceCall>;
    stage: ToolStage;
}

struct ToolIntent {
    id: AttemptId;
    call: FunctionCall;
    grant: Grant;
    stage: ToolStage;
}

struct ToolReceipt {
    id: AttemptId;
    call: FunctionId;
    grant: Grant;
    projection: Projection;
    value: Result;
}

struct ToolMessage {
    id: FunctionId;
    value: Result;
}

fn tool(read: Read) -> agents::Tool {
    match read {
        Read.issue(issue) => agents::Tool.issueStatus,
        Read.order(order) => agents::Tool.lookup,
    }
}

fn validGrant(grant: Grant, needs: Requirements, now: Instant) -> Bool {
    let allowed = match grant.resource {
        Read.issue(issue) => grant.destination == Destination.issues && issue > 0,
        Read.order(order) => grant.destination == Destination.orders && order > 0,
    };
    allowed && grant.actor == needs.actor && grant.revision == needs.revision
        && now >= 0 && now < grant.expires && now < needs.expires
}

fn authorized(grants: List<Grant>, needs: Requirements, read: Read, now: Instant) -> Grant? {
    let allowed = filter(grants, |g| g.resource == read && validGrant(g, needs, now));
    if len(allowed) == 1 { allowed[0] } else { null }
}

/// The last turn still sends prior tool results even when it offers no more tools.
/// Revalidate the exact historical resources before sending or releasing a reply.
fn reusable(history: List<agents::Exchange>, grants: List<Grant>, needs: Requirements, workspace: agents::ToolGrants, at: Instant) -> Bool {
    all(history, |e| match e.call {
        agents::Call.issueStatus(issue) => authorized(grants, needs, Read.issue(issue), at) != null,
        agents::Call.lookup(order) => authorized(grants, needs, Read.order(order), at) != null,
        agents::Call.workspace(call) => at < needs.expires && contains(workspace, agents::workspaceTool(call.action)),
        agents::Call.reads(calls) => at < needs.expires && all(calls, |c| contains(workspace, agents::workspaceTool(c.action))),
        _ => false,
    })
}

fn matchesResult(grant: Grant, result: Result) -> Bool {
    match result {
        Result.issue(status) => grant.destination == Destination.issues,
        Result.order(status) => grant.destination == Destination.orders,
    }
}
