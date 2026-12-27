# Entaxis Agents

Read the rules of the organization to the end before you work: `docs/rules/agent-rules.md` of the
private repository https://github.com/entaxis/org, whose checkout stands beside this one as `org`. They
bind every session and every sub-agent here, and a brief to a sub-agent starts with
`docs/rules/wave-brief.md` of the same place.

- The agent protocol, the session, the gateway rules, the inbox, the teams,
  the fleet and the workforce are the package `entaxis-agent-sdk` of the
  repository `systems` (`specs/domains/agentic-sdk`, `worker-orders` and
  `specs/vendors/openrouter`). Change a rule of them there, with its cases.
  `.spec` names the digest of the package and `CATALOG_REV` in `Taskfile.yml`
  its commit: change both together. `task catalog` installs it below `target/`
  from the checkout of `systems` beside this one, or from `SYSTEMS_REPO`. A
  build node has neither: send `target/catalog` along. A direct call of the
  compiler needs `XDG_DATA_HOME=$PWD/target/catalog/<revision>`.
- A system of the package cannot be continued with `extend system`. Declare one
  here with `#[extends(agentic-sdk::X)]`, and replace a part with `#[override]`.
- Use `evals/` for the evaluation suite and its standard measure
  declarations. Use `systems 2` in every Spec source and the project
  manifest. Keep credentials and side effects in the caller.
- Use concrete types throughout. Declare each operation's parameters,
  result and refusal set. Use enums for decisions and records for data.
  Reject untyped fields, arbitrary maps, encoded records in strings and
  unvalidated input. Keep text for prose, file contents and external names.
  Test a wrong result, a foreign run and a repeated effect.
- The SDK build reads the package and `sdk/`. The native controller composes
  the session. Use `cases/` for conformance drivers, outside the SDK. The
  Rust binding of the inbox persists one generated snapshot
  before returning an acknowledgment. Connectors owns the socket.
  Keep private references in `runtime/authority/`. Generate that owner
  with `task authority:build` and check synthetic inputs with `task access`.
  Neither the public SDK nor the local service may load that profile.
  The demo profile reads the package and `examples/`.
  The JSON fixtures supply external replies. Generate Go and Rust with
  Entaxis Spec. Leave generated products out of version control.
- Write pages, simulations, checks and tools as `.spec`. Do not add Python,
  shell, JavaScript or TypeScript files, or script bodies in the Taskfile.
  Report a missing capability to the owning project instead of scripting it.
- Write programs as `.spec`, and as Rust where a binding needs it. This covers
  engines, launchers, supervisors and test helpers. No JavaScript programs,
  `.mjs` included. JSX components of a user interface, as in
  `tui/screen/components`, are fine (the owner, 2026-12-22).
- Keep proposed contracts and simulated inputs in `design/preview/`.
  The project checks them. The SDK and demo exclude them. Never bypass a
  refusal to compile `confine` or present simulation as host enforcement.
  Keep both model and tool credentials, including their locations, outside
  the model and all agent-visible data. Use synthetic inputs for previews.
- Flow owns workflow execution and gating. Spec owns checking, simulation,
  lowering and the generated library interface. Report missing capabilities
  to the owning project. Keep the Taskfile limited to invoking the tools
  and moving build inputs and outputs. Write expectations in typed
  `scenario` blocks. For malformed wire data or compiler results,
  check the observations in `cases/boundaries.spec`. Keep cross-process
  Host assertions in `cases/restart.spec`. Declare native
  comparisons in the `.spec` manifest. `task scenarios` runs the Spec cases.
  Put rules over all states and their small setups in `cases/*Search.spec`.
  `task states` judges them. Add each new system to `SYSTEMS`. Repair a
  broken rule in the model. Do not weaken the rule or shrink the setup.
- `runtime/model` owns the recorded coding setup, progress and host
  observations. The `local` build adds that model to the SDK. Keep Rust
  limited to binding the generated world, storage, strict wire decoding,
  local I/O and tests. Never give raw provider inputs to a generated call.
  The public client must never accept a host observation. Use
  `task runtime:test` for recovery and `task runtime:build` for Linux clients.
- Declare protocol contracts, client and server behavior in systems 2.
  Generate both endpoints with Spec. Do not add a protocol dependency
  or a product-specific generator. Escalate missing writers to Spec.
  Keep local control in `runtime/control`. A public command cannot
  supply a peer identity or a host observation. The persisted model
  covers the package and `runtime/model` independently of the client.
- Keep terminal state in `tui/coding-agent/view.spec`, input editing in
  `editor.spec` and follow-up answers in `chat.spec`. Bind Linux keys and
  rendering here until Host can supply the terminal. Use the same generated
  commands and durable writer for standalone and connected clients. Test both clients on one host and run.
- Free-form terminal chat uses `tui/native/` for the generated conversation,
  menus and layout. The recorded terminal stays separate. Keep provider
  configuration in the gateway. A model selection is a public alias.
  Exercise the real terminal with a synthetic upstream before a live test.
  See [Terminal chat](runtime/chat.md) for the build inputs and controls.
- After a change to the window run `task gpu:test` and `task gpu:gallery`, and
  look at the pictures in `build/gallery`. Both clients read a reply through
  `screen/markdown.rs`: add a block there, then draw it in the terminal and in
  `window/paint/document.rs`. A page at rest must not ask for frames.
