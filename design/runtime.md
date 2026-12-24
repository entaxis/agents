# Runtime, SDK and harnesses

[Product map](README.md) · [Native loop](#openrouter-in-the-native-loop) · [Confinement](isolation.md)

## What a client works with

- **Agent profile** — immutable revision of instructions, context rules,
  executor, model requirements, tool contracts, result type and limits.
  Many sessions can use the same profile.
- **Session** — conversation and its selected context. A **task** asks
  for a result under explicit acceptance criteria. One task can take
  several **runs**. Each run pins its profile, context, workspace, caller,
  grants and budget. A retry or handoff preserves task identity and
  records a new attempt.
- **Turn** — a model decision. An **invocation** addresses one tool or
  delegated task. Two calls to the same tool have different IDs.
- **Artifact** — immutable result with type, digest, author, base revision
  and access policy. Messages carry references. A new patch gets a new ID.
- **Event** — an accepted observation with owner, run, sequence, cause
  and schema version. Store a durable event before acknowledging it.
  Raw vendor payloads and private bindings stay outside the event stream.

The proposed SDK lets clients `start`, `send`, `delegate`, `inspect`,
`watch(after)`, `cancel` and `resume`. A command carries a caller identity,
request ID and expected revision. Return an accepted event, the previous
receipt for an identical command, or a typed refusal. Reusing the ID with
different input is a conflict. An authorized client reconnects with a
snapshot plus subsequent events. A separate privileged interface accepts host
observations. Never expose it to models, remote tools or ordinary clients.

The [local host](../runtime/README.md) implements these commands for the
recorded coding task. It runs the generated [composition](../runtime/model/run.spec)
and [session](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/session.spec) on one writer. The client can retrieve
[metrics](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/measurements.spec) and committed events. Live provider
reconciliation and deployment still need their own bindings.

## From one run to an installed team

Start with an immutable [setup](evaluation.md#what-to-version). It binds
roles to profiles, communication rules, model requirements, tool contracts
and permissions. The proposed SDK groups commands by authority.

- A developer can simulate a setup, derive cases from redacted evidence,
  evaluate a suite and compare a candidate to a baseline.
- An experiment owner can request [bounded tuning](evaluation.md#hill-climbing)
  over approved dimensions. Live trials require additional authority.
- A deployment owner can plan, apply, observe and drain a [team](deployment.md).
  Its installed identity admits a source such as a [Slack mention](connectors.md).
- A user can run an admitted role and see a permitted view of its history.
  Neither the role nor the user-facing session can change its own grants.

## Choose a loop

```text
native       AgentSession → model → tool → model → result
supervised   harness → vendor session → events → result
delegated    peer → task or direct reply → artifacts
```

An embedded agent and a supervised agent accept the same task envelope.
Their controls differ. Select by verified ability to enforce scope,
budget, output type, model route and [isolation](isolation.md). Refuse
a missing requirement before starting the process or sending context.
A new adapter describes capabilities. Profiles refer to the adapter by
name and revision. Client code needs no vendor switch.

### Harness contract

The [session contract](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/harness.spec) and [recorded consumer](../cases/runner.spec)
exercise admission, reconnect, scoped checks, bounded usage and cancellation.
Run `task harness`. Process launches still require Host enforcement.

Keep Spec's [`Harness<Out>`](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/spec/contracts/agentic/agentic.spec#L18-L74)
for a bounded call with typed output and refusal reasons. The
[existing Claude binding](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/spec/vendors/claude.spec#L60-L71)
is an example. Long-lived sessions need the following companion contract,
building on the [team harness](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic-team.spec#L116-L135).

1. `describe` returns binding version, supported controls, observable
   usage and resume semantics. Verify them against contract tests.
2. `open` consumes the admitted plan and returns an opaque handle bound
   to the run. `send` accepts user or peer messages at a known cursor.
3. `observe` emits progress, input requests, tool proposals when supported,
   artifacts, usage and exactly one terminal result. Normalize events to
   a durable per-run sequence. On gaps, request replay or reconcile.
4. `interrupt` requests a stop. A racing completion can still win.
   `attach` checks owner, handle and last cursor. When resumption is
   unavailable, report the interruption before considering a new run.

The [executable inbox](preview/harness.spec) checks capability selection,
handle ownership, sequence and stop races. It consumes synthetic events.
A real adapter must also bound startup, detect a lost process and prove
which actions occurred. A vendor progress message cannot authorize a tool.

- **Codex.** Map thread and turn IDs separately. Start or resume a
  thread, start a turn, normalize item notifications and request
  `turn/interrupt` when needed. Await the terminal turn event.
  [Codex App Server](https://developers.openai.com/codex/app-server/)
- **Claude Code (CC).** Capture its [session ID](https://code.claude.com/docs/en/agent-sdk/sessions)
  for resume or fork. Verify loaded tools and [permission rules](https://code.claude.com/docs/en/agent-sdk/permissions).
  A callback sees only calls that reach it. Run the entire binding inside
  the required isolation boundary.
- **Other adapters.** A process returning one typed result can implement
  the bounded contract alone. Test how it handles cancellation, malformed
  output and hidden side effects before allowing more capabilities.

## Model routing

The [SDK](../sdk/README.md) admits recorded offers, reserves and settles
usage, checks read grants and correlates the next model turn. Try
`task native` for a complete example with a lost charge receipt. The
Cloudbase and OpenRouter bindings still require a provider.

An agent asks for a logical model. The host resolves requirements, then
the shared [model gateway](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic-dev.spec#L390-L420)
admits the request, selects an upstream and accounts for usage.

```text
role       alias      hard requirements        preference
planner    plan       structured result        context capacity
coder      code       tools + patch context    code evaluation score
tester     verify     tool schema + locality   latency
reviewer   review     independent context      different provider if allowed
```

Filter by identity, data policy, region, tool support, output format,
context size and remaining limits. Rank eligible routes using declared
preferences and a stable tie break. Return `no-route` when none qualify.
Record alias, policy version, allowed route identifier, selection reason
and actual usage. Make spend unknown when it is unreported. A mandatory
cost ceiling requires enforceable bounds before admission.

Reserve against the parent budget before each attempt. Settle the
reported usage once and release the unused reservation. Keep an
unresolved charge reserved until reconciliation. Do not retry an uncertain
request blindly. Select fallback only within the same constraints and
before accepting a result or dispatching a tool. A supervised harness
that selects its own model cannot promise gateway enforcement without
a verified binding.

Run `task design:routing` for the [admission example](preview/routing.spec).
A failed first attempt can fall back. The next route has to meet the
same capability and cost requirements. Missing usage keeps the reservation
open. A confirmed settlement closes it once. The figures use invented
units. This checks how a runtime handles gateway observations.

## OpenRouter in the native loop

[`task egress`](../sdk/bindings.md) now connects the controller,
gateway and broker through generated ports. The provider peers inspect
the public requests using recorded data. The live connector, network
exchange and credential boundary remain upstream.

`task design:openrouter` runs a [two-turn scenario](preview/native.spec)
using normalized observations. The network binding below is proposed.
No key or HTTP client is involved in the replay.

1. The session emits `model(code)`. The private model binding resolves
   `code` to an admitted OpenRouter model. The outbound proxy supplies
   [authentication](https://openrouter.ai/docs/api/reference/authentication)
   to the fixed [Chat Completions endpoint](https://openrouter.ai/docs/api/reference/overview).
   Only the task context and public tool schemas enter the prompt.
2. Restrict [provider routing](https://openrouter.ai/docs/guides/routing/provider-selection)
   to eligible providers. Require support for selected parameters.
   Disable unapproved fallbacks. Enforce any required data policy at
   admission, including the [provider's retention terms](https://openrouter.ai/docs/guides/privacy/data-collection).
3. Assemble a complete [function call](https://openrouter.ai/docs/guides/features/tool-calling).
   Keep the assistant message and call ID `c1` scoped to this attempt.
   Decode `issue_status` with `{"issue":42}` against the closed schema
   and check the resource grant. A partial stream cannot trigger execution.
4. The tool broker gets the issue number. The connector uses its own
   [private binding](isolation.md#declare-by-reference) and returns only
   `open` or `closed`. Submit the matching tool result once.
5. The gateway appends the assistant call and the tool reply with
   `tool_call_id = c1`. Preserve the schema required for the conversation.
   The final turn allows no new calls. Request `tool_choice = none` and
   independently enforce the turn limit in Agents.

The current session has one pending call. Request
[`parallel_tool_calls = false`](https://openrouter.ai/docs/api/reference/parameters)
and refuse a multiple-call response before any effect. A future batched
turn needs separate call IDs, independent authorization, serialization of
conflicts and a join in proposal order. The [same-tool example](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic-dev/responses-bridge.spec#L369-L393)
is a regression case.

## Generation boundary

Describe state, types, transitions, refusals, policies, trace projections,
examples and compatibility tests in `systems 2`. Generate SDKs and protocol
shapes from those contracts wherever Spec supports it. Keep I/O in
narrow host providers. The existing [host interfaces](https://github.com/entaxis/entaxis-host/blob/12955fb6a1f860730797d373f7e4ac0ed35f44f5/crates/entaxis-host/src/capability.rs#L21-L59)
read stdin to its end and wait for an executed program. The [Linux terminal](../tui/coding-agent/main.rs)
reads keys and resize events in the client process. General terminal
streams, duplex harness I/O and interruption still need host support.
