systems 2

package mcp;

use agents;

fn stream(run: agents::RunId, epoch: Int) -> Binding {
    Binding {run: run, epoch: epoch}
}

fn principal(name: String, channel: Transport) -> Principal {
    Principal {name: name, revision: 1, channel: channel}
}

fn subject(tool: Signature) -> agents::Call {
    if tool == Signature.retryMatrix { agents::Call.retryMatrix(agents::retryInvocation("r", 1, agents::PatchRef {id: "p7"}, agents::RetryRule.first503)) }
    else { agents::Call.issueStatus(42) }
}

fn grant(peer: String, origin: Origin, tool: Signature, version: Version, channel: Transport) -> Grant {
    Grant {binding: stream("r", 1), peer: principal(peer, channel), version: version, origin: origin, call: subject(tool)}
}

fn issue() -> Reply {
    Reply.issue(IssueValue {issue: 42, status: agents::IssueStatus.open})
}

fn verified(rule: agents::RetryRule) -> Reply {
    let patch = agents::retryTarget(agents::PatchRef {id: "p7"}, agents::RetryRule.first503);
    Reply.matrix(MatrixValue {
        target: MatrixInput {patch: patch.patch, digest: patch.content},
        results: agents::retryResults(rule),
    })
}

fn status(id: Int, version: Version, reply: Reply) -> Response {
    Response {id: id, version: version, reply: reply}
}

/// MCP 2025-06-18 Lifecycle and 2026-07-28 Versioning. The host binding stays outside the message.
fn opening(version: Version) -> List<Message> {
    if version == Version.initialize {
        [Message {id: 1, version: version, request: Request.initialize}, Message {id: null, version: version, request: Request.initialized}]
    } else {
        [Message {id: 1, version: version, request: Request.discover}]
    }
}

extend system Client {
    /// MCP 2026-07-28 Basic, Requests. The host scopes request IDs to the original connection.
    scenario oldExchange {
        step connect(grant("qa", Origin.peer, Signature.retryMatrix, Version.discover, Transport.streamable));
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(1, Version.discover, Reply.ready));
        step list();
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(2, Version.discover, Reply.tools(Signature.retryMatrix)));
        step call(principal("qa", Transport.streamable), arguments(subject(Signature.retryMatrix)));
        step accept(stream("old", 1), principal("qa", Transport.streamable), status(3, Version.discover, verified(agents::RetryRule.first503))) refused(stale);
        step accept(stream("r", 2), principal("qa", Transport.streamable), status(3, Version.discover, verified(agents::RetryRule.first503))) refused(stale);
        step expect { stage == Stage.pending; receipt == null; };
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(3, Version.discover, verified(agents::RetryRule.first503)));
        expect { receipt.outcome == End.returned; receipt.evidence.invocation.run == "r"; }
    }

    /// MCP 2026-07-28 Basic versioning, unknown version. No fallback.
    scenario unsupported {
        step connect(grant("qa", Origin.peer, Signature.retryMatrix, Version.unsupported, Transport.stdio)) refused(denied);
        step connect(grant("qa", Origin.peer, Signature.retryMatrix, Version.discover, Transport.stdio));
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(1, Version.initialize, Reply.ready));
        step list() refused(unexpected);
        expect { stage == Stage.closed; }
    }

    /// MCP 2025-06-18 Tools, Listing Tools. A schema change requires a fresh grant.
    scenario schema {
        step connect(grant("qa", Origin.peer, Signature.retryMatrix, Version.initialize, Transport.stdio));
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(1, Version.initialize, Reply.ready));
        step list();
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(2, Version.initialize, Reply.tools(Signature.changed)));
        step call(principal("qa", Transport.stdio), arguments(subject(Signature.retryMatrix))) refused(denied);
        expect { stage == Stage.closed; }
    }

    /// MCP 2026-07-28 Tools, Structured Content. Never accept a substituted result.
    scenario forged {
        step connect(grant("qa", Origin.peer, Signature.retryMatrix, Version.discover, Transport.streamable));
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(1, Version.discover, Reply.ready));
        step list();
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(2, Version.discover, Reply.tools(Signature.retryMatrix)));
        step call(principal("qa", Transport.streamable), Arguments.issue(42)) refused(scope);
        step call(principal("qa", Transport.streamable), arguments(subject(Signature.retryMatrix)));
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(3, Version.discover, verified(agents::RetryRule.first503))) refused(denied);
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(2, Version.discover, verified(agents::RetryRule.first503))) refused(stale);
        step accept(stream("r", 1), principal("qa", Transport.streamable), status(3, Version.discover, verified(agents::RetryRule.every503)));
        expect { stage == Stage.closed; receipt.outcome == End.invalid; receipt.answer == null; }
    }
}

