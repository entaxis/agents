# Native sessions

[Peer and harness contracts](peers.md) · [Teams and evaluations](teams.md) · [Support tools](support.md) · [Durable inbox](../runtime/inbox.md) · [Lease-bound native loop](../runtime/inbox.md#tie-the-native-loop-to-a-claim) · [Scheduled work](fleet.md) · [Lifetimes](fleet.md)

[Provider contracts](bindings.md) · [Admission](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/gateway.spec) · [Grants](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/grants.spec) · [Controller](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/native.spec) · [Cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-support.spec)

Use `agentic-sdk::NativeSession` for one agent under a host policy. It composes
the same [ConversationSession](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/session.spec) used by the local CLI. The
Go and Rust libraries contain the controller. To run its nested session,
compile your configured instance and the controller together. Use
[the composed driver](../cases/provider.spec) as an example. It emits typed requests
and consumes observations. A trusted host owns storage and transport.

Run `task repairs` to give a session with one repair, and one with none, a
reply that is not a valid call. The [case](../cases/repairs.spec) follows the
scenarios of the [workspace tools](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-workspace.spec). Run
`task test:sessions` to compare it with the generated Go and Rust programs.

Run `task native` to drive the [provider fixture](../cases/provider.spec)
through the generated contract. The [strict decoder](../runtime/src/reads.rs)
first reads the [public arguments](../cases/issue-arguments.json) and
[projected result](../cases/issue-result.json). The first request loses its charge
receipt. The host holds six units. It refuses another attempt, reconciles
the charge, checks one issue and finishes on a route with a four-unit
ceiling. The fixture injects a foreign call ID, a stale grant and a
duplicate observation. Only one result reaches the model.

## Configure a role

Supply the tenant, role, policy revision, alias, region, data class,
required context and output size, ordered route IDs, expiry and a
budget assigned by the parent. The default has no authority. The host
supplies a monotone time in the same units as its policy expiries.
Configure a prompt and turn bound separately. Declare resource grants.

```spec
Grant {
    actor: Actor { tenant: 8, role: Role.support },
    revision: 7,
    resource: Read.issue(42),
    destination: Destination.issues,
    expires: 49,
}
```

An issue and an order have different input and output types. The
controller offers only the functions granted to this actor. A final
turn offers none. `Read.issue(42)` can authorize neither another issue
nor a write. Changing the role, resource, destination or revision
requires a new grant. The gateway route and the tool destination are
different enums. Neither accepts a URL or a credential reference.

## Drive it from a trusted host

1. Start a run. At each waiting model turn, call `reserve` with current
   gateway offers. Reject conflicting offers. Select the first eligible
   route in the configured order. An estimate cannot satisfy a hard cap.
2. Persist the reservation. `releaseUnsent` can release it before send.
   Use `sendModel` once with the current policy revision. Deliver its
   `ModelSent` event to the private gateway only after the new state is
   durable. It carries policy and correlation data. Send only the
   [`Chat` projection](bindings.md) to the model API. The provider
   must enforce the admitted route, output limit and ceiling.
3. Settle the attempt once, even when the completion is unusable.
   `missingCharge` blocks fallback. Cancellation keeps a sent request
   reserved until the matching settlement arrives. An overcharge stays
   unresolved for the operator. This controller never silently raises a cap.
4. Only the trusted decoder may call `receive`. It must assemble a complete
   frame, check the exact wire schema, remove private material and attest
   the projection. Submit one answer or one typed call with its original ID.
   Reject partial frames, unknown fields, wrong types, multiple calls and
   reused IDs before dispatch. Text beside a call is a remark of the model:
   show it apart from the call, and keep it out of the action, the approval
   and the history. Cancel on unusable output,
   or call `discard` when the policy sets `repairs`. The reply stays paid,
   runs nothing and enters no history. Then reserve a new attempt of the
   same turn and tell the model why its reply was refused.
5. Persist the prepared intent. Re-read the scoped grant before `sendRead`
   and again before `observe`. Deliver `ReadSent` only to the private
   broker. Use a separate connector identity for its projected request. A receipt must match the attempt, call, resource, grant and
   result type. On loss use `missingRead`. Supply a matching observation
   after readback. The operation cannot send twice.
6. Send only the public request and correlated messages to the next model
   turn. Stop when the session finishes. Inspect `usage` for attempts,
   held units and settled charges. `measurements` counts logical turns
   and accepted tool replies. A transport attempt is not a new turn.

The [raw input tests](../runtime/tests/reads.rs) reject arrays, duplicate
keys, extra fields, tagged status objects and synthetic secret echoes.
Both the decoder and the test fixture omit provider credentials. Only the
trusted provider can test end-to-end redaction against its real transport.

For a workspace session, use `receiveReads` when a settled attempt
returns two to eight independent file listings, reads or searches.
The controller checks each ID, action and tool grant. Persist the
prepared group and call `sendReads` once with the same attempt and
ordered calls. Run them concurrently and use `observeReads` for the
complete list in request order. Use `missingReads` if delivery is
uncertain. Only matching observations can complete that group.
The [workspace cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-workspace.spec) cover mixed effects,
partial replies, foreign attempts and repeated results.

Give untrusted callers no direct access to child operations, internal
state, provider observations or the grant revision source. The controller
trusts the host's admissions, time, projection decisions and readbacks.
A simulator or SDK call alone cannot verify a remote claim. Keep
[private bindings](../design/isolation.md#declare-by-reference) in the
operator's provider. Live OpenRouter, private secret resolution, external
tool execution and governed writes are outside this fixture.
