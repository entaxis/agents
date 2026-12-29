# agents

Read `../org/docs/rules/agent-rules.md` (`org/.model/rules.spec`, `adr-0206`): it binds every session and sub-agent; this file is only an orientation map. Repo purpose: generate an agent runtime and embeddable SDK from a runnable `systems 2` model with the Entaxis Spec CLI.

## Layout
| Path | What |
|---|---|
| `sdk/` | `systems 2` session, delegation, teams, fleet, support, peers specs and docs |
| `runtime/` | Rust runtime: `runtime/native/*.spec`, local host, workforce specs |
| `tui/` | Terminal UI: coding agent, native parts, recording and screen specs |
| `cases/`, `examples/`, `evals/` | Conformance cases, recorded demos, evaluations |
| `design/`, `docs/`, `website/` | Design notes, user guide, landing specs |

## Commands
- `slot -- task check test build` — repository gate (never `slot --local`).
- `task native:generate:interactive` — fast codegen after edits to `runtime/native/*.spec` or `tui/native/*.spec`.
- `task install:fast` — fast local install.
- `task lint:names` — test-naming hygiene ratchet (`entaxis-work slop-names --max 247`). New tests must use crisp `<subject>_<behavior>` names (`<= 6` words, no leading `a_`/`the_`/`each_` riddle sentences).

## Spec v2
- Stringify `Int` with `str(n)`; integer division is `floor(a / b)`.
- Never name query params `args` or `state` (reserved root names; use `phase`, `items`, ...).
- Annotate lists explicitly (`let xs: List<String> = ...;`) for `[]`, `filter`, `map`, `fold`; never `Any`.
- No duplicate top-level `fn` names in `package live;`.
- `runtime/native/*.spec` modules (`package live`): `batch`, `bus`, `confinement`, `context`, `limits`, `place`, `policy`, `trace`.
