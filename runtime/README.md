# Local coding run

For free-form conversations, see [Terminal chat](chat.md).
The following instructions cover the separate recorded example.

[Build the SDK](../README.md#try-it) · [Run model](model/run.spec) · [Host tests](tests/cli.rs) · [Support inbox](inbox.md)

Use Linux with `/proc` mounted and an owner-only directory outside the checkout.
The host creates missing directories with mode `0700`. It refuses
symlinks, a different owner, a second writer or an incompatible record.
It listens on a Unix socket and checks the peer's effective user ID.

## Try the chat

On Linux, build once with `task runtime:build`. From the repository root, run

```sh
build/bin/coding-agent
```

Press Tab to fill the recorded prompt and Enter to send it. Or type
`Retry a 503 once. Never retry a 404.` The terminal shows the actual
answer from the saved run. Try the follow-ups below.

- `What changed?` explains the in-memory patch. `/diff` shows both versions.
- `Why 404?` reads the failure in the original rule.
- `What about 429?` or `/try 429` simulates that status with the
  original and proposed rules. Use a code from 100 to 599. The
  comparison runs locally and adds no check receipt or model turn.
- `/checks` summarizes the three results. `/proof` opens their receipts.
- `/usage` counts model turns and tool replies. `/help` lists the commands.
- `/step` starts paused or advances one action. `/run` starts or resumes.
- `/cancel` needs `y` to confirm. `/quit` closes the terminal.

Use the left and right arrows to edit and the up and down arrows to
scroll. Ctrl+U clears the draft. The editor accepts a single line of
up to 256 printable ASCII characters. A paste with a line break or
unsupported characters is rejected as a whole. Pasting in review opens
the editor. If a run changes while you draft a command, review the new
revision and submit a fresh command. Use `/resume` only for a paused
run. Press Esc to switch
to review and `i` to go back to chat.

The demo answers a small vocabulary of questions from the current status.
It uses no live model. Unknown lines stay local and cannot start work.
The last eight follow-ups are kept only while the terminal is open.

With no `--store`, the terminal owns one local writer for this process.
It keeps the run named `fix` under `~/.local/share/entaxis/agents-demo/data`.
Close and reopen the same command to recover the prompt, results and
answer. Only the selected run advances while the demo is open. Use
`build/bin/coding-agent trial2` for a fresh run, or attach to a separate
writer for background progress.

## Start and reattach

Build from the repository root and keep the first terminal open.

```sh
task runtime:build
build/bin/agents --store "$HOME/.local/share/entaxis/agents" serve
```

After `ready`, open this [terminal client](../tui/coding-agent/view.spec)
in a second terminal. Use a fresh run name for a new task.

```sh
build/bin/coding-agent --store "$HOME/.local/share/entaxis/agents" fix
```

Add `--chat` to the client command to open the same run in chat.
The standard review controls also remain available.

1. Press `s` to start paused. Press `s` again to save a dispatch.
2. Press `q` to detach. Stop the host with Ctrl+C and restart `serve`.
3. Reopen `fix`. Press Enter to resume. Compare the three rows in the
   diff. The original incorrectly retries 404.
4. Press `d` to see the receipt digests and suite. Use the up and down
   arrows in a short terminal. Press `d` to return.

`c` followed by `y` cancels a pending action. Esc keeps the run.
On a paused run, only that exact revision can be cancelled. A continuous
run can advance on its own while you confirm, and the prompt stays open.
A later command from another client invalidates that confirmation. A completed run stays completed.
Use `r` to reload an idle screen after a change from another client.
`--print` or redirected output prints one plain view without starting
or changing a run. The same run name works with `agents inspect`.

The [view](../tui/coding-agent/view.spec), [editor](../tui/coding-agent/editor.spec)
and [conversation](../tui/coding-agent/chat.spec) generate the state and
decisions. The [Linux client](../tui/coding-agent/main.rs) binds that
model to local terminal events. Keep the terminal binding in Agents until
Entaxis Host can supply keyboard input, redraw, resize and detach. Moving
the binding leaves the conversation, editing and review state in Spec.

The [terminal tests](tests/cli/terminal.rs) open a controlling terminal, resize it and run both clients across a
writer restart. The client cannot start an external program or apply a
patch. It does not expose a terminal stream to the agent.

### Use the CLI

The recorded model accepts this one prompt. Other prompts are refused before a run is stored.

```sh
build/bin/agents --store "$HOME/.local/share/entaxis/agents" start r1 --paused "Retry a 503 once. Never retry a 404."
build/bin/agents --store "$HOME/.local/share/entaxis/agents" resume r1 --request step --expected 1 --single
build/bin/agents --store "$HOME/.local/share/entaxis/agents" inspect r1
```

The run is paused at revision 3 with a dispatched request. Interrupt
the host and restart it with the same `serve` command. Repeating the
`resume` command with ID `step` returns the receipt at cursor 2. It
leaves revision 3 and the pending ticket intact.

```sh
build/bin/agents --store "$HOME/.local/share/entaxis/agents" watch r1 --after 1
build/bin/agents --store "$HOME/.local/share/entaxis/agents" resume r1 --request finish --expected 3
build/bin/agents --store "$HOME/.local/share/entaxis/agents" inspect r1
```

`watch` returns the events committed after the cursor at the time of
the request. Each `inspect` reads the current snapshot. After completion,
look for `verified: true`, four model turns, three tool replies and
no pending action. The checks include both the original and the proposed
rule. Their first 404 decisions differ. No workspace files change.

To exercise cancellation separately, start a new run.

```sh
build/bin/agents --store "$HOME/.local/share/entaxis/agents" start r2 --paused "Retry a 503 once. Never retry a 404."
build/bin/agents --store "$HOME/.local/share/entaxis/agents" cancel r2 --request stop --expected 1
```

For a continuous run, use `interrupt r1 --request stop --since 3` with the
cursor you observed. The host can accept an interrupt after automatic
progress. Another command, a lost receipt or a reconciliation after
that cursor makes the interrupt stale. `cancel --expected` always requires
an exact match.

## Client and server

[Control](control/commands.spec) declares seven operations. The CLI
and terminal use the generated `RunClient` to form their requests.
The generated `RecordedRun` offers the same contract. The local host
supplies the authenticated owner, selects the run, drives the private
steps, and returns a committed receipt on a mutation. `inspect` and
`snapshot` read the same public status. The terminal needs its tagged
representation. `watch` returns the events after the supplied cursor.

The [Linux binding](src/socket.rs) owns framing and peer credentials.
It reads up to eight clients at once and gives each three seconds to
send its request. The writer handles complete requests one at a time.
The existing [closed input decoder](src/protocol.rs) still validates
incoming bytes and the persisted journal in Rust. Spec does not yet
generate that decoder. The control declarations add no stored fields or
private operations. This leaves the journal and replay digest unchanged.

## What the writer commits

- The [setup](model/run.spec) fixes the role, model, tools, turn limit,
  prompt, in-memory workspace, candidate and suite. Every run gets its own
  world containing a [session](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/session.spec).
- The host serializes changes. Each accepted command and each private
  `advance` creates one ordered event. A matching request ID and identical
  input read back that event. A different input with the same ID conflicts.
  A stale expected revision cannot change the run.
- Dispatch, receipt and application use separate commits. The private
  operation resolves a recorded observation for the same ticket. The SDK
  checks the invocation and results before the agent sees a verdict.
  An ordinary client has no operation to report an observation.
- A missing result puts its ticket in `unresolved` and blocks another
  dispatch. Cancellation preserves this obligation, also for a call that
  was dispatched and has not returned yet. Only a private,
  matching readback can clear it. The recorded binding reconstructs
  the pure result in memory. An external provider would have to prove
  the outcome independently.
- [FileRecords](src/storage.rs) commits the commands, generated checkpoint,
  events, cursor and pending observation as one versioned record. A write
  with an unknown outcome requires recovery and exact readback. The writer
  stops when it cannot prove the result.
- On restart the [host](src/host.rs) verifies a checksum, owner, run ID,
  version and digest of the generated model. It replays the typed inputs
  in memory and compares the entire generated checkpoint byte for byte.
  An interrupted run continues from its committed stage. The checksum
  detects accidental changes. The owner of the private directory is trusted.
- Storage is local and unencrypted. Use only this synthetic example. The
  model digest pins stored runs to their build. The host also recognizes
  the models in [digests.json](model/digests.json) and two earlier
  journals: the one before `interrupt`, and the one that
  dropped a dispatched call on cancellation. Each run must replay to
  identical checkpoint bytes. A run cancelled that way does not, so every
  request for it is refused. Its record is kept and the other runs open. A
  new command then saves the current digest. Preserve the old binary
  and store when switching revisions. Other model digests are refused.
- `models` in that file holds every model that stood on `main`, oldest
  first, and ends with the model of this tree. `main` is the last one that
  stood there. `task check` fails when the model changes and the list does
  not end with it, or when the list lacks `main`. Add the new digest at the
  end and keep the others, so that a stored run survives the update. Whoever
  lands the change then sets `main` to its digest.

## Verification

`task runtime:test` exercises the socket, separate clients, process death
at three stages of the patch check, duplicate and foreign commands, corrupt
checkpoints and an interrupted file commit. The tests use temporary stores.

The [client comparison](tests/cli/terminal.rs) runs the same task in a plain
store and in one whose path holds two synthetic references. It submits four
synthetic private values as rejected prompts, pauses after dispatch and reopens
the same run. The two command replies, status, event stream, plain terminal
view and stored checkpoint must be byte-identical for the two stores and hold
none of the values. This check covers the local recorded path. A live provider
still needs its own [isolation evidence](../design/isolation.md#what-to-verify).

The recorded checker interprets a typed rule. This host has no subprocess,
provider or workspace binding. It cannot run model-written code, spend money,
apply changes or reconcile a real provider charge. Those need the
[confinement](../design/isolation.md) and [gateway](../design/runtime.md#model-routing)
contracts.
