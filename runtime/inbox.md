# Receive-only support inbox

[Queue](../sdk/inbox.spec) · [Local store](src/inbox.rs) · [Consumer](../cases/triage.spec) · [Recovery tests](tests/inbox.rs)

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
5. The worker receives a stable run ID, a role, a claim generation, an
   expiry and the issue number. The model sees only the public question,
   run, allowed tool and projected result. Resolve the matching issue
   grant separately. Submit only the verified enum to `finish`. An
   expired generation cannot complete after another worker takes over.
6. If the last attempt expires, the owner can [release the thread](#release-a-blocked-thread).
7. On access loss, call `revoke` to reject pending and new work and
   invalidate outstanding claims. Reopening the store cannot undo it.

The [fixture](../cases/mentions.spec) exercises redelivery, conflicting
data for an event ID, expired claims, stale results and revocation.
The [support example](../cases/triage.spec) consumes an admitted claim
with the [native controller](../sdk/README.md) and records the result
from the issue receipt. The model's prose cannot supply that result.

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

The host accepts the previous inbox snapshot only after validating the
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
