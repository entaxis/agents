# Agent swarm

[Product map](README.md) · [Teams](teams.md) · [Coding app](coding.md)

Status, 2026-12-22: the SDK has the board, in [`team.spec`](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/team.spec).
Its workers are still simulated. `task hidden` compares a swarm with a solo
agent and a fixed team. A swarm runs only if a plan names it.

The [board simulation](preview/swarm.spec), `task design:swarm`, is the
earlier sketch. It has no patch check and no review, and it uses text keys and
the state names `changes` and `stopped`. Where the two differ, this page
describes the SDK.

A swarm is a team whose task list grows while it works. Several workers
answer small questions about the same patch. An answer can reveal new
questions. One independent review turns the answers into a single verdict.

## When to use one

Use a swarm when all three hold:

- The questions are not known at the start.
- Most questions can be answered without waiting for each other.
- A wrong or missing answer can be detected.

Use a solo agent or a [fixed team](teams.md#the-same-fix-with-different-teams)
otherwise.

There are two simulated comparisons. In the
[benchmark](../sdk/teams.md#run-the-experiment) the task list is known at the
start. The swarm verified 4 of 5 cases for 22 units, a pinned solo agent 4 of
5 for 6 units. In the [hidden-caller cases](../sdk/teams.md#compare-teams-on-hidden-callers)
the callers appear only while reading:

| 8 cases, 29 callers | Solo | Fixed team | Swarm |
| --- | ---: | ---: | ---: |
| Cases verified | 3 | 7 | 6 |
| Callers missed without a warning | 4 | 5 | 0 |
| Wrong patches accepted | 1 | 1 | 0 |
| Simulated ticks | 61 | 67 | 38 |
| Simulated units | 50 | 57 | 56 |

Units and ticks are simulated, not measured. The simulated readers make no
mistakes. These numbers show how the board behaves. They show nothing about
real models.

## Example

Goal: change the retry rule and find every caller that depends on it.

```text
SWARM  /  retry rule  /  base 4f1c        5 of 5 answered

  rule:retry        first    small   clear
  tests:retry       second   small   clear
  caller:billing    first    small   clear     found by first
  caller:search     third    small   clear     found by first
  summary           second   small   clear     needs rule, tests

  Working 0 of 2    Units 5 of 12    Not read 0
Ready for integration
```

`task design:swarm` replays these steps in the earlier sketch. Two workers
find `caller:billing`, and the board keeps one item.

## Order of work

1. The run opens with an existing patch, and the author's check comes first.
2. Investigators answer the first questions and add new ones.
3. An independent reviewer reads all answers and closes the board.

The first design had an integrator who writes the patch after the
investigation. The SDK's Coordinator needs the patch when it opens, so that
role does not exist there.

## Roles

- **Lead.** Sets the patch, limits and first questions in the plan. It cannot
  add questions later.
- **Author.** Supplies the check receipt for the patch.
- **Investigator.** Claims one question, reads, proposes further questions
  and reports. It should get read-only tools. The host grants them.
- **Reviewer.** Gives the closing verdict. It is another member than the
  author.

The host fixes each worker's identity. A worker cannot choose its name, its
model or its limits. The board says `small` or `large`, and the host maps
that to a model.

## Rules of the board

1. **One key per subject.** A key is a typed pair of an aspect and a subject,
   such as `caller` and `billing`. A second proposal of the same key adds
   nothing. If its path is shorter, the question takes the smaller depth.
2. **Only an investigator with a claim can propose.** So the list can grow
   only while someone is working. No claims and no open questions means the
   search is finished.
3. **Only first questions can wait, and only for earlier ones.** Waits cannot
   form a cycle, and no cycle detection is needed. A worker never waits for a
   question it proposed. The reviewer reads that answer.
4. **A limit is reported.** A subject beyond the depth or question limit is
   stored as unread. The review is then refused, and the result cannot be
   `ready`.
5. **The unread list is bounded too.** It holds as many subjects as the
   question limit allows. A further one is refused as `full`.
6. **An unread subject can return.** If it is found again within the limits,
   it becomes a question.
7. **Money is reserved at the claim.** A lost worker frees its place when its
   lease expires. Its reservation stays until the real charge is known.
8. **Small model first.** The first attempt uses the small model. Later
   attempts use the large one. The plan limits the attempts per question.
9. **Renewal is bounded and is no progress.** Only a new subject or an answer
   counts as progress. After the stall time without either, the host can halt
   a board that still has active claims.
10. **A late answer loses.** The board refuses it and does not store it.

## What a worker sees

- The question, its model size and the patch.
- The reports of the questions it waits for. The reviewer gets all reports.
- The known and the unread keys, so it does not propose them again.

It does not see other workers' conversations. Workers do not chat. Everything
shared goes through the board. Every report names its author, and every added
question names the claim that proposed it.

An investigator's report is a verdict and a charge. It has no text and no
cited lines. It comes from an untrusted author, is passed on as evidence, and
cannot change limits, roles or grants.

## Outcomes

| State | Meaning | Did the patch pass? |
| --- | --- | --- |
| `ready` | Everything answered and reviewed, nothing asks for changes | yes |
| `blocked` | Everything answered and reviewed, something asks for changes | no |
| `incomplete` | A limit left subjects unread | no verdict |
| `exhausted` | An open question has no attempts or budget left | no verdict |
| `stalled` | Halted, because active workers learned nothing | no verdict |
| `canceled` | Cancelled | no verdict |
| `timedOut` | The time of the plan is over | no verdict |

To continue an `incomplete` search, open a new run with higher limits.

## What people see

This is not built. The terminal and the web page should show the same board:
one row per question, the worker on it, units spent and held, and subjects not
read. New questions appear under the question that revealed them. The website
can use the same simulation as a seventh story, with movement driven by the
board's events.

## Limits to start with

Three investigators, 20 questions, depth 2, two attempts per question. The SDK
has no default limits, so a plan must set them. The comparison used these
values. In one case the broken caller was at depth 3. The swarm reported it as
unread, and the fixed team found it. Choose new limits on other cases than
these eight.

## Prove it before shipping

The rule was written before the comparison:

- **Ship if** the swarm finds more callers for the same budget, or the same
  callers in less time, and accepts no more wrong patches.
- **Otherwise** keep it as a preview.

The result, with the same budget limit for all:

- **Against the fixed team** the swarm meets the rule by count: 24 of 29
  callers each, 38 ticks instead of 67, and 0 wrong patches instead of 1. They
  are not the same 24 callers. The swarm missed a broken one that the fixed
  team found, and it verified one case fewer, 6 instead of 7.
- **Against the solo agent** it does not meet the rule: 24 callers instead
  of 25. It was faster and accepted no wrong patch.
- **The time follows from the setup.** Three investigators read in parallel,
  the others read alone.

So the swarm is in the SDK and stays off unless a plan names it. Turning it on
by default needs a result with real models.

A second [simulated comparison](../sdk/teams.md#lose-a-worker-in-each-team)
loses a worker in each of the three teams. It counts duplicate effects and
refused writes from what the board did. Duplicate work, such as reading a
subject again after a loss, is not measured.

The full comparison has no Rust check. It runs in the simulator and in Go, and
Rust covers only the last two swarm cases.

## From here to the SDK

1. Done: keyed questions and the rules above replace the fixed question jobs
   in `team.spec` of the package `agentic-sdk`. `solo` and `reviewed` are plans whose list is closed.
2. Done: the hidden-caller cases are in `cases/` and `evals/`, with the
   comparison above.
3. Bind three recorded native sessions to the board and run them on one host.
   Kill one during a claim.
4. Show the board in the terminal client.
5. Use live models only after [confinement](isolation.md) is enforced.

Open, not built:

- An integrator who writes the patch after the investigation.
- Raising a limit, or a person accepting unread subjects, on the same run.
- Recording every worker that found a subject. The board keeps only the first.
- An acceptance condition per question.
- Findings with text and cited lines in a report, and checking those lines
  against the base revision.
- Keeping a late answer for inspection.
- Measuring duplicate work.
- A Rust check of the full comparison.

## Not covered

Workers that write in parallel, swarms across organizations, and voting.
Parallel writers need a workspace each and a merge step. More votes cannot
replace a required check.
