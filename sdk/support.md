# Support tools and workflow receipts

Run `task support` in the [project root](../README.md#try-it).
The [consumer](../cases/escalation.spec) receives a committed mention and
a lease from the same `MentionInbox` as [the local reader](../runtime/inbox.md).
It projects ticket 7 and issue `OPS-42`, proposes a Jira bug and a reply
to the original Slack thread. Each proposal gets one simulated handoff.
Both receipts are lost. Repeating the proposals makes no further handoff.
An independent lookup for each effect confirms `OPS-43` and timestamp
`10.300`. A second conversation declines both drafts. A reply receipt
must be later than both the thread root and the requesting message.
The comparison retains every fractional digit in the accepted format.

Three more runs lose the claim by revocation, completion or reassignment.
Each immediately refuses both cached reads and the proposals. No
withdrawn run reaches the workflow.

The native fixtures verify that both read grants are closed. After
restarting, `task support` also sends each desk the original
[typed issue reference](../cases/withdrawn-reads.json) through
`spec sim --v2 --step`. The pinned native conformance reader converts
scenario arguments through `spec-model/1` and rejects records. These
three additional calls are verified in the interpreter only.

This is a recorded fixture with synthetic observations. It uses no account,
network, token, ticket text or provider write. The task also loads a
checkpoint in a new Spec process after every input and compares the full
sequence of child deliveries with an uninterrupted run. `task test` checks
the hand-authored fixture against Go and Rust at O0 and O1.

## Configure a binding

Use a [Desk](desk.spec) per run and effect. The [fixture](../cases/desks.spec)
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

## Integrate the owners

1. The host supplies the committed entry and active lease. Advance the clock
   before exposing an operation. For a composed owner set `notify: true`
   on the inbox and bind its `changes` port to **each** affected desk.
   The [link](../cases/escalation.spec) invalidates both desks atomically.
   A separate store must recheck the committed snapshot on every call
   and propagate clock advances and revocation before exposing any read.
   Keep the ports that can supply observations private.
2. Forward the exact intent to Flow for review. Only the trusted workflow
   can supply a decision. A positive decision records one logical handoff
   for the current lease. The fixture injects this decision explicitly.
3. Before any real send, the owner must durably reserve that handoff under
   the effect ID. The ID is stable across worker replacements and scope
   changes for the same run and action. The owner must reject conflicting
   content, keep the full intent and recover it on restart. A new Desk
   alone cannot ensure uniqueness across processes.
4. The connector must project the matching receipt. An unknown outcome
   stays unresolved until the separately granted read proves the exact
   effect. Missing records cannot establish a failed write. A late receipt
   can account for an existing handoff after revocation without restoring
   worker access. Never expose the workflow port to an agent.

The external Flow binding, durable effect reservation and the [live
connector acceptance tests](../design/connectors.md#missing-integration)
remain open. The local runtime continues to provide receive-only intake.
