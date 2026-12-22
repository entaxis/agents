# Local agent daemon

`agentsd` runs in the foreground on Linux. It opens one private store and accepts
same-user clients on `run.sock`. A terminal or a service manager can own the process.
Stopping a client leaves the daemon and all its runs in place.

## Start and reattach

Build the Linux clients from the repository root with `task runtime:build`.
Start the daemon in one terminal.

```sh
target/release/agentsd --store "$HOME/.local/share/entaxis/agents"
```

The daemon prints `ready` after recovering the store and binding the socket.
`build/bin/agents --store "$HOME/.local/share/entaxis/agents" serve` starts the
same writer. A second writer on the same store is refused.

In another terminal, start two recorded runs. The first waits for a decision.
The second runs to completion even if all clients disconnect.

```sh
store="$HOME/.local/share/entaxis/agents"
build/bin/agents --store "$store" start review --paused 'Retry a 503 once. Never retry a 404.'
build/bin/agents --store "$store" start check 'Retry a 503 once. Never retry a 404.'
build/bin/agents --store "$store" top
```

Use the arrow keys to scroll, Home or End to jump and `r` to refresh.
Press `q` to detach. A `~` marks a name shortened for the terminal.
A `!` marks a missing receipt, including one still owed after cancellation.
Use `top --once` to print the full names and a single plain view.
Redirected output also selects this mode.

```sh
build/bin/agents --store "$store" top --once
build/bin/agents --store "$store" list
build/bin/agents --store "$store" status review
build/bin/coding-agent --store "$store" review
```

In the [coding terminal](README.md#start-and-reattach), press `s` for one
checkpoint, `q` to close it and reopen the same run to see that checkpoint.
Press Enter to resume. A run can progress without an attached terminal.
The revision counts committed events, including accepted client commands.
The stage distinguishes a ready action, a dispatch and a received result.
The model turns and tool replies are counts from the saved session.

This build uses the [recorded retry example](model/run.spec). It checks
the example in memory. It sends no request to a provider.

## Read-only access

[The directory contract](control/overview.spec) supplies the same rows to
`list`, `status` and `top`. The two read-only requests on the existing socket
are `{"op":"list","after":null}` and `{"op":"status","run":"review"}`.
Send one JSON object then close the write half of the connection.

- `list` returns `runs` in run ID order and a nullable `next` cursor.
  Read up to 100 rows per page. Pass a non-null cursor to `list --after ID`.
  Each page reads committed revisions together. Later pages can see new commits.
- `status RUN` returns the same row for one run. Each row has the ID, backend,
  revision, state, action, stage, model turns, tool replies, verification and
  missing-receipt flags. It omits prompts, answers, requests and tool arguments.
  Choose run IDs that are safe to display.
- Rust callers use `agents_runtime::list(&store, None)` and
  `agents_runtime::status(&store, "review")`. See [the binding](src/daemon/directory.rs).
- Neither read can supply a peer identity, an observation or a command to
  stop the writer. [The existing client](README.md) can still read the full
  recorded session with `inspect` and its event history with `watch`.

## Recovery

Stop the writer with Ctrl+C or its service manager. Start it again with
the same store. It checks each record and replays its journal before
serving clients. Paused runs stay paused. Runnable sessions continue from
their committed stages. Reuse the request ID for a command whose reply
was lost.

The writer recognizes the recorded model digests immediately before and
after workspace actions entered the SDK, along with the earlier migrations
in [the host](src/host.rs). Every byte of the header and checkpoint must
match replay under the original digest. An unknown digest is refused.

Run `task runtime:test` for the process, socket and terminal tests.
[Directory tests](tests/cli/directory.rs) cover concurrent clients, recovery,
pagination and plain output. [Terminal tests](tests/cli/terminal.rs) exercise
detach and reattach while another terminal follows the same run.
