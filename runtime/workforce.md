# The program around `Crew`

[`Service`](workforce/service.spec) serves the contracts `Workforce` and
`Supervision` of the [bounded workers](../sdk/peers.md#bounded-workers) as a
program of its own. It keeps the records of `Crew` in a store, so its state
outlives the process. It takes the mode `recorded` only and starts no worker
process. The supervisor reports what happened to a worker.

```sh
spec build --profile workforce --entry service --target Cir/WasiWasm32
entaxis-host-run --bindings bindings.json build/workforce/cir/agents.wasm
```

The bindings need the capability `streamIn` with the listeners `caller` and
`supervisor`, `streamOut` without peers, and `records`.
[`rehearsal-bindings.json`](../cases/rehearsal-bindings.json) is an example with
both listeners on localhost. The program checks no identity: who reaches a
listener may use its entry.

## Limits

The defaults are those of `Crew`: one role `implementer`, one worker at a time.
To set your own roles, limits and number of workers, replace
[`program.spec`](workforce/program.spec) in your build with an instance of your own:

```
systems 2

package workforce;

instance service {
    system: Service;
    params: {capacity: 2, limits: [{role: "implementer", ceiling: 500, duration: 60, writes: true}]};
}
```

A store keeps the limits of its first start. A later build with other limits
still uses the stored ones on that store.

## Requests

Each entry is a TCP stream. A request is one line of JSON, at most 1048576
bytes long. A longer line closes the connection. Each request gets one line of
JSON back, in the order of the requests. An entry serves one connection at a
time, and other connections wait.

| Entry | Request | Answer |
|---|---|---|
| `caller` | `{"start":{"key":"k1","task":{…}}}` | `"done"` |
| `caller` | `{"stop":{"key":"k1"}}` | `"done"` |
| `caller` | `{"running":{}}` | `{"running":["k1"]}` |
| `caller` | `{"result":{"key":"k1"}}` | `{"status":{…}}` |
| `supervisor` | `{"spent":{"key":"k1","used":200}}` | `"done"` |
| `supervisor` | `{"finished":{"key":"k1","reply":{…},"used":300}}` | `"done"` |
| `supervisor` | `{"lost":{"key":"k1"}}` | `"done"` |

A refused operation answers `{"refused":"busy"}` with the name of the refusal in
the contract. A line that is not one of these requests answers
`{"refused":"unreadable"}` and changes nothing. That includes a request with an
unknown member, a wrong type or a missing member.

## Time

A tick is one second of the program's own clock, counted from 1970. `duration`
in a task is a number of seconds. No request carries a time. When a deadline
passes, the program marks the worker as stopping without a request. A deadline
that passed while the program was down counts at the next start.

The program sends no notice to the supervisor. The supervisor learns from
`result` on the entry of the caller that a worker has to stop.

## Values

- An enum member without content is its name as text: `"end":"unknown"`.
- An enum member with content is an object with one member:
  `"value":{"text":"Two files changed."}`.
- An absent value is `null` in an answer. In a request it can be `null` or left out.
- The order of members has no meaning.
- A request uses the same forms, with one exception. The reply `exited` is sent
  as `{"exited":true}`.

## Restart

The program sends an answer after the store has the change. A caller that got no
answer sends the same request again: the same key with the same task starts
nothing twice.

The listeners open some seconds after the start of the process, also after a
restart. A caller has to dial again until then.

```sh
task rehearsal
```

This task runs the program twice on one store, with a caller and a supervisor on
real connections. The second process answers with the result that the first one
stored. The [questions and answers](../cases/workforceRestart.spec) and the
[recorded scenarios](../cases/workforceService.spec) are in `cases/`. The task
needs `entaxis-host-run` on the path and the ports 7541 and 7542.
