# Entaxis Agents

- Keep the agent protocol, policy, dispatch, invariants and scenarios in
  `spec/session.spec`. Use `systems 2` in every Spec source and the project
  manifest. Keep provider credentials and side effects in the caller.
- The SDK build reads `spec/`. The demo profile also reads `examples/`.
  The JSON fixture supplies external replies. Generate Go and Rust with
  Entaxis Spec. Leave generated products out of version control.
- Flow owns workflow execution and gating. Spec owns checking, simulation,
  lowering and the generated library interface. Report missing capabilities
  to the owning project. Keep the Taskfile limited to invoking the tools
  and moving build inputs and outputs.
- Use a managed worktree based on `origin/main` and the Entaxis bot for
  GitHub. Keep private records and credentials out of the checkout.
- Document plain Task commands. Keep machine-specific build settings
  outside the repository.
- Run `task check test build demo`. The source formatter takes
  `spec examples`. Check the root manifest with `spec check`. The pinned
  formatter treats the manifest's version declaration as a source error.
- When changing the compiler pin in `Taskfile.yml`, repeat the separate CLI
  step and SDK consumer checks in [README.md](README.md). The SDK uses
  `OptLevel.O0` to retain the standalone world and handle constructors.
  Both native executors must agree with the simulated example at O0 and O1.
