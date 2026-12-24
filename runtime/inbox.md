# Receive-only support inbox

[Queue](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/inbox.spec) · [Local store](src/inbox.rs) · [Consumer](../cases/triage.spec) · [Recovery tests](tests/inbox.rs)

Run `task inbox` for a recorded delivery and a complete support
turn. Run `task runtime:test` for process loss and concurrent claimants.
The public coding socket cannot inject a connector observation. This
binding is a private Rust API for a trusted connector host on Linux.

## Accept a delivery

Use one owner-only store per subscription. `Inbox::open` installs its
immutable route. Subsequent opens must supply the same configuration.
An installation binds tenant, app, workspace, channel, allowed member and
revision. It also limits entries, lease duration and attempts per task.
Supply monotone timestamps and a duration in the same units. Choose the
current revision from the connector's authorization state.

1. The connector authenticates the socket, validates the installation
   and projects a supported issue inquiry. Keep tokens, WebSocket URLs,
   arbitrary Slack text and provider errors out of the envelope.
   Classify bots, other apps, edits and shared contexts before delivery.
2. Call `Inbox::receive`. For a new event the generated model commits a
   decision and work identity together. Entaxis Host owns the file lock,
   staged write and recovery. The run ID covers tenant, app, installation
   and event ID. The socket and envelope are absent from stored state.
