# Coding agent · one SDK consumer

[Product map](README.md) · [Inspect](#inspect-a-call) · [Patch](#review-a-patch) · [Recovery](#come-back-after-a-crash)

[Run the terminal](../runtime/README.md#start-and-reattach) on Linux.
The [view](../tui/coding-agent/view.spec) selects keys, actions, evidence
and warnings. The [terminal binding](../tui/coding-agent/main.rs) handles
I/O and scrolling. It shares a recorded task with the CLI. Closing a
view only detaches it. The team, editable prompts, external review and
workspace actions below describe the wider design.

The [screen](../tui/screen/components/CodingScreen.jsx) is written once with
Entaxis UI for the web, the terminal and a window. Only the web page exists.
Pictures in the native window are planned in [images](images.md).
Its example states and key lists come from [recorded runs](../tui/recording/states.spec).
Build the pages into `build/screen/site/ui-web`:

```sh
task screen
```

## Start with one task

```text
ENTAXIS  /  code                     new task

  Workspace   example / http-client     clean
  Agent       coder             native / code
  Access      read · propose patch
  Sandbox     source read-only · private output
  Network     broker only · no host environment
  Checks      retry matrix + policy review

> Retry a 503 once. Never retry a 404.
  [Enter] Run    [Tab] Configure    [?] Help
```

`Tab` changes the workspace, role, harness, model alias, context, tools
or limits. Show what a change removes. For example, a harness that cannot
restrict its built-in shell is unavailable for this read-only assignment.
Display the unmet requirement before collecting source files. Open
[the confinement view](isolation.md#before-each-run) to compare required
and verified restrictions. No secret names, paths or values belong here.

The prompt starts one task. Open a second pane only when work branches
or the user asks for it. In a narrow terminal switch panes in place.

## Follow the team

```text
ENTAXIS  /  code  /  r42                     attached
Retry a 503 once. Never retry a 404.

  WORK                       EVIDENCE
  ✓ Coder     proposed p7    retry.go      +1 -1
  › Tester    running        qa.retry_matrix(p7)
  · Peer      waiting        policy.review / t9

  Last event  Review for p6 ignored
> @tester include a second consecutive 503
  [d] Diff    [i] Inspect    [x] Stop    [?] Help
```

The operator can address a role with `@tester` or steer the parent. Show
whether the message was queued, delivered or refused. A change to the
acceptance criteria creates a new revision. Old results stay visible
against the revision they checked. Never silently carry a verdict forward.

`x` first selects a task or the whole tree and names affected work.
After confirmation, show **Stopping** until outcomes arrive. A peer can
finish while the stop is in flight. Surface any outstanding effects.

## Inspect a call

This frame comes from [`task design`](preview/coding.spec).

```text
ENTAXIS  /  code  /  r42
Retry a 503 once. Never retry a 404.

  Tester   qa.retry_matrix
  MCP      qa / retry_matrix
  Patch    p7

Waiting for result    [t] Team
```

The full inspector would add call ID, effective grant, input and output
schema revisions, workspace, timeout, redacted arguments, route choice,
attempts and usage source. Expand a refusal to see which check failed.
Show unreported cost as **unknown**. A screen reader gets the same state
words as the visual display. Never interpret control sequences in output.

## Review a patch

```text
ENTAXIS  /  code  /  r42
Retry a 503 once. Never retry a 404.

  Patch p7
  retry.go
- return n == 0 && status >= 400
+ return n == 0 && status == 503

Ready for review    No files changed    [t] Team
```

The example uses zero-based attempt `n`. The [SDK checker](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/checks.spec)
evaluates three cases in memory. The original rule fails the 404 case.
The proposed rule retries the first 503 and stops on a repeat or a 404.
The preview uses this receipt and compares both the proposed change and
the checked invocation. The displayed Go source remains inert.

The full view would open the artifact at its immutable base revision.
Offer **Request changes**, **Export patch** and, only with a valid
workspace grant, **Apply**. Recheck the base before applying. A mismatch
requires a new patch and new evidence. Applying, committing and publishing
are separate effects. A positive review authorizes none of them.

For a Flow-controlled change, show the gate's own description and
decision channel. The current [Flow dialog](https://github.com/entaxis/flow/blob/df2ad5dcd2029361ff5c1709089baec8722c25f5/runtime/src/mcp.rs#L22-L34)
serves Claude Code. A standalone TUI must display **Waiting in Flow**
or **Unsupported approval client** until Flow offers that client a
person-bound approval path. A typed message cannot approve a step.

## Come back after a crash

```text
ENTAXIS  /  resume                 1 unresolved

  r42   p7   workspace write     receipt missing
  r43   p7   checks              passed
  t9    p7   policy review       passed

  Last confirmed event  28
  [i] Inspect write    [t] Team    [Esc] Detach
```

Read a snapshot, replay events after its cursor, then subscribe. The
persistent host can still be active. Reattach to a live harness or fetch
the known peer task. If a patch may already have been applied, compare its
base, content and receipt with the workspace before enabling any retry.
A new attempt must remain visibly distinct from a recovered one.

## Compare configurations

```text
ENTAXIS  /  evaluate  /  handoffs        simulated

  Same coder, check and reviewer      2 snapshots
  Policy       Verified     Wrong      Checks
  Latest          1 / 2         0           2
  Pinned          2 / 2         0           2

  Difference   board p6 · proposed p7
  [i] Inspect case    [t] Team    [Esc] Back
```

Open [the paired comparison](evaluation.md#run-a-paired-experiment)
from a reviewed patch. The proposed inspector shows which messages,
tool calls and revision caused a difference. A user can save the
redacted case or request a new trial. Live execution and deployment use
separate permissions. The simulation has no control that spends money
or publishes a change.

## Replay the design

- `task design` shows the team, a pending check and the final diff.
- `task design SCENE=stale` switches to `ci.retry` and asks the tester
  to read the latest board. Its pass for `p6` cannot clear `p7`.
- `task design:eval` shows the four observations behind the comparison.
- `task design SCENE=changes` shows a reviewer requesting a revision.
- `task design SCENE=cancelled` shows a stopped native session.
- `task design SCENE=answers-are-not-evidence` shows why a model saying
  “pass” does not establish a tool result.

These are fixed scenarios. The start, expanded team and recovery sketches
illustrate later interactions. For a live client, exercise key events
against a headless terminal and compare the SDK's resulting task tree
with a second client. Cover resize, reconnect, duplicate delivery, stale
approval, interrupted writes and hostile terminal content.
