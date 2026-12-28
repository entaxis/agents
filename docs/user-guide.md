# Entaxis Agents — User Guide

Entaxis Agents gives you **terminal and GPU (native window) views for coding
conversations** with AI agents, and keeps a persistent record of a coding run
on your machine. It also ships an SDK for developers who build agents in Go or
Rust (see [For developers](#for-developers)).

When the agent is offered `run_check`, it runs the project's check, test or
build task itself and reports the output (bounded in time and size).

Contents:

- [Requirements](#requirements)
- [Open the app](#open-the-app)
- [Try it offline, with no credentials](#try-it-offline-with-no-credentials)
- [Chat basics](#chat-basics)
- [Choose an agent and a model](#choose-an-agent-and-a-model)
- [Review edits and run checks yourself](#review-edits-and-run-checks-yourself)
- [Read earlier messages](#read-earlier-messages)
- [Change the theme](#change-the-theme)
- [Work with several agents](#work-with-several-agents)
- [Inspect a turn](#inspect-a-turn)
- [Read several files at once](#read-several-files-at-once)
- [Use the persistent recorded coding run](#use-the-persistent-recorded-coding-run)
- [Connect the model gateway](#connect-the-model-gateway)
- [Command reference](#command-reference)
- [What works today and what is only simulated](#what-works-today-and-what-is-only-simulated)
- [For developers](#for-developers)
- [Troubleshooting](#troubleshooting)

## Requirements

- Linux for the persistent coding run and its local host.
- [Task](https://taskfile.dev), `jq`, Go, and Rust with Cargo (the repository
  builds with these).
- For the optional GPU window: a graphical session and a wgpu adapter. The
  terminal client works without display libraries.
- Access to the private Entaxis repositories.
- Run every command below from the repository root. The first command also
  installs the pinned Spec compiler into the checkout's build cache.
- The recorded examples need **no provider credentials**. Live chat needs a
  configured gateway (see [Connect the model gateway](#connect-the-model-gateway)).

## Open the app

Install once with `task install`, which places `entaxis-chat` and
`entaxis-window` in `~/.local/bin`. Then start the terminal UI or the GPU
desktop window with zero flags; an optional positional path picks the project
folder (the current folder by default):

```sh
task install
entaxis-chat                # terminal UI, current folder
entaxis-chat /path/to/project
entaxis-window              # GPU desktop window, current folder
entaxis-window /path/to/project
```

On first launch the client reads the routing and sandbox contracts from sibling
checkouts (`systems` and `work`). It reads their Git objects directly and does
not change either checkout. A managed worktree uses the siblings of its primary
checkout. To point at another location, pass `ROOT=/path/to/collection`, or
name the checkouts explicitly with `SYSTEMS_REPO` and `WORK_REPO`.

From a checkout, `task tui` and `task gpu` open the same clients without
installing (`task tui WORKSPACE=/path/to/project` and
`task gpu WORKSPACE=/path/to/agent-worktree` choose a project). The GPU build
adds the Cargo feature `gpu`, and `task agents:gpu` starts on the agent
overview. The terminal and the window share the same generated screen,
conversation and session navigation, so menus, labels, layout, Markdown
rendering and controls match.

A prebuilt copy started outside a checkout opens without workspace tools; pass
it a path to choose a project. From a checkout, the workspace defaults to that
checkout.

Useful extras:

- `task tui -- --print` shows the initial screen without sending a prompt.
- `task tui:vendors` tests installed Codex and Claude Code clients against a
  temporary loopback server, with no provider account.
- `task gpu:gallery` draws the pages as pictures into `build/gallery` without
  opening a window (needs a GPU).

## Try it offline, with no credentials

Two previews run entirely locally:

```sh
task tui:preview
task gpu:preview
```

Each opens a temporary sample workspace using a `preview` model that returns a
fixed example for any prompt. Ask what is in `sample.txt` to try the editor,
Markdown rendering and a sandboxed file read. Only the sample route is exposed
in this mode.

You can also run the recorded order example, which prints one JSON line per
session step and needs no provider:

```sh
task demo
```

## Chat basics

1. Type a question. **Enter** sends it.
2. **Ctrl+J** adds a line to the draft.
3. **Esc** asks the agent to cancel while it is busy. A cancelled turn adds
   nothing to the conversation.
4. Paste inserts text without sending it.
5. **Up** and **Down** recall earlier prompts when a menu is not open.

A turn that ends with an error stays in the conversation: your next prompt
carries the error and the tools that ran, so you can ask what went wrong.

A refused tool call shows its target and the reason. Nothing runs; the agent
receives the reason and tries again, up to three times in one turn. Each try is
charged. Replies appear as Markdown: headings, nested and numbered lists, task
lists, tables, quotes, notes such as `> [!WARNING]`, links, rules and colored
code. A table too wide for the terminal becomes one labelled line per cell. In
the window, **Copy** on a code card copies its source, and clicking a web link
opens the browser after the pointer has shown its address. The transcript never
runs terminal commands from an answer.

Chat history lasts for the process. For a run that persists on disk, see
[Use the persistent recorded coding run](#use-the-persistent-recorded-coding-run).

## Choose an agent and a model

1. Type `/agent` and press Enter, then pick **Native**, **Codex** or **Claude
   Code** and confirm a compatible route.
   - **Native** runs the Entaxis session.
   - **Codex** and **Claude Code** use the programs installed on your machine;
     each needs a compatible route in the model gateway.
2. Use `/model` to change the route. The name in the header is a gateway alias,
   which maps to a model and one or more upstreams.
3. Changing the agent or the route starts a **fresh conversation**, so a
   different model never inherits the previous conversation by accident.

Type `/` to open the command menu. Up/Down highlight a match, **Tab** fills the
composer without running the command, **Enter** applies the selection, and
**Esc** closes the menu. For example, type `/mo` and press Tab to list model
aliases compatible with the current agent; type the start of an alias and press
Tab again to complete the name.

These commands are available while idle:

| Command | Effect |
| --- | --- |
| `/agent` | Choose Native, Codex or Claude Code |
| `/model` | Choose a model route (gateway alias) |
| `/theme` | Change the color theme |
| `/usage` | Show spending |
| `/reset` | Clear the conversation but keep spending |
| `/changes` | List the workspace changes made in this chat |
| `/export` | Write a JSON trace of this chat to the state folder |
| `/quit` | Leave the terminal |
| `/agents` | Same as the agent overview (Ctrl+O) |
| `/new` | Same as a new chat (Ctrl+N) |
| `/stats` | Same as the activity panel (Ctrl+T) |
| `/mcp` | List MCP servers and their allowed tools |
| `/sh <cmd>` | Run a confined shell command in the workspace (`bwrap`, secrets masked) |
| `/context [kib\|off]` | Show, set (`>= 16` KiB), or clear the Spec-governed context cap |

MCP servers are configured in `~/.config/entaxis/agents/mcp.json`; `--mcp-list` prints each server's status and allowlisted tools, and `--mcp-call <SERVER> <TOOL> [JSON]` invokes one tool.

## Review edits and run checks yourself

Open an installed client against a Git worktree. When Native can propose edits,
the footer shows `ask before changes`. A checkout that contains the running tool
stays read-only, so edits cannot replace the tool carrying them out: use an
installed copy outside the target, or select a different worktree.

- Reads run without a prompt.
- Native can propose creating a file or replacing one exact match. Scroll to
  review the quoted lines.
- **Ctrl+Y** allows only that action. The window also shows **Allow once** beside
  the editor.
- **Ctrl+X** denies it and tells the model why. The window shows **Deny**.
- **Esc** cancels the turn. Opening another conversation leaves the decision
  with its original chat.

When Native has write access, it is offered `run_check` to run one named
project check directly in the project folder with a 600 second limit and
bounded output (the last 16 KiB). Where an older chat shows the old refusal,
the command still stands below its row so you can run it yourself:

- `check`: `task check`
- `test`: `task test`
- `build`: `task build`
- `validate`: `spec check`

Modes:

```sh
task tui WORKSPACE=/path/to/project
task gpu WORKSPACE=/path/to/project -- --read-only
```

- `--read-only` offers only the read tools.
- Piped input and one-shot `-p` requests default to read-only.
- `--write` grants Native the change tools without an interactive approval in
  those two modes.
- Vendor agents (Codex, Claude Code) stay read-only.

## Read earlier messages

- Mouse wheel, or drag the scrollbar beside the transcript.
- **Page Up** / **Page Down** move by the visible height of the transcript.
- **Ctrl+Home** jumps to the first message.
- **Ctrl+End** returns to the latest message and follows the reply as it arrives.
- **Home** / **End** move the cursor in the draft; the editor stays in place
  while you scroll.
- In terminals that capture the mouse, hold **Shift** to select text with the
  terminal's own controls.

## Change the theme

Press **F4** or enter `/theme`. Move through the choices to preview the colors;
**Esc** restores the previous theme and **Enter** saves the selection for all
chats, the agent overview and activity panels.

| Choice | Result |
| --- | --- |
| `/theme terminal` | The terminal's own background |
| `/theme dark` | A dark surface |
| `/theme warm` | A warm dark surface |
| `/theme light` | A light surface |
| `/theme mono` | Colors off |

The saved choice is kept in `$XDG_STATE_HOME/entaxis/agents/theme`, normally
`~/.local/state/entaxis/agents/theme`.

The window uses a dark blue background for `terminal`, and the terminal honors
`NO_COLOR`; select `mono` for a monochrome window. Zoom in the window with
**Ctrl+wheel** or **Ctrl+plus** / **Ctrl+minus**; **Ctrl+0** restores the default
size. The window draws frames only while something moves, and fewer when it has
no focus. To keep every shape at rest:

```sh
ENTAXIS_MOTION=off task gpu
```

## Work with several agents

The client keeps several conversations open. Start the overview with
`task agents`, or press **Ctrl+O** in a chat.

- The overview lists each session's first prompt, agent, model, latest activity
  and cost, and adds up charges across sessions.
- Arrow keys move the selection, **Enter** opens a session, **Esc** returns to
  the previous chat.
- Press **n** to create a conversation from the selected agent and model, or
  **x** to cancel its current turn.
- Exit with **q** in the overview, after running requests have settled.
- **F3** opens the overview, and **F2** toggles activity.

**Ctrl+N** opens a new chat even while a reply is streaming. Choose `/agent` or
`/model` there to use a different backend. A new chat shares the selected
workspace, but each chat has its own history, draft, scroll position and budget.
An unread marker shows when a reply finished in the background.

## Inspect a turn

Press **Ctrl+T** to show or hide the activity panel, including during a reply.

- Wide terminals show events, the first visible text time, model calls, tools,
  usage and the budget reservation beside the chat.
- Narrow terminals show a shorter summary above the input.
- Bars compare the duration of the last 20 prompts in this chat.
- Token counts come from the gateway when usage arrives; time to first text is
  available for streamed responses. Timings use the local clock and include
  gateway latency.

For later analysis, `--trace <PATH>` writes a JSON trace of a headless `-p`
run to that path, and `--trace-report <PATHS...>` prints run, exchange, tool
call, refusal, workspace change and spend totals per model for one or more
trace files or directories, then exits.

### Parallel workers

For headless parallel workers, five flags orchestrate status, batches and
notifications:

- `--status <PATH>` keeps a live JSON status of one headless `-p` worker at
  that path while it runs. Each update is written atomically (temp file,
  fsync, rename) with mode `0600`, so a poller never reads a partial file.
- `--status-report <PATHS...>` accepts status files or directories (each
  directory contributes its `*.status.json` files in name order), prints one
  Spec-formatted line per worker — phase, turn, tool and change counts, spend
  and active tool — then exits.
- `entaxis-chat --watch <DIR>` draws a live batch dashboard for the
  `*.status.json` files in a status directory, refreshing every 500 ms until
  every worker has finished. On a terminal it redraws in place; otherwise it
  prints a frame only when it changes.
- `entaxis-chat --bus-send <PEER> <MESSAGE>` notifies another peer on the
  native Unix-socket session bus, with zero JS or Node involved, and
  `entaxis-chat --bus-listen <PEER>` binds a private mode-0600 Unix socket and
  prints incoming JSON-line messages cleanly. Both bypass the default `--gpu`
  and `--workspace` flags.
- `--batch <MANIFEST.json>` runs a Spec-governed parallel batch and prints the
  combined status, trace and git diff reports. Pass `--batch-dry-run` alongside
  `--batch` to validate disjoint path ownership, safe worker names, shared budget
  cap and timeouts and print the execution plan without spawning workers or
  spending tokens. Each worker entry may also set an optional `route` alias to
  override the default gateway route for that worker only, and an optional
  `notify_peer` naming a session-bus peer to notify when that worker finishes. A worker entry may
  also set `require_changes: true` to fail the batch when that worker changes
  no workspace paths (`(no-changes)`), and `verify_check` naming a project check
  task such as `check` or `test` that runs confined in the worker's workspace
  after it finishes; a failing check reports `verify <task>: failed` and fails
  the batch (`verify-failed: <task>`). The dry-run plan shows both as
  `require_changes=true` and `verify=<task>` when set.
  Before spawning any worker it validates
  disjoint path ownership (no two workers may own the same path or one inside
  the other) and the shared budget cap (every worker's budget must be
  positive and their sum must fit `max_budget_cents`); an overlap is refused
  as `batch-paths-overlap` and an over-budget batch as
  `batch-budget-exceeded`. Paths are compared after dropping empty and `.`
  parts and folding `..` away, so `./src//a.rs` is `src/a.rs`; `.`, an empty
  path and a path that climbs out with `..` name the whole workspace and
  overlap every other path. Each worker runs in its own process with its own
  status, trace and log. The manifest may also set an optional
  `max_concurrency` to bound how many workers run simultaneously, and each
  worker (or `--context-kib <KIB>` on the CLI, at least 16) may set an optional
  `context_kib` cap to trigger earlier Spec-governed read pruning. Workers
  default to `context_kib: 128` (~32k tokens) via Spec
  `batchDefaultContextKib()` unless overridden per worker in the manifest.

A compact manifest:

```json
{
  "max_budget_cents": 300,
  "status_dir": "/tmp/workers/status",
  "trace_dir": "/tmp/workers/traces",
  "workers": [
    {"name": "alpha", "workspace": "/tmp/a", "prompt": "Fix the parser",
     "paths": ["src/a.rs"], "budget_cents": 100, "max_turns": 16},
    {"name": "beta", "workspace": "/tmp/b", "prompt": "Update the docs",
     "paths": ["docs"], "budget_cents": 200, "max_turns": 16, "write": true}
  ]
}
```

`write` is optional and defaults to `false` (read-only). Duplicate or blank
worker names, empty worker lists and budget or path violations are refused
before anything starts; a failing worker ends the command with
`batch-worker-failed`.

## Read several files at once

On a compatible Chat Completions route, ask Native to read several files in
parallel, for example: *"Read README.md and AGENTS.md in parallel and compare the
build instructions."* The model decides whether to group the calls.

- A group contains two to eight independent `list_files`, `read_file` or
  `search` calls.
- Native checks the entire group before starting any tool. Each tool runs in its
  own sandbox.
- The next model request includes all results in the order requested, with the
  original call IDs. Activity counts each tool separately; the group uses one
  model turn.

If the next request would exceed the route's input allowance, the gateway keeps
the current prompt and every call with its matching result. It shortens large
read outputs at UTF-8 boundaries and marks each excerpt with
`[output truncated to fit context]`; small results stay intact. If needed it
leaves out the oldest complete prompt and answer pairs for that request. Your
scrollback is unchanged. For details past an excerpt, ask for a smaller line
range or a narrower search.

The gateway checks the serialized request size (including JSON escaping) after
reserving room for the reply, and totals tokens across all model calls for your
prompt in the activity panel. A request that still cannot fit is refused locally
before that call incurs a charge.

## Use the persistent recorded coding run

On Linux, the coding agent works on one recorded task and saves its run on disk:

```sh
task runtime:build
build/bin/coding-agent
```

Press **Tab**, then **Enter**. The agent proposes a fix for a retry rule and
shows the checks. Then ask `Why 404?`. Close it with `/quit`. Start the same
command again to return to the same run.

A local host keeps a run going while terminals attach and detach, and the
recorded coding example has no filesystem tool, provider call, or credential
access: it changes no files.

## Connect the model gateway

Live chat sends prompts to the selected model route. Only the gateway opens
provider credentials; the terminal and window see only public aliases. Keep the
gateway's routing file and the credentials outside any workspace the agents can
read.

Start the gateway in another terminal (both processes use the same local
socket; set `AGENTS_GATEWAY` to an absolute path in **both** to pick a different
one):

```sh
build/bin/agents-gateway --config /path/to/routes.json --check
build/bin/agents-gateway --config /path/to/routes.json
```

`--check` validates configuration without loading credentials. Restart the
gateway after editing its routing file, then reopen `/model` in the client to
refresh the list.

### Model routes

- **Native** can use Chat Completions, Responses and Messages. It streams Chat
  Completions; on other wires the answer appears in one step.
- **Codex** routes need Responses; **Claude Code** routes need Messages.
- A model served on RunPod is an upstream. Choose the protocol the endpoint
  actually serves — a provider name alone does not establish protocol support.
- For a private HTTPS endpoint, set the upstream's `base_url` to the API root
  (no operation, no trailing slash) and `wire` to `chat-completions`,
  `responses` or `messages`.
- For file credentials use `{"kind":"file","path":"/absolute/private/file"}`,
  readable only by the gateway owner.
- Set the route's actual upstream model ID, context and output limits, and rates
  in millionths of a US dollar per million tokens. The gateway uses them to
  bound a turn before sending a prompt; a missing charge can keep a reservation
  open.
- For Codex and Claude Code the gateway previews text as it arrives, then
  releases the validated response to the CLI once usage is known. Cancellation
  suppresses the rest of the preview and waits for that charge. Tool activity
  appears inline.

### Example configuration

This example expects a gateway serving a Responses endpoint under `/v1` on
loopback. Replace the port, model, limits and prices with the gateway operator's
values. The zero rates are for a free local test service. No endpoint starts
when the file is checked.

```json
{
  "version": 1,
  "upstreams": [
    {
      "name": "local",
      "base_url": "http://127.0.0.1:4100/v1",
      "wire": "responses",
      "credential": {"kind": "local"}
    }
  ],
  "routes": [
    {
      "alias": "code",
      "model": "local-code",
      "upstreams": ["local"],
      "context": 131072,
      "output": 4096,
      "limit": 0,
      "prompt_micros_per_million": 0,
      "completion_micros_per_million": 0
    }
  ]
}
```

Add a Messages upstream and a second route for Claude Code. The terminal needs
only the public aliases.

## Command reference

### Task commands

| Command | What it does |
| --- | --- |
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
| `task check` / `task test` | Checking and conformance suites |

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| Enter | Send the prompt |
| Ctrl+J | New line in the draft |
| Esc | Cancel the turn / close a menu / restore theme |
| Tab | Complete a command or alias without running it |
| Up / Down | Recall prompts, or move in a menu |
| Page Up / Page Down | Scroll the transcript by a screen |
| Ctrl+Home / Ctrl+End | Jump to first message / follow the latest |
| Ctrl+Y / Ctrl+X | Allow / deny a proposed edit |
| Ctrl+O or F3 | Agent overview |
| Ctrl+N | New chat |
| Ctrl+T or F2 | Activity panel |
| F4 | Theme picker |
| Ctrl+wheel, Ctrl+plus/minus, Ctrl+0 | Zoom in the window, restore size |
| Shift+wheel | Select text with the terminal's own controls |

## What works today and what is only simulated

**Runs today**

- The session SDK, generated for Go and Rust.
- The coding agent in a Linux terminal, on one recorded task, saving its run on
  disk.
- A local host that keeps a run going while terminals attach and detach.

**Recorded or simulated**

- The model replies and tool results in every demo.
- Model charges, Slack mentions, Jira drafts and thread replies, agent teams
  and resident agents.
- The recorded coding example has no filesystem tool, provider call or
  credential access, and changes no files.

**Requires a configured gateway**

- Terminal chat sends prompts to the selected model route. The recorded example
  remains available without a gateway.

**Only proposed**

- Live integrations with outside services such as Slack and Jira.
- Deployment and automatic tuning.

## For developers

`task build` compiles the session and the SDK from the pinned `entaxis-agent-sdk` package and `sdk/`:

| | Go | Rust |
| --- | --- | --- |
| Library | `build/sdk/go` | `build/sdk/rust` |
| Use it as | local module `spec.local/agents` | Cargo path dependency `agents` |
| Session prefix | `Agents_AgentSession_` | `agents_AgentSession_` |

A session tells your program which model or tool to call next; your program
makes the call and reports the result. A result for the wrong run, turn or tool
is refused, and the refusal has a name. The session makes no calls and holds no
credentials.

The steps in your own program:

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

Keep untrusted data away from this interface: the generated library accepts
names and value maps, ignores unknown top-level arguments and can preserve a
valid enum name as text. Restrict callers to trusted adapters that reject
unknown keys, check the complete schema and construct tagged values.

Further developer documents: [Drive a session](sdk/session.md),
[Native sessions](sdk/README.md), and the wider design in `design/`.

## Troubleshooting

- **The client shows no workspace tools.** A prebuilt copy started outside a
  checkout opens without them. Run from a checkout, or pass `WORKSPACE=…`.
- **Edits cannot be proposed.** The footer does not show `ask before changes`
  when the checkout contains the running tool (it stays read-only), when you
  used `--read-only`, or when the agent is Codex or Claude Code.
- **No model aliases under `/model`.** Check that the gateway is running on the
  same socket (`AGENTS_GATEWAY` must match in both processes), that the routing
  file is valid (`--check`), and reopen `/model` after a gateway restart.
- **A turn is refused locally.** The request could not fit the route's context
  after reserving room for the reply. Ask for a smaller line range or a narrower
  search; no charge is incurred for the refused call.
- **`task tui` cannot read the routing or sandbox contract.** Pass `ROOT=…`, or
  `SYSTEMS_REPO=…` and `WORK_REPO=…`, pointing at checkouts of the two commits
  the task names.
- **The window will not start.** It needs a graphical session and a wgpu adapter;
  use `task tui` on machines without display libraries.
- **`task gpu:gallery` fails.** It needs a GPU. On a headless machine, inspect
  the terminal client instead.
- **Fonts or colors look wrong.** Press F4 or use `/theme mono` (the terminal
  also honors `NO_COLOR`); in the window, restore zoom with **Ctrl+0**.
