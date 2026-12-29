# Parallel batch orchestration

`--batch <manifest.json>` runs several headless coding workers at once under a
Spec-governed manifest. Every worker runs in its own process with its own
status file, trace and log, and a single manifest fixes path ownership, budget,
timeouts and how many workers may run together.

Before anything starts, the manifest is validated. Problems are refused with
the names below, so a bad batch spends nothing.

## Manifest fields

Top level:

| Field | Meaning |
| --- | --- |
| `default_route` | Optional gateway route alias applied to workers that omit `route`. |
| `default_write` | Optional boolean; when `true`, grants change tools to every worker in the batch. |
| `max_budget_cents` | Shared spending cap in cents. Every worker's budget must be positive and their sum must fit this cap. |
| `max_concurrency` | Optional bound on how many workers run simultaneously. |
| `retry_failed` | Optional boolean, default `false`. When `true` (or when `--retry-failed` is passed on the CLI), a failed or timed-out worker is retried once. |
| `status_dir` | Directory for each worker's live `*.status.json`. |
| `summary_json` | Optional path for an atomic mode-`0600` JSON wave summary receipt written when the batch ends. |
| `trace_dir` | Directory for each worker's JSON trace. |
| `workers` | Non-empty list of worker entries. |

Each worker entry:

| Field | Meaning |
| --- | --- |
| `name` | Worker name. Must be present, non-blank and unique. |
| `workspace` | Project folder the worker runs in. |
| `prompt` | The prompt sent to the worker's session. |
| `paths` | Workspace paths this worker owns. No two workers may own the same path or a path inside another's. |
| `write` | Optional, defaults to `false` (read-only). Set `true` to grant change tools. |
| `budget_cents` | Worker budget; must be positive, and the sum across workers must fit `max_budget_cents`. |
| `max_turns` | Turn limit for the worker. |
| `route` | Optional gateway route alias overriding the default route for this worker only. |
| `context_kib` | Optional context cap in KiB, at least 16, to trigger earlier Spec-governed read pruning. Defaults to `128` (~32k tokens) via Spec `batchDefaultContextKib()`. |
| `require_changes` | Optional `true` to fail the batch when the worker changes no workspace paths (`(no-changes)`). |
| `verify_check` | Optional project check (`check`, `test`, `build` or `validate`) that runs confined in the worker's workspace after the worker finishes. A failing check reports `verify <task>: failed` and fails the batch as `verify-failed: <task>`. |
| `notify_peer` | Optional session-bus peer notified when this worker finishes; see [Session bus and SDK](bus-and-sdk.md). |

The `--context-kib <KIB>` CLI flag (at least 16) sets the same context cap for a
worker started outside a manifest.

## Refusals

- `batch-paths-overlap`: two workers own the same path or one path lies inside
  another. Paths are compared after dropping empty and `.` parts and folding
  `..` away, so `./src//a.rs` is `src/a.rs`. A `.` path, an empty path, or a
  path that climbs out with `..` names the whole workspace and overlaps every
  other path.
- `batch-budget-exceeded`: a worker budget is not positive, or the sum of
  worker budgets does not fit `max_budget_cents`.
- Duplicate or blank worker names, and an empty worker list, are refused before
  anything starts.
- `batch-worker-failed`: a worker failed; the command ends with this marker.
- `(no-changes)`: `require_changes` found no workspace change for that worker.
- `verify <task>: failed` and `verify-failed: <task>`: the worker's
  `verify_check` failed.

## A compact manifest

```json
{
  "max_budget_cents": 300,
  "max_concurrency": 2,
  "status_dir": "/tmp/workers/status",
  "trace_dir": "/tmp/workers/traces",
  "workers": [
    {"name": "alpha", "workspace": "/tmp/a", "prompt": "Fix the parser",
     "paths": ["src/a.rs"], "budget_cents": 100, "max_turns": 16},
    {"name": "beta", "workspace": "/tmp/b", "prompt": "Update the docs",
     "paths": ["docs"], "budget_cents": 200, "max_turns": 16, "write": true,
     "require_changes": true, "verify_check": "check"}
  ]
}
```

The batch prints the combined status, trace and git diff reports when it ends.

## Dry run

Add `--batch-dry-run` beside `--batch` to validate disjoint path ownership,
safe worker names, the shared budget cap and timeouts, then print the execution
plan. No worker is spawned and no tokens are spent. The plan shows
`require_changes=true` and `verify=<task>` for each worker that sets them.

## Live dashboard

`--watch <status_dir>` draws a live batch dashboard for the `*.status.json`
files in a status directory, refreshing every 500 ms until every worker has
finished. It shows each worker's phase and latest activity with an ETA and the
total spend across the batch. On a terminal it redraws in place; otherwise it
prints a frame only when the frame changes.

## Status files and reports

- `--status <PATH>` keeps a live JSON status of one headless `-p` worker at
  that path while it runs. Each update is written atomically (temporary file,
  fsync, rename) with mode `0600`, so a poller never reads a partial file.
- `--status-report <PATHS...>` takes status files or directories (each
  directory contributes its `*.status.json` files in name order), prints one
  Spec-formatted line per worker — phase, turn, tool and change counts, spend
  and the active tool — then exits.

## Traces

- `--trace <PATH>` writes a JSON trace of a headless `-p` run to that path.
- `--trace-report <PATHS...>` prints run, exchange, tool call, refusal,
  workspace change and spend totals per model for one or more trace files or
  directories, then exits.

## Running from `entaxis-work` (`--from-work`)

`entaxis-chat --from-work <work-spec.json>` pulls open work items and org gaps
directly from `entaxis-work`'s JSONL store (`~/.local/share/entaxis/work/items.jsonl`
by default), builds a strictly disjoint `BatchManifest` validated by Spec rules,
runs the workers, and emits structured receipts:

```sh
entaxis-chat --from-work wave.work.json --batch-dry-run
entaxis-chat --from-work wave.work.json
```

Set `"deliver": true` in the spec JSON to hand passing receipts (`done` with
required changes satisfied) back to `entaxis-work deliver --summary ...`.
