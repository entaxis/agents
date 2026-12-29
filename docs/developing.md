# Developing

This guide covers building from source, the project checks and the repository
layout. Every `task ...` command lives here.

## Requirements

- Linux for the persistent coding run and its local host (`agentsd`).
- [Task](https://taskfile.dev), `jq`, Go, and Rust with Cargo.
- For the GPU window: a graphical session and a wgpu adapter. The terminal
  client works without display libraries; it needs no GPU.
- Access to the private Entaxis repositories.
- Run every command from the repository root. The first command also installs
  the pinned Spec compiler into the checkout's build cache.

On first launch the clients read the routing and sandbox contracts from sibling
checkouts (`systems` and `work`). They read their Git objects directly and do
not change either checkout. A managed worktree uses the siblings of its primary
checkout. To point at another location, pass `ROOT=/path/to/collection`, or
name the checkouts explicitly with `SYSTEMS_REPO` and `WORK_REPO`.

## Building from source

`task install` builds and places `entaxis-chat` and `entaxis-window` in
`~/.local/bin`. `task build` compiles the session and the SDK from the pinned
`entaxis-agent-sdk` package and `sdk/`, producing `build/sdk/go` and
`build/sdk/rust`:

| | Go | Rust |
| --- | --- | --- |
| Library | `build/sdk/go` | `build/sdk/rust` |
| Use it as | local module `spec.local/agents` | Cargo path dependency `agents` |
| Session prefix | `Agents_AgentSession_` | `agents_AgentSession_` |

To work from a checkout without installing:

```sh
task tui                          # terminal UI
task gpu                          # GPU desktop window
task agents                       # terminal UI starting on the agent overview
task agents:gpu                   # GPU window starting on the agent overview
```

`WORKSPACE=…` chooses a project (`task tui WORKSPACE=/path/to/project`,
`task gpu WORKSPACE=/path/to/agent-worktree`). The GPU build adds the Cargo
feature `gpu`.

## Checks and tests

```sh
task check
task test
task gpu:test
task drive:check
```

- `task check` runs the project's static and schema checks.
- `task test` runs the conformance and unit suites.
- `task gpu:test` runs the GPU window test suite (needs a GPU and a graphical
  session).
- `task drive:check` checks the session drive path end to end against the
  operations described in [Drive a session](../sdk/session.md).

`task runtime:test` runs the recovery tests for the local host.
`task lint:names` runs the `entaxis-work slop-names` test-naming hygiene
ratchet, and the checks and generated SDKs use Spec `0.4.4`.

## Previews and demos

```sh
task tui:preview                  # offline sample workspace in the terminal
task gpu:preview                  # offline sample workspace in the window
task demo                         # recorded order example (JSON line per step)
task tui:vendors                  # installed Codex and Claude Code against loopback
task gpu:gallery                  # draw the pages into build/gallery
task runtime:build                # build the recorded coding agent (Linux)
build/bin/coding-agent            # run the recorded coding run
```

The previews open a temporary sample workspace using a `preview` model that
returns a fixed example for any prompt; only the sample route is exposed. The
recorded examples need no provider credentials. For live chat, start the
gateway in another terminal (both processes must use the same local socket; set
`AGENTS_GATEWAY` to an absolute path in both to pick a different one):

```sh
build/bin/agents-gateway --config /path/to/routes.json --check
build/bin/agents-gateway --config /path/to/routes.json
```

`--check` validates configuration without loading credentials. `task gpu:gallery`
needs a GPU; on a headless machine inspect the terminal client instead. Other
useful switches: `task tui -- --print` shows the initial screen without sending
a prompt, and `ENTAXIS_MOTION=off task gpu` keeps every shape at rest.

## Website

`task website` builds the documentation site from `docs/`.

## Command reference

| Command | What it does |
| --- | --- |
| `task install` | Build and install `entaxis-chat` and `entaxis-window` in `~/.local/bin` |
| `task tui` | Open the terminal client (`WORKSPACE=…`, `-- --print`) |
| `task gpu` | Open the native window (`WORKSPACE=…`, `-- --read-only`, `-- --write`) |
| `task agents` / `task agents:gpu` | Start on the agent overview |
| `task tui:preview` / `task gpu:preview` | Offline sample workspace with the `preview` model |
| `task tui:vendors` | Test installed Codex and Claude Code against a loopback server |
| `task gpu:gallery` | Draw the pages as pictures into `build/gallery` |
| `task runtime:build` | Build the recorded coding agent (Linux) |
| `task runtime:test` | Recovery tests for the local host |
| `task demo` | Run the recorded order example |
| `task build` | Compile the session and the SDK from the pinned `entaxis-agent-sdk` package and `sdk/` |
| `task check` | Project checks |
| `task test` | Conformance and unit suites |
| `task gpu:test` | GPU window test suite |
| `task drive:check` | End-to-end session drive check |
| `task website` | Build the documentation site |

## Repository layout

| Path | Contents |
| --- | --- |
| `docs/` | These guides; `docs/README.md` is the index |
| `runtime/` | Coding agent and local host: `chat.md` (detailed client behaviour and model routes), `README.md` (chat, reattach, recovery) |
| `sdk/` | Native session SDK: `README.md` (model routes, budgets, tool grants), `session.md` (operations, tools, saved state) |
| `design/` | Design notes: confinement, protocols and previews |
| `build/` | Build output: `build/bin` (clients and gateway), `build/sdk/go`, `build/sdk/rust`, `build/gallery` |
| `Taskfile.yml` | Definitions of every command in the table above |

Sibling checkouts of `systems` and `work` provide the routing and sandbox
contracts; the clients read them as Git objects and never modify them.

## Guides

Start at the [documentation index](README.md): [Install](install.md),
[Clients](clients.md), [Parallel batch](batch.md),
[Confinement and MCP](confinement-mcp.md),
[Session bus and SDK](bus-and-sdk.md).
