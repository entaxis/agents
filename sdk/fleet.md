# Resident agents and scheduled work

Run `task fleet` to take over two active sessions and roll back a release.
Run `task timer` to check what happens when the owner misses a tick.
Both use observed placements supplied by the [fixture](../cases/lifetimes.spec).
They start no services and install no resources.

## One owner, two sources

[`fleet::Fleet`](fleet.spec) holds the active release, the next intended
instant, worker assignments and receipts. Its `Lifetimes` port accepts
a committed mention, a scheduled occurrence or a result. The host retains
the operations that change installation, ownership and recovery. Keep
the host and the receipts out of the model's tools.

- **Resident.** [The application](../cases/installation.spec) reads
  `inbound::MentionInbox` after commit. Fleet checks the subscription,
  route, audience and run ID. To start work, the team must hold the live
  inbox claim at the host's observation time. The inbox controls ordering
  within each thread. A repeat with the same cause is a no-op before and
  after completion. An event with a conflicting body fails. The assignment
  includes the exact subscription and claim at launch. Before returning
  a result to the inbox call `fleet::settleable` with a fresh snapshot and
  the trusted time. A different worker, generation, expiry, subscription
  or event cannot inherit an earlier worker's answer.
- **Scheduled.** The tenant, team, schedule and intended instant identify
  the run. A new owner or image cannot rename it. A tick consumes the next
  instant once. If a scheduled job is active, the owner records a skip.
  Pausing or draining also prevents a start. A duplicate tick fails.
- **Worker.** Each assignment starts a keyed `agents::AgentSession`.
  Finishing an assignment completes the matching session. The example
  supplies an observed issue status to a one-turn worker. A host that
  cannot establish the result must keep the assignment unresolved.

The [70-step case](../cases/fleet.json) tries a mention before claiming
it. The fleet refuses it and starts no session. The source then grants
the team its turn. The owner disappears with that request and a scheduled
run in flight. Two receipts recovered by the new owner settle both jobs.
The host can now close the original claim with the matching result.
A second settlement fails. Replaying a recorded result starts no work.
After a further takeover, an identical readback retains the original
receipt, owner and provenance. A conflicting result fails.

This installation retires after three starts, three completions, one
skip and one rollback. A second installation consumes second 60 while
paused. After restart it refuses a replay of 60 and starts at 120.
Two more installations let the first lease expire at instant 6. Work
started under the second lease settles it. A result from the first lease
leaves the second claim open. The final installation stays paused across
a restart until the next owner explicitly drains and rolls back.
`task fleet` compares each step and every nested delivery with a fresh
process restoring the prior checkpoint.

## Clock and downtime

[`fleet::Periodic`](timer.spec) gives Spec responsibility for the clock.
The [timed case](../cases/timer.json) starts at second 60. The owner is
offline at 120. At 180 it records the missed window and starts one run.
The tick at 240 skips the overlap. This policy records downtime without
sending a burst of overdue work. Use an aligned first instant and a
positive period. A trusted scheduler may instead resolve instants through
the same fleet operations. Choose one time source per schedule.

Keep the next deadline and its version in the same checkpoint. The first
activation sets the version to 1. Each start, skip or missed window advances
it once. Pause, recovery and release changes preserve it. This follows
[ADR-0169](https://github.com/entaxis/org/blob/e23ad2dada1ec8a28ca5041a2fec36f55b23f1bb/decisions.spec#L3634-L3649).
The case covers the fleet record. An installed scheduler must also
persist its own deadline.

## Release and rollback

1. Stage a release for intake, workers and triage. Give each group its
   standard `Deployment` name, immutable image digest and expected
   replica count. The release identifies the configuration, source
   subscription and private binding revision.
2. Activate only after an authenticated placement observation covers
   the exact release, every group, replica counts and required
   capabilities. A readiness claim in a fixture exercises admission.
   Provisioning, authentication and isolation belong to the providers.
3. On restart, advance the owner epoch and compare the installed
   placement again. A receipt from an earlier owner requires explicit
   reconciliation. Revoked bindings must stay revoked. An idle offline
   installation can drain under the next epoch without restoring the old
   placement. This permits replacement or retirement. Unfinished work
   still needs verified recovery. A restart does not lift a pause.
4. Drain before switching revisions. Rollback restores the prior code
   and configuration with the **current** binding and subscription.
   The case returns from code 2 to code 1 with binding 8.

The example retains every start. At the configured bound, new resident
requests are refused and scheduled ticks count as skips. A production
owner needs durable retention, lease issuance and authenticated
observations. The host must take a fresh snapshot, advance its clock,
and finish the same claim only while it is still valid. See the
[realization boundary](../design/deployment.md#what-remains-upstream)
for the remaining deployment work.
