# Teams, mailboxes and paired evaluations

Run from the [project root](../README.md#try-it).

```sh
task messages
task benchmark
```

`task build` generates these systems in both libraries. The [consumer
cases](../cases/lab.spec) and [sampling scenarios](../evals/team.spec) stay outside the SDK.
`task test` compares both generated targets with the simulator at O0 and O1.

## Assign work on one patch

Give a [Coordinator](team.spec) an exact `CheckInvocation`, role roster,
duration, attempt ceiling, concurrency limit, lease length and cost budget.
The parent owns the clock, admission, reconciliation and cancellation.
Bind `Assignments` to authenticated participants. The host supplies their
member IDs, run ID and current clock. An agent cannot choose those inputs.

- `solo` requires a check receipt for the exact target.
- `reviewed` also requires a verdict from another member.
- `swarm` lets investigators claim policy, regression and caller reviews
  after the candidate check. The independent reviewer waits for all three.

A claim reserves its maximum charge. Only the matching member, job,
run, epoch and expiry can return a finding. Duplicate findings consume
no extra units. A late claim loses its right to publish. The parent
retains its cost reservation until it receives a settlement. Cancellation
ends dispatch and retains outstanding reservations. See the [loss,
reassignment and cancellation cases](../cases/teams.spec).

This portfolio handles immutable evidence and read-only findings. A
`ready` board establishes eligibility for review. It grants no write,
merge or release. A governed effect belongs to Flow. No generated
endpoint launches a process or advances its own clock.

## Send a scoped message

The [mailbox](messaging.spec) binds one run and patch to a finite network.
Declare direct routes, channels with explicit publishers and members,
the maximum pending messages per inbox and a total post limit. The
[review room](../cases/room.spec) binds two `Participant` clients to
the same `Exchange`. The links supply identities. Only the trusted host
can configure, advance or revoke the conversation.

`post` accepts an announcement, typed question or verdict. The mailbox
deduplicates a sender's message ID, refuses changed content and checks
the entire audience before enqueueing. A full inbox refuses a whole
broadcast. A reviewer can answer a delivered question once, while it
is current. A reply expires no later than its question.

`next` selects the oldest current entry. The host forwards only the
corresponding `read` result. Repeating that request returns the same
entry until the participant acknowledges its cursor or it expires.
Cursors order each inbox separately. A broadcast transfers no authority.
The [conversation cases](../cases/conversation.spec) exercise backpressure,
wrong runs, expiry, an unseen question and revocation after delivery.

## Run the experiment

[Configurations and cases](../cases/cohorts.spec) fix the model alias,
component revisions, roster, clock, fault schedule and evaluator. The
[driver](../cases/lab.spec) starts a separate keyed Coordinator for each
cell. Each case delivers real claims and reports to that board, reads
its counters and receipt, then archives the board. The observer retains
the evidence. The driver supplies deterministic clock values, read-only
review verdicts and a synthetic clean safety record. No provider, network
or operating system isolation is measured here.

| Setup | Verified out of 5 | Spent units | Median ticks | p95 ticks |
| --- | ---: | ---: | ---: | ---: |
| Solo, latest | 3 | 6 | 2 | 12 |
| Independent review, pinned | 4 | 10 | 3 | 12 |
| Swarm, pinned | 4 | 22 | 4 | 12 |
| Solo, pinned | 4 | 6 | 2 | 12 |

Each row includes a clean case, a 404 regression, stale board data,
one lost worker and a timeout. The [scorecard](evaluation.spec) checks
the requested patch independently. Correctly blocking the regression
counts as verified. Checking another patch does not. Every timeout stays
in the denominator. The two solo rows isolate the handoff change. The
other two also change the work plan. These simulated units cannot predict
provider cost or production quality.

## Configure an evaluation

1. Construct an `evaluation::Setup` per configuration. An example in
   [the fixture](../cases/cohorts.spec) selects the team strategy,
   handoff policy and pinned controls together.
2. Open one `Scorecard` for a `Suite` with a revision, split, mode and
   seeded cases. A cell identity binds configuration, suite revision,
   mode, split and case. Keep each suite revision immutable.
3. For each assigned case, have the trusted observer call `record`
   with the board metrics, check receipt and independent safety evidence.
   Exact repeats are idempotent. A mismatched run, mode or seed is refused.
   Missing safety evidence remains unknown. Keep simulated, replay,
   hybrid and authorized live observations in separate scorecards.
   Only simulated runs are supplied here.
4. Read `report` or `scoreboard`. Include spent and reserved units,
   attempts, p50, p95, timeouts, missing cases, protection failures,
   false accepts and unresolved effects. The [standard measures](../evals/team.spec)
   show how to sample costs, expiration and refused reports in scenarios.

## Review a candidate once

[Selection](selection.spec) admits one proposed neighbor that changes
only handoff policy and display name. Freeze the baseline, training suite,
required gain, minimum coverage, trial, spend and time caps and a digest
of the reserved suite before comparing. The paired input contains the
observations themselves. No participant supplies its own aggregate score.

The fixture uses 10 selection runs out of the 20 above. Its remaining
four runs compare the two solo configurations on two different cases.
Selection improves from 3/5 to 4/5. Held-out validation improves from
1/2 to 2/2. Repeating the validation is refused. The fixtures are public
examples. A real evaluator keeps the reserved suite outside the agent's
access until selection is frozen.

The [negative cases](../cases/audit.spec) check safety, changed grants,
unpaired trials, protected-case loss, repeated or overlapping validation,
cancellation and budget caps. The result is a review record. Spec owns
[automated search](../design/evaluation.md#hill-climbing). Live trials
and deployment each require separate authority.
