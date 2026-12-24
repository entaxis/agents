systems 2

package mcpCases;

use agentic-sdk;

fn grant(peer: String, origin: agentic-sdk::McpPeerOrigin, tool: agentic-sdk::Signature, version: agentic-sdk::McpProtocolVersion, channel: agentic-sdk::McpTransport) -> agentic-sdk::McpGrant {
    agentic-sdk::McpGrant {binding: stream("r", 1), peer: principal(peer, channel), version: version, origin: origin, call: subject(tool)}
}

fn issue() -> agentic-sdk::McpRpcReply {
    agentic-sdk::McpRpcReply.issue(agentic-sdk::IssueValue {issue: 42, status: agentic-sdk::IssueStatus.open})
}

/// MCP 2025-06-18 Lifecycle and 2026-07-28 Versioning. The host binding stays outside the message.
fn opening(version: agentic-sdk::McpProtocolVersion) -> List<agentic-sdk::McpMessage> {
    if version == agentic-sdk::McpProtocolVersion.initialize {
        [agentic-sdk::McpMessage {id: 1, version: version, request: agentic-sdk::McpRpcRequest.initialize}, agentic-sdk::McpMessage {id: null, version: version, request: agentic-sdk::McpRpcRequest.initialized}]
    } else {
        [agentic-sdk::McpMessage {id: 1, version: version, request: agentic-sdk::McpRpcRequest.discover}]
    }
}

fn principal(name: String, channel: agentic-sdk::McpTransport) -> agentic-sdk::McpPrincipal {
    agentic-sdk::McpPrincipal {name: name, revision: 1, channel: channel}
}

fn status(id: Int, version: agentic-sdk::McpProtocolVersion, reply: agentic-sdk::McpRpcReply) -> agentic-sdk::McpResponse {
    agentic-sdk::McpResponse {id: id, version: version, reply: reply}
}

fn stream(run: agentic-sdk::RunId, epoch: Int) -> agentic-sdk::McpSessionBinding {
    agentic-sdk::McpSessionBinding {run: run, epoch: epoch}
}

fn subject(tool: agentic-sdk::Signature) -> agentic-sdk::Call {
    if tool == agentic-sdk::Signature.retryMatrix { agentic-sdk::Call.retryMatrix(agentic-sdk::retry_invocation("r", 1, agentic-sdk::PatchRef {id: "p7"}, agentic-sdk::RetryRule.first503)) }
    else { agentic-sdk::Call.issueStatus(42) }
}

fn verified(rule: agentic-sdk::RetryRule) -> agentic-sdk::McpRpcReply {
    let patch = agentic-sdk::retry_target(agentic-sdk::PatchRef {id: "p7"}, agentic-sdk::RetryRule.first503);
    agentic-sdk::McpRpcReply.matrix(agentic-sdk::MatrixValue {
        target: agentic-sdk::MatrixInput {patch: patch.patch, digest: patch.content},
        results: agentic-sdk::retry_results(rule),
    })
}
