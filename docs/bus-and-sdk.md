# Session bus and session SDK

Two native interfaces sit beside the clients: a Unix-socket session bus for
notifying peers, and a generated session SDK for Go and Rust.

## Native Unix-socket session bus

The session bus is a Unix socket, with no JavaScript or Node involved.

- `--bus-send <PEER> <MESSAGE>` notifies another peer on the bus. The message
  is sent as one JSON line and the command exits.
- `--bus-listen <PEER>` binds a private Unix socket for that peer with mode
  `0600` and prints incoming JSON-line messages cleanly, one per line, until
  interrupted.

Both are headless flags: they bypass the default `--gpu` and `--workspace`
flags, so they run without opening a window.

A batch worker can notify a peer when it finishes by setting `notify_peer` in
its entry of the batch manifest (see [Parallel batch](batch.md)):

```json
{"name": "alpha", "workspace": "/tmp/a", "prompt": "Fix the parser",
 "paths": ["src/a.rs"], "budget_cents": 100, "max_turns": 16,
 "notify_peer": "coordinator"}
```

With a listener started for `coordinator`, the batch sends it a message when
`alpha` finishes.

## Go and Rust session SDK

The session SDK is generated for Go and Rust from the pinned
`entaxis-agent-sdk` package and `sdk/`. Building from source is covered in
[Developing](developing.md); the outputs are:

| | Go | Rust |
| --- | --- | --- |
| Library | `build/sdk/go` | `build/sdk/rust` |
| Use it as | local module `spec.local/agents` | Cargo path dependency `agents` |
| Session prefix | `Agents_AgentSession_` | `agents_AgentSession_` |

A session tells your program which model or tool to call next; your program
makes the call and reports the result. A result for the wrong run, turn or tool
is refused, and the refusal has a name. The session makes no calls and holds no
credentials.

### Steps in your own program

1. Create a standalone session with `New`, a parameter map, an empty state map,
   `V2_World()` and `V2_None()`.
2. Use `Call` with the operation name and typed arguments (in Go a string is
   `Val{Kind: "text", S: "demo"}`, a turn is `Val{Kind: "int", N: 1}`), empty
   facts and outputs, a null caller, and the same world and handle. Use tagged
   enum members for tools and statuses.
3. Check `Outcome` and run `Check` on the returned `Next` with the operation,
   arguments and `After`. Stop on violations, unknowns or open checks.
4. Carry `Next` forward. Read `Let` with `nextRequest` and use `V2_Json` for
   structured dispatch data. Rust field names are lowercase.

### Handling untrusted data

Keep untrusted data away from this interface. The generated library accepts
names and value maps, ignores unknown top-level arguments and can preserve a
valid enum name as text. Restrict callers to trusted adapters that reject
unknown keys, check the complete schema and construct tagged values.

Further material: [Drive a session](../sdk/session.md),
[Native sessions](../sdk/README.md), and the wider design in
[design](../design/README.md).
