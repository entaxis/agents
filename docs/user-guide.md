# Entaxis Agents — User Guide

Entaxis Agents gives you zero-flag Linux coding clients — the `entaxis-chat`
terminal and the `entaxis-window` GPU window — plus persistent recorded coding
runs on your machine, parallel `--batch` orchestration, Bubblewrap workspace
confinement, an environment-isolated MCP client, a native Unix-socket session
bus and a session SDK for Go and Rust.

This page is the short overview. Each topic has its own guide:

| Guide | What it covers |
| --- | --- |
| [Install and launch](install.md) | Prebuilt binaries for Linux x86_64 and macOS, the WSL2 note, provider API keys and zero-flag launch. |
| [Clients](clients.md) | Using `entaxis-chat` and `entaxis-window`: chat basics, reviewed edits (Ctrl+Y / Ctrl+X), `@path` completion, `Ctrl+F` search, Markdown images, themes, `/sh`, `/context`, `/changes`, `/export`, sub-agents and offline/demo mode. |
| [Parallel batch](batch.md) | `--batch <manifest.json>` orchestration, manifest fields, `--batch-dry-run`, the live `--watch` dashboard with ETA and spend, status and trace reports. |
| [Confinement and MCP](confinement-mcp.md) | Bubblewrap workspace confinement, the `agentsd` local host, `/sh` secret masking and the env-isolated MCP stdio client (`/mcp`, `--mcp-list`, `--mcp-call`, allowlists, gateway `extra_tools`). |
| [Session bus and SDK](bus-and-sdk.md) | The native Unix-socket session bus (`--bus-send`, `--bus-listen`, `notify_peer`) and the generated Go and Rust session SDK. |
| [Developing](developing.md) | Building from source, the project checks, the website, the repository layout and every `task ...` command. |

The full document index, with deeper reference links, is
[docs/README.md](README.md).

## Start in a minute

1. Install the clients and open one with zero flags; a positional path picks
   the project folder ([Install and launch](install.md)).
2. Type a question and press **Enter**. The agent reads files without a prompt
   and proposes edits for review: **Ctrl+Y** allows, **Ctrl+X** denies
   ([Clients](clients.md)).
3. Try it offline with no credentials using the `preview` model, which answers
   any prompt with a fixed example in a temporary sample workspace.
4. For many workers at once, write a manifest and run `--batch`, preview the
   plan with `--batch-dry-run`, and follow it with `--watch`
   ([Parallel batch](batch.md)).
5. For automation, notify peers with the session bus and drive turns from Go
   or Rust with the session SDK ([Session bus and SDK](bus-and-sdk.md)).

## What works today and what is only simulated

**Runs today**

- The session SDK, generated for Go and Rust.
- The coding agent in a Linux terminal, on one recorded task, saving its run on
  disk, kept by the `agentsd` local host while terminals attach and detach.
- Bubblewrap confinement of workspace tools, `/sh` with secret masking and the
  MCP stdio client.
- Parallel batch workers with status, trace and watch reports.

**Recorded or simulated**

- The model replies and tool results in every demo.
- Model charges, Slack mentions, Jira drafts and thread replies, agent teams
  and resident agents.
- The recorded coding example has no filesystem tool, provider call or
  credential access, and changes no files.

**Requires a configured gateway**

- Terminal chat sends prompts to the selected model route. The recorded example
  remains available without a gateway. See [Install and launch](install.md) for
  provider keys and [Terminal chat](../runtime/chat.md) for model routes and
  gateway configuration.

**Only proposed**

- Live integrations with outside services such as Slack and Jira.
- Deployment and automatic tuning.

## For developers

The session SDK is generated for Go and Rust: a session tells your program which
model or tool to call next, your program makes the call and reports the result,
and the session makes no calls and holds no credentials. Build steps, the
generated package names, the project checks and the repository layout are in
[Developing](developing.md); the bus and SDK details are in
[Session bus and SDK](bus-and-sdk.md), [Drive a session](../sdk/session.md) and
[Native sessions](../sdk/README.md).

## Troubleshooting at a glance

- **The client shows no workspace tools.** A prebuilt copy started outside a
  checkout opens without them. Run from a checkout, or pass the project path.
- **Edits cannot be proposed.** The footer does not show `ask before changes`
  when the checkout contains the running tool (it stays read-only), when you
  used `--read-only`, or when the agent is Codex or Claude Code.
- **No model aliases under `/model`.** Check that the gateway is running on the
  same socket (`AGENTS_GATEWAY` must match in both processes), that the routing
  file is valid (`--check`), and reopen `/model` after a gateway restart.
- **A turn is refused locally.** The request could not fit the route's context
  after reserving room for the reply. Ask for a smaller line range or a narrower
  search; no charge is incurred for the refused call.
- **The routing or sandbox contract cannot be read.** Pass `ROOT=…`, or
  `SYSTEMS_REPO=…` and `WORK_REPO=…`, pointing at checkouts of the two commits
  named in the task definitions ([Developing](developing.md)).
- **The window will not start.** It needs a graphical session and a wgpu
  adapter; use the terminal client on machines without display libraries.
- **Fonts or colors look wrong.** Press F4 or use `/theme mono` (the terminal
  also honors `NO_COLOR`); in the window, restore zoom with **Ctrl+0**.

