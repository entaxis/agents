# Tools a team can declare

[Product map](README.md) · [Secret paths](isolation.md#declare-by-reference) · [MCP](protocols.md#mcp)

A domain supplies a catalog. A profile picks tools by name. A deployment
binds each operation to a provider. The run gets the authorized subset.
An operator can publish some of these operations through MCP independently.

## Bind an existing tool

The [native controller](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/native.spec) derives its public tool list
from [read grants](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/grants.spec). A host can grant issue 42 or
order 9 by configuration. The [Linux decoder](../runtime/src/reads.rs)
accepts exact argument and status objects. A provider must never forward
raw inputs, unknown fields or parser errors to a generated call.

The [checked terminal example](preview/coding.spec) has a binding parameter.
Changing it changes the tester's public tool name and the inspector.

```spec
check: McpTool = McpTool {
    name: "qa.retry_matrix",
    server: "qa",
    operation: "retry_matrix",
};
```

Run `task design SCENE=stale` to see `ci.retry` bound to
`ci / test_retry`. The previous tool name is refused. The supplied result
covers a different patch, so it cannot make the patch ready.

Here `server` identifies a configured service. The operator resolves it
outside the agent. Before using a real binding, check the operation's
schema against the expected contract. Keep the approved schema revision
stable for the run. Rediscovery can propose changes for a later run.

## Add a domain tool

Suppose a support agent needs to check an issue without seeing its
description or any customer details. Start with the public operation in
[`native.spec`](preview/native.spec).

```spec
#[operations([issue_status])]
#[signatures({
    issue_status: {kind: query, input: {issue: agentic-sdk::IssueNumber}, returns: agentic-sdk::IssueStatus, refuses: [denied, unavailable]},
})]
contract IssueLookup {}
```

1. **Declare the contract.** Name the input, bounded output and refusal
   reasons. For a pure computation, implement it as a Spec query. For an
   effect, bind the operation to an existing connector, MCP server or
   narrowly scoped host capability.
2. **Configure the binding.** Pin the implementation and schema, effect
   class, resource mapping, timeout, retry safety and result projection.
   A private mapping supplies the connector connection and secret path.
   A credentialed operation gets a dedicated wrapper. A generic process
   given a key cannot provide this guarantee.
3. **Grant it to a role.** In this example the worker gets only
   `issue_status` and only issue 42. A different number, an extra input
   field or a request for the environment must fail before any I/O.
4. **Choose publication.** Select the callers and transports separately.
   Preview the public tool schema. A locally callable tool starts private.
5. **Test both outcomes.** Feed successful, denied, unavailable,
   malformed and duplicate replies through the same session. Check what
   appears in model history, the TUI and exported protocol results.

The [current SDK catalog](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/tools.spec) is closed at build time.
An author adds a tool by giving it a `Tool` member, one `Call` and
`ToolReply` variant, a matching entry in each tool lookup function and
concrete request and report operations. Regenerate the SDK and test
grants, input shapes and the new exchange. A role can bind an existing
signature by configuration. No role gets newly added tools by default.

The target generator should derive those declarations, model function
definitions, MCP schemas and validation from one signature. The previews
offer the contracts on Spec ports. A query returns a typed projection of
recorded evidence. The scenarios check the returned value, missing
evidence and access outside the grant. Testing a real adapter also
requires wire validation, authorization and provider conformance tests.
Schema generation, connector registration and transport remain proposals.

See [Connectors](connectors.md#bind-typed-operations) for a second
domain with scoped ticket reads, a gated issue draft and a read-back
check. A Slack subscription delivers events independently of tool calls.

## Built-in domains

These are candidate packages. Import only the operations a role needs.

| Domain | Example operations | Limit |
| --- | --- | --- |
| Source | `repo.find`, `repo.read`, `repo.diff` | Selected files and base revision |
| Changes | `patch.propose`, `patch.apply` | Separate artifact creation from workspace writes |
| Verification | `spec.check`, `test.run`, `qa.retry_matrix` | Named checks in an isolated workspace |
| Knowledge | `docs.search`, `docs.read` | Authorized collections with source references |
| Work tracking | `issue_status`, `issue.comment` | Fixed project, separate read and write bindings |
| Support | `read_ticket`, `read_issue`, `create_issue` | Fixed account, project, issue kind and write policy |
| Data | `dataset.query`, `report.export` | Named queries, row scope and output limits |
| Operations | `service.status`, `logs.search` | Approved service, time range and redacted fields |
| Team | `task.delegate`, `peer.ask`, `artifact.share` | Delegable roles, recipients and context budget |

The same runtime can serve a support app. Give it knowledge and issue
reads, a typed answer and an escalation peer. No repository, shell,
coding TUI or change authority is required.

## One invocation

```text
offer → proposal → validate → authorize → reserve
      → invoke → project result → record receipt
```

Bind each call to the run, turn, call ID, grant revision and canonical
argument digest. Check identity, current grant, resource, effect, isolation
and remaining limits again at execution. If Flow governs the operation,
the authorized path is its gate. There is no second direct route.

Validate the complete input, reject unknown fields and bound its size.
Treat examples and discovered annotations as untrusted. Run only the
configured implementation. Validate a minimal result, store large outputs
as restricted artifacts and return a typed refusal on invalid data.
[Tool grants](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic-dev/session.spec#L4-L14)
are specific to actor, tool and sandbox.

For a retry, keep the same logical call ID and add an attempt number.
Keep a durable intent before sending the effect. A known receipt replays
the result. When a non-idempotent effect has an unknown outcome, require
reconciliation. Never convert a missing receipt into permission to repeat
the write.
