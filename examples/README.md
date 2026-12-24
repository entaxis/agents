# Recorded examples

Every example here runs offline on recorded or synthetic input. No model
provider, Slack, Jira or vendor process takes part. Install the
[prerequisites](../README.md#try-it) first and run the commands from the
repository root.

## Order lookup

`task demo` compiles [ten input steps](lookup.json) into
`build/demo/go/agents` and `build/demo/rust/agents` and prints the Go trace.
The example supplies both the model replies and the order lookup result.
It needs no provider credentials.

1. The model asks for order 42. Only `lookup` is available.
2. The tool returns `shipped`. A duplicate result is refused.
3. The second model request includes the result and offers no more tools.
4. The session finishes with `Order 42 shipped.` and no pending dispatch.
5. [`measurements()`](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/measurements.spec) reports two logical model
   turns, one accepted tool result and zero pending calls.

## Coding agent

`task runtime:build` builds the [recorded coding agent](../runtime/README.md#try-the-chat)
for Linux. Start it with `build/bin/coding-agent` and press Tab then Enter.

- Ask `What changed?` or `Why 404?`.
- Try `What about 429?` to compare both retry rules on a different code.
  That simulation leaves the three check receipts unchanged. See them
  with `/proof`.
- Reopen the command to recover the same run. The demo supports one
  prompt and local follow-up questions.

For background work, [start the host](../runtime/README.md#start-and-reattach)
and attach the [terminal](../tui/coding-agent/view.spec) or CLI. Pause after
a dispatch, restart the host and recover the same pending action. The
recorded run checks a typed retry rule and displays a patch. It has no
filesystem tool, provider call or credential access.

## Routed model turn

Guide: [native sessions](../sdk/README.md)

`task native` runs a recorded gateway and issue lookup through the native
controller. Reconcile a lost charge, reject an out-of-scope issue, settle
two attempts and finish on one accepted tool result. It uses synthetic
charges and typed public inputs. A trusted provider is required for live
model or connector calls.

`task egress` runs the [OpenRouter and tool bindings](../sdk/bindings.md)
against recorded peers. It checks which fields leave the host and what
remains payable if a client cancels.

## Support task from a mention

Guide: [inbox](../runtime/inbox.md)

The [private binding owner](../runtime/authority.md) checks model and tool
references separately. `task access` exercises rotation, cancellation and
exact path echoes using synthetic inputs.

`task inbox` replays a mention on two connections, recovers a lost
worker and drives a recorded issue lookup. The private inbox stores
one task per event. [`task respond`](../runtime/inbox.md#tie-the-native-loop-to-a-claim)
runs the generated provider clients under that lease. With
`entaxis-host-run` installed, [`task worker`](../runtime/inbox.md#restart-between-a-send-and-its-bill)
restarts the service with a charge still outstanding. It finishes the
original claim with one recorded issue read. Connectors owns live Slack.

## Support proposals

Guide: [support tools](../sdk/support.md)

`task support` exercises one Jira draft and one thread reply from
a committed mention, including declined approval and lost receipts.
A shared outbox blocks repeat dispatch after restart or reassignment.
[`task dispatch`](../sdk/support.md#recover-the-journal-on-disk)
recovers the two pending commands in a second Host process.
Both external effects are simulated.

## Typed calls and a delegated review

Guide: [peer and harness contracts](../sdk/peers.md)

`task mcp` and `task a2a` connect generated clients and servers in
process. [`task imported`](../sdk/peers.md#import-an-issue-tool-into-a-native-run)
feeds an MCP result into a native agent's second model turn.
`task harness` replays the same coding task through three
recorded bindings. No network or vendor process is involved.

## Team experiment

Guide: [teams and evaluations](../sdk/teams.md)

[`task kpi`](../design/evaluation.md#inspect-a-run) checks six scenarios and
writes a standard Spec report with 33 readings from 27 measures.

`task messages` exercises request, reply and channel delivery.
`task benchmark` scores solo, independent review and swarm runs.
[`task hidden`](../sdk/teams.md#compare-teams-on-hidden-callers) compares them on callers missing from the first question list.
It checks one frozen handoff change against two held-out cases.
These are simulated evaluations with synthetic safety records.

## Resident and scheduled agents

Guide: [lifetimes and scheduled work](../sdk/fleet.md)

`task fleet` restarts two active sessions and rolls back a release.
`task timer` checks downtime and overlap on the simulated clock.
With `entaxis-host-run` on the path, [`task resident`](../sdk/fleet.md#run-the-generated-service)
starts two bounded processes and checks the same worker survives
a restart. All three use synthetic placement and worker receipts.

## Design previews

The [product design](../design/README.md) lists every preview. With `jq`
installed, `task design` replays the terminal. Try `task design:eval`,
`task design:deployment` and `task design:slack` for simulated teams. After
the [compiler installation](../README.md#try-it), the replays use recorded
inputs and run offline. They read no provider credentials and install no
services.
