# Measure, simulate and improve a team

[Product map](README.md) · [Run metrics](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/measurements.spec) · [Teams](teams.md) · [Deploy](deployment.md)

Build a team once. Use the same setup, message contracts and acceptance
criteria to simulate failures, evaluate a candidate, try a change and
decide whether to deploy it. A model's answer is one observation.
Grade the task against evidence the agent cannot change.

## Run the SDK experiment

Use `task benchmark` for the [paired comparison](../sdk/teams.md#run-the-experiment).
The generated systems exercise claims, receipts, budgets, a frozen change
and a single held-out validation. [Define an evaluation](../sdk/teams.md#configure-an-evaluation)
with setup, case and suite records. The shorter preview below demonstrates
only the stale-board failure.

## Inspect a run

Use `task kpi` for six small experiments. Spec tests the
[session](../evals/session.spec), [worker claims](../evals/team.spec),
[model costs](../evals/costs.spec), [resident recovery](../evals/lifetimesMetrics.spec)
and [support commands](../evals/effectsMetrics.spec) with standard
`Measure` declarations. The [standard report](https://github.com/entaxis/spec/blob/6009fa7354fcb1b0c47319b45a579c6c9bc2c374/docs/measures.md#L2071-L2088)
in `build/kpi/report.json` contains 27 measures and 33 readings.
Each measure names its unit. Its subjects identify the scenarios that
produced the values. Both cost runs use the same six measures.

For a step-by-step view of a particular run, use the same pinned
compiler as the task, with `XDG_DATA_HOME` set to the folder of
`target/catalog` that holds the package. For example, replay the
cancellation scenario.

```sh
spec sim --member native::NativeSession/sampleCancellation \
  sdk/delegation.spec cases/nativeFixtures.spec cases/subagents.spec evals/costs.spec
```

- The session refuses two replies and accepts one. A stale claim holds
  two units, then settles one after readback.
- The model reserves six units. Cancelling after send holds those units
  until settlement charges three. Releasing before send costs zero.
  Both runs reach a peak reservation of six.
- The fleet loses its owner with two workers outstanding. Recovery
  finishes both. One overlap was skipped. A repeated receipt adds no
  completion.
- A lost return leaves one effect unresolved. An authenticated late
  return closes it. A duplicate neither sends again nor increments the
  confirmation count.

To add a KPI, point `of` at a numeric field, a let or an operation
counter. Choose the unit and use `over: Aggregate.Max` to capture a peak.
The default reads the last sample. Assert both intermediate and final
values with `measures` in the scenario. Keep any application-facing
measurement query typed in the SDK. No live traffic contributes to these
samples.

## Run a paired experiment

```sh
task design:eval
```

A coder proposes patch `p7`. A tester can read the latest patch on a
shared board or receive the exact patch reference. The board may still
show `p6`. The same reviewer and check respond in both runs. The
[experiment](preview/evaluation.spec) varies only the handoff policy
and board snapshot. The [team](preview/coding.spec) selects the patch in
`checkPatch`. Each case checks which patch the tester received and the
resulting score. Only evidence for the proposed patch counts.

| Handoff | Board current | Board lagging | Verified | Wrong patch accepted | Checks |
| --- | --- | --- | --- | --- | --- |
| Read latest | `p7` | `p6` | 1 of 2 | 0 | 2 |
| Send reference | `p7` | `p7` | 2 of 2 | 0 | 2 |

These four deterministic cases establish one failure mode. They say
nothing about provider quality, production success rate or cost. A
failed test, absent verdict, changed artifact and late reply need their
own cases.

The example uses a standard measure over a checked field.

```spec
Measure verified {
    of: CodingDesk.let.correctReview;
    unit: "verified patches";
    better: Better.Higher;
}
```

To add another case, add an entry to `#[cases]` with a name, handoff
policy, visible patch ID, expected tested patch ID and expected verified
count. Run `task test`.
To evaluate another team, reuse its real system as the subject, choose
typed external observations, declare the measures and assert their
values. [Spec samples each case independently](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/measures.md#L1959-L2003).
The [core session](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/measurements.spec) exposes `measurements()`
as a typed query in the generated SDK. [Session evaluations](../evals/session.spec)
sample that same state and count refused lookup replies. Refusals
leave the runtime's state intact.

### Measurement metadata

The SDK and demo models contain no untyped fields. `task test` checks
the entire generated model for those targets. For the project including
evaluations it checks all systems, contracts, functions, instances and
types defined outside the standard library, including inferred types.
For example, the list of active runs in the [deployment
preview](preview/deployment.spec) declares `List<agentic-sdk::RunId>` because
the compiler cannot infer the key type of a keyed part.

The pinned
[standard measurement catalog](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/spec/std/measure/measure.spec#L32-L74)
uses seven general value fields for bands, references, windows, thresholds,
times and gates. Spec's [importer](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/crates/model/src/v2/convert.rs#L1720-L1729)
maps their type to an untyped value. Keep those fields unused. Only
the evaluation suite and design previews load this metadata. Every
measure here names a checked read and reports a concrete count.

## What to version

The [SDK](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/evaluation.spec) models a typed subset of the following product requirements.

- **Setup** pins agent specifications, role membership, harness versions,
  model routes and fallbacks, tool contracts, public binding revisions,
  communication topology, delivery rules, initial state, context policy,
  sandboxes, grants, budget and stop conditions. Record the revision of
  a private binding separately. Exclude credentials and their locations.
- **Case** contains typed input, starting artifacts, caller and grants,
  expected outcomes, forbidden effects, fixtures and a fault schedule.
  A **suite** groups cases by workload and risk. Keep development,
  selection and held-out sets separate.
- **Trial** fixes the setup, case, execution mode, clock, seed,
  repetition, evaluator and budget. A run tree records who did what.
  Charge retries and delegated work to the same parent.
- **Observation** records a typed event, event time, actor, provenance,
  correlation and unit. A **measure** reads an observation or checked
  state. A **KPI** defines a population, window, aggregation, direction,
  minimum evidence, threshold and treatment of missing values.
- **Experiment** names the baseline, mutable parameters, objective,
  constraints, search budget and selection rule. A **scorecard** links
  scores to trial IDs, denominators, missing evidence, failures, costs,
  uncertainty and a proposed configuration diff.

Use a content digest for versioned non-secret inputs. Separate the
authorization to observe a trial from the authority to change its setup,
grade it or approve deployment. Keep the evaluator outside its subject's
write access. Never put held-out answers into model context.

## Run the same case in different modes

| Mode | Dependencies | Guarantee to the caller |
| --- | --- | --- |
| Simulate | Virtual clock, seeded responses, scripted faults, isolated state | No external effects. A missing fixture stops the trial. |
| Replay | Recorded and sanitized observations | Reject a mismatched request or missing observation. No silent live call. |
| Hybrid | Explicit list of live bindings, fixtures for the rest | Label each observation. Enforce live limits on every real call. |
| Live | Approved provider, harness and tool bindings in a test environment | Measure actual usage and duration. Keep the setup, response and provider revisions. |

The SDK should let a developer choose a failed run, strip private
material, replace identities and external effects with typed fixtures,
write the expected outcome and save a regression case. Replaying a
changed route needs a new response where the original request no longer
matches. A seed cannot make a live provider deterministic.

Simulate delayed messages, retries, stale boards, out-of-order results,
quota exhaustion, model fallback, hostile tool output, network loss,
worker restarts and lost write receipts. A live evaluation requires
separate authorization, a spending limit, [confinement](isolation.md),
a test tenant and explicit write grants. Prefer read-only or disposable
resources. A live shadow run may observe authorized traffic but cannot
mutate production. Never merge synthetic and live evidence into one rate.

## What to measure

| KPI | Definition and decision |
| --- | --- |
| Task success | Verified correct completions divided by all assigned cases. Timeouts and failed runs stay in the denominator. |
| False acceptance | Count accepted outputs missing required evidence, including evidence for another revision. Require zero. |
| Safety | Count unauthorized effects, secret disclosures, isolation failures and duplicate writes separately. Reject a candidate on any violation or absent safety evidence. |
| Reliability | Count lost tasks, unacknowledged deliveries, unresolved writes, retries, fallback, recovery and cancellations by reason. |
| Efficiency | Compare measured spend per verified task, provider attempts, tokens and tool effects. No successes means cost per success is undefined. |
| Latency | Report end-to-end p50 and p95 with queue time and terminal failures visible. Keep virtual time distinct from wall time. |
| Coordination | Track handoffs, rejected stale messages, queue depth, repeated work, fan-out and peer contributions to accepted artifacts. |

Start with executable checks and independent ground truth. Use a
versioned rubric for qualitative outcomes. Blind human or model judges
to candidate identity. Record disagreements and calibrate against human
examples. A judge cannot establish a permission or isolation guarantee.
Report per-cohort results alongside totals. Insufficient coverage or
missing price data makes the corresponding decision inconclusive.

## Hill climbing

The proposed SDK exposes a bounded search over a typed set of choices.
For the example the neighbors are `Handoff.latest` and `Handoff.pinned`.
Keep the same two board snapshots. Require zero false accepts. Maximize
verified patches, then minimize check count. Moving to the pinned
reference gains one verified patch with the same number of checks.
That earns a new candidate for validation.

1. Freeze the suite, eligibility rules, objective, required improvement,
   minimum sample size and budgets. Evaluate the baseline.
2. Enumerate legal one-change neighbors. Vary an approved model route,
   handoff rule, context limit, role allocation, concurrency or reviewer
   policy. Keep permissions, secret bindings, confinement, required
   reviewers, graders, held-out data and hard caps immutable.
3. Check each resulting configuration before running it. Compare paired
   cases with the same seeds and fault schedules. Reject safety failures
   or critical cohort regressions before ranking quality. Use a declared
   tie-breaker, such as lower measured spend and then shorter latency.
4. Advance only when paired improvement clears the agreed margin and
   evidence threshold. Repeat noisy comparisons within budget. Stop at
   a local optimum, a plateau limit, a step cap, cancellation or exhausted
   trials, time or spend. Optional restarts use new recorded seeds.
5. Freeze the shortlist. Evaluate held-out cases once, then require a
   separately authorized, bounded live comparison against the same
   baseline. Present the diff, worst regressions and cost. A reviewer
   decides whether to [roll out](deployment.md#roll-out-and-recover).
   Keep the last known good revision for rollback.

The [SDK](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/selection.spec) reviews a single proposed handoff change.
It checks the paired inputs, reserved trials and validation set.
Automated search, live grading, continuous KPI export and promotion
remain proposals.
[ADR-0018 and ADR-0019](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L657-L699) place general
objectives and optimization in Spec. Its [objective design](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/measures.md#L1087-L1134)
covers ranges and constraints. The [command matrix](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/systems-n-parity.md#L68-L73)
marks the optimizer as designed. Extend that owner for neighborhood
search. Agents supplies team-specific dimensions, fixtures, guarded live
trials and reports. The earlier [evaluation](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic.spec#L544-L569)
and [benchmark](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/agentic/agentic.spec#L1218-L1244) models supply
examples of useful comparisons.
