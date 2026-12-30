# Clients

Entaxis Agents has two end-user clients that share one Native agent:

- `entaxis-chat` — a terminal client for SSH, WSL2 and quick edits.
- `entaxis-window` — a GPU desktop window (wgpu) with the same chat, plus
  mouse selection, buttons for edits and zoomable text.

Start either one with zero flags from your project folder:

```sh
entaxis-chat .
entaxis-window .
```

Both open in Native mode with the workspace tools of that folder and start the
local gateway automatically when it is not running. They ask before changing
files.

## Chat basics

- Type a prompt and press **Enter** to send. **Ctrl+J** starts a new line in a
  longer prompt. **Up/Down** recalls earlier prompts.
- **Ctrl+C** clears the draft; another **Ctrl+C** quits. **Esc** cancels a
  running reply. Pasted text is shown without being sent by itself.
- Errors stay in the chat and the plan stays editable. A refused tool call
  names the target and the reason; the agent reads the refusal and may try
  again.
- Replies render Markdown, including headings, lists, tables and code blocks.
  In the window, code blocks have a Copy button and links open in your browser.
- Markdown images are shown as their alt text and path rather than drawn inline.
- The transcript never runs commands. Only the tools of the agent can act, and
  edits are reviewed (below).
- The agent reads trusted project context such as `AGENTS.md`. Keep secrets out
  of workspaces.

### Agents, models and commands

Type `/` to open the command menu and **Tab** to complete commands and paths.

| Command | Effect |
| --- | --- |
| `/agent` | Choose the agent: Native, Codex or Claude Code. Other harnesses run read-only. |
| `/model` | Choose a model from the routes for the current agent. Changing agent or model starts a fresh conversation. |
| `/theme` | Open the theme picker (also **F4**). |
| `/usage` | Show usage for this conversation. |
| `/stats` | Show session statistics. |
| `/reset` | Reset the conversation. |
| `/agents` | List conversations; `/new` starts another. |
| `/changes` | List the workspace files changed in this chat, with added and removed lines. |
| `/export` | Write a JSON trace of this chat to the state folder and print its path. |
| `/context [kib\|off]` | Show or set the context cap. The cap is at least 16 KiB; `off` removes it. The batch default is 128 KiB. |
| `/sh` | Show whether the model-callable shell tool is on or off. |
| `/sh on` / `/sh off` | Turn the model-callable `run_shell` tool on or off for this chat. Off by default; `--shell` opts in at startup. |
| `/sh <cmd>` | Run a confined shell command yourself in the workspace (Bubblewrap), with secrets masked in the output. |
| `/workspace [path]` | Show or attach/switch a git workspace live (alias `/cd [path]`). |
| `/browse <url>` | Fetch an `http(s)` page as Markdown via Entaxis `surf`, or drive a stateful `surf-agent` session (`/browse open\|go\|look\|follow\|fill\|pick\|press\|back\|forward\|log\|close`; alias `/surf`). |
| `/mcp` | Show the MCP servers and tools of this session (see [Confinement and MCP](confinement-mcp.md)). |
| `/quit` | Leave the client. |

## Reviewed edits

A footer shows `ask before changes` while the agent is in review mode.

- **Ctrl+Y** allows a change. You can allow all changes in the turn or in the
  named files; the prompt says what each choice covers.
- **Ctrl+X** refuses it. The agent reads that you refused and can propose
  something else. **Esc** cancels the whole turn.
- A model-proposed `run_shell` command always asks for approval: **Ctrl+Y**
  allows that one command and **Ctrl+X** denies it. It is available only after
  `--shell` or `/sh on`, and runs behind Bubblewrap (`bwrap`) with home secrets
  masked, a 60 s timeout and a 64 KiB output cap.
- Reads, outlines and searches do not ask for approval.
- The window shows the same choices as buttons.
- A change that runs the project's checks stays in a read-only checkout while
  it runs. Checks are named `check`, `test`, `build` or `validate`, run in the
  project folder, stop after 600 seconds and keep at most 16 KiB of output.
- Read-only modes still work for questions: non-interactive and piped prompts
  are read-only for Native, and Codex and Claude Code run read-only unless a
  session grants writes. Use `--read-only` or `--write` to pick the mode when
  starting a client.

## Paths, search and display

- **`--browse-url <URL>`** fetches one `http(s)` page headlessly and prints it as
  Markdown via `surf`, then exits (one-shot; use `/browse` in a chat for an
  interactive session).
- **`@path` completion:** type `@` in the prompt to complete a path from the
  workspace. `@path` adds that file to the prompt, for example
  `@README.md — explain its build steps`. Git-ignored files and secrets are
  never included.
- **Ctrl+F** finds text in the window. **Esc** closes the find prompt.
- **Themes:** press **F4** or run `/theme`. **Enter** saves the choice and
  **Esc** closes the picker. The window renders the terminal theme in dark
  blue, and the terminal honors `NO_COLOR`. Zoom the window with **Ctrl+wheel**,
  **Ctrl+plus**, **Ctrl+minus** and **Ctrl+0**.
- Long replies can be read in pages or scrolled as described in the
  [terminal chat reference](../runtime/chat.md).

## Sub-agents

Native can hand parts of a large question to sub-agents with one `delegate`
call. Each sub-agent starts with its own instruction and an empty history, so
what it reads stays with it and the main chat receives only its answer. Ask for
it, for example: "Write the user guide of this project. List the files, then
let one sub-agent write each section."

- A row in the chat shows each sub-agent's title, state, model calls, tokens
  and whether it is reading or editing. Selecting the row opens its page; the
  activity panel lists sub-agents too.
- A sub-agent has the workspace, model route and rights of its chat. If two
  edits touch one file, they are ordered. A question that needs your decision
  names the sub-agent that asked (`asked by sub-agent 2, Guide`) and the others
  continue meanwhile.
- Limits: a prompt has one hour, also while a question waits for you; a
  sub-agent cannot start further sub-agents; the call share of the budget is
  reserved for sub-agents.
- When a sub-agent fails, the chat says why, which files it changed and what it
  returned.
- Only the terminal client and the window offer sub-agents, because only they
  can show the rows and ask you questions.

## Offline and demo mode

The repository build contains an offline demo of the editor, rendering and a
sandboxed file read that uses recorded model replies — no network or API key is
needed. That mode is part of the development preview, so its commands live in
[Developing](developing.md). End-user clients start the local gateway and use
your configured provider key.

## Next steps

- [Parallel batch](batch.md) — run workers from a manifest.
- [Confinement and MCP](confinement-mcp.md) — sandbox and tool servers.
- [Session bus and SDK](bus-and-sdk.md) — talk to or script a session.
