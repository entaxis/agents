# Support tools and workflow receipts

Run `task support` in the [project root](../README.md#try-it).
The [consumer](../cases/escalation.spec) receives a committed mention and
a lease from the same `MentionInbox` as [the local reader](../runtime/inbox.md).
It projects ticket 7 and issue `OPS-42`, proposes a Jira bug and a reply
to the original Slack thread. Both are approved. A shared
[Outbox](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/outbox.spec) reserves both intents, restarts and issues exactly
one command for each. The owner restarts again. Both receipts are lost.
Repeating the proposals makes no further handoff.
An independent lookup for each effect confirms `OPS-43` and timestamp
`10.300`. A second conversation declines both drafts. A reply receipt
must be later than both the thread root and the requesting message.
The comparison retains every fractional digit in the accepted format.

Three more runs lose the claim by revocation, completion or reassignment.
Each immediately refuses both cached reads and the proposals. No
withdrawn run reaches the workflow. A [replacement desk](../cases/replacement.spec)
tries the same approved Jira intent. The second reservation is rejected.
The owner withdraws the first before issue and neither can send.

A separate run loses both receipts after issue. At instant 6 a different
worker claims the original event, now at generation 2 with expiry 11.
The new worker gets a current grant and review. The previous reservation
still fences the same effect ID. The old worker cannot read either result.
Both delayed original receipts are recorded, even after restart.

[The same recording](../cases/support.json) sends each desk a typed
`IssueRef` before it loses authority and after recovery. All three
first reads return `OPS-42` open. Revocation, completion and reassignment
each close the read grant. The last three reads are denied. Go and Rust
use the same inputs as the simulator, including the record fields.

This is a recorded fixture with synthetic observations. It uses no account,
network, token, ticket text or provider write. The task also loads a
checkpoint in a new Spec process after every input and compares the full
sequence of child deliveries with an uninterrupted run. `task test` checks
the hand-authored fixture against Go and Rust at O0 and O1.

## Recover the journal on disk

With `entaxis-host-run` on the path, run `task dispatch`. The
[service](../cases/dispatch.spec) is generated from the same contracts.
Two consecutive Host processes use one fresh store with the
[same record binding](../cases/host-bindings.json) as the
[resident example](fleet.md#run-the-generated-service).

- The first process receives the mention, binds both desks, drafts,
  accepts and issues two simulated commands. It ends before either
  receipt arrives.
- [RestartAudit](../cases/restart.spec) checks that the second process
  loads both the inbox and the outbox from disk. The worker records
  both timeouts, withdraws the subscription and
  supplies two delayed original receipts. Their IDs must match the
  original attempts. The worker has no read access. No command may be
  issued in the second process.
- Both call records must replay successfully. The combined actions,
  including the issued and settled IDs, must match the simulation
  after dropping timestamps, step numbers and simulator queries.
  The last line names the private directory under `$HOME/.cache`.
  All stored data is synthetic.

Run `task durability` for the same [fixed-clock case](../cases/durability.json).
`task test` checks that case in Go and Rust at O0 and O1. These runs
exercise storage and recovery with a recorded decision and connector
observations. They do not contact Slack, Jira or Zendesk.

## Configure a binding

Use a [Desk](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/desk.spec) per run and effect. The [fixture](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-desks.spec)
uses different permissions for escalation and conversation. Bind the
desk to the current durable claim, tenant, actor, route revision, expiry,
fixed Jira project, Zendesk ticket, template revision and explicit rights.
Default to no rights. Configure provider and secret references separately
at the trusted connector. The grant contains no locator or credential.

Expose only the granted operations to the worker.

- `TicketReader.read_ticket` returns a scoped status and subject category.
- `IssueReader.read_issue` returns the fixed issue reference and status.
- `IssueProposal.create_issue` accepts a draft for the observed ticket.
  The project comes from the binding.
- `ReplyProposal.reply` accepts the observed issue projection. The thread
  comes from the original authenticated mention.

Each submitted proposal is immutable. A different destination, new issue
kind, altered status, expired decision, revoked grant or replaced worker
prevents an authorized handoff. The reader must grant each additional
resource separately. Observing a created issue confers no read access to it.

## Commit an effect

Use a single [Outbox](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/outbox.spec) per installation with all desks linked
to its `Reservations` port. Run the entire composition under one writer.
The effect ID depends on the run and the action, so a replacement worker
cannot reserve a second send. A reused ID with different content fails.
At capacity, new effects fail closed. No record is removed to admit one.

1. An approval reserves the full intent and matching review in the same
   transition as the desk handoff. The host must commit that transition.
2. Before dispatch, read the current authenticated source state, policy
   and time. Call `Dispatch.issue` under the same writer. It rechecks
   scope, lease, binding, expiry and withdrawal and records one attempt.
3. Commit the attempt **before** forwarding `Issued` to the connector.
   That projection contains only the ID, bounded action and template.
   A restart or a repeated call cannot authorize a second attempt.
4. Use `Dispatch.inspect` for recovery. A missing return after commit
   leaves an unresolved effect even if no bytes were sent. Record an
   unknown outcome. Await an authenticated late return or use a separately
   authorized read for confirmation. Do not send again. Missing evidence cannot prove a failed write.
5. One created issue or posted message proves one effect. A second effect
   with the same proof is refused with `conflict` and stays unresolved.

The journal limits attempts. It cannot prove a remote effect occurred.
The [cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-effects.spec) include lost receipts, duplicate
approval, conflicting content, expiry and revocation.

## Integrate the owners

1. The host supplies the committed entry and active lease. Advance the clock
   before exposing an operation. For a composed owner set `notify: true`
   on the inbox and bind its `changes` port to **each** affected desk
   and to the outbox. The [links](../cases/escalation.spec) invalidate
   both desks and the reservation atomically.
   A separate store must recheck the committed snapshot on every call
   and propagate clock advances and revocation before exposing any read.
   Keep the ports that can supply observations private.
2. Forward the exact intent to Flow for review. Only the trusted workflow
   can supply a decision. A positive decision records one logical handoff
   for the current lease. The fixture injects this decision explicitly.
3. Keep `Workflow`, `DispatchReturns` and `Readback` private. Give Flow
   only the first port. The connector supplies `observed` on the second.
   After an unknown return, `returned` can record a delayed original
   result, including a definitive failure. It must refer to the issued
   attempt. Retain the timeout and refuse conflicting evidence. This
   passive path survives revocation without restoring worker access.
4. Only a separate, authorized read can supply `Readback.reconciled`.
   The owner must authenticate the evidence and ensure the read is still
   permitted. A matching original and readback count once.

The external Flow binding and the [live connector acceptance tests](../design/connectors.md#missing-integration)
remain open. The local runtime continues to provide receive-only intake.