extend system Server {
    /// MCP 2026-07-28 Structured results. Transport identity is checked before the callback.
    scenario delayedCompletion {
        step publish(grant("user", Origin.local, Signature.issueStatus, Version.discover, Transport.stdio));
        step receive(stream("old", 1), principal("user", Transport.stdio), Message {id: 1, version: Version.discover, request: Request.discover}) refused(stale);
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 1, version: Version.discover, request: Request.discover});
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 2, version: Version.discover, request: Request.list});
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 3, version: Version.discover, request: Request.call(Arguments.issue(42))});
        step complete(stream("r", 2), 3, issue()) refused(stale);
        step complete(stream("old", 1), 3, issue()) refused(stale);
        step complete(stream("r", 1), 3, issue());
        expect { state.calls == 1; !active; }
    }

    /// MCP 2025-06-18 Lifecycle, Initialization. Reject calls before the initialized notification.
    scenario handshake {
        step publish(grant("user", Origin.peer, Signature.issueStatus, Version.initialize, Transport.stdio)) refused(denied);
        step publish(grant("user", Origin.local, Signature.issueStatus, Version.initialize, Transport.stdio));
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 1, version: Version.initialize, request: Request.initialize});
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 2, version: Version.initialize, request: Request.list}) refused(unexpected);
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: null, version: Version.initialize, request: Request.initialized});
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 2, version: Version.initialize, request: Request.list});
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 3, version: Version.initialize, request: Request.call(Arguments.issue(43))}) refused(scope);
        step revoke();
        step receive(stream("r", 1), principal("user", Transport.stdio), Message {id: 3, version: Version.initialize, request: Request.call(Arguments.issue(42))}) refused(denied);
        expect { stage == Stage.closed; state.calls == 0; }
    }
}

extend system Client {
    /// MCP 2025-06-18 Tools, Tool Execution Error. Never turn a tool error into evidence.
    scenario toolFailure {
        step connect(grant("qa", Origin.peer, Signature.retryMatrix, Version.initialize, Transport.stdio));
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(1, Version.initialize, Reply.ready));
        step list();
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(2, Version.initialize, Reply.tools(Signature.retryMatrix)));
        step call(principal("qa", Transport.stdio), arguments(subject(Signature.retryMatrix)));
        step accept(stream("r", 1), principal("qa", Transport.stdio), status(3, Version.initialize, Reply.toolError));
        expect { receipt.outcome == End.toolError; receipt.evidence == null; stage == Stage.listed; }
    }

    /// MCP 2025-06-18 Basic Transports, Disconnection. No automatic retry.
    scenario lost {
        step connect(grant("support", Origin.peer, Signature.issueStatus, Version.initialize, Transport.streamable));
        step accept(stream("r", 1), principal("support", Transport.streamable), status(1, Version.initialize, Reply.ready));
        step list();
        step accept(stream("r", 1), principal("support", Transport.streamable), status(2, Version.initialize, Reply.tools(Signature.issueStatus)));
        step call(principal("support", Transport.streamable), Arguments.issue(42));
        step close(stream("r", 2)) refused(stale);
        step close(stream("r", 1));
        step accept(stream("r", 1), principal("support", Transport.streamable), status(3, Version.initialize, issue())) refused(unexpected);
        expect { receipt.outcome == End.disconnected; receipt.answer == null; stage == Stage.closed; }
    }
}
