# Orchestrating agents

[Product map](README.md) · [Coding example](coding.md) · [A2A](protocols.md#a2a)

A team is a set of roles, a task board and rules for allocating work.
Each task has a requester, owner, result contract, grant, budget, deadline,
context revision and completion rule. A peer can perform a task without
joining the team or gaining access to its board.

## The same fix with different teams

```mermaid
flowchart TD
    U["Request · fix retries"] --> L["Lead · define acceptance"]
    L --> C["Coder · produce p7"]
    C --> V["Tester · check p7"]
    C --> P["Peer · review p7"]
    V --> J{"Same patch<br/>and both pass?"}
    P --> J
    J -->|"yes"| R["Human review"]
    J -->|"no"| B["Explain blocker or request a revision"]
```

- **Solo.** One worker reads, proposes and explains. Use when there
  is one clear owner and no independence requirement.
- **Lead and specialists.** A lead assigns a coder and an independent
  tester. The lead can ask for more evidence. It cannot count its own
  claim as an independent test.
- **Handoff.** A triage agent transfers responsibility to a specialist.
  The old owner keeps responsibility until the receiver accepts. Change
  ownership once, fence the former owner and preserve the original task ID.
- **Parallel review.** Test and review the same immutable patch in
  parallel. Require all mandatory checks. An advisory reviewer may time
  out with a visible warning. Use a quorum only for interchangeable votes.
- **Author and critic.** A failing review returns concrete findings.
  Give the author a bounded number of revisions. A new patch invalidates
  previous evidence for readiness. When the bound is reached, surface
  the unresolved findings.
- **Swarm.** Workers select independent work from a common board.
  Use this when the complete task list emerges during exploration.

Once the business process prescribes a sequence, approval or rollback,
express that in [Flow](https://github.com/entaxis/flow/blob/df2ad5dcd2029361ff5c1709089baec8722c25f5/AGENTS.md#L42-L54). For example, Flow can
give a team the single step “produce a reviewed patch” and then own
approval and release. A team never creates a parallel approval path.

## Where Flow begins

A retry of a model attempt is local to the agent. A retry of a workflow
step belongs to Flow. An agent may draft an issue and submit that exact
draft for review. Only the authorized workflow can perform a gated create.
Its receipt rejoins the agent's task board as evidence. See [ticket
escalation](connectors.md#bind-typed-operations).

## How agents talk

Run `task messages` for a [generated mailbox and two clients](../sdk/teams.md#send-a-scoped-message).
`task benchmark` drives the [shared board](../sdk/teams.md#assign-work-on-one-patch).
Delegation and human decisions below describe the wider product.

- **Inbox.** Send a direct message to one role. It can arrive while a
  worker is busy. Expose queued, delivered and acknowledged separately.
- **Request and reply.** Ask a question with a correlation ID, response
  type and deadline. Wait only for that answer. An answer to an old
  question cannot satisfy a new one.
- **Channel.** Publish a fact such as `patch.created(p7)` to subscribed
  roles. Filter recipients and payload per grant. A notification never
  transfers ownership.
- **Shared board.** Claim tasks, attach results and update an entry with
  its expected revision. A stale claim loses. Keep the patch itself in
  an artifact store.
- **Delegation.** Create a child with explicit inputs, permitted outputs
  and a completion rule. Return a handle immediately. The parent can
  await one, all or a declared quorum.
- **Human input.** Request clarification or a decision. Show who is
  waiting and why. Only the authenticated decision channel can exercise
  approval authority.

A message carries a sender fixed by the host, recipient, conversation,
task, message ID, reply reference, expiry and typed payload or artifact
reference. Order each inbox by its own cursor. Deduplicate deliveries by
sender and message ID. Reject ID reuse with a different payload. Bound
queue size, signal backpressure and expose unresolved deliveries. Avoid
assuming a global order across peers.

## Bounded swarm

Example policy for a codebase investigation. Three workers can investigate
in parallel. Only the integrator can submit the candidate patch.

1. The lead creates a board for one goal and a shared budget. Seed
   tasks for the retry rule, failing examples and affected call sites.
   Each item has a stable key, acceptance condition and allowed roles.
2. A worker claims one compatible item with an expiring lease and a
   monotonically increasing claim number. Reserve a share of the parent
   budget atomically. Duplicate discoveries link to the same item.
3. A worker can post findings or propose further items within the depth
   and total-work limits. Give each writer a separate workspace.
   Publish only immutable artifacts and attributed evidence.
4. On worker loss, reconcile effects and outstanding reservations. After
   expiry a new owner can claim the item. Reject stale results and writes
   at the effect boundary using the claim number. Preserve late evidence
   for inspection.
5. The integrator resolves conflicts against one base. A verifier checks
   the integrated candidate. Disagreement or missing mandatory evidence
   blocks completion. More votes cannot override a required check.
6. Stop when every required item is resolved and no producer can add more
   work. Also stop admitting work on cancellation, deadline, budget or
   stalled progress. Detect cycles in the wait graph. Cancel descendants,
   reconcile effects and report unresolved items before claiming success.

Try [the read-only board](preview/swarm.spec) with `task design:swarm`.
Three investigators share two active claims and four attempts. A late
answer from the original owner is refused. The new finding blocks
integration. Use `SCENE=ready`, `SCENE=bounded` or `SCENE=cancelled` to
compare the other outcomes. This simulation models the coordinator and
the workers' observations. No processes start.

## Context and recovery

Start a child with a task brief, selected instructions, authorized facts
and explicit artifact references. A fork pins its source revision and
receives only selected context. It inherits no credentials, handles or
ambient environment. Shared memory consists of scoped, versioned records
with provenance, expiry and a deletion policy. A summary retains links to
its sources. A peer's assertions stay distinct from verified observations.

Replay the board, inbox cursors, active leases, reservations and effect
receipts alongside the runs. Revalidate grants and ownership at resume.
Test two workers claiming the same item, a partition after a write, a
child waiting on its parent, an expired lease returning late, budget
exhaustion during fan-out and cancellation racing a remote completion.

Adapt the earlier [team](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic-team.spec#L1-L14),
[context](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic-context.spec#L1-L8),
[delegation](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agent-protocols/agent-protocols-coordination.spec#L671-L719)
and [stall detection](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agent-operations.spec#L1-L15) cases into
`systems 2` acceptance scenarios as each capability is built.
