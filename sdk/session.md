# Drive a session

[Try it](../README.md#try-it) · [Use the SDK from Go and Rust](../README.md#use-the-sdk-from-go-and-rust) · [Native sessions](README.md)

Use the [lookup instance](../examples/lookup.spec) as a template. Configure a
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

The [catalog](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/tools.spec) defines these operations and their payloads.

| Tool | Request after run and turn | Report after run and turn unless carried in receipt |
| --- | --- | --- |
| `lookup` | `requestLookup(order: OrderNumber)` | `reportLookup(status: OrderStatus)` |
| `proposePatch` | `requestPatch(change: Patch)` | `reportPatch(patch: PatchRef)` |
| `retryMatrix` | `requestChecks(patch: PatchRef, rule: RetryRule)` | `reportChecks(receipt: CheckReceipt)` |
| `issueStatus` | `requestIssue(issue: IssueNumber)` | `reportIssue(status: IssueStatus)` |
| Workspace reads | `requestReads(calls: List<WorkspaceCall>)` | `reportReads(observations: List<WorkspaceObservation>)` |

A group of two to eight workspace reads uses one exchange. Validate
the entire list before running any tool. Each observation carries
the original call and its result. Return the complete list in request
order. The session counts every read in `measurements()` and rejects
reused IDs across groups and individual calls. See the
[workspace scenarios](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-workspace.spec) for examples.

The session stores a tagged `Call` and `ToolReply` for each exchange.
It rejects mismatched replies, nonpositive IDs and duplicate tool grants.
`fail` accepts a `Failure` value. These operations replace the earlier
text-based request and result pair. Restart old test runs with fresh
checkpoints and regenerate clients for this revision.

## What the host owns

The host owns tool authorization, argument validation, credentials, I/O
and storage. Serialize changes per run. A pending request can be read
again after a crash. Deduplicate side effects by run, turn and request kind
before retrying a call. A recorded result cannot advance that turn twice.

`maxTurns` counts logical model turns. A refused response leaves the
current request pending. Bound provider calls, costs and retries separately.
If the current request cannot be satisfied, submit `fail` with its phase.

## Check a retry rule

The [checker](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/checks.spec) runs three cases over a closed set of typed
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

[Native replay](../examples/retry.spec) drives the same SDK through typed
events. [Rejection cases](../evals/receipts.spec) vary one binding at a time.
The [CLI input fixture](../examples/checks.json) includes a missing case,
a forged result and a duplicate. `task test` passes the fixture's typed
records unchanged to the simulator and the generated Go and Rust targets
at O0 and O1. [The retry replay](../examples/retry.json) also checks the
failing original rule and the passing revision.

## CLI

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
The [evaluation suite](../evals/session.spec) samples the same state separately
from the SDK and its checkpoints.
Keep real session records outside build caches and protect them like the
prompt. Supply the entire `.state` snapshot. The CLI checks computed values
against the restored state and [rejects inconsistent values or changed
parameters](https://github.com/entaxis/spec/blob/6009fa7354fcb1b0c47319b45a579c6c9bc2c374/crates/sim/tests/v2_restore.rs#L53-L110).
`task test:restore` runs each command and query in a new process. It checks
every returned trace line against one uninterrupted run, including the
refused duplicate, final answer and measurements.
