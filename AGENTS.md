# agents

Read `../org/docs/rules/agent-rules.md` before you work: org's rules book (`org/.model/rules.spec`)
binds every session and sub-agent (`adr-0206`). This file is an orientation map only.

Generate an agent runtime and embeddable SDK from a runnable `systems 2` model with the Entaxis Spec
CLI (`entaxis/agents`).

## Layout

| Path | What |
|---|---|
| `spec/` | `systems 2` session model, scenarios and temporal properties |
| `examples/` | Configured agent and offline tool lookup inputs |
| `runtime/`, `docs/` | Runtime implementation, docs and `docs/agent-reference.md` |

## Docs

- `docs/agent-reference.md` — full layout, runtime/MCP notes and operational reference.

## Commands

Run checks and tests through `slot` (never `slot --local`):

- `slot task check test build` — repository gate.