3. Return only the matching [Socket Mode acknowledgment](https://docs.slack.dev/apis/events-api/using-socket-mode/)
   on that connection when `receive` returns an `Ack`. A queued decision
   describes the original admission, including on redelivery after
   completion or exhaustion. Ignored events are safe to acknowledge. Do not acknowledge
   on error. Reopen after a storage fault. Recovery either finds the
   committed task or leaves the delivery available for retry.
4. Call `claim` with the event ID, original thread root, worker, grant
   revision and current time. Preserve [event timestamps](https://docs.slack.dev/reference/events/app_mention/)
   as strings. Separate threads can progress independently. Earlier work
   in one thread blocks a later task. `work` recovers an active claim.
   A time whose lease would end past the 64-bit clock is refused with
   `invalid-claim`.
5. The worker receives a stable run ID, a role, a claim generation, an
   expiry and the issue number. The model sees only the public question,
   run, allowed tool and projected result. Resolve the matching issue
   grant separately. Submit only the verified enum to `finish`. An
   expired generation cannot complete after another worker takes over.
6. If the last attempt expires, the owner can [release the thread](#release-a-blocked-thread).
7. On access loss, call `revoke` to reject pending and new work and
   invalidate outstanding claims. Reopening the store cannot undo it.

The [fixture](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-mentions.spec) exercises redelivery, conflicting
data for an event ID, expired claims, stale results and revocation.
The [support example](../cases/triage.spec) consumes an admitted claim
with the [native controller](../sdk/README.md) and records the result
from the issue receipt. The model's prose cannot supply that result.

## Tie the native loop to a claim

Use [Responder](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/responder.spec) once per claimed event. The
[example](../cases/triage.spec) links it to the inbox on two private
ports. Supply a current authenticated snapshot, an exact subscription,
one grant for that issue and a support policy for the same tenant.
Set the policy expiry **no later** than either the lease deadline or
the tool grant expiry. The default policy grants nothing.
The model sees a question about an issue number.
The connector sees only that number.

The inbox task ID stays stable. The private model session ID binds
that task to a single claim generation. A different worker after expiry
gets a distinct attempt identity. The model request omits credentials,
installation names, worker names and private correlation values.

The inbox owns completion and lease changes. Use `notify: true` and an
atomic link to the responder. When the claim is released or revoked,
the active loop cancels. An unsent reservation is released. A sent
attempt holds its ceiling until the matching bill arrives. An outstanding
read can no longer feed the next model turn. Give only the trusted
owner access to child operations, time and policy observations.
Invalidate the claim when revoking the worker's grant. Closing just a
provider binding stops that transport and leaves the claim in place.

Before settlement, supply a fresh snapshot and current time. A response
requires a completed loop, its single typed issue result and the exact
lease that launched it. The model's prose cannot supply that result.
If the model finished without evidence, `close` returns `missing-evidence`.
Stop polling that session. Let the original claim expire and follow the normal reclaim
or [exhaustion path](#release-a-blocked-thread). `pending` means the
worker is still running.

Settlement releases the claim, so a completed worker also loses access.
Keep the inbox and worker under the same writer. Persist their combined
transition before acknowledging it. For separate stores the host must
revalidate before every external operation and coordinate invalidation.

`task respond` drives [seven recordings](../cases/respond.json) through
the [generated provider clients](../sdk/bindings.md). The first has
two model requests, one read and one completed task. Revoking before
send or reaching expiry sends nothing. Reassignment after send retains
six units until a bill for three arrives. Revoking during a read drops
the late result. A prose-only answer cannot close the inbox. The
second claim rejects the previous bill while completing with its own.
These are synthetic inputs. `task test` compares both
generated targets at O0 and O1. The [intake](../cases/respond/intake.spec)
and [handoff](../cases/respond/handoff.spec) cases have separate entry
points to bound generated stack use. `task respond` verifies that their
117 inputs and all emitted trace lines still match the whole interim
fixture in order. Only step numbers restart.

## Restart between a send and its bill

Run `task worker` with `entaxis-host-run` on the path. The
[worker service](../cases/worker.spec) advances every 125 ms.
Each Host process runs for 1.25 seconds against one private file store.

1. The first process admits one mention and claims it. It stops while
   the first model request has six units reserved and an unknown charge.
2. The second process settles that request for three units, reads issue
   42 once and closes the original claim. The second model turn costs
   two units. No money changes hands.
3. [RestartAudit](../cases/restart.spec) checks the inbox, model session
   and agent records loaded by the second process. It rejects a second
   start or claim.
4. Both recordings replay against the same module. The task compares
   their actions with the [simulated run](../cases/worker.json). It
   drops the Host timestamps, step numbers and simulator-only queries.

The last line gives the private directory of call records, traces and
the store. Use `task recovery` to run the simulation alone. The fixture
uses recorded inputs. It does not open a Slack connection.

## Release a blocked thread

Only the process holding the private store may act as the inbox owner.
The host binds the `owner` caller for `pending` and `exhaust`. Keep that
handle private. Give workers only their work view.

1. Call `pending(revision, at)` to recover final expired leases, even
   after a restart. Supply the current time. The query leaves state intact.
2. Verify the event and call `exhaust(event, worker, generation, revision, at)`
   for that lease. A live, retryable or superseded lease is refused.
3. After commit, claim the next event in the thread. The failed event
   retains its admission, run ID and final lease in the checkpoint.
   The worker snapshot omits it. It contributes no result or write grant.

`progress` uses the committed inbox clock. `claimed` counts live leases.
`queued` includes expired work that can retry. `awaiting` counts final
expired leases awaiting the owner. `exhausted` counts recorded failures.
`expired` counts expired leases across attempts, including those still
awaiting action. Revocation disables both owner operations.

The host accepts the three previous inbox snapshots only after validating the
model digest, subscription, invariants and exact stored bytes. The next
change writes the checkpoint with exhaustion history.

## Limits

Capacity counts every retained delivery, including ignored, completed
and exhausted events. A full inbox accepts exact redeliveries and
refuses new events with `full`. It never evicts older decisions.
For rollover, pause intake, resolve pending work and retain the old
store for redeliveries. Use a separate owner-only store for a new
binding only when the connector can route old retries to the original
store. Without that separation keep intake paused. There is no automatic
rollover, deletion, external write or network subscriber.
Each store has a single writer. Workers share that writer. A task record
alone does not make a provider effect idempotent.

[Connectors](../design/connectors.md#missing-integration) still owns
live socket intake, identity verification, credentials, actual
acknowledgments and Slack reconnects. A polling tool cannot substitute
for an inbound subscription. Posting a reply needs its own authority.
