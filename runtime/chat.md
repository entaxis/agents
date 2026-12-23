# Terminal chat

The Linux terminal keeps several conversations open. Native runs the Entaxis
session. Codex and Claude Code use their installed programs. Each needs
a compatible route in the model gateway. Changing the agent or route
starts a fresh conversation so a different model never gets the previous
conversation by accident.

## Open the terminal

Run from the Agents repository. On first launch the task reads the
routing contract from Systems `58e39445` and the sandbox contract
from Work `770c932` in sibling repositories. The task reads the Git
objects directly. It does not change either checkout. A managed tree
uses the siblings of its primary checkout. To override that location
pass `ROOT=/path/to/collection` or specify `SYSTEMS_REPO` and
`WORK_REPO`. The two commits may only be available locally.

```sh
task tui
```

By default the terminal can read the Agents checkout. A prebuilt copy
outside a checkout opens without workspace tools. Set
`WORKSPACE=/path/to/git-worktree` to choose a workspace. To build explicitly
from checked out contracts use `task native:build SYSTEMS_REPO=/path/to/systems WORK_REPO=/path/to/work`.
Use `task tui -- --print` to inspect the initial screen without sending
a prompt. `task tui:vendors` tests installed Codex and Claude Code clients
against a temporary loopback server without a provider account.

To try the editor, rendering and a sandboxed file read offline, run
`task tui:preview`. It opens a temporary sample workspace. Ask what is
in `sample.txt`. The `preview` model returns a fixed example for any prompt.
This mode exposes just the sample route.

In another terminal, start the gateway with a private routing file if
one is not running. Both processes use the same local socket. To pick
a different socket, set `AGENTS_GATEWAY` to its absolute path for both.

```sh
build/bin/agents-gateway --config /path/to/routes.json --check
build/bin/agents-gateway --config /path/to/routes.json
```

The check validates configuration without loading credentials. Only the
gateway opens provider credentials. Keep its file and the credentials
outside any workspace the agents can read.

## Choose an agent and model

1. Type `/agent` and press Enter. Choose Native, Codex or Claude Code
   and confirm a compatible route.
2. Use `/model` to change the route. The name in the header is the
   gateway alias. Each alias maps to a model and one or more upstreams.
3. Type a question. Enter sends it. Ctrl+J adds a line. Esc requests
   cancellation while the agent is busy.

Use the arrow keys to navigate a menu and Enter to select. Esc closes
the menu. Page Up and Page Down scroll the conversation. Up and Down
recall previous prompts. Paste inserts text into the draft without
sending it.

`/usage` shows spending. `/reset` clears the conversation and keeps
spending. `/quit` leaves the terminal. The chat history lasts for this
process. For the persistent recorded run see [Local coding run](README.md).

## Work with several agents

Start with `task agents` or press Ctrl+O in a chat. The overview lists
each session's first prompt, agent, model, latest activity and cost.
Arrow keys move the selection. Enter opens it. Esc returns to the
previous chat. Press `n` to create a conversation from the selected
agent and model, or `x` to cancel its current turn.

Ctrl+N opens a new chat even while a reply is streaming. Choose
`/agent` or `/model` there to use a different backend. A new chat
shares the read-only workspace. Each chat has its own history, draft,
scroll position and budget. The overview adds the charges across
sessions. An unread marker indicates a reply finished in the background.
Exit with `q` in the overview after running requests have settled.

## Inspect a turn

Ctrl+T shows or hides activity, including during a reply. Wide terminals
show events, the first visible text time, model calls, tools, usage
and the budget reservation beside the chat. Narrow terminals show
a shorter summary above the input. The bars compare the duration of
the last 20 prompts in this chat. The gateway reports token counts
when usage arrives. Time to first text is available for streamed
responses. Timings use the local clock and include gateway latency.

Use `/agents`, `/new` and `/stats` for the same controls while idle.
F3 opens the overview and F2 toggles activity.

## Model routes

Native can use Chat Completions, Responses and Messages. A Codex route
needs Responses. A Claude Code route needs Messages. A model served on
RunPod is an upstream. Choose the protocol the endpoint serves. For
example, a Chat Completions endpoint can supply a Native route named
`runpod-code`. A provider name alone does not establish protocol support.

For a private HTTPS endpoint, set the upstream's `base_url` to the API
root, without the operation or a trailing slash. Set `wire` to
`chat-completions`, `responses` or `messages`. For file credentials use
`{"kind":"file","path":"/absolute/private/file"}`. Keep that file
readable only by the gateway owner. Set the route's actual upstream model
ID, context and output limits, and rates in millionths of a US dollar per
million tokens. The gateway uses them to bound a turn before it sends a
prompt. A missing charge can keep a reservation open.

Native streams Chat Completions. Its other wires display a complete
answer in one step. For Codex and Claude Code the gateway previews text
as it arrives, then releases the validated response to the CLI once
usage is known. Cancellation suppresses the rest of the preview and
waits for that charge. Tool activity appears inline. The transcript
never runs terminal commands from an answer.

### Example configuration

This example expects a gateway serving a Responses endpoint under
`/v1` on loopback. Replace the port, model, limits and prices with
the gateway operator's values. The zero rates are for a free local
test service. No endpoint starts when the file is checked.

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

Add a Messages upstream and a second route for Claude Code. The
terminal needs only the public aliases. Restart the gateway after
editing its routing file and reopen `/model` to refresh the list.
