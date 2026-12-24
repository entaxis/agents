# OpenRouter and private tool bindings

Run `task egress`. The [application](../cases/connections.spec) sets one
role, two turns, a policy requiring one provider per attempt and a read grant
for issue 42. It names no key or secret location. The fixture runs the
generated clients and three recorded servers in process.

The first conversation loses a model charge and a tool reply. It finishes
after reconciling both, with one issue read and eight synthetic units spent.
The second cancels after a send. The original charge settles for five units.
No answer is released after cancellation. In the third case the first
charge is four instead of five. The primary provider still fits the
remaining budget for the second turn. The generated client selects it
again. A charge from a different tenant using the same run and turn
does not release the reservation.

## Bind a private reference

Run [`task access`](../runtime/authority.md) to check one model endpoint
and one read grant against separate private references. `task authority:build`
generates that owner outside the SDK. Connectors owns credential lookup.

## What crosses each boundary

1. **Inside the host.** [`NativeLoop`](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/bindings.spec) binds a
   [controller](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/native.spec) to separate model and read services. The
   host supplies the tenant, role, policy, run and authenticated observations.
   The controller selects the route. An atomic link refuses dispatch when
   the private service has no usable binding for that attempt.
2. **To the model provider.** [`OpenRouter`](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/vendors/openrouter/openrouter/router.spec) consumes a
   model binding for the selected offer. Its `ChatCompletions` client
   emits only `Chat`. This record includes the chosen endpoint and model,
   instructions, question, public tools, output bound and previous
   call/result pairs. The provider receives no authority to read a tool.
   Each result references its own function call. The last turn offers
   no tools.
3. **To the tool provider.** [`ReadBroker`](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/broker.spec) consumes a
   separate read binding for the exact resource, actor and revision.
   The `IssueLookup` request contains only an issue number. The
   `OrderLookup` request contains only an order number. The provider
   receives no prompt or model credentials. Only the matching projected
   status can enter the conversation. With an [imported MCP tool](peers.md#import-an-issue-tool-into-a-native-run),
   the MCP client owns the only external delivery.
4. **Back to the host.** The private observer checks the actual route,
   current permission, expiry, attempt, call ID and result schema. Bill
   separately from releasing an answer. Missing evidence keeps the charge
   reserved. A revoked or cancelled send can still settle. A stale tool
   result cannot change the run.

For a prepared attempt, the host may repeat the same binding or supply
a higher generation for the same purpose. Reject older observations and
destination changes. Only the matching run can cancel a prepared request.
A bill must match the complete original binding, including the actor,
policy revision and route. Keep that correlation private. A charge can
settle after cancellation or expiry without disclosing any reply.

The reply must arrive before the offer, policy and binding expire.
A tool grant also covers reuse of its result. Check the original resource
grant when reserving, sending and receiving the next turn, even when
that turn offers no more tools. Cancel an unresolved run if authority
cannot be restored.

Configure the credential references in the
[private provider binding](../design/isolation.md#declare-by-reference).
`Binding` is an observation of availability and purpose. It cannot resolve
a credential. Never publish `prepare`, `bill`, `complete` or a host event
stream as an agent tool. Only give the remote provider its public request.
Keep the authenticated origin, filtering and injection of credentials
inside the trusted connector. Raw provider bytes and diagnostics must
stay outside the generated controller and its checkpoints.

## Contract evidence

The following hand-authored cases are interim. They check a normalized
profile. The fixture values `fixture/assistant`, `fixture/first` and
`fixture/second` name synthetic peers.

- **[Provider routing](https://openrouter.ai/docs/guides/routing/provider-selection)**
  covers endpoint selection, fallback, supported parameters and data
  policies in four cases. `exactEndpoint` refuses a base slug and a
  dynamic model variant. The [three conversations](../cases/egress.json) check
  one exact endpoint in `order` and `only`, `allow_fallbacks=false`,
  `require_parameters=true`, `data_collection=deny` and `zdr=true`.
  Account settings can permit safety retention. The host must independently
  check the policy and actual endpoint before admitting any live data.
- **[Request parameters](https://openrouter.ai/docs/api/reference/parameters)**
  covers tool choice and parallel calls in three cases. `chat`, `cheaper`
  and `otherDomain` each check a serial read followed by a final turn.
  The profile uses `auto` followed by `none` and disables parallel calls.
- **[Tool calling](https://openrouter.ai/docs/guides/features/tool-calling)**
  covers the exchange with tool results in those same three cases. They
  preserve the original call ID, typed arguments and projected status.
  The [recorded recipients](../cases/authorizations.spec) check their
  own input. [Additional cases](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/cases-binding-checks.spec) cover
  purpose, revoked grants, invalid charges and cancellation.

The command compares each input with a fresh process loading the last
checkpoint. `task test` also compares both generated targets at both
optimization levels. These checks cover no HTTP exchange, streaming,
provider authentication, real retention guarantee, external secret
store, charge or sandbox. A live binding requires the generated wire
projection, the Connectors provider and the approved environment,
data policy and cost ceiling. The recorded application has none of them.
