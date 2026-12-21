# Deploy a team

[Product map](README.md) · [SDK](runtime.md) · [Slack source](connectors.md) · [Evaluation gates](evaluation.md)

The SDK should let an operator install one setup, inspect what is
running, change its revision and stop it. A team may contain a resident
agent, a pool of workers and a scheduled background job. A terminal can
attach and leave without becoming responsible for their lifetime.

**Boundary.** Agents owns the team's desired behavior and lifecycle.
Entaxis Spec owns the standard `Deployment` resource and its providers.
The runtime owns in-flight work. The target supplies enforced capabilities
and reports what actually happened.

## Run the SDK

The [lifecycle contract](../sdk/fleet.md) connects a durable inbox and
a timer to one fleet of keyed sessions. `task fleet` replays a takeover,
a drained revision change and rollback across separate processes.
`task timer` drives the generated schedule across downtime.
[`task resident`](../sdk/fleet.md#run-the-generated-service) runs the
generated service twice against one file-backed Host store. The second
process reloads and finishes the first process's outstanding worker.
These exercises supply placement receipts. Installing a resource
requires the standard provider below.

## Try a restart

```sh
task design:deployment
```

[TeamHost](preview/deployment.spec) uses `systems 2` timers and restart
semantics. The support agent has a live turn in the simulation. A periodic
triage activation becomes due at simulated second 60. Restarting clears
the host's online state. The pending work and revision survive. A new
owner attaches. The next tick skips the busy job. The host rejects both
a job completion and an answer from the former owner. Pausing stops new
work and allows the pending job to finish. By second 300 the counter shows
three starts and one skip.

The resident role uses a keyed session per run. `#[max(1)]` limits it
to one active request. Finishing `s1` releases the session, preserves its
ID across restarts and allows `s2`. A duplicate `s1` is refused. A real
host needs a durable deduplication index with a retention policy for the
delivery window. The preview keeps the two IDs in persistent state.

The host also refuses nonpositive intervals and a target missing
confinement or private bindings. The clock is simulated.
The background job is a typed activation. No process, clock service,
cloud account, scheduled automation or container is created.

## Deployment requirements

Use the same immutable [setup](evaluation.md#what-to-version) for a trial
and a deployment. Attach a placement policy to it.

1. **Plan** a team revision for a named environment. Group roles that
   share a lifecycle, isolation level and scaling policy. Choose target
   bindings. Return a checked resource graph, changes, missing
   capabilities, expected costs and what requires approval.
2. **Apply** a reviewed plan by digest against an expected prior
   revision. Include setup, artifact, policy, environment and provider
   revisions in that digest. Recheck permissions and [isolation](isolation.md)
   when each worker starts. Refuse drift or an unavailable binding.
3. **Observe** desired and observed revisions per group. Report health,
   active owners, pending tasks, next scheduled instant, blocked actions,
   receipts and [KPIs](evaluation.md#what-to-measure). A submitted plan
   cannot move a deployment to ready.
4. **Operate** with pause, resume, drain, scale, change revision,
   roll back and retire. A retry of one command returns its receipt.
   A changed command needs a new review. Surface partially applied
   changes and keep restoring the approved state or stop with a reason.

The author declares roles and operating constraints. The realization
selects a concrete service and target for each placement group.

```mermaid
flowchart LR
    S["Versioned setup"] --> R["Agents SDK<br/>roles and lifetimes"]
    P["Target capabilities<br/>and binding references"] --> R
    R --> V{"Placement valid?"}
    V -->|no| G["List missing capabilities"]
    V -->|yes| B["Spec Build<br/>service entry"]
    B --> I["ImageBuild"]
    I --> D["Deployment per group"]
    D --> A["Reviewed apply"]
    A --> H["Resident and background workers"]
    H --> O["Observed revision, health, KPIs"]
    O --> R
```

## Map to standard realization resources

For an image target, use the standard [build resources](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/spec/std/build/2/build.spec#L265-L313).

| Team requirement | Owner and representation |
| --- | --- |
| Same executable for compatible roles | A `Build` names the sources, language and platform for a served runtime. Reuse an artifact by digest. |
| Image identity | `ImageBuild.build` references that build. Set `image`, `base` and container `port` on the image. |
| One placement group | A `Deployment` references the image through `image`. Set a supported `target`, optional host `port` and routed `health` path. |
| Role membership, triggers, limits, routes | An immutable Agents setup revision is an input to the installed runtime. Keep application fields off the standard deployment resource. |
| Data, identity and credentials | The target binds the stores, identity, network limits, [connector](connectors.md) routes and private secret references. Agent workers cannot resolve those references. |
| Apply and observation | The provider must prove placement, enforcement and health. Agents records ownership and run receipts against the observed revision. |

Example team **support** has the following groups.

- **Intake** owns a durable subscription and a resident coordinator.
  Give only the trusted connector access to Slack's WebSocket. A new
  message wakes an existing thread or starts a scoped run.
- **Workers** consume bounded tasks. Give one role ticket reads and
  another role issue drafts. Only the approved binding can create an
  issue. Independent replicas require disjoint work claims.
- **Triage** runs in the background on a schedule. It can submit findings
  to the coordinator. An interactive client may also start one explicitly
  identified run. A separate team revision can replace the roles, model
  route or communication policy without copying the target definitions.

Co-locate compatible roles on a workstation. Split by identity or
capacity in a cluster. A serverless target can take finite jobs only if
it supplies durable triggers, leases and the required confinement. Use a
separate approved resident target for any permanent connection. Reject
an incomplete placement. The portability goal is a single setup with
target-specific bindings, subject to each target's capabilities.

## Lifetimes and clocks

- **Resident.** Retain a mailbox, checkpoints and ownership epoch. Start
  on demand or at install. Sleep while idle. Replace a failed owner by
  claiming the lease, fencing its writes and resuming unfinished work.
  Hold a heartbeat independently of model turns.
- **Scheduled.** Use Spec [`every` and `at`](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/contracts.md#L2798-L2806)
  for intervals and deadlines. For calendar schedules declare local
  time, zone, repeated and missing civil-time rules, lateness window and
  an overlap policy. A trusted scheduler resolves each occurrence to an
  instant. Choose skip, coalesce or bounded catch-up for missed work.
  Bound jitter and retries separately. The preview uses skip on overlap.
- **Event-driven.** Bind a source, filter, identity, queue and ordering
  key. Admit only committed messages. Map one event key to one logical
  request. A manual run has its own request ID and caller.
- **Finite.** A worker claims a task, loads context, runs within its
  budget, publishes a receipt and releases the claim. Scale to zero only
  when a durable source can wake it.

Use tenant, deployment identity, role, schedule ID and intended UTC
instant as the occurrence key. Persist the selected setup revision with
the first claim. Updating the revision cannot create a second occurrence
at the same instant. An attempt has its own number and a new fencing
token. Reject a result from a former owner. Keep the logical effect key
stable across attempts and check its receipt before every write.

The [host record store](https://github.com/entaxis/entaxis-host/blob/12955fb6a1f860730797d373f7e4ac0ed35f44f5/docs/stores.md#L17-L52) supports due
records, claim visibility and atomic versioned commits with one writer.
The [served timer model](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/run.md#L960-L985) uses persisted
deadlines. Prove multi-writer fencing before allowing multiple scheduling
owners. Use a single scheduling authority per occurrence.

## Roll out and recover

Validate the plan in simulation. Require the agreed held-out and live
checks, enforce cost caps and obtain separate deployment approval.
Start a small cohort, verify readiness and observe failure, latency,
retry, security and cost limits. Shift new work only after checks pass.
Keep in-flight work on its selected revision unless a tested checkpoint
migration is approved.

Drain stops admission. Suspend intake, keep leases until work finishes
or checkpoints, and reconcile uncertain writes before handing off.
Rollback restores the approved previous artifact and configuration for
new runs. It cannot undo provider effects. Flow owns any prescribed
compensation. Retiring a deployment revokes bindings and removes
listeners. Retention and deletion of data need independent policy.

## What remains upstream

- At the pinned revision, the standard image path needs a Go HTTP service
  and the only declared deployment target is `LocalDocker`. The Agents
  [build](../.spec) produces libraries, an offline demo and a timed
  CIR/WASI service.
- A minimal `systems 2` project and Go `Build` passed `spec check
  --phase deploy` on `2e2f98d6` and `6523e354`. Appending the standard
  `ImageBuild` and `Deployment` [resources](#provider-probe) failed on both. The [library conversion](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/crates/check/src/systems/config.rs#L1685-L1735)
  rejects the [Docker execution requirement](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/crates/model/src/v2/convert.rs#L829-L832)
  and nested host types. [`spec build`](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/crates/cli/src/build.rs#L507-L517)
  skips those resources. The [local Docker creation path](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/systems-n-parity.md#L98-L102)
  for the older format does not establish support here.
- [Timed services](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/docs/build.md#L907-L915) have a separate
  CIR/WASI path. A checked [realization plan](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L2260-L2275)
  does not execute. The [Kubernetes target](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L985-L998)
  and [deployment command](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L1110-L1125) belong in Spec.
  Extend the standard provider surface there. Keep a single source of
  deployment truth.

The first live acceptance test should install the same team on two
supported targets, restart the owner during a scheduled run, redeliver a
message, rotate credentials and roll back a failed revision. Verify
unchanged task identity, no duplicate effect, retained evidence and
revoked access on retirement.

## Provider probe

These are the two additional declarations used to check the release
boundary. The probe's `support` build has one `systems 2` source,
`Language.Go`, `Platform.Host` and `OptLevel.O0`. Keep this probe
outside the product manifest until `spec check --phase deploy`
accepts the resources and the service provider can use them.

```spec
ImageBuild teamImage {
    build: support;
    image: "support:v1";
    port: 8080;
}

Deployment intake {
    image: teamImage;
    target: DeployTarget.LocalDocker;
    health: "/api/_dev/initial";
}
```
