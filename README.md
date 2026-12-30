# Entaxis Agents

v0.3.5

Entaxis Agents gives you zero-flag Linux coding clients — the `entaxis-chat`
terminal and the `entaxis-window` GPU window — for
[coding conversations](runtime/chat.md), parallel `--batch` orchestration
with a live `--watch` dashboard, and Bubblewrap confinement for agent
commands. It also ships a Spec-verified session SDK for Go and Rust.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/entaxis/agents/main/scripts/install.sh | sh
```

Linux & macOS prebuilt binaries. For the multi-page documentation, see
[docs/README.md](docs/README.md).

A session tells your program which model or tool to call next; your program
makes the call and reports the result. A result for the wrong run, turn or
tool is refused, and the refusal has a name. The session makes no calls and
holds no credentials. Its rules are an
[executable model](https://github.com/entaxis/systems/blob/d4a3fa6dbbfb4791331d6d1e3804c1391a6c7935/specs/domains/agentic-sdk/session.spec)
written in Entaxis Spec; the Spec compiler checks the model, simulates it
and generates the Go and Rust SDKs. The project is in development, and its
demos use recorded model replies.

[Example](#example-where-is-order-42) · [Try it](#try-it) · [Launch](#install-and-launch) · [What works today](#what-works-today) · [Use the SDK](#use-the-sdk-from-go-and-rust) · [Documents](#documents)

## Example: where is order 42?

The agent may use one tool, `lookup`, and gets two model turns. This file,
[examples/lookup.spec](examples/lookup.spec), is the whole setup:

```spec
systems 2

