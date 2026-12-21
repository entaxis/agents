# Entaxis Agents

Run an agent session from an [executable Spec model](spec/session.spec).
Entaxis Spec checks the model, simulates it and generates the Go and Rust SDKs.
The [build manifest](.spec), model and [example](examples/lookup.spec) all use
`systems 2`.

[Roadmap](https://github.com/entaxis/org/blob/main/.model/roadmap.spec#L154-L235) · [Gaps and closing tests](https://github.com/entaxis/org/blob/main/.model/gaps-agents.spec)

**[Talk to the recorded coding agent](runtime/README.md#try-the-chat)**

```sh
task runtime:build
build/bin/coding-agent
```

On Linux, press Tab then Enter. Ask `What changed?` or `Why 404?`.
Try `What about 429?` to compare both retry rules on a different code.
That simulation leaves the three check receipts unchanged. See them with
`/proof`. Reopen the command to recover the same run. The demo supports
one prompt and local follow-up questions.

For background work, [start the host](runtime/README.md#start-and-reattach)
and attach the
[terminal](tui/coding-agent/view.spec) or CLI. Pause after a dispatch,
restart the host and recover the same pending action. The recorded run checks a
typed retry rule and displays a patch. It has no filesystem tool, provider
call or credential access.

**[Run a routed model turn](sdk/README.md)**

`task native` runs a recorded gateway and issue lookup through the native
controller. Reconcile a lost charge, reject an out-of-scope issue, settle
two attempts and finish on one accepted tool result. It uses synthetic
charges and typed public inputs. A trusted provider is required for live
model or connector calls.

`task egress` runs the [OpenRouter and tool bindings](sdk/bindings.md)
against recorded peers. It checks which fields leave the host and what
remains payable if a client cancels.

**[Receive one support task](runtime/inbox.md)**

The [private binding owner](runtime/authority.md) checks model and tool
references separately. `task access` exercises rotation, cancellation and
exact path echoes using synthetic inputs.

`task inbox` replays a mention on two connections, recovers a lost
worker and drives a recorded issue lookup. The private inbox stores
one task per event. [`task respond`](runtime/inbox.md#tie-the-native-loop-to-a-claim)
runs the generated provider clients under that lease. With
`entaxis-host-run` installed, [`task worker`](runtime/inbox.md#restart-between-a-send-and-its-bill)
restarts the service with a charge still outstanding. It finishes the
original claim with one recorded issue read. Connectors owns live Slack.

**[Check support proposals](sdk/support.md)**

`task support` exercises one Jira draft and one thread reply from
a committed mention, including declined approval and lost receipts.
A shared outbox blocks repeat dispatch after restart or reassignment.
[`task dispatch`](sdk/support.md#recover-the-journal-on-disk)
recovers the two pending commands in a second Host process.
Both external effects are simulated.

**[Exchange typed calls and delegate a review](sdk/peers.md)**

`task mcp` and `task a2a` connect generated clients and servers in
process. [`task imported`](sdk/peers.md#import-an-issue-tool-into-a-native-run)
feeds an MCP result into a native agent's second model turn.
`task harness` replays the same coding task through three
recorded bindings. No network or vendor process is involved.

**[Run a team experiment](sdk/teams.md)**

[`task kpi`](design/evaluation.md#inspect-a-run) checks six scenarios and
reports session, lease, charge, recovery and support measurements.

`task messages` exercises request, reply and channel delivery.
`task benchmark` scores solo, independent review and swarm runs.
It checks one frozen handoff change against two held-out cases.
These are simulated evaluations with synthetic safety records.

**[Recover resident and scheduled agents](sdk/fleet.md)**

`task fleet` restarts two active sessions and rolls back a release.
`task timer` checks downtime and overlap on the simulated clock.
With `entaxis-host-run` on the path, [`task resident`](sdk/fleet.md#run-the-generated-service)
starts two bounded processes and checks the same worker survives
a restart. All three use synthetic placement and worker receipts.

**[Explore the product design](design/README.md)**

- [Coding terminal](design/coding.md) and [agent teams](design/teams.md)
- [Native loop and harnesses](design/runtime.md), [tools](design/tools.md) and [confinement](design/isolation.md)
- [A2A and MCP](design/protocols.md) and [Connectors with inbound Slack](design/connectors.md)
- [Simulation, KPIs and tuning](design/evaluation.md) and [deployment](design/deployment.md)

With `jq` installed, `task design` replays the terminal. Try
`task design:eval`, `task design:deployment` and `task design:slack`
for simulated teams. After the [compiler installation](#try-it), the
replays use recorded inputs and run offline. They read no provider
credentials and install no services.

The session tells a host which model or tool to call next. The host performs
that call and returns the result. [Flow](https://github.com/entaxis/flow/blob/df2ad5dcd2029361ff5c1709089baec8722c25f5/README.md#L1-L12)
owns workflows. A workflow can use a session as one unit of work.

## Try it

You need Task, `jq`, Go, Rust with Cargo and access to the private Entaxis
repositories. Run these commands from the repository root. The first task
installs the [pinned Spec compiler](Taskfile.yml) in the checkout's build cache.

```sh
task demo
task check test build
```

`demo` compiles [ten input steps](examples/lookup.json) into
`build/demo/go/agents` and `build/demo/rust/agents` and prints the Go trace.
The example supplies both the model replies and the order lookup result.
It needs no provider credentials.

1. The model asks for order 42. Only `lookup` is available.
2. The tool returns `shipped`. A duplicate result is refused.
3. The second model request includes the result and offers no more tools.
4. The session finishes with `Order 42 shipped.` and no pending dispatch.
5. [`measurements()`](spec/measurements.spec) reports two logical model
   turns, one accepted tool result and zero pending calls.

Use `task scenarios` for a quick check. Spec runs the typed scenarios
and temporal properties and saves the results in `build/tests.json`.
The expectations live with the [systems](spec/) and in the
[scenarios](cases/) and [evaluations](evals/). The [manifest](.spec)
selects the native comparisons and Linux tests.

`task test` also explores the default session and compares the generated
Go and Rust traces with the simulator at O0 and O1. It runs the Linux
host, read decoder and keyboard tests and checks the SDK,
demo and local host models for untyped values. This includes declarations
and inferred types in the previews and evaluations. See the [standard
measurement metadata](design/evaluation.md#measurement-metadata) for
the distinction.

The [boundary checks](cases/boundaries.spec) judge the observed decoder
results independently of agreement between generators. The
[raw inputs](examples/refusals.json) include fractional and text order
numbers and a reply from the wrong enum. The [receipt inputs](examples/checks.json)
include both a missing result and a false result. The host must expose
only the expected issue and status.

To run the same checks in smaller builds, invoke the following tasks
separately. Each generates its inputs before checking both languages.
Use `task test:sessions` for the session, types and gateway,
`task test:private` for the private owner, `task test:inbound` for
claims, `task test:peers` for protocols, `task test:imports` for
the MCP tool, `task test:teams` for team evaluations,
`task test:support` for approvals and
`task test:deployment` for schedules. The remaining two tasks are
`task derive` and `task runtime:test`. The last one exercises Linux clients.

## Derive conformance cases

Run `task derive` to exercise the [configured session](examples/lookup.spec)
from the [session rules](spec/session.spec) and [tool operations](spec/tools.spec).
The pinned Spec compiler explores start, lookup, report, finish, fail and
cancel up to four commands deep. The [input domains](examples/lookup-domains.json)
include an empty prompt,
two order numbers, an empty answer and one failure reason.

`build/derived/suite.json` records 50 reached targets and their source
nodes. Some targets share the same sequence of calls. The task compares
each of the 28 distinct paths step by step with the simulator on generated
Go and Rust, at O0 and O1. A path includes its arguments, so different
arguments are different tests. The 112 comparisons include accepting a
reply, rejecting a reply for the wrong turn and cancelling a pending lookup.

Eight targets remain unreached in this bounded search. Four concern
invalid configuration at startup, two require a different tool setup or
call and two are invariant witnesses. This is coverage of the selected
configuration. Hand-authored cases for other operations and end-to-end
compositions are interim checks.

## Drive a session

Use the [lookup instance](examples/lookup.spec) as a template. Configure a
model alias that the host understands, instructions, allowed `Tool` members
and a positive turn limit. The reusable system defaults to four turns with no tools.

- `start(run, prompt)` opens the first model turn. Give each run a unique ID.
- Read `nextRequest` or call `dispatch()`. Both expose the same value.
- For `model`, send the prompt, instructions, tools and ordered history to
  the selected model. Submit either `finish(run, turn, text)` or the
  request operation for the proposed tool.
- For `tool`, send the typed call to the authorized binding. Use its
  matching report operation. An accepted result opens the next model turn.
- Use `fail(run, turn, phase, reason)` for a failed model or tool call.
  Use `cancel(run)` to stop the session. A terminal session dispatches
  `none`. Read `phase`, `answer` and `error` for the outcome.

The [catalog](spec/tools.spec) defines these operations and their payloads.

| Tool | Request after run and turn | Report after run and turn unless carried in receipt |
| --- | --- | --- |
| `lookup` | `requestLookup(order: OrderNumber)` | `reportLookup(status: OrderStatus)` |
| `proposePatch` | `requestPatch(change: Patch)` | `reportPatch(patch: PatchRef)` |
| `retryMatrix` | `requestChecks(patch: PatchRef, rule: RetryRule)` | `reportChecks(receipt: CheckReceipt)` |
| `issueStatus` | `requestIssue(issue: IssueNumber)` | `reportIssue(status: IssueStatus)` |

The session stores a tagged `Call` and `ToolReply` for each exchange.
It rejects mismatched replies, nonpositive IDs and duplicate tool grants.
`fail` accepts a `Failure` value. These operations replace the earlier
text-based request and result pair. Restart old test runs with fresh
checkpoints and regenerate clients for this revision.

The host owns tool authorization, argument validation, credentials, I/O
and storage. Serialize changes per run. A pending request can be read
again after a crash. Deduplicate side effects by run, turn and request kind
before retrying a call. A recorded result cannot advance that turn twice.

`maxTurns` counts logical model turns. A refused response leaves the
current request pending. Bound provider calls, costs and retries separately.
If the current request cannot be satisfied, submit `fail` with its phase.

### Check a retry rule

The [checker](spec/checks.spec) runs three cases over a closed set of typed
rules. The source lines displayed in the diff are inert text. No code is
compiled or executed from the patch.

1. Ask for checks on a patch reference and rule. Bind the reference to
   the immutable result of `retryPatch(rule)`. The SDK derives the base
   digest from the original line and the patch digest from the file,
   original and replacement lines joined by LF.
2. The authorized checker calls `runChecks` on the pending invocation.
   It returns decisions for the first 503, second 503 and first 404.
   The original rule retries a 404 and fails. Only the corrected rule
   passes all three cases.
3. Submit the full receipt. The SDK verifies the run, turn, call,
   attempt, reference, rule, both digests, suite revision and all three
   results. The model sees only the verdict in the tool reply.
   An exact repeat leaves history unchanged. Use `receipt(turn)` to
   read the accepted evidence again.

[Native replay](examples/retry.spec) drives the same SDK through typed
events. [Rejection cases](evals/receipts.spec) vary one binding at a time.
The [CLI input fixture](examples/checks.json) includes a missing case,
a forged result and a duplicate. `task test` passes the fixture's typed
records unchanged to the simulator and the generated Go and Rust targets
at O0 and O1. [The retry replay](examples/retry.json) also checks the
failing original rule and the passing revision.

### CLI

`task -s step` takes one JSON event file and an optional checkpoint.
Try two separate invocations with the fixture and `jq`.
If you already have the matching Spec revision installed, pass
`SPEC="$(command -v spec)"` to each `task -s step` invocation.

```sh
mkdir -p build/steps
jq '.steps[0]' examples/lookup.json > build/steps/start.json
task -s step EVENT=build/steps/start.json > build/steps/model.json
jq '.state.session.lets.nextRequest' build/steps/model.json
jq '.state' build/steps/model.json > build/steps/one.json
jq '.steps[2]' examples/lookup.json > build/steps/ask.json
task -s step STATE=build/steps/one.json EVENT=build/steps/ask.json
```

The last command returns a tool request. A refusal is a normal result.
Inspect `.outcome` and `.line.refusal` before dispatching anything.

Save the session with the original configuration and model revision.
The [evaluation suite](evals/session.spec) samples the same state separately
from the SDK and its checkpoints.
Keep real session records outside build caches and protect them like the
prompt. Supply the entire `.state` snapshot. The CLI checks computed values
against the restored state and [rejects inconsistent values or changed
parameters](https://github.com/entaxis/spec/blob/a1aa694d0417bc062bd94b03fd1fbe40a28d7783/crates/sim/tests/v2_restore.rs#L53-L97).
`task test:restore` runs each command and query in a new process. It checks
every returned trace line against one uninterrupted run, including the
refused duplicate, final answer and measurements.

### Embed the SDK

`task build` compiles [the session](spec/session.spec) and the [SDK](sdk/README.md)
from `spec/` and `sdk/`. The consumer examples, host bindings and demo
grants stay outside the generated library.
Use `build/sdk/go` as a local module named `spec.local/agents` or
`build/sdk/rust` as a Cargo path dependency named `agents`.

Both expose the [generated Spec library interface](https://github.com/entaxis/spec/blob/a1aa694d0417bc062bd94b03fd1fbe40a28d7783/docs/build.md#L1408-L1479).
The Go prefix is `Agents_AgentSession_`. Rust uses `agents_AgentSession_`.

1. Create a standalone session with `New`, a parameter map, an empty state
   map, `V2_World()` and `V2_None()`.
2. Use `Call` with the operation name and typed arguments. In Go a string
   argument uses `Val{Kind: "text", S: "demo"}`, a turn uses
   `Val{Kind: "int", N: 1}`. Supply empty facts and outputs, a null caller
   and the same world and handle. Use tagged enum members for tools
   and statuses as in [the lookup fixture](examples/lookup.json).
3. Check `Outcome` and run `Check` on the returned `Next` with the operation,
   arguments and `After`. Stop on violations, unknowns or open checks.
4. Carry `Next` forward. Read `Let` with `nextRequest` and use `V2_Json`
   for structured dispatch data. Rust field names are lowercase.

The generated library accepts names and value maps. Its call interface
ignores unknown top-level arguments and can preserve a valid enum name
as text. Restrict callers to trusted adapters that reject unknown keys,
check the complete schema and construct tagged values. Keep untrusted
transport data away from this interface. The source contracts determine
the valid operations and the generated transition checks enforce state
and input constraints.
