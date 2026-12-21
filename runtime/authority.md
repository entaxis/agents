# Bind model and tool access

Run `task access` for 18 recorded cases. Run `task authority:build`
to generate the [private owner](authority/gate.spec) in Go and Rust under
`build/authority`. It composes the [same two-turn loop](../sdk/bindings.md)
as the public SDK. The SDK, demo, CLI, terminal and background services
exclude this owner. An operator embeds it in a separate trusted process.

## Declare two references

Choose a policy, one eligible model endpoint and one read grant. The
[example](../cases/access.spec) pins a support role, a model provider
and one issue or order. The sources are separate.

- The model uses an OS keychain reference at generation 11.
- The tool uses a protected mounted reference at generation 23.
- Both expire at instant 30. The numbers are local to the fixture.

Call `refs.bind` once before starting the worker. Supply both references
as `Secret` inputs alongside the store, generation and expiry. Empty or
identical references fail. A reference identifies a connection in the
operator's installation. Keep its canonical spelling stable. Register
only connections with independent, least-privilege credentials. Different
paths alone cannot prove that the underlying identities differ.

Keep real references out of source, scenarios, CLI arguments and
environment variables. Only the trusted connector can read the referenced
credential. Supply only references here. Model API keys and tool tokens stay with
the connector.
The [recordings](../cases/access.json) use invented paths. Do not edit
them to point at a real connection. A reference is a direct scalar input
of the owner. It never travels in a delivery event or payload.
Four groups replay the same 195 inputs in order. Each group has its own
generated entry point to bound the native stack. The checks compare every
input and output to the full trace. Only the step numbers restart.

## Use the private owner

1. Bind the pair and call `open` on the private owner to start the
   [controller](../sdk/README.md#drive-it-from-a-trusted-host). A verbatim
   reference in the model ID, provider ID, instructions or prompt fails
   before submission.
   Call `reserve` on this owner with the turn and the current time. It
   offers only the pinned endpoint to the native controller. If the
   budget cannot cover the offer, the controller returns `no-route`
   without a hold. Revoke the run. A worker sees only projected tools
   and sanitized results. The owner keeps child operations, secret
   comparisons and raw state private.
2. Before sending, check the connection again. Supply `send` with its
   current reference and an authenticated `Attestation`. It pins the
   full attempt, purpose, source, status and time. Only an exact match
   with a connected source can prepare and submit that operation.
3. Persist the public intent and the host's decision before delivery.
   Route only `ChatRequested.chat` or the projected issue or order
   number. Settle the original model charge even after cancellation.
4. Before releasing data, recheck the same authority. Use `completion`
   for a projected model answer or tool request and `result` for a typed
   read receipt. The connector must filter credentials and sensitive
   material before decoding a result for this interface. The owner
   also rejects a verbatim reference inside an answer or call ID.
5. To cancel a run or withdraw a connection, call `revoke`. The owner
   also stops the run on a changed binding, an unavailable source or a
   mismatched path for the pending attempt. Stale time and unrelated
   attempts are refused. Rebind in a fresh owner after rotation.

The registration listens to the native session's `Stopped` and `Completed`
events. It clears both private references and their source metadata in the
same transition, including when a trusted controller cancels directly. A
sent model request keeps its original budget hold until the first matching
bill settles. A late reply cannot reach the worker. The recorded operator
cancellation holds six units, settles four, then refuses a second bill.

The owner is ephemeral. Never save its raw world in an agent checkpoint.
A masked value is unsuitable for restore. After failure reconcile the
original attempt and any outstanding charge before starting fresh work.

## Limits

The [Connectors proxy](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/specs/domains/connectors/proxy-process.spec#L299-L321)
owns the backend reference. Its [keychain cache](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/docs/api.md#L97-L114)
can outlive a rotation. A cached connection status alone cannot attest
freshness. Fail closed without an authoritative generation and revocation
signal. The profile neither resolves a reference nor contacts a provider.
Its private inputs and connection observations are synthetic. Live use
also requires the [isolation and provider checks](../design/isolation.md#what-to-verify).
