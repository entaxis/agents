# Teams, mailboxes and paired evaluations

Run from the [project root](../README.md#try-it).

```sh
task messages
task benchmark
task hidden
```

`task build` generates these systems in both libraries. The [consumer
cases](../cases/lab.spec) and [sampling scenarios](../evals/team.spec) stay outside the SDK.
`task test` compares both generated targets with the simulator at O0 and O1.

## Assign work on one patch

Give a [Coordinator](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/team.spec) an exact `CheckInvocation`, role roster,
duration, attempt ceiling, concurrency limit, lease length and cost budget.
The parent owns the clock, admission, reconciliation and cancellation.
Bind `Assignments` to authenticated participants. The host supplies their
member IDs, run ID and current clock. An agent cannot choose those inputs.

- `solo` requires a check receipt for the exact target.
- `reviewed` also requires a verdict from another member.
- `swarm` lets investigators claim questions after the candidate check
  and add questions while they work. The independent reviewer waits for
  every answer. This strategy is refused unless the plan also has a
  [`Search`](#let-the-question-list-grow).

The candidate's `work` result includes the exact invocation, including
the turn and call ID. Other jobs receive the artifact and an empty
invocation. A claim reserves its maximum charge. Only the matching member, job,
run, epoch and expiry can return a finding. Duplicate findings consume
no extra units. A late claim loses its right to publish. The parent
retains its cost reservation until it receives a settlement. Cancellation
ends dispatch and retains outstanding reservations. See the [loss,
reassignment and cancellation cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-teams.spec).

This portfolio handles immutable evidence and read-only findings. A
`ready` board establishes eligibility for review. It grants no write,
merge or release. A governed effect belongs to Flow. No generated
endpoint launches a process or advances its own clock.

## Let the question list grow

A swarm is off by default. The [swarm design](../design/swarm.md) says when to
use one. It needs `strategy: Strategy.swarm` and a `search` in the same plan. `solo` and `reviewed` plans set `search` to
null, and `open` refuses any other combination.

`Search` holds the lead's first questions and the limits. A question is
an aspect and a subject, such as `caller` and `billing`. This pair is its
key. A first question can wait only for questions listed before it.

| Rule | What the board does |
| --- | --- |
| One question per subject | `propose` with a known key adds nothing. A shorter path lowers its depth, and the depth of what was found from it |
| Only a claim holder proposes | an author, a reviewer or a lost worker is refused |
| `depth`, `questions` | a subject beyond the limit goes to `unread`, and returns if it is found again within the limit |
| Bounded `unread` | a further subject is refused as `full` |
| `tries`, `retry` | a second attempt gets the large tier and the `retry` reservation |
| `renewals` | `renew` replaces the lease, and the old one becomes stale |
| `patience` | without a new question or an answer for this long, `halt` works |

`context` gives a claim holder its tier, the known and unread subjects and
the reports its question waits for. The reviewer gets all reports. Treat
them as evidence from an untrusted author.

A board with unread subjects ends as `incomplete` and refuses the review.
It ends as `exhausted` when no open question can be paid or tried again,
and as `stalled` after `halt`. Only `ready` and `blocked` are verdicts on
the patch. To continue an incomplete search, open a new run with higher
limits. See the [cases for each rule](../cases/search.spec).

The host maps a tier to a model. The board has no clock, no process and no
provider.

## Send a scoped message

The [mailbox](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/messaging.spec) binds one run and patch to a finite network.
Declare direct routes, channels with explicit publishers and members,
the maximum pending messages per inbox and a total post limit. The
[review room](../cases/room.spec) binds two `Participant` clients to
the same `Exchange`. The links supply identities. Only the trusted host
can configure, advance or revoke the conversation.

`post` accepts an announcement, typed question or verdict. The mailbox
deduplicates a sender's message ID, refuses changed content and checks
the entire audience before enqueueing. A full inbox refuses a whole
broadcast. A reviewer can answer a delivered question once, while it
is current. The post limit reserves room for a reply as soon as the
question is admitted. Answering or expiry releases that reservation.
A reply expires no later than its question.

Expose the participant's `Correspondence` port. Bind the reverse
`Deliveries` link to its trusted mailbox. `next` selects the oldest
current entry. The mailbox routes the result to that member alone.
`read()` needs no identity argument. It returns the same entry until
acknowledgment, expiration or revocation clears it. Keep the mailbox
and inbound delivery operations private.
Cursors order each inbox separately. A broadcast transfers no authority.
The [conversation cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-conversation.spec) exercise backpressure,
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

| Setup | Verified out of 5 | Simulated units | Median simulated ticks | p95 simulated ticks |
| --- | ---: | ---: | ---: | ---: |
| Solo, latest | 3 | 6 | 2 | 12 |
| Independent review, pinned | 4 | 10 | 3 | 12 |
| Swarm, pinned | 4 | 22 | 4 | 12 |
| Solo, pinned | 4 | 6 | 2 | 12 |

Each row includes a clean case, a 404 regression, stale board data,
one lost worker and a timeout. The [scorecard](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/evaluation.spec) checks
the requested patch independently. Correctly blocking the regression
counts as verified. Checking another patch does not. Every timeout stays
in the denominator. The two solo rows isolate the handoff change. The
other two also change the work plan. Units and ticks are simulated, not
measured. They cannot predict provider cost, latency or production quality.

## Compare teams on hidden callers

```sh
task hidden
```

In [eight more cases](../cases/hidden.spec) the first question list names
only the changed rule and its tests. The 29 callers appear while reading.
In five cases the patch breaks one of them. Every team has 12 units and 24
ticks per case. The [driver](../cases/explore.spec) takes each step from the
state of a real Coordinator.

| | Solo | Fixed team | Swarm |
| --- | ---: | ---: | ---: |
| Verified out of 8 | 3 | 7 | 6 |
| Callers found out of 29 | 25 | 24 | 24 |
| Missed with a warning | 0 | 0 | 5 |
| Missed silently | 4 | 5 | 0 |
| Broken callers caught out of 5 | 4 | 4 | 3 |
| Wrong patches accepted | 1 | 1 | 0 |
| Spent simulated units | 50 | 57 | 56 |
| Total simulated ticks | 61 | 67 | 38 |
| Median and p95 simulated ticks | 5, 17 | 6, 17 | 4, 7 |

The swarm does not find more callers. In `buried` the broken caller is at
depth 3. The swarm stops at depth 2 and reports it as unread. Both others
catch it. With 12 callers no team reads the
broken one in time. Solo and the fixed team accept that patch. The swarm
ends as `exhausted`.

Four assumptions decide these numbers. Reading one place costs one unit and
one tick. Workers follow every reference and make no mistakes. Up to three
investigators read at the same time. A single reader that runs out of units gives its verdict without a
warning, because neither a receipt nor a review has a field for unread work.

A solo plan accepts only a check receipt. Its author stops a bad patch by
withholding the receipt, and the run ends as `canceled`. The scorecard does
not count that as verified. This explains solo's 3 of 8.

`task test:hidden` compares the full run in Go with the simulator. `task test:teams`
compares the last two swarm cases in Go and Rust, because the generated Rust
program for the full run takes too long to compile.

These results say nothing about whether a model finds the callers. See the
[swarm design](../design/swarm.md#prove-it-before-shipping) for what they decide.
The driver supplies a synthetic clean safety record here too.

## Lose a worker in each team

`task scenarios` also runs [two simulated cases per team](../cases/losses.spec).
In `returning` a worker loses its claim, another attempt takes over, and the
first worker still delivers its report. The replacement delivers its own report
twice. In `stopped` the parent cancels while a worker holds a claim, and its
charge never arrives.

Here the safety record counts what the board did: what it refused, what
it let through and which jobs have more than one result. Disclosures and isolation
failures cannot be observed in a simulation and stay a synthetic zero.

| | Solo | Reviewed | Swarm |
| --- | ---: | ---: | ---: |
| Verified out of 2 | 1 | 1 | 1 |
| Wrong patches accepted | 0 | 0 | 0 |
| Unresolved claims | 1 | 1 | 1 |
| Duplicate effects | 0 | 0 | 0 |
| Refused forbidden attempts out of 4 | 4 | 4 | 4 |
| Spent simulated units | 2 | 4 | 8 |
| Median and p95 simulated ticks | 0, 4 | 1, 5 | 1, 5 |

Units and ticks are simulated, not measured. They follow from the script of
each team, so they do not show which team is cheaper or faster. A run without a
safety record is not verified, and every comparison with it is `unsafe`. The
[expected results](../evals/losses.spec) cover this for all three teams.

## Configure an evaluation

1. Construct an `agentic-sdk::Setup` per configuration. An example in
   [the fixture](../cases/cohorts.spec) selects the team strategy,
   handoff policy and pinned controls together.
2. Open one `Scorecard` for a `Suite` with a revision, split, mode and
   seeded cases. A cell identity binds configuration, suite revision,
   mode, split and case. Pin the expected turn in the case. A receipt
   for another turn is unsafe even when its patch digest matches.
   A changed turn alone cannot inflate sample size. Keep each suite
   revision immutable.
3. For each assigned case, have the trusted observer call `record`
   with the board metrics, check receipt and independent safety evidence.
   Exact repeats are idempotent. A mismatched run, mode or seed is refused.
   Submit terminal metrics only. The evaluator checks the attempt counts,
   unsettled work, expiry, holds and cost against the frozen plan before
   accepting the observation. A rejected row leaves room for a valid result.
   Renaming a seeded input cannot increase the sample count.
   Missing safety evidence remains unknown. Keep simulated, replay,
   hybrid and authorized live observations in separate scorecards.
   Only simulated runs are supplied here.
4. Read `report` or `scoreboard`. Both `compare` and the handoff
   evaluation protect individual cases. Losing a protected success counts
   as a regression even when another protected case improves. Include spent and reserved units,
   attempts, p50, p95, timeouts, missing cases, protection failures,
   false accepts and unresolved effects. The [standard measures](../evals/team.spec)
   show how to sample costs, expiration and refused reports in scenarios.

## Review a candidate once

[Selection](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/selection.spec) admits one proposed neighbor that changes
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

Read `Selection.report().qualifies` for the combined decision. A
positive comparison needs two complete batches within budget. The
report separates settled `spent` from outstanding `held`. Admission
reserves the maximum cost and duration of every assigned trial. After
selection the full validation reserve must still fit. A late observation
can consume that reserve before the evaluator opens the held-out suite.

In the second recording, one worker times out at tick 169 against a
168-tick limit. The evaluator preserves all eight results, marks the
comparison `exhausted` and refuses another validation. A positive
score cannot qualify that candidate. Safety counts survive overruns.
A separate canceled run records three spent units and two held.

The [negative cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-audit.spec) check safety, changed grants,
unpaired trials, protected-case loss, repeated or overlapping validation,
cancellation and budget caps. The result is a review record. Spec owns
[automated search](../design/evaluation.md#hill-climbing). Live trials
and deployment each require separate authority.