- Use a managed worktree based on `origin/main` and the Entaxis bot for
  GitHub. Keep private records and credentials out of the checkout.
- Document plain Task commands. Keep machine-specific build settings
  outside the repository.
- Run `task check test states build demo`. Push in the same command as the
  gate: `<gate> && git push`. The push then needs the exit code of the gate.
  Put no `echo` and no pipe at the end. For design changes also run
  the replay commands listed in [the product design](design/README.md).
  The formatter takes the folders of `PROFILE` in `Taskfile.yml`. Check the manifest
  with `spec check`. The pinned formatter treats the manifest's version
  declaration as a source error.
- When changing the compiler pin or public operations, repeat the
  [CLI checkpoint](sdk/session.md#cli) and the
  [SDK consumer checks](README.md#use-the-sdk-from-go-and-rust). The SDK uses
  `OptLevel.O0` to retain the standalone world and handle constructors.
  Both native executors must agree with every fixture in `task test`
  at O0 and O1. Run `task derive` for session or compiler changes and
  `task derive:run` for changes to the recorded run. A job on a build node ends
  after 1 h, so start `task derive:part PART=1` to `PART=4` there as four jobs,
  each in a tree of its own. Keep
  the suite generated and label hand-authored conformance cases as interim.
- Never write a `Time` or a `Duration` as text with `str` or `to_json` in an
  identity or a digest. The unit of that text belongs to the compiler: at
  1442de23 a time is in milliseconds and a duration in seconds. Divide by a
  named unit and round, as `occurrence` in `fleet.spec` of the package does. Its
  examples hold the stored form of the run ID.
- Before moving `SPEC_REV` past 8675fd76 of Spec, write in the commit message:
  end all open workers before the update, or start the workforce program with
  an empty store. From that revision `to_json` writes a number in an enum
  member as `2` where it wrote `2.0`. `replyDigest` of the workforce
  then differs for an answer sent as `2.0`, and the program refuses the same
  result when it is sent again. Released workers are not affected.
- The observer owns metrics and evidence. Keep scenarios, seeds and
  synthetic safety observations in `cases/`. A selection or a review
  cannot authorize a live trial, a deployment or a provider effect.
- Use `task residency` for the simulated service. Changes to its supervisor,
  persistence or clock also need `task resident` with `entaxis-host-run`
  on the path. For support reservations use `task support durability` and
  `task dispatch` to check recovery across two Host processes.
  For the receive-only worker run `task worker`. For the workforce program run
  `task rehearsal` and `task errand`, and after a change to how it reads or
  writes the files of a place also `task errand:killed`. A change to what a unit
  in `runtime/workforce/units` does also changes `Site` in
  `cases/workforcePlaces.spec` and `errand:units` in `Taskfile.yml`; then run
  `task states` and `task errand:placed`, which needs systemd 254 or newer. Keep
  file-backed demonstrations bounded and synthetic.
- After a change to a unit, the native worker or its sandbox run
  `task native:compile`, then `task place:check place:own place:installed
  place:work confinement:check`. `UNITS` names another folder of units. A machine
  with its libraries in `/usr/lib64` needs a copy with one more line after
  `--ro-bind /usr /usr`:
  `--overlay-src /usr/lib --overlay-src /usr/lib64 --ro-overlay /usr/lib`.
  `runtime/examples/place_check/work.rs` repeats figures of
  `cases/workforceInstall.spec`, so change both together.
- `task test` compiles the Rust crate without the features `gateway`,
  `worker` and `gpu`. For a change to the gateway, native sessions, the
  worker, the tool program or the live terminal also run
  `task native:build native:test gpu:test`, then `task native:host-check`.
  Pass `SYSTEMS_REPO` and `WORK_REPO` as checkouts of the two commits that
  `tui:bootstrap` names. The generated text of Work may go to a build node.
  `native:generate:client` reads only this repository. Run
  `native:generate:routing` and `native:generate:work` again only after a
  change of their commit or of the compiler pin.
- After a change to either live client also run `task drive:check`. Its
  scenarios are in `tui/native/drive.spec` and play a person in the terminal
  and in the window.
- After a change to the recorder or the tool sandbox run `task tests:compile`,
  then `task audio:test sandbox:test` on a machine that runs the clients. The
  sound is virtual. `gpu:gallery` also needs `task tests:compile` first.
- `agents-worker activity <key>` prints what a run did. The file
  `runtime/native/activity.spec` owns its lines and limits. Never add content
  of a message, a file or an argument.
- `outline` names lines as a read does. A new format needs a fixture in
  `runtime/src/tool/outline/tests.rs`.
- A change of the durable model adds its digest at the end of
  `runtime/model/digests.json`. Whoever lands it sets `main` to that digest.
- After a change of a `.spec` file run `task test:sessions states` before the
  push. A new operation needs an input in the `explore` block of its system.
- `task files:check` refuses Python with the rule of a Spec Formats checkout
  in `FORMATS_SOURCE`. It reads a commit, so it cannot run on a build node.
- `delegate` hands parts of the work of a chat to sub-agents. Its rules are in
  `sdk/delegation.spec`. `runtime/src/native/delegate.rs` runs them and
  `tui/coding-agent/native/crew.rs` shows them. Only the two interactive
  clients offer it.
