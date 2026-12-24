# The program around `Crew`

[`Service`](workforce/service.spec) serves the contracts `Workforce` and
`Supervision` of the [bounded workers](../sdk/peers.md#bounded-workers) as a
program of its own. It keeps the records of `Crew` in a store, so its state
outlives the process. It starts no worker process. The supervisor reports what
happened to a worker. The default mode is `recorded`. See
[supervised workers](#supervised-workers) for the other one.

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
still uses the stored ones on that store. To change the
limits, start with an empty store.

## Requests

Each entry is a TCP stream. A request is one line of JSON, at most 65536
bytes long on the entry `caller` and 262144 on `supervisor`. A longer line is
dropped and answers `{"refused":"too-long"}`. Each request gets one line of
JSON back, in the order of the requests. An answer has no such limit: `open`
holds the whole task of every open worker. Nine open workers with the longest
line fit in the default memory of the host, 256 MiB. An entry serves one
connection at a time, and other connections wait.

| Entry | Request | Answer |
|---|---|---|
| `caller` | `{"start":{"key":"k1","task":{…}}}` | `"done"` |
| `caller` | `{"stop":{"key":"k1"}}` | `"done"` |
| `caller` | `{"running":{}}` | `{"running":["k1"]}` |
| `caller` | `{"result":{"key":"k1"}}` | `{"status":{…}}` |
| `caller` | `{"release":{"key":"k1"}}` | `"done"` |
| `supervisor` | `{"confined":{"key":"k1","confinement":{…}}}` | `"done"` |
| `supervisor` | `{"spent":{"key":"k1","used":200}}` | `"done"` |
| `supervisor` | `{"finished":{"key":"k1","reply":{…},"used":300}}` | `"done"` |
| `supervisor` | `{"lost":{"key":"k1"}}` | `"done"` |
| `supervisor` | `{"open":{}}` | `{"open":[{…}]}` |

A refused operation answers `{"refused":"busy"}` with the name of the refusal in
the contract. A request of the other entry answers `supervisor-only` or
`caller-only`. A line that is not one of these requests answers
`{"refused":"unreadable"}` and changes nothing. That includes a request with an
unknown member, a wrong type or a missing member.

## Time

A tick is one second of the program's own clock, counted from 1970. `duration`
in a task is a number of seconds. No request carries a time. When a deadline
passes, the program marks the worker as stopping without a request. A deadline
that passed while the program was down counts at the next start.

The program sends no notice to the supervisor. The supervisor asks with `open`.

## Open workers

`open` lists every worker whose end nobody has seen. A worker leaves the list
with `finished`.

```json
{"open":[{"key":"k1","task":{…},"writes":true,"due":1797960000,"used":200,"stop":null,"lost":false,"hazards":[],"bounds":[],"confined":false}]}
```

- `task` is the whole task as it was started.
- `due` is the tick of the deadline, `used` the last reported cost.
- `stop` is `null`, or why the worker has to stop: `caller`, `deadline` or `ceiling`.
- `lost` is true after the supervisor reported `lost`. The worker can still write,
  so it stays in the list until `finished`.
- `hazards` and `bounds` are what its sandbox has to stop and to set. `confined` is
  true after the supervisor has reported such a sandbox. In the mode `recorded`
  the two lists are empty and `confined` is false.

A supervisor compares the list with its own processes. A lost message or its own
restart then costs nothing:

1. A new worker without `stop`: write its key down, then start it.
2. A worker with `stop` whose process runs: stop the process, then send `finished`.
3. A new worker with `stop`: do not start it, send `finished` with `{"exited":true}`.
4. A key that is written down, without a process: send `finished` if the end is
   known, else `lost`. Never start it a second time.

The notes have to outlive the process of the supervisor. `Crew` does not know
whether a worker was started. When a stop and an answer cross, send what you saw:
`Crew` decides by the stop, and the answer is no result.

## Supervised workers

In the mode `supervised` each worker runs in a sandbox that the supervisor
starts. The user of the program names what this sandbox has to do, in the words
of the sandbox:

```
instance service {
    system: Service;
    params: {
        mode: "supervised",
        hazards: [
            "write-outside-root", "read-hidden", "read-unbound", "environment-leak",
            "outlives-parent", "terminal-injection",
        ],
        bounds: ["memory", "processes", "running-time"],
    };
}
```

- `hazards` are what the sandbox has to stop, `bounds` the limits it has to set.
  With one of the two empty, every `start` answers `unavailable`.
- A worker that needs a model cannot name `network-escape` as stopped.

Before the supervisor starts a worker, it reports the sandbox:

```json
{"confined":{"key":"k1","confinement":{"stops":["write-outside-root","read-hidden","read-unbound","environment-leak","outlives-parent","terminal-injection"],"sets":["memory","processes","running-time"]}}}
```

- `"done"`: start the worker.
- `open-hazard` or `unset-limit`: the sandbox does not do all that `open` asks for.
  Do not start the worker. Send `finished` with `{"exited":true}`.
- `stopping`: the worker was told to stop in between. Do not start it.

The program takes no answer from a worker without this report and refuses it as
`unconfined`. When a limit ended the worker, send `finished` with
`{"limited":"memory"}`. The caller then reads `{"limited":"memory"}` as the end. A
limit that the report did not name is refused as `unset-limit`. When the deadline
was already recorded and `open` shows it as `stop`, the caller reads
`{"failed":"timeout"}` instead, whatever limit ended the worker.

A changed `hazards` or `bounds` needs a new store.

The report is the word of the supervisor. The program sees no process and cannot
check it. It enforces no confinement itself. Give a worker no secret in its
environment.

## Release

The program keeps the goal and the result of every worker until the caller
releases it. Read the result, save it, then send `release`:

```json
{"status":{"key":"k1","used":300,"measured":true,"stopping":false,"end":{"released":"completed"}}}
```

This is the answer to `result` after a release. The content cannot be read again.
A second `release` of the same key answers `"done"`. A worker whose end nobody saw
answers `unfinished`.

`held` is the most workers whose content is kept, with those that still run. It is
twice `capacity` if you set none. Below `capacity` or above 40 every `start`
answers `invalid-limit`. At that number a new `start` answers `unreleased` and
stores nothing. Release an ended worker, then send the same start again. A
`start` that repeats a known key is still answered.

50 results of the longest line fit in the default memory of the host, 256 MiB.
Each one makes every request slower, so release early. After a release the store
still keeps a short entry for each key, without the goal and the result.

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

## The native worker

`agents-worker` runs one task of Work in a systemd user unit. `Crew` and the
program above do not use it.

| Command | What it does |
|---|---|
| `probe` | checks the roles, the gateway and the model |
| `start <task.json>` | starts a task and returns |
| `run <task.json>` | starts a task, waits and prints the outcome |
| `running` | prints the keys of the running workers |
| `outcome <key>` | prints the state or the result |
| `activity <key>` | prints what the worker did so far |
| `stop <key>` | stops the worker |

`activity` prints one line of JSON for each event, in order. [Its
specification](native/activity.spec) sets the form and the limits. `at` is the
time in milliseconds since 1970.

```json
{"at":1766480000000,"event":{"run_begun":{"limits":{"cents":100,"deadline":1800,"turns":64},"model":"code"}}}
{"at":1766480000010,"event":{"turn_begun":{"turn":1}}}
{"at":1766480002300,"event":{"remarked":{"turn":1}}}
{"at":1766480002310,"event":{"turn_ended":{"cents":0.0011,"input":91,"output":9,"turn":1}}}
{"at":1766480002320,"event":{"tool_begun":{"call":1,"target":{"path":"src/main.rs"},"tool":"read_file","turn":1}}}
{"at":1766480002480,"event":{"tool_ended":{"call":1,"exit":null,"ok":true,"target":{"path":"src/main.rs"},"tool":"read_file","turn":1}}}
{"at":1766480004100,"event":{"tool_denied":{"call":2,"fault":"absolute_path","reason":"invalid-call","target":"outside","tool":"write_file","turn":2}}}
{"at":1766480004200,"event":"full"}
{"at":1766480004300,"event":{"run_ended":{"reason":"completed"}}}
```

- A line that was written never changes. A `begun` line without its `ended` line
  is what runs now. After `run_ended` nothing runs, even when an `ended` line is
  missing because the worker was killed.
- `run_begun` has the model's alias and the limits: the model calls, the cost in
  cents and the deadline in seconds. The model reads how many calls are left before
  the last ones. Each call offers its tools, so a worker without a finish in its last
  call ends with the reason `turn-limit`.
- `turn_begun` asks the model and `turn_ended` has its reply. The tokens and the
  cost are those of this turn. The cost can be a fraction of a cent. `outcome`
  rounds the cost of the whole run up.
- `remarked` tells that the model wrote text beside the call of this turn. The
  call runs as it would without the text, and the record does not hold the text.
- `null` is what nobody measured. When a charge is lost, all three numbers are
  `null`. When a request is refused before it is billed, the cost is 0 and the
  tokens are `null`.
- `tool_ended` with `"ok":false` is an error of the tool. `ok` is `null` when the
  run ended before the worker had the result.
- `tool_denied` is a reply that the session refused: a tool the role does not
  have, a path outside the project, another invalid call or a reply that nobody
  could read. No tool ran, so none failed. A reply that nobody could read has
  `null` as `call`, `tool` and `target`.
- The `reason` of `tool_denied` is a name. `tool-denied` is a limit of the role
  and ends the run at once, and so does `reused-id`. `invalid-call` is a wrong
  call of the model, and `output-limit` a reply that was cut off because it used
  all the output tokens of the route. After these two, and after any other reply
  that nobody could read, the model reads why and replies again. It gets three
  such replies in a run, whatever the reasons are, and the next refused reply ends
  the run. Each refused reply is charged and is one of the model calls. A reason
  that is no name becomes `refused`.
- The `fault` of `tool_denied` names what is wrong with the arguments of an
  `invalid-call`. The model reads the same reason in words:

  | `fault` | The argument |
  | --- | --- |
  | `empty_path` | An empty path. |
  | `absolute_path` | A path with a slash at its start. |
  | `parent_folder` | A path with `..` in it. |
  | `protected_folder` | A path with `.git` in it. |
  | `extra_slash` | A path with a slash at its end or two in a row. |
  | `line_range` | A read of no line, of more than 1,000 lines or from before the first line. |
  | `empty_query` | A search without a text. |
  | `empty_text` | An edit without a text to replace. |
  | `same_text` | An edit whose old and new text are the same. |
  | `other` | Anything else, such as an ID that is not valid. |

  A path with more than one fault has the first name of this table. `fault` is
  `null` for every other `reason`. A record of an earlier version has no `fault`.
- `target` is `{"path":"…"}`, for a search the folder. It is `"outside"` for a
  path that leaves the project or enters `.git`. It is `"unprintable"` for a path
  with more than 512 characters, a control character, a line break or an invisible
  format character. A format character can turn the direction of the text, so a
  page would show another name. A check has its name: `{"check":"test"}`.
- `exit` is the exit code of a check. The worker runs no checks and hands the
  command to the person, so `ok` is `false` and `exit` is `null`.
- The `reason` of `run_ended` is `completed` or the `reason` of `outcome`.

A line holds no text of the task, a reply or a file, no search text and no other
argument of a call.

A run has at most 1,000 lines. The last one is kept for `run_ended`, so a reader
always learns that the run ended. When there are more than 998 other events,
line 999 is `"full"` and the later ones are left out.

The record is the file `activity.jsonl` beside the outcome, in the directory of
the key under `WORKER_STATE`. Only its owner can read it. Read it with the
command, which prints whole lines only, even while one is being written. A
killed worker leaves what it had, and its unit adds `run_ended`. A power failure
can lose the last lines. A run that cannot write its record ends with
`state-write`.

A key is used once: a second `start` answers `already-started`, and the record
stays as it is. No command removes an outcome. Removing the directory of an ended
worker removes the outcome and the record together. The key is then free, and
its next run starts a new record.
