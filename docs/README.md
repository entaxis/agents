# Entaxis Agents documentation

Entaxis Agents gives you zero-flag Linux coding clients — the `entaxis-chat`
terminal and the `entaxis-window` GPU window — plus parallel `--batch`
orchestration, Bubblewrap confinement, a local host and a native session bus.

Start here, then open the guide for what you need.

| Guide | What it covers |
| --- | --- |
| [Install and launch](install.md) | Prebuilt binaries from GitHub Releases for Linux x86_64 and macOS (Apple Silicon and Intel), the WSL2 note for Windows, provider API keys and zero-flag launch. |
| [Clients](clients.md) | Using `entaxis-chat` and `entaxis-window`: chat basics, reviewed edits (Ctrl+Y / Ctrl+X), `@path` completion, `Ctrl+F` search, Markdown images, themes, `/sh`, `/context`, `/changes`, `/export`, sub-agents and offline/demo mode. |
| [Parallel batch](batch.md) | `--batch <manifest.json>` orchestration, manifest fields, `--batch-dry-run`, the live `--watch` dashboard with ETA and spend, status and trace reports. |
| [Confinement and MCP](confinement-mcp.md) | Bubblewrap workspace confinement, `agentsd` local host, `/sh` secret masking and the env-isolated MCP stdio client (`/mcp`, `--mcp-list`, `--mcp-call`, allowlists, gateway `extra_tools`). |
| [Session bus and SDK](bus-and-sdk.md) | The native Unix-socket session bus (`--bus-send`, `--bus-listen`, `notify_peer`) and the generated Go and Rust session SDK. |
| [Developing](developing.md) | Building from source, the project checks, the website task and the repository architecture. All `task ...` commands live here. |

The [user guide](user-guide.md) is a short overview of the same material and
links to every page above.

## Deeper reference

- [Terminal chat](../runtime/chat.md): detailed client behaviour and model routes
- [Coding agent and local host](../runtime/README.md): chat, reattach, recovery
- [Native sessions](../sdk/README.md): model routes, budgets and tool grants
- [Drive a session](../sdk/session.md): operations, tools, saved state
- [Coding agent design](../design/README.md): confinement, protocols and previews

The project is in development; demos use recorded model replies unless a
configured gateway is named.
