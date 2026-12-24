# Checks and conformance cases

Run these commands from the [repository root](../README.md#try-it).

```sh
task check test build
```

Use `task scenarios` for a quick check. Spec runs the typed scenarios
and saves the results in `build/tests.json`. `task states` judges the
[rules over all reachable states](#search-all-states).
The expectations live with the systems of the
[package](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/tools/agent-sdk/.spec) and in the
[scenarios](.) and [evaluations](../evals/). The [manifest](../.spec)
selects the native comparisons and Linux tests.

`task check` refuses an untyped value in the SDK and in every other source
of the project. This includes declarations and inferred types in the
previews and evaluations. See the [standard measurement
metadata](../design/evaluation.md#measurement-metadata) for the distinction.

`task test` also explores the default session and compares the generated
Go and Rust traces with the simulator at O0 and O1. It runs the Linux
host, read decoder and keyboard tests and checks the demo and local host
models for untyped values.

The [boundary checks](boundaries.spec) judge the observed decoder
results independently of agreement between generators. The
[raw inputs](../examples/refusals.json) include fractional and text order
numbers and a reply from the wrong enum. The [receipt inputs](../examples/checks.json)
include both a missing result and a false result. The host must expose
only the expected issue and status.

## Smaller builds

To run the same checks in smaller builds, invoke the following tasks
separately. Each generates its inputs before checking both languages.

| Task | What it checks |
| --- | --- |
| `task test:sessions` | the session and gateway |
| `task test:private` | the private owner |
| `task test:inbound` | claims |
| `task test:peers` | protocols |
| `task test:imports` | the MCP tool |
| `task test:teams` | team evaluations |
| `task test:support` | approvals |
| `task test:deployment` | schedules |
| `task derive` | [derived cases](#derive-conformance-cases) |
| `task derive:run` | [derived paths of the coding run](#derive-paths-of-the-coding-run) |
| `task runtime:test` | Linux clients |

## Search all states

A scenario follows one path. `task states` visits every state that a small
setup can reach and judges the `property` rules there: what must never
happen, and what must stay possible. The `*Search.spec` files hold the
setups and the rules, outside the SDK. A setup has one or two workers,
short leases and a few inputs, so the search ends. It says nothing about
larger setups or about inputs the file does not list.

A run fails if a rule is broken, if a search stops early, if a rule never
applies, or if a declared rule was not judged. Results are in `build/states`.
A file that needs a value with a payload wraps the system and builds the
value in an operation, because `explore.inputs` cannot list one.

`spec test` would repeat the whole search for each rule. `task scenarios`
therefore leaves the rules out.

## Derive conformance cases

Run `task derive` to exercise the [configured session](../examples/lookup.spec)
from the [session rules](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/session.spec) and [tool operations](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/tools.spec).
The pinned Spec compiler explores start, lookup, report, finish, fail and
cancel up to four commands deep. The [input domains](../examples/lookup-domains.json)
include an empty prompt, two order numbers, an empty answer and one failure
reason.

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

### Derive paths of the coding run

`task derive:run` does the same for the [recorded run](../runtime/model/run.spec),
up to six commands deep. The [inputs](run/domains.json) include a negative
owner, a foreign owner, an empty request, a request used before, an old and
a future revision, an unknown prompt and a wrong call. A second
[setup](run/setups.spec) is one that the run does not support.

A second search starts [four commands before the end](run/nearEnd.json) of a
run, and one of its paths finishes it. The compiler finds 62 distinct paths. A
refused command changes nothing, so the refusals of one state share a run.
This gives 19 derived runs inside one program. The query `whole` follows
every step after the common lead, so the comparison sees the outcome, the
refusal and the state. The query exists only in this test.
Generated Go and Rust must write the same trace as the simulator at O0 and O1.

No command of a caller stores a wrong result, so the three checks that
`advance` makes on its own stored result need a [damaged run](run/damaged.json).
It changes the stored intent, evidence and patch, expects the refusal of each
and then finishes. The refusal of `readBack` without recorded evidence is
impossible by its type: `Backend` has one member, and `start` accepts only
the recorded setup. The check stays for a later backend.
