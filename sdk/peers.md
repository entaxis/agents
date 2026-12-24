# Peer contracts

`task build` generates both endpoints for Go and Rust from [the SDK](../.spec).
A contract declares the operations, input records, refusals and guarantees.
One system offers each port. Its peer requires it. Each [test
composition](../cases/pair.spec) connects the ports with links and supplies
identity separately from message content. Both peers run in process. The hand-authored conformance cases
are interim until Spec derives them directly from the contracts.

Use `task mcp`, `task a2a` and `task harness` for the three conversations and
`task crew` for bounded workers.
`task test` also compiles and compares the same steps at O0 and O1 on
both targets. The fixtures live under `cases/` and stay outside the SDK.
To use the contracts, declare instances of the endpoint systems in the
consuming project and bind only their public ports. The trusted owner
supplies grants and dispatches the remaining events.

## Tool calls

[Requests and Responses](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/mcp.spec) connect `agentic-sdk::McpClient` to `agentic-sdk::McpServer`.
Publish a grant for one local operation and bind a separate caller to
that peer. The endpoint can read one issue or evaluate a named retry
patch. The matrix reply must name the same patch and content digest.
The client reconstructs the receipt and verifies all three decisions.
Only the projected request and response travel over the two links.

The binding fixes the principal, revision, transport, version and one
allowed call. Allocate a distinct transport epoch for every binding of
a run. Capture the run and epoch with each dispatched call and return
that exact pair on delivery, close and completion. Never relabel a
delayed event with the current connection. The binding is private host
metadata outside the message and response bodies. A publication cannot refer to an imported call.
A server can revoke after listing. Cancellation fences the outstanding
request ID, and a delayed response cannot settle the next call. The
binding uses increasing positive integer IDs. Reconnect with a fresh
binding after a version or signature mismatch.

In the [eight conversations](../cases/mcp.json), both capabilities run
under both lifecycles with each of the two declared transport profiles.
Each conversation cancels one call, rejects its late reply, completes
another and then attempts a call after revocation.

