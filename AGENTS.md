# agents

Read `../org/docs/rules/agent-rules.md` before you work: org's rules book (`org/.model/rules.spec`)
binds every session and sub-agent (`adr-0206`). This file is an orientation map only.

Generate an agent runtime and embeddable SDK from a runnable `systems 2` model with the Entaxis Spec
CLI (`entaxis/agents`).

## Layout

| Path | What |
|---|---|
| `sdk/` | `systems 2` session, delegation, teams, fleet, support and peers specs and docs |
| `runtime/` | Rust runtime: native specs in `runtime/native/`, local host, workforce specs |
| `tui/` | Terminal UI: coding agent, native parts, recording and screen specs |
| `cases/`, `examples/`, `evals/` | Conformance cases, recorded demos and evaluations |
| `design/`, `docs/`, `website/` | Product design notes, the user guide and the landing specs |

## Commands

Run checks and tests through `slot` (never `slot --local`):

- `slot task check test build` — repository gate.

## Spec v2 quick reference (for native/policy/trace specs)

- Stringify `Int` with `str(n)` (no `to_string`).
- Reserved root names: never name a query parameter `args` or `state` (use `phase`, `items`, etc.).
- Explicit list types: annotate `let xs: List<String> = ...;` for `[]`, `filter`, `map`, `fold` so `task check`'s no-`Any` check passes on the first try.
- Domain `.spec` layout in `runtime/native/`: `confinement.spec`, `highlight.spec`, `mcp.spec`, `trace.spec`, `policy.spec` (all in `package live; extend system ModelClient`).
- Avoid duplicate top-level `fn` names in `package live;`.
- Fast codegen when only `runtime/native/*.spec` or `tui/native/*.spec` changed: `task native:generate:interactive`.