instance session {
    system: agentic-sdk::ConversationSession;
    params: {
        model: "orders",
        instructions: "Use lookup to check the order status.",
        tools: [agentic-sdk::Tool.lookup],
        max_turns: 2,
    };
}
```

`task demo` builds the example and runs the Go program, which prints one
JSON line per step. Once it has run, this command shows the step, event,
outcome and next phase or refusal:

```sh
build/demo/go/agents | jq -r '[.step, .event, .outcome, .refusal // .to] | @tsv' | column -t
```

```text
1   start          moved     waitingModel
2   dispatch       answered  waitingModel
3   requestLookup  moved     waitingTool
4   dispatch       answered  waitingTool
5   reportLookup   moved     waitingModel
6   reportLookup   refused   not-waiting-tool
7   dispatch       answered  waitingModel
8   finish         moved     completed
9   dispatch       answered  completed
10  measurements   answered  completed
```

An outcome of `moved` changes the phase (from and to in the trace),
`answered` returns a value such as a dispatch without changing it, and
`refused` declines the step with the named reason. Step 6 reports the tool
result a second time. The session refuses it and nothing changes. Step 8
ends the run with `Order 42 shipped.` The
[example input](examples/lookup.json) supplies the model replies and the
order status.

## Try it

### Install and launch

Install once. This puts `entaxis` and `entaxis-tui` in `~/.local/bin`
(`entaxis-window` and `entaxis-chat` remain aliases), and keeps the previous
installed version as a fallback:

```sh
task install
```

`task install:fast` skips the helper binaries and rebuilds just the chat and
window clients.

Open the desktop GPU window in the current directory, or name a project:

```sh
entaxis
entaxis /path/to/project
```

Open the terminal UI the same way:

```sh
entaxis --tui
entaxis --tui /path/to/project
# or use the dedicated command
entaxis-tui /path/to/project
```

`entaxis-window` and `entaxis-chat` remain aliases for the GPU window and
terminal. Inside a session, `/workspace <path>` switches to another project and
`/browse <url>` fetches a web page as Markdown.

Both start in Native mode on that folder, start the local gateway themselves
if it is not running (see [Terminal chat](runtime/chat.md) for provider
setup), and ask before making any edit (Ctrl+Y allows, Ctrl+X denies).

Building needs [Task](https://taskfile.dev), `jq`, Go, Rust with Cargo and
access to the private Entaxis repositories: the `systems` and `work` checkouts
beside this one, or `ROOT`, `SYSTEMS_REPO` and `WORK_REPO` for another
location. Run the task commands below from the repository root; the first one
also installs the pinned Spec compiler in the checkout's build cache.

### Offline previews and recorded demo

Start with the recorded order example. It needs no gateway, account or
provider credentials:

```sh
task demo
```

To try a client offline, run `task tui:preview` or `task gpu:preview`. Each
opens a temporary sample workspace with a scripted model. The
[user guide](docs/user-guide.md) covers chat basics, shortcuts, the command
reference and troubleshooting.

The window needs a graphical session and a wgpu adapter; the terminal works
without display libraries. Use `/agent` to choose Native, Codex or Claude
Code, and `/model` to choose a model route. The gateway owns the provider
configuration. From a checkout, `task tui` and `task gpu` open the same
clients without installing.

On Linux, build and open the recorded coding agent:

```sh
task runtime:build
build/bin/coding-agent
```

Press Tab, then Enter. The agent proposes a fix for a retry rule and shows
the checks. Then ask `Why 404?`. Close it with `/quit`. Start the same
command again to return to the same run.

[Recorded examples](examples/README.md) lists every other demo, and
[Checks](cases/README.md) explains `task check test build`.

## What works today

**Runs today**

- **Session SDK** — the
  [session SDK](https://github.com/entaxis/systems/blob/d4a3fa6dbbfb4791331d6d1e3804c1391a6c7935/specs/domains/agentic-sdk/session.spec),
  generated for Go and Rust.
- **Terminal and GPU clients** — the installed `entaxis` GPU window and
  `entaxis --tui` / `entaxis-tui` terminal UI (`entaxis-window` and
  `entaxis-chat` remain aliases) (the [coding agent](runtime/README.md)).
  A run saves on disk, and a
  [local host](runtime/README.md#start-and-reattach) keeps it going while
  terminals attach and detach. `/changes` lists the workspace edits from a
  chat, `/export` writes a JSON trace, and the window shows Markdown images
  as their alt text and path.
- **Parallel `--batch` and `--watch`** — `--batch` runs parallel workers,
  reports their combined status, trace and diff, and verifies each worker
  afterwards with `require_changes` and `verify_check`. `--watch <DIR>` draws
  a live batch dashboard of worker status files, with spend and an ETA.
- **Confinement and checks** — `/sh <cmd>` runs a confined `bwrap` shell in
  the workspace with secrets masked, and `run_check` lets the agent run one
  named project task (`check`, `test`, `build` or `validate`) itself, with a
  time limit and bounded output. MCP tools are reachable through `/mcp`
  from an env-isolated client.
- **Session bus** — the native Spec session bus sends JSON-line messages
  between peers: `--bus-send <PEER> <MESSAGE>`, `--bus-listen <PEER>` and a
  batch worker's `notify_peer` notify a peer when that worker finishes.
- **Context cap** — `/context [kib|off]` and `--context-kib <KIB>` set a
  Spec-governed context cap (default `128 KiB` for `--batch` workers).

**Recorded or simulated**

- The model replies and tool results in every demo.
- [Model charges](sdk/README.md), [Slack mentions](runtime/inbox.md),
  [Jira drafts and thread replies](sdk/support.md), [agent teams](sdk/teams.md)
  and [resident agents](sdk/fleet.md).
- The recorded coding example has no filesystem tool, provider call or
  credential access. It changes no files.

**Requires a configured gateway**

- [Terminal chat](runtime/chat.md) sends prompts to the selected model
  route. The recorded example above remains available without a gateway.

**Only proposed**

- Live integrations with outside services such as Slack and Jira.
- The [sandbox](design/isolation.md) every live agent has to run in.
- [Deployment](design/deployment.md) and [automatic tuning](design/evaluation.md).

## Use the SDK from Go and Rust

`task build` installs the pinned `entaxis-agent-sdk` catalog package, then
compiles [the session](https://github.com/entaxis/systems/blob/d4a3fa6dbbfb4791331d6d1e3804c1391a6c7935/specs/domains/agentic-sdk/session.spec) and the [SDK](sdk/README.md)
from that package and `sdk/`. The examples, host bindings and demo grants
stay outside the generated library.

| | Go | Rust |
| --- | --- | --- |
| Library | `build/sdk/go` | `build/sdk/rust` |
| Use it as | local module `spec.local/agents` | Cargo path dependency `agents` |
| Session prefix | `Agents_AgentSession_` | `agents_AgentSession_` |

Both expose the [generated Spec library interface](https://github.com/entaxis/spec/blob/1442de23750ef4f2ea3d0c99dde2d7cd1baab623/docs/build.md#L1642-L1751).
This Go program starts a run, tries to start it again and prints the next
request:

```go
package main