- [2025-06-18 lifecycle](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle),
  [tools](https://modelcontextprotocol.io/specification/2025-06-18/server/tools),
  [cancellation](https://modelcontextprotocol.io/specification/2025-06-18/basic/utilities/cancellation)
  and [transport shutdown](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports).
  Four [scenarios](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-tools.spec) cover handshake, schema change,
  tool error and disconnect. Four conversations exercise the initialized notification.
- [2026-07-28 versioning](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning)
  [request IDs](https://modelcontextprotocol.io/specification/2026-07-28/basic)
  and [structured results](https://modelcontextprotocol.io/specification/2026-07-28/server/tools).
  Four scenarios cover unsupported versions, forged evidence and
  delayed responses and completions across bindings.
  Four conversations exercise discovery.

These are typed protocol actions. A transport must still authenticate the
peer, check metadata and derive the signature match from the actual
schemas. The current profiles omit multi-page discovery, additional
input, extensions, prompts, resources and sampling.

## Import an issue tool into a native run

Run `task imported`. The [example](../cases/imported.spec) gives a
two-turn [IssueLoop](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/imports.spec) one issue grant, a server identity
and a version. The model asks for issue 42. A generated MCP client
negotiates the version and lists the tool. A generated server receives
the issue number and returns a status. The next model request contains
that status and the original function call ID. The final turn offers
no tools.

To bind this in a trusted process, keep the `IssueImport` port, the
children and the original transport metadata private.

1. Drive the [native loop](bindings.md) until a proposed call passes
   its grant check. Pin the server, revision, transport and version
   outside the model. Reserve a fresh generation for this connection
   within the run. Supply its current read binding to `attach`.
2. Check the peer, schema and current permission before each delivery.
   This includes a delayed initialization response that can trigger
   a notification. When ready, call `list` and then `send`. Supply
   the same authority and a fresh time at each step. The loop checks
   the binding and read grant separately. The model's tool ID and
   the MCP request ID have different owners. The loop retains both.
3. Persist each transition before external delivery. Only the client's
   `Sent.message` goes to the MCP peer. Keep the transport binding
   private. The broker's `IssueLookup` is an internal projection here.
   Never send it to a second connector.
4. Deliver the reply on its original binding. Call `collect` with
   fresh authority and time. Only the client can supply the result.
   A stale authorization, a tool error or an incorrect issue cannot
   release a status.
5. For a live pending call, invoke `cancel`. It sends a notification
   for that request ID, closes the client and stops the local run.
   On revocation, rejection or disconnect use `withdraw` immediately.
   Local shutdown requires no peer or renewed authority. Reconcile
   the remote outcome independently.

[Fourteen recordings](../cases/imported.json) cover 224 inputs. One uses
the 2025-06-18 initialization and shutdown profile above. Thirteen use
2026-07-28 discovery, request IDs, tool results and cancellation. The
server sees eight calls. Only one status reaches a model. The cases
exercise a clock moving backwards, a grant expiring before its binding,
server revocation before and after a call, notification failure, late
delivery and tool errors. The test checks each observed refusal against
its declared operation. These interim cases use recorded responses
and in-process delivery. Neither transport opens a connection.
The four groups have independent entry points.
The test checks their input sequence and complete trace against the
single run. Only step numbering restarts.

## Delegation

[Delegation and Observations](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/a2a.spec) connect `agentic-sdk::A2aClient` to
`agentic-sdk::A2aServer`. A review names a patch, revision and digest. A grant
fixes the authenticated tenant, caller, reviewer and depth limit. The
host assigns a unique delegation ID and a fresh task and context pair. A card
advertises only the supported review skill. Required extensions, push
delivery and unknown security requirements fail admission.

One message can ask a question or start a review. A duplicate with the
same content returns the recorded outcome. Reusing the ID for a different
request fails. A blocked reviewer can request one clarification. A task
can complete with a request for changes. The receiving peer verifies
the initiating message, delegation, caller, issuer, task, context,
target and digest. Authentication belongs to
the transport. A digest alone establishes no authority.

Losing the initial send leaves its outcome uncertain. Once a task is
known, read that task to reconcile a lost stream or cancellation.
Every response must match the request epoch or active subscription.
A stale poll cannot consume the next one. After readback shows the
operation was still pending, the client can repeat a cancellation or
the exact same clarification. A new task or different clarification
requires separate authorization. Subscription returns a snapshot first
and closes on a terminal result.
An authentication request never accepts a credential in a message.

The [13 scenarios](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-reviews.spec) and [three paired
conversations](../cases/a2a.json) exercise [A2A 1.0](https://a2a-protocol.org/v1.0.0/specification/)
sections 3.1.1, 3.1.3, 3.1.5–6, 3.3.1, 3.3.4, 3.4.1–3 and 4.1.
The profile covers one task per binding. Task listing, push callbacks,
extended cards, attachments and subsequent authentication are outside
this profile.

## Supervised sessions

[SessionControl and Observations](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/harness.spec) describe a long-lived
binding. The [consumer](../cases/runner.spec) uses the same operations
for the recorded native, Codex and Claude Code profiles. It submits a
retry review, repeats a proposal, loses the connection, reattaches at
the last cursor and races completion with a stop. A single checker
receipt is required. Only the trusted checker supplies it.

Each attachment has a new generation. A delayed disconnect or report
cannot affect its successor. If the returned receipt is lost, reconnecting
at the check cursor delivers the same receipt. An attached supervisor can
also request it by lease, attachment and check sequence. Neither route
issues a second check.

The work itself is sent once. If the connection drops before the first
report, the session cannot know whether the harness received it. Sending
it again could run it twice, so a reconnect does not repeat it. Use
`interrupt` to end such a session.

A supervisor must establish the binding revision, effective isolation,
tool restrictions, model policy, budget, cancellation and reconnection
controls before releasing a prompt. Usage must be monotone. Missing
controls, a changed lease or a forged check fail closed. See the
[five additional scenarios](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-harnesses.spec).

## Bounded workers

[Workforce and Supervision](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/workforce.spec) describe one bounded call: one
goal, one answer, no conversation. The caller decides what runs and judges
the result. `Crew` starts the worker, stops it, lists what runs and returns
a typed result. It holds no item, lane or claim and names no vendor.

The caller supplies the key of a start. The same key with the same task
starts nothing, also after the end. The same key with another task is
refused. A task names its role, goal, workspace, tools, expected fields, ceiling
and running time. The host limits the tools and the last two for each role. A
tool that the role does not have is refused as `tool-not-allowed` before
anything starts.
The workspace is a name. The private binding resolves it to a directory, so
no path of the machine reaches the caller.

No new turn starts after the ceiling is reached. The turn that crosses it is
paid in full, so the cost can be higher than the ceiling. The ceiling is
held by the relay.

A worker counts as running until its end is seen. A stop, a passed deadline
or a spent ceiling asks for the end once, and that first cause decides the
result. An answer that arrives over the ceiling or after the deadline is
not a result. An answer must have each required field in its type and no
field that nobody asked for. A change comes back as the text of a patch
against a full commit id. The tree of the worker stays with its supervisor.
A worker that somebody stopped from outside reads `stopped`: it is not done and
made no mistake.

A worker ended by a kill or its deadline can report no cost. The status then
says `measured: false` and gives the last reported cost. A total that
contains it is a lower bound. So `total`, the most that all runs may cost
together, counts the whole ceiling of such a worker. It has no default: without
it every start is refused as `over-total`. `unknown` means that nobody saw the end.
The worker can still run and can have done its work, so the caller must not
treat the task as not done. When it is proven that nothing of it runs any more,
it is `lost`: it can be released, and it is neither stopped nor done. After a
stop an unknown worker is `abandoned` until its end is
seen. Neither counts against the capacity.

The status names the SHA-256 of the goal, so the caller can check which text the
worker got, and the model as the supervisor reported it.

The caller releases a worker with `release` after it has read the end. The goal
and the result are then gone. The key, the digests of the task and of its goal,
the model, the kind of the end and the cost stay, so the key still starts nothing twice. `result` then answers
`released` with the kind of the end. A worker without a seen end cannot be
released. `held` is the most workers whose content is kept, twice the capacity if you set
none. At that number a new start is refused as `unreleased` until the caller
releases one. A worker whose end nobody saw counts too, until the supervisor
reports its end.

With `record` the caller follows what a worker did, while it runs and after its
end, in pages of 100 lines. A run has 1000 lines at most. The record stays with
the supervisor, and the [lines](../runtime/native/activity.spec) hold no text of
the task, a reply or a file. After the release `record` answers `released`.

The supervisor asks with `open` which workers have no seen end, with their
tasks and with the cause of a stop. It compares that list with its processes.
The [rule](../runtime/workforce/supervisor.spec) takes one entry and what can be
seen of its unit, and names the next step. It keeps nothing, so its own restart
loses nothing. The [scenarios](../cases/workforceSupervisor.spec) show it with
two workers at the same time. It starts no worker twice.

The service can be killed between any two steps while its workers run on. The
[search of a kill](../cases/workforceKill.spec) shows that no second worker
begins, that a stop also holds for a start still on its way, and that a worker
without a recorded end is `unknown`.

With [places](../runtime/workforce.md#places) the served program orders a worker with
files alone and needs no right on the process manager.

A worker can write in its workspace until its end is seen. A start in the same
workspace is refused as `occupied`, also after a stop that was only asked for.
A caller that cannot wait names another workspace.

An implementation must keep every key, end and running worker across a
restart. `task crew` saves and restores the state after each step.
The [served program](../runtime/workforce.md) keeps the state in a store.

In `recorded` mode a binding must not hand in a result that no recorded reply
gave. `Crew` cannot see where a result comes from, so the binding has this duty.
In `supervised` mode the supervisor runs each worker in a sandbox of its own.
`hazards` and `bounds` name what the sandbox has to stop and which limits it has
to set. With one of them empty every start is refused as `unavailable`. The
supervisor reports the sandbox with `confined` before it starts the worker, and
an answer without that report is refused as `unconfined`. The report is the word
of the supervisor. `Crew` enforces nothing. See the [scenarios](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-workforce.spec)
and the [search](../cases/crewSearch.spec) over every order of two keys. Supervised
workers have a [search](../cases/confinedSearch.spec) of their own.

## Transport boundary

The generated systems do not open sockets or launch vendor processes.
These cases exercise the typed actions above. They do not prove wire
interoperability or enforcement by a vendor. The remaining
[interoperability gates](../design/protocols.md#interoperability-gates)
need Spec's strict typed wire decoding, schema projection, versioned
transport bindings and Host's duplex streams and confinement. No
protocol implementation package is linked. The supervised mode returns
`unavailable` until the owner can prove those controls.
