# Changelog

All notable changes to Entaxis Agents are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.5] - 2026-12-30

- Added live **inline SVG rendering** (`resvg`) and a **20 FPS SMIL `<animate>` /
  `<animateTransform>` frame animator** directly inside the `entaxis` GPU window.
- Auto-enabled approval-gated `surf__*` web browsing in interactive sessions when
  `surf` is installed, enabled workspace-free `surf` browsing when launched from `~`,
  added `surf__pick` for dropdowns/checkboxes, and clarified SVG vs `surf__*` system guidance.
- Guarded `/sh on` in read-only sessions (preventing `invalid-grant`) and unlocked
  write mode when attaching a writable repo via `/workspace <path>`.
- Populated real per-worker token totals from trace JSON in `summary_json` receipts
  and updated `UI_REV` to `entaxis-ui@dd8d450d`.

## [0.3.4] - 2026-12-30

- Hardened Entaxis `surf` browsing: env-isolated subprocesses (`apply_isolated_env`),
  30s bounded timeout (`wait_with_timeout`), leak-free `SurfSession::Drop` cleanup,
  headless `--browse-url <URL>` flag (bypassing default GPU/workspace flags), and
  end-to-end denied + approved `surf__*` integration tests.
- Fixed `--batch` changed-path auditing with `git status --porcelain --untracked-files=all`
  so new files inside newly created directories are audited by exact path.
- Bumped **Spec `0.4.9`** (`e037dfa4`), made macOS jobs non-blocking in
  `.github/workflows/release.yml`, and updated docs to lead with `entaxis` / `entaxis-tui`.

## [0.3.3] - 2026-12-30

- Added Spec-governed web browsing backed by **Entaxis `surf`** (`/browse <url>`,
  stateful `/browse open|go|look|follow|fill|pick|press|back|forward|log|close`,
  and opt-in model-callable `--browse` / `/browse on|off` with `Ctrl+Y`/`Ctrl+X` approval).
- Added clean primary client names **`entaxis`** (GPU app, or `--tui` for terminal)
  and **`entaxis-tui`** (backwards-compatible with `entaxis-window` / `entaxis-chat`).
- Added shared `/workspace [path]` (alias `/cd [path]`) command and clean launch
  from outside a git repository (walking up subdirectories or opening in chat mode).
- Bumped **Spec `0.4.8`** (`f316ae3d`), added built-in `◐` light/dark theme toggle
  in `entaxis-ui` (`b508e9f`), added `--retry-failed` CLI override, and cached
  `spec-cli` in `.github/workflows/release.yml`.

## [0.3.2] - 2026-12-29

- Pinned **Spec 0.4.6** (`3cbeaf50`) and **Entaxis UI** (`dd8bfb6`) with editorial
  `ui-web` masthead, 3-column ruled proof cards, light/dark Entaxis brand tokens,
  strict all-links verification, and automated GitHub Pages deployment
  (`https://entaxis.github.io/agents/`).
- Fixed `--batch` worker spawning to pass `--model <route>` (was `--route`),
  added `default_route` / `default_write` on `BatchManifest`, `--summary-json`
  on `--from-work`, and regression test `batch_worker_route_uses_model_flag`.
- Added interactive `/mcp allow <server> <tool>`, `/mcp auto <server> on|off`,
  `/mcp ` Tab-completions, and `auto_approve` reporting in `/mcp` status.
- Switched `.github/workflows/release.yml` and `pages.yml` to scoped
  `entaxis-bot` GitHub App tokens (`actions/create-github-app-token@v1`).

## [0.3.1] - 2026-12-29

- Pure Spec `ui-web` 8-page website (`website/*.spec`, `UI_REV 6ba8ff1`,
  `Role.Markdown`, Entaxis brand overlay + SVG logo/favicon + link verification)
  replacing `runtime/examples/build_website.rs` and `website/styles.css`.
- Tab-completions for `/sh on`, `/sh off`, and `/context off` in
  `tui/native/repl.spec`.
- Optional atomic mode-`0600` `summary_json` receipt on `BatchManifest`.
- Trimmed unused `pulldown-cmark` `html` feature and synced `tui/screen/.spec`
  to `UI_REV 6ba8ff1`.

## [0.3.0] - 2026-12-29

### Added

- Live allowlisted MCP tool calls in the Native turn loop:
  `Content::ExtraCall`, `Request.extra_history` and
  `McpBroker::execute_call`. Interactive sessions approve each call with
  **Ctrl+Y** / **Ctrl+X**; a server can opt out with `"auto_approve": true`.
- Confined `run_shell` wired end-to-end as an opt-in: `--shell` CLI flag,
  interactive `/sh on|off` live toggle, Bubblewrap secret masking, 60 s
  timeout, 64 KiB output cap and a `ShellReceipt`.
- Spec `v0.4.5` (`ea2b7239`) upgrade, 499/499 green Spec scenarios, batch
  `retry_failed` single-retry recovery, and `task lint:names` (`--max 0`, 0%
  riddle names across all 532 Rust tests and 481 `.spec` scenarios).

## [0.2.0]

### Added

- `--from-work` lets the coding clients start a run from a work checkout,
  and emits structured per-item telemetry receipts describing the outcome
  of each item.
- Opt-in `--shell` and the `Tool.run_shell` tool. When a model calls the
  tool, the TUI displays an approval card before execution, and each call
  produces a `ShellReceipt`.
- `McpBroker::extra_tools()` registers additional MCP tools, and
  `McpBroker::execute_call()` dispatches tool calls through the broker.
- A multi-page, mobile-responsive documentation website generated from
  `docs/*.md`, with its stylesheet in the external `website/styles.css`.
- macOS portability fixes, a `.github/workflows/release.yml` release
  workflow, and `scripts/install.sh` for installing prebuilt binaries.
- Spec `0.4.4`, shrinking the generated `libagents.rlib` by 0.9 MB.
- `task lint:names`, a test-naming hygiene ratchet for the test suite.

### Changed

- Documentation is now published as a multi-page site rather than a single
  page.
- Release builds for Linux and macOS are produced by the new workflow.

## [0.1.0]

### Added

- Initial release of the zero-flag `entaxis-chat` terminal client and
  `entaxis-window` GPU window.
- `--batch` for parallel orchestration, with the live `--watch` dashboard
  showing run progress.
- Bubblewrap confinement for agent commands.
- MCP stdio client for connecting Model Context Protocol servers over
  standard input and output.
- Native `--bus-send` and `--bus-listen` commands for the session bus.

[0.3.0]: https://github.com/entaxis/agents/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/entaxis/agents/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/entaxis/agents/releases/tag/v0.1.0
