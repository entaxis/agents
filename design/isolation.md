# Confined execution and private bindings

[Product map](README.md) · [Native loop](runtime.md#openrouter-in-the-native-loop) · [Tool declarations](tools.md)

**Target guarantee.** The agent can request `issue_status(42)` and
receive `open`. It cannot inspect the host environment, read a key,
choose a credential, fetch an arbitrary URL or see the authenticated
exchange. The same rule applies to the agent's model connection.

This is a design requirement. The preview exercises simulated file
checks and public messages. It provides no process isolation or live
credential handling.

## Who sees what

```mermaid
flowchart TB
    subgraph Worker["Confined worker"]
      A["Agent · harness · child processes"]
    end
    A -->|"prompt + public tools"| R["Run host · admission and limits"]
    A -->|"tool name + typed args"| R
    R -->|"model alias"| G["Model gateway"]
    R -->|"approved operation"| T["Tool broker"]
    G -->|"model binding"| P["Trusted outbound proxy"]
    T -->|"tool binding"| P
    P --- K["Scoped secret store"]
    P -->|"fixed model destination"| M["OpenRouter"]
    P -->|"fixed tool destination"| S["Issue service"]
    R -->|"checked reply"| A
```

The proxy is a trust boundary. Model and tool operations use separate
identities, grants and credential namespaces. A model caller cannot resolve
a tool credential. A tool cannot choose the model route. Only the trusted
outbound provider can resolve its specific credential and put it on the
authorized request. The remote service necessarily receives its own
authentication material.

[Connectors' outbound proxy](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/README.md#L3-L15) already owns
credential injection, connection selection and audit. Reuse that boundary.
It requires a provider operation for OpenRouter. The preview has no such
live operation. Keep workflow approval upstream of any connector write.
[Slack intake](connectors.md#bring-up-a-slack-source) adds two separate
bindings, an app credential for the socket and a bot identity for replies.
The temporary socket URL stays with the trusted connector.

## Declare by reference

The [private owner](../runtime/authority.md) binds two `Secret` references
in a separate build profile. `task access` compares them with synthetic
observations before each send and before accepting results. Its recorded
responses exercise policy only. The connector owns storage and resolution.

The deployment owner pairs a public operation with a **private** binding.
Illustrative records follow. The paths are invented logical names. They
are neither key values nor a proposed command line.

```text
Public contract                  Trusted deployment only
model alias  code                provider  OpenRouter / chat completions
                                 secret    models/openrouter/inference

issue_status(issue: IssueNumber) connector jira / issues.show
  -> open | closed               secret    tools/issues/reader
                                 project   selected by workspace policy
```

The operator selects a secret path **when binding the tool**. Only the
private deployment record contains the path. Separate it physically from
agent-readable specs, repository files, generated SDKs and run records.
The executable definition pins the operation, permitted resource subset,
request mapping, output fields, audience and revision. A model supplies
none of the private columns. A path is bound to the tenant, purpose and
specific destination, with no interpolation from arguments.

- On a workstation the trusted connector can use an OS keychain reference.
  Its account and IPC endpoint stay outside the worker. A missing, locked
  or revoked key produces `credential-unavailable`. Reconnection is an
  operator action outside the conversation.
- For a deployed Spec service, preserve [ADR-0028](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L934-L954).
  If a trusted provider needs a deployed binding secret, mount the protected
  file only in that provider. No command line or environment value carries
  a credential. The worker gets no secret mount.
- Resolve authorization again on use and after resume. Reject a changed
  destination or broader revision. Support revocation without copying
  secrets into a checkpoint, trace, error, model message or tool response.

## Before each run

1. **Compute the ceiling.** Pin the profile, tool contracts, workspace
   revision and system identity. A child can narrow its parent's
   delegable grants. Check every deployment grant against the inherited
   `confine` limits. Omitted grant fields confer nothing, even where a
   source default is permissive. Refuse an overbroad grant.
2. **Allocate isolation.** Give the worker its own read-only input snapshot
   and disposable output area. Exclude host home, credential files, private
   configuration, repository metadata containing credentials, sibling
   workspaces, host process information and privileged sockets. A worktree
   separates edits. The host enforces access at the filesystem boundary.
3. **Constrain processes.** Start with no inherited host environment,
   descriptors or service credentials. If a binary requires runtime paths,
   supply sandbox-local constants only. Deny environment inspection as an
   agent tool. Enforce executable, filesystem, network, CPU, memory, process,
   time and disk limits on the entire process tree including hooks, language
   servers, builds, tests and local MCP servers. Clean up descendants on
   stop. Refuse startup if required controls cannot be enforced.
4. **Constrain communication.** Grant only the run's narrow broker channel.
   No ambient outbound network, listeners, host keychain access or generic
   authenticated HTTP. Bind each handle to its calling instance. Map an
   approved request to a fixed service, method and path template. Validate
   destination and transport before adding authorization. Refuse redirects
   outside the binding. Keep upstream tokens out of downstream calls.
5. **Filter both directions.** Admit only selected files and classified
   inputs into the model context. Treat every message, document, patch
   and tool reply as untrusted. Enforce closed input schemas, bounded
   output types and field projections. For a status check return an enum.
   Keep raw headers, bodies, errors, stdout, stderr and tool diagnostics
   out of agent channels. Discard responses that fail the output policy. Log IDs, outcomes and counts only.

These constraints apply outside the harness too. [Claude Code's Bash
sandbox](https://code.claude.com/docs/en/sandboxing) leaves other tools
and local servers to separate controls. [Codex's controls](https://learn.chatgpt.com/docs/agent-approvals-security)
also need verification against the required profile. A harness requiring
a credential visible to its agent, unmediated network access or an
unconfined fallback is ineligible for this profile.

A remote A2A peer or MCP server runs in a different trust domain. Local
confinement controls what we send. Only send the approved subset. Refuse
a task requiring verifiable remote isolation if that evidence is absent.
A capability advertisement alone cannot establish isolation.

## What to verify

[ADR-0148 and ADR-0149](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L3264-L3301) define source
limits and deployment admission. [ADR-0151](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L3322-L3337)
binds each grant and handle to a caller. [ADR-0155](https://github.com/entaxis/org/blob/b6409a12a5c549adc57807cb5a7268111a17e64a/decisions.spec#L3394-L3408)
preserves that identity in replay.

**Executable today.** `task design:confine` runs [PatchWorkspace](preview/confinement.spec).
The inherited input tree stays read-only. Only `work/out/p7` is staged
in the scenario. An out-of-scope read, a source write, a sibling write,
a similar directory name and a parent traversal are refused. A provider
failure leaves the previous staged result intact. No file is touched by
the simulated calls. The [pinned compiler](https://github.com/entaxis/spec/blob/6009fa7354fcb1b0c47319b45a579c6c9bc2c374/docs/systems-n.md#L553-L608)
checks the declarations and simulates file refusals. It refuses both Go and Rust
builds for this file policy, except a program whose scenario answers every call.
Native polling has separate support for
network limits on static instances.

Two more models are searched by `task states`. In [limitSearch.spec](../cases/limitSearch.spec)
a coder and a reviewer inherit one ceiling and narrow it differently. Six
rules hold for their simulated file calls. [hostSearch.spec](../cases/hostSearch.spec)
models what a host must decide for both: whether a grant fits, who owns a
handle, who gets a replayed answer and what a stop ends. Eleven rules hold
in all of its states. Both are models. They start no process, open no file
and enforce nothing.

**Required before a live claim.** Exercise the real host with synthetic
canaries in separate model and tool stores. Verify isolation across two
simultaneous runs, nested agents, a failing child and a resumed run.
Check the denials at the host, including changed filesystem links, foreign
handles, direct network, inherited environment and out-of-scope programs.
Prove the two destinations receive only their own authorization. Inspect
all public requests, results, errors, crash reports, logs, artifacts,
protocol responses and checkpoints for canaries and private paths. Test
rotation, revocation and an upstream echo. Confirm a denied operation
sends no request. These are acceptance criteria for the live bindings.
