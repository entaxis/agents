# Confinement, the local host and MCP

Workspace tools run confined with Bubblewrap (`bwrap`), the coding run is kept
by the `agentsd` local host, and external tools are reached through an
environment-isolated MCP stdio client.

## Bubblewrap workspace confinement

Every workspace tool call runs in its own Bubblewrap sandbox. A sandbox sees
the worker's workspace and the read-only system paths it needs; it cannot read
or write outside the workspace. The same confinement applies to the sandboxed
file read in offline previews, to worker turns in a batch, and to `/sh`.

- Reads (`list_files`, `read_file`, `search`) need no approval.
- A proposed write shows the quoted lines for review; **Ctrl+Y** allows that
  one action and **Ctrl+X** denies it with a reason. A refused call runs
  nothing and shows its target and the reason; the agent may try again, up to
  three times in one turn, and each try is charged.
- A checkout that contains the running tool stays read-only, so an edit cannot
  replace the tool carrying it out. Use an installed copy outside the target,
  or select a different worktree.
- `--read-only` offers only read tools; piped input and one-shot `-p` requests
  default to read-only; `--write` grants change tools without an interactive
  approval in those two modes. Vendor agents (Codex, Claude Code) stay
  read-only.
- Answer text never runs terminal commands.

### `/sh <cmd>` and secret masking

`/sh <cmd>` runs a shell command in the workspace under the same Bubblewrap
confinement. Secrets are masked: credential values are never handed to the
confined shell or written into the transcript or model context, so a command
cannot print a provider key and leak it to the model. Confinement and masking
hold for every command, whether you type it or the model proposes it.

`/sh on` turns on the model-callable `run_shell` tool for the session;
`/sh off` turns it off; `/sh` with no argument shows the current status. The
tool is off by default.

## `agentsd` local host

On Linux, the coding agent works on one recorded task and saves its run on
disk. The `agentsd` local host keeps that run going while terminals attach and
detach: close a terminal, start it again, and you return to the same run.

- The run, its conversation and its checks live in the session state, not in
  the terminal process.
- Attaching again replays the saved run; detaching does not cancel work.
- Recovery tests cover the host's restart and reattach paths (see
  [Developing](developing.md) for the check commands).
- The recorded coding example has no filesystem tool, provider call or
  credential access, and changes no files.

## Env-isolated MCP stdio client

MCP servers are configured in `~/.config/entaxis/agents/mcp.json`. Each server
runs as a stdio subprocess with an isolated environment: only the environment
variables that server is allowed is passed to it, so one server never inherits
the gateway's credentials or another server's settings.

An allowlist names the tools a server may expose. Only allowlisted tools can be
called; anything else is refused before it starts.

In an interactive session, live allowlisted MCP tool calls prompt for
**Ctrl+Y** / **Ctrl+X** approval by default. Set `"auto_approve": true` on the
server in `mcp.json` to allow its calls without a prompt.

In a chat:

- `/mcp` lists the configured servers, their allowed tools, and any `auto_approve` servers.
- `/mcp allow <server> <tool>` adds `<tool>` to `<server>`'s allowlist in `mcp.json`.
- `/mcp auto <server> on|off` toggles `auto_approve` for `<server>` in `mcp.json`.
- `/mcp <server> <tool> [json]` invokes one allowlisted tool directly.

Headless:

- `--mcp-list` prints each server's status and allowlisted tools, then exits.
- `--mcp-call <SERVER> <TOOL> [JSON]` invokes one allowlisted tool with an
  optional JSON argument object and prints the result, then exits.

The gateway can add MCP tools to a route with `extra_tools`, so a model reaches
an allowlisted MCP tool the same way it reaches a built-in tool. The gateway
still holds all provider credentials; neither the clients nor the MCP servers
see them.

## Opt-in confined shell (`--shell` / `run_shell`)

Model-callable `run_shell` is **OFF by default**. `--shell` opts in for a
session, and `/sh on` / `/sh off` toggle it interactively (`/sh` shows the
status). Every model call always requires interactive person approval in the
client: **Ctrl+Y** allows that one command and **Ctrl+X** denies it. There is
no non-interactive approval path.

Each approved command runs behind Bubblewrap (`bwrap`) with home secrets
masked, a 60 s timeout and a 64 KiB output cap. The result carries a
`ShellReceipt` recording the command, exit status, byte count, truncation and
confinement state.

## Opt-in web browsing (`--browse` / `surf`)

Model-callable `surf__*` browsing tools are **OFF by default**. `--browse` opts
in for a session, and `/browse on` / `/browse off` toggle it interactively.
Every model call always requires interactive person approval in the client:
**Ctrl+Y** allows that one action and **Ctrl+X** denies it. Pure URL and action
rules are enforced from the Spec (`surfUrlAllowed` / `surfActionAllowed`).

Each call caps output at 64 KiB with a 30 s timeout. `SURF_TOKEN` stays in
memory only and is never written to the transcript or model context. Abandoned
browser sessions are closed on drop.

See also [Clients](clients.md) for the commands listed in the chat command
menu, and [Developing](developing.md) for the checks that cover confinement.
