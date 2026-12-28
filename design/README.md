# Entaxis Agents · product design

Give an agent a task, choose where it runs, and get back a result you can
inspect and share. An application can embed one agent, supervise a team or
offer a skill to another application. Use the same setup to [compare
configurations](evaluation.md), [deploy a team](deployment.md) and
measure what changed.

The first consumer is a [terminal coding app](coding.md). Ask for a fix,
inspect the patch while tests run, and see which reviewer checked which
revision. Close the terminal. Come back to the same work.

```text
ENTAXIS  /  code  /  r42
Retry a 503 once. Never retry a 404.

  Coder    code / proposed p7
  Tester   verify / qa.retry_matrix
  Peer     policy.review / waiting for t9

Waiting for evidence    [d] Diff    [i] Inspect
```

[Inspect call](coding.md#inspect-a-call) · [See diff](coding.md#review-a-patch) · [Bind a tool](tools.md#bind-an-existing-tool) · [Design a swarm](swarm.md) · [Generate the terminal and window](terminal.md)

The second example is a [Slack support agent](connectors.md). A mention
starts a thread-scoped task. The agent can check an issue and propose
a reply. Another profile can turn a Zendesk ticket into a reviewed Jira
draft. Closing the terminal leaves the deployed team available.

**Every live run requires [confinement](isolation.md).** The agent sees a
tool's schema and a filtered result. The host keeps the environment, model
keys, tool credentials and their locations out of the agent's reach.

## What runs today

The [local coding host](../runtime/README.md) runs one recorded task with a
durable store. The [coding terminal](../tui/coding-agent/view.spec) and CLI
attach to that same run. The [native SDK](../sdk/README.md) separately
runs `task native` with typed gateway offers and connector replies.
The following previews exercise wider product designs.

Use the [build prerequisites](../README.md#try-it) and `jq` from the repository root.

| Replay | What to look for |
| --- | --- |
| [`task design`](preview/coding.spec) | A coder and tester share one patch with an external reviewer. |
| [`task design SCENE=stale`](coding.md#replay-the-design) | A pass for another patch leaves review blocked. |
| [`task design:openrouter`](preview/native.spec) | Two model turns with a typed issue tool in between. |
| [`task design:routing`](preview/routing.spec) | Fallback respects the same restrictions and holds an uncertain charge. |
| [`task design:confine`](preview/confinement.spec) | Inherited filesystem restrictions deny a write to source. |
| [`task design:swarm`](preview/swarm.spec) | The question list grows while workers read. Two workers find the same caller once. |
| [`task design:eval`](preview/evaluation.spec) | Compare two handoff policies with the same stale and current boards. |
| [`task design:slack`](preview/slack.spec) | Two deliveries of one mention produce one run and one scoped Jira lookup. |
| [`task design:connectors`](preview/connectors.spec) | Read a ticket, gate an issue draft and read back the created issue. |
| [`task design:deployment`](preview/deployment.spec) | A resident agent and periodic job survive a simulated restart. |

[`worker.spec`](preview/worker.spec) has no replay. It holds the types that are
proposed for the catalog, so that the service, its callers and its supervisor
order a worker in one form.

These previews use synthetic observations. They require no live keyboard,
provider credentials, OS sandbox or network peers. `task test` also
checks the [harness contract](preview/harness.spec) and [publication
rules](preview/publication.spec). [Go and Rust builds](../.spec)
contain the [session](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/session.spec), [tool contracts](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/tools.spec)
and [run metrics](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/measurements.spec). The previews are excluded.
The live integrations, automated optimization and deployment are proposals.

## How it fits together

```mermaid
flowchart TB
    T["Coding TUI"] --> S["Agent SDK"]
    C["IDE · app · worker"] --> S
    P["A2A agent · MCP server"] --> S
    S --> V["Versioned setup"]
    V --> E["Simulate and evaluate<br/>KPIs · experiments · tuning"]
    E -->|reviewed revision| L["Deployment plan<br/>Spec resources and target bindings"]
    L --> R["Agents runtime<br/>runs · teams · context · events"]
    V -->|embedded| R
    R -->|observations| E
    Q["Slack via Connectors"] -->|durable inbox| R
    subgraph Workers["Confined execution"]
        N["Native session"]
        H["Supervised harness<br/>Codex · Claude Code · others"]
    end
    R --> N
    R --> H
    R --> A["A2A client<br/>peer tasks"]
    N --> G["Model gateway · OpenRouter and others"]
    N --> B["Tool broker"]
    H -.->|mediated tools| B
    B --> D["Domain tools · host bindings"]
    B --> M["MCP client"]
    B --> F["Flow gate"]
    B --> K["Connectors<br/>authorized reads"]
    F -->|approved effects| K
```

There are three ways to give work to an agent. The choice determines
who controls the next action.

- **Native.** Agents chooses each model or tool request. A host performs
  it. Use this for control over individual calls and model routes.
- **Supervised.** A harness runs its own loop. Agents starts, observes and
  interrupts it within verified capabilities. Use this to run an existing
  coding agent with its own session.
- **Delegated.** A peer owns the task. Exchange messages, status and
  artifacts through A2A. Use this across application boundaries.

A team can mix all three. For example, an embedded planner asks a Codex
worker for a patch, an independent Claude Code worker for a critique,
and a remote policy agent for a verdict. Each gets its own inputs and
limits. The client sees one task tree.

## Product boundaries

- [Runs, harnesses and model routing](runtime.md) define the SDK and the
  contract a host implements. Spec generates transitions, checks and views.
  The host supplies storage, processes and streams.
- [Confinement and secret handling](isolation.md) cover every child,
  tool and harness. The outbound proxy resolves separate private bindings
  for model and tool requests.
- [Tools](tools.md) give a role named operations over a domain. A binding
  connects an operation to a local implementation, a connector or MCP.
- [Connectors](connectors.md) owns provider calls and the proposed inbound
  Slack connection. Agents gives a subscription a role and task scope.
- [Measurement and evaluation](evaluation.md) are core SDK features.
  Define KPIs, simulate a configuration, compare paired trials and
  validate a candidate with separately authorized live cases.
- [Deployment](deployment.md) maps roles and triggers to standard Spec
  resources. Agents owns the team lifecycle. Spec owns target providers.
- [Teams](teams.md) decide who works together and what they exchange.
  [Flow](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L1603-L1616) owns prescribed workflow order,
  retries of workflow steps, approvals and compensation. A Flow step can
  call an agent. An agent can request a gated operation.
- [Protocol adapters](protocols.md) let another application use a
  published skill or tool and let a local agent consume one. Publication
  is a separate choice from consumption.
- [Images in the native window](images.md) show raster pictures and SVG in a
  reply or on request; the terminal keeps the text alternative.
- [Cloudbase](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/cloudbase/cloudbase.spec#L1-L11) owns the shared
  `model_gateway` contract. Agents asks for a model by role and
  constraints. The gateway resolves the provider and books usage.

## Two ways to host the same product

**A · Embedded.** An application links the generated SDK and supplies
bindings. It controls the process, scheduling and storage. Exiting that
process stops local progress until recovery. This suits an IDE extension,
a test or a single command.

**B · Persistent host.** A host owns the runs. The terminal, other clients
and protocol listeners attach to them. Closing a view leaves work running.
This adds a process, durable state, caller identity and recovery. It also
gives remote peers an address while the terminal is closed.

**Recommendation** — preserve A as the SDK contract and use B for a
reattachable TUI. A workstation can run B locally. The software distribution,
hosting and trust decisions remain proposals. No hosted account is needed
for the offline example.

## What to prove in order

1. **Isolation first.** Prove the host can enforce the declared limits
   on a worker and its children. Verify that synthetic credentials and
   private bindings cannot appear in outputs, traces or model requests.
2. **One change, one workspace.** Drive the terminal and a headless client
   with the same commands. Reconstruct the same diff and test evidence
   after a disconnect. Lose a write receipt and show an unresolved action.
3. **Interchangeable executors.** Run the same task through native,
   Codex and Claude Code bindings. Refuse an unavailable control before
   sending context. Test stop, reconnect and invalid output on each.
4. **Two-way interop.** Round-trip an exported check through an independent
   MCP client and a review task through an independent A2A agent. Test the
   reverse directions, version mismatch, cancellation and authorization.
5. **Teams under load.** Compare a solo run, an independent review and a
   bounded swarm on the same fixtures. Count correct patches, wrong
   revisions accepted, duplicate effects, unresolved tasks and usage.
   Ship the extra coordination only where it improves the outcome.
6. **A resident service.** Prove one subscription, one scheduled role
   and one replicated worker group can recover a pending task without a
   second effect. Repeat on another supported target. Admit a rollout
   only with an evaluated diff and an approved rollback path.
