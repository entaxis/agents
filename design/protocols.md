# Two protocols in both directions

[Product map](README.md) · [Teams](teams.md) · [Tool catalog](tools.md)

The [generated SDK endpoints](../sdk/peers.md) exchange typed calls,
responses, review tasks and artifacts in process. Run `task mcp` and
`task a2a`. [`task imported`](../sdk/peers.md#import-an-issue-tool-into-a-native-run)
uses the MCP pair from a native loop. The wire bindings and live peers below remain open.

Choose A2A to **delegate an outcome** to a peer that may ask questions
or produce artifacts over time. Choose MCP to **invoke an operation**
with a known schema. One coding task can use both.

```mermaid
sequenceDiagram
    participant App as Coding client
    participant A as Agents
    participant M as QA service
    participant P as Policy peer
    App->>A: Check candidate p7
    par Run a check
        A->>M: MCP tools/call · retry_matrix(p7)
        M-->>A: pass
    and Obtain a review
        A->>P: A2A Send Message · review p7
        P-->>A: Task t9
        P-->>A: Completed · verdict artifact for p7
    end
    A-->>App: Show both receipts for p7
```

An application imports a specific capability or exports one by name,
version and audience. Neither operation grants its inverse. Each call
is subject to [run admission](isolation.md#before-each-run). No adapter
exports environment access, private binding data, generic process
execution or the host's internal observation interface.

## A2A

Target [Agent2Agent v1.0](https://a2a-protocol.org/v1.0.0/specification/).
Consider HTTP+JSON first. Keep bindings independent of the team model.

**Client.** Resolve a configured peer to its Agent Card. Check its
identity, advertised interface, protocol version, required extensions,
skill, accepted content and authentication method. Approve an endpoint
before preparing context. Send a message containing the goal, acceptance
criteria and a limited artifact reference. Preserve the message ID.

- A direct message may answer a question. For a task, persist the peer,
  caller, returned context ID and task ID. A local task can have several
  remote attempts.
- Subscribe when supported. Otherwise read the task. Reconcile on
  disconnect using the known ID. A lost send response does not imply
  the peer never started. Do not assume universal send deduplication.
- For input-required, deliver the answer to that same task and context.
  For auth-required, involve the operator through a separate trusted
  channel. Never send tokens as model messages.
- On completion validate artifact type, origin, digest and requested
  revision. A completed review can legitimately request changes.
  Distinguish rejected, failed and canceled. A local stop remains pending
  until the remote outcome is known.

**Server.** Publish a selected profile as a skill such as `code.review`.
Its Agent Card advertises supported interfaces, input and output types
and actual capabilities. Keep private details out of the card. Authenticate
and authorize each operation, including task reads, streams and artifacts.

Map the authenticated caller, skill revision and message ID to a durable
receipt. Repeated identical submissions return that receipt. Conflicting
reuse fails. Create a scoped task, emit status changes, accept follow-up
input and serve the typed review as an artifact. Reject mismatched
context/task pairs. A new review of a revised patch gets a fresh task.
Advertise push delivery only after authorized callbacks and retries work.

## MCP

Target [stdio and Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports).
Select a version-specific implementation before invoking any effect.

- The [2026-07-28 protocol](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning)
  carries version and capabilities per request. Support `server/discover`
  and validate the negotiated extensions.
- [Flow's current stdio client](https://github.com/entaxis/flow/blob/df2ad5dcd2029361ff5c1709089baec8722c25f5/runtime/src/downstream.rs#L1-L21)
  uses [2025-06-18 initialization](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle).
  Support that version explicitly for Flow. Exercise initialization,
  version agreement and `notifications/initialized` in a separate suite.
  A version mismatch must never trigger resubmission of a write.

**Client.** Launch an approved local server in a separate sandbox or
connect to a fixed remote service. Page through `tools/list`, qualify
names by server, check the selected schema and expose only approved
operations. A changed schema invalidates the binding until rechecked.
Map the local call ID to the transport request, enforce a deadline and
verify the typed response. Treat a [tool error](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
separately from transport failure. A request for more input suspends
the call. It cannot confer approval by itself.

**Server.** Project the caller's permitted operations to `tools/list`.
For `tools/call`, recheck access even for a previously listed tool.
Validate arguments, apply the same broker checks as a local call and
return structured output. An agent skill can explicitly export a bounded
operation such as `review_patch`. A long-running agent can instead offer
separate start, status and cancel tools with caller-scoped handles.
Do not require optional protocol extensions from every client.

Expose selected artifacts as read-only resources and curated templates
as prompts only when enabled. Treat sampling, additional user input and
task extensions as independent capabilities. Follow [MCP credential
isolation guidance](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices).

## Interoperability gates

1. A separate client calls the exported `issue_status` and a separate
   server supplies `retry_matrix`. Verify both transports and versions,
   including revoked permissions between discovery and invocation.
2. A separate peer requests `code.review` from us. We also delegate one
   review to it. Verify direct reply, input request, stream loss, resuming
   the same task, duplicate delivery, cancellation and foreign task IDs.
3. Reject automatic re-export of imports, recursive calls past the
   delegation bound and references to unauthorized artifacts. Check that
   private routes and credentials never appear on either public surface.

The [client preview](preview/coding.spec) starts from normalized
tool replies and peer observations. It verifies patch correlation.
The [server preview](preview/publication.spec) checks a private default,
separate exports for tool and skill, caller isolation, revocation after
listing, submission deduplication, context, evidence and cancellation.
The host supplies the authenticated caller and allocates task IDs. A
repeated submission resolves to its stored receipt before any new work.
The transport gates above still require independent wire tests.