import (
	"fmt"

	sdk "spec.local/agents"
)

func text(s string) sdk.Val { return sdk.Val{Kind: "text", S: s} }

func main() {
	world, handle := sdk.V2_World(), sdk.V2_None()
	none, facts, caller := map[string]sdk.Val{}, map[string]string{}, sdk.Val{Kind: "null"}
	session := sdk.Agents_AgentSession_New(none, none, world, handle)

	args := map[string]sdk.Val{"run": text("demo"), "prompt": text("Where is order 42?")}
	first := sdk.Agents_AgentSession_Call(session, "start", facts, args, none, caller, world, handle)
	check := sdk.Agents_AgentSession_Check(first.Next, facts, true, "start", args, first.After, world, handle)
	if len(check.Violations)+len(check.Unknown)+len(check.Open) > 0 {
		panic("the session check failed")
	}
	fmt.Println(first.Outcome, first.To)

	again := sdk.Agents_AgentSession_Call(first.Next, "start", facts, args, none, caller, world, handle)
	fmt.Println(again.Outcome, again.Refusal)

	next := sdk.Agents_AgentSession_Let(first.Next, "nextRequest", world, handle)
	fmt.Println(sdk.V2_Json(next))
}
```

The first two lines of its output are:

```text
moved waitingModel
refused already-started
```

The third line is the request for the model as JSON: the run, turn, model,
instructions, prompt, allowed tools and history. To build the program, point
its `go.mod` at the generated module:

```text
require spec.local/agents v0.0.0

replace spec.local/agents => <path to this repository>/build/sdk/go
```

The same steps in your own program:

1. Create a standalone session with `New`, a parameter map, an empty state
   map, `V2_World()` and `V2_None()`.
2. Use `Call` with the operation name and typed arguments. In Go a string
   argument uses `Val{Kind: "text", S: "demo"}`, a turn uses
   `Val{Kind: "int", N: 1}`. Supply empty facts and outputs, a null caller
   and the same world and handle. Use tagged enum members for tools
   and statuses as in [the lookup fixture](examples/lookup.json).
3. Check `Outcome` and run `Check` on the returned `Next` with the operation,
   arguments and `After`. Stop on violations, unknowns or open checks.
4. Carry `Next` forward. Read `Let` with `nextRequest` and use `V2_Json`
   for structured dispatch data. Rust field names are lowercase.

**Keep untrusted data away from this interface.** The generated library
accepts names and value maps. Its call interface ignores unknown top-level
arguments and can preserve a valid enum name as text. Restrict callers to
trusted adapters that reject unknown keys, check the complete schema and
construct tagged values. The source contracts determine the valid operations
and the generated transition checks enforce state and input constraints.

[Drive a session](sdk/session.md) covers the operations, the tool table, what
your program must own, saved state and the `task step` command line.

## Documents

- [User guide](docs/user-guide.md): requirements, chat basics, commands,
  troubleshooting
- [Drive a session](sdk/session.md): operations, tools, retry checks, CLI
- [Native sessions](sdk/README.md): model routes, budgets and tool grants
- [Coding agent and local host](runtime/README.md): chat, reattach, recovery
- [Terminal chat](runtime/chat.md) with Native, Codex and Claude Code
- [Support inbox](runtime/inbox.md) and [private bindings](runtime/authority.md)
- [Recorded examples](examples/README.md): every demo command
- [Checks and conformance cases](cases/README.md): `task test` and its parts
- [Product design](design/README.md): the wider design and its previews
  - [Coding terminal](design/coding.md) and [agent teams](design/teams.md)
  - [Native loop and harnesses](design/runtime.md), [tools](design/tools.md)
    and [confinement](design/isolation.md)
  - [A2A and MCP](design/protocols.md) and
    [Connectors with inbound Slack](design/connectors.md)
  - [Simulation, KPIs and tuning](design/evaluation.md) and
    [deployment](design/deployment.md)
- [Roadmap](https://github.com/entaxis/org/blob/main/.model/roadmap.spec#L154-L235)
  and [gaps with their closing tests](https://github.com/entaxis/org/blob/main/.model/gaps-agents.spec)

The [build manifest](.spec), the model and the examples use `systems 2`.
[Flow](https://github.com/entaxis/flow/blob/df2ad5dcd2029361ff5c1709089baec8722c25f5/README.md#L1-L12)
owns workflows. A workflow can use a session as one unit of work.
