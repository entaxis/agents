# The program around `Crew`

[`Service`](workforce/service.spec) serves the contracts `Workforce` and
`Supervision` of the [bounded workers](../sdk/peers.md#bounded-workers) as a
program of its own. It keeps the records of `Crew` in a store, so its state
outlives the process. It starts no worker process. With [places](#places) it orders
a worker through files and reads its end from files. Without them a supervisor
outside starts the workers and reports what happened. The default mode is
`recorded`. See [supervised workers](#supervised-workers) for the other one.

```sh
spec build --profile workforce --entry service --target Cir/WasiWasm32
entaxis-host-run --bindings bindings.json build/workforce/cir/agents.wasm
```

The bindings need the capability `streamIn` with the listeners `caller` and
`supervisor`, `streamOut` without peers, `records`, and `files` with the provider
`local-versioned`. Its roots are `ask`, `done`, `may` and `workers`, and only `ask`
and `may` are `writable`. All four folders have to be there before the start, also
without places. The format is `entaxis-bindings/11`.
[`rehearsal-bindings.json`](../cases/rehearsal-bindings.json) is an example with
both listeners on localhost.

## Who may ask

An entry reads nothing from a connection until the host has checked a client
certificate of the other side. Without one the program closes the connection and
takes the next. No setting of the program turns this off.

In the bindings give each listener `tls` and a `clientCa` of its own. The start does
not refuse a listener without them. The program then runs and answers nobody at that
entry, so a caller without any answer is the sign of a missing setting.

The two roots decide who may do what:

- Who holds a certificate from the `clientCa` of `caller` may order, stop and read
  every worker of this program. Sign nothing else with that root.
- Take another root for `supervisor`. Its entry decides how a worker ended and what
  it cost.
- The program sees that a certificate was checked, not whose it is. To take the
  right away from one of two callers, give the other one a new root.

## Limits

`total` is the most that all runs of the caller may cost together, in
millionths of a dollar. It has no default. Without it the entry `caller` does
not open, and nothing starts. The other defaults are those of `Crew`: one role
`implementer`, one worker at a time. To set your limits, replace
[`program.spec`](workforce/program.spec) in your build with an instance of your own:

```
systems 2

package workforce;

instance service {
    system: Service;
    params: {total: 2000, capacity: 2, limits: [{role: "implementer", tools: ["read_file", "edit_file"], ceiling: 500, duration: 60, writes: true}]};
}
```

`tools` are the tools that a role may have at most. By default it has none. A
task names the tools that it needs, `[]` for none. One that its role does not
have is refused as `tool-not-allowed`, and nothing starts. The tools belong to
the content of the order: the same key with other tools is a `conflict`.

`longestTask` is the longest `duration` of a task, 3000 seconds, whatever its role
allows. A longer one is refused as `over-duration`, and nothing starts. The bound
is there because the lease of a tree ends 3600 seconds after its last heartbeat
and a unit may run 60 seconds past its deadline; it goes away together with that
gap, once a worker holds its tree as long as it runs.

A start reserves its whole ceiling. When a run ends with a known cost, that cost
counts instead. Without one, as after a kill, the ceiling stays counted, or the
last reported cost if that is higher. A release changes nothing. A start that
would pass `total` is refused as `over-total`. Only the last turn of a run can
cost more than was reserved. One program counts for one caller, so each caller
needs a program and a store of its own.

A store keeps the limits of its first start. A later build with other limits
still uses the stored ones on that store. To change the
limits, start with an empty store. It has forgotten the costs and the keys.
A store that was written before tasks named their tools, or before `total`,
`late` and `model` were there, does not fit this program: start with an empty one.

## Requests

Each entry is a TCP stream. A request is one line of JSON, at most 262144
bytes long. A longer line is dropped and answers `{"refused":"too-long"}`. Each
request gets one line of JSON back, in the order of the requests. An answer has no
such limit. An entry serves one connection at a time, and other connections wait.

| Entry | Request | Answer |
|---|---|---|
| `caller` | `{"start":{"key":"k1","task":{…}}}` | `"done"` |
| `caller` | `{"stop":{"key":"k1"}}` | `"done"` |
| `caller` | `{"running":{}}` | `{"running":["k1"]}` |
| `caller` | `{"result":{"key":"k1"}}` | `{"status":{…}}` |
| `caller` | `{"release":{"key":"k1"}}` | `"done"` |
| `caller` | `{"record":{"key":"k1","from":0}}` | `{"record":{"ended":false,"lines":[…],"next":7}}` |
| `caller` | `{"broken":{}}` | `{"broken":[{"place":1,"ready":null,"fault":"silent"}]}` |
| `supervisor` | `{"confined":{"key":"k1","confinement":{…}}}` | `"done"` |
| `supervisor` | `{"routed":{"key":"k1","model":"code"}}` | `"done"` |
| `supervisor` | `{"spent":{"key":"k1","used":200}}` | `"done"` |
| `supervisor` | `{"finished":{"key":"k1","reply":{…},"used":300}}` | `"done"` |
| `supervisor` | `{"lost":{"key":"k1"}}` | `"done"` |
| `supervisor` | `{"open":{}}` | `{"open":[{…}]}` |
| `supervisor` | `{"order":{"key":"k1"}}` | `{"order":{…}}` |

A refused operation answers `{"refused":"busy"}` with the name of the refusal in
the contract. A request of the other entry answers `supervisor-only` or
`caller-only`. A line that is not one of these requests answers
`{"refused":"unreadable"}` and changes nothing. That includes a request with an
unknown member, a wrong type or a missing member.

`result` answers how it stands with a worker:

```json
{"status":{"key":"k1","goal":"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d","model":"code","used":300,"measured":true,"stopping":false,"end":{"failed":"outputLimit"},"late":null}}
```

- `goal` is the SHA-256 in hex of the goal's bytes in UTF-8, here of
  `Fix the retry rule.`. It is there from the start on.
- `model` is the route at the gateway that the worker ran with. It is `null` until
  the supervisor has reported it. Both stay after a release.
- `{"failed":"outputLimit"}` is an answer that was cut off because it used all the
  output tokens of the route. Every other answer that nobody could read is
  `{"failed":"invalidOutput"}`.

There is no request for a review. A review is a task with the fields `passed`
(`flag`) and `note` (`text`) and no tool that writes. Its verdict exists only
with the end `completed`.

`record` asks for what a worker did so far, in the lines of the [native
worker](#the-native-worker). `from` is the number of lines that the caller has.
A page has 100 lines at most, the count to send next and whether the run has
ended. A line that is still being written is left out. After a release the
answer is `released`.

The program reads `workers/<key>/activity.jsonl` below the `base` that the binding
of `files` gives. That is the folder `WORKER_STATE` of the native worker when
its name is `workers`. The program only reads there. A run without a file has an
empty page. A file that cannot be read or is no text is `unavailable`.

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
{"open":[{"key":"k1","role":"implementer","workspace":"copy-1","goal":"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d","writes":true,"due":1797960000,"used":200,"stop":null,"lost":false,"hazards":[],"bounds":[],"confined":false,"model":null}]}
```

- `goal` is the SHA-256 of the goal, as in `result`. The list has no order in it,
  because a supervisor asks for it again and again.
- `order` answers the whole task of one worker as it was started, until its release.
  It never changes, so ask once, before the start. The supervisor gives the worker
  the tools in it and no other.
- `due` is the tick of the deadline, `used` the last reported cost.
- `stop` is `null`, or why the worker has to stop: `caller`, `deadline` or `ceiling`.
- `model` is the route that the supervisor has reported with `routed`, else `null`.
- `lost` is true after the supervisor reported `lost`. The worker can still write,
  so it stays in the list until `finished`.
- `hazards` and `bounds` are what its sandbox has to stop and to set. `confined` is
  true after the supervisor has reported such a sandbox. In the mode `recorded`
  the two lists are empty and `confined` is false.

[`Supervisor`](workforce/supervisor.spec) is the rule for each entry of the list. It
compares the entry with what can be seen of the worker's unit and keeps nothing
itself, so a lost message or a restart costs nothing. [Places](#places) says how a
unit gets its orders.

| Seen | Without `stop` | With `stop` |
|---|---|---|
| nothing has used the key | report the sandbox if the entry asks for one, then start | stop the key, so that a start on its way begins nothing |
| the unit runs | wait, and send `spent` when the cost has grown | stop the unit |
| the end is on record | send `finished` | send `finished` |
| no end, and nobody knows whether a process is left | send `lost` | send `lost`, then stop the key |

An entry with `lost` is never started again, also when nothing of its unit is
left. A key begins at most once. An end goes on record only after every process of
the unit is gone.

When a worker ended without an answer, say how:

- `{"failed":"…"}` with the word that belongs to the last reason of the record. [In a
  place](#in-a-place) has the list.
- `{"exited":true}`: it ended by itself. The caller reads `{"failed":"invalidOutput"}`.
- `{"stopped":true}`: somebody stopped its unit from outside. The caller reads
  `stopped`, although it asked for no stop. A deadline or a ceiling that the
  program recorded before still decides.
- `lost`, as a request of its own: its processes are gone and nothing says how, as
  after a kill of the whole unit. The caller reads `unknown`. The workspace stays
  taken, and the worker cannot be released.
- `{"lost":{"run":"k1","restarted":true}}` as the reply: it is proven that nothing of
  the run can still act. The start of the process manager found the mark of this
  run without an end. After a restart of the machine say
  `{"lost":{"run":"k1","boots":{"before":"…","now":"…"}}}` with the two boot ids. A
  missing process, an old time or a silent unit is no proof. A mark of another run
  or the same boot id twice is refused as `no-proof`. The caller reads `lost`.

`lost` is neither `stopped` nor a result. The caller can release such a worker, and
its workspace is free. The key never starts again. Nobody knows the cost, so
`measured` is false and the whole ceiling counts toward `total`. When the true end
arrives later, `late` names it beside `lost`, also after the release. The first
one decides: neither the end nor the cost changes.

What a unit leaves has to outlive the program. `Crew` does not know
whether a worker was started. When a stop and an answer cross, send what you saw:
`Crew` decides by the stop, and the answer is no result.

## Places

A worker runs in a place that the owner installs beforehand. The program has no
right on the process manager: it orders a worker with files alone.
[`Places`](workforce/places.spec) is the rule. It keeps which run has which place,
names the next file to write and compares each place with its run.
[`Folders`](workforce/folders.spec) reads and writes the files.

**Not done:** no place is installed anywhere, and no worker in a place has asked a
real model.

`places` is the number of places. It has no default. With it the entry `supervisor`
does not open, because nobody else may say how a worker ended. `capacity` does not
count then: when all places are taken, a start is refused as `busy`. A place that is
not installed gets no run. When none can be used, a run ends as `unavailable` with
the cost 0. In the mode `supervised` name with `stops` and `sets` what the units
stop and which limits they set. Both are empty, so no worker starts until somebody
has shown it.

The program looks at one place at a time: every second in the first two minutes after
a start or a stop. Later each place has its turn within a sixtieth of the time since,
so the end of a worker that ran for 30 minutes is seen after 30 seconds at most.
Without an open worker it looks once a minute. After a time in which it did not run,
the program looks at one place at once. The next look follows after a sixtieth of the
time since the last start or stop: 600 seconds after ten hours.

The files of the place 1:

| File | Written by | Content |
|---|---|---|
| `may/order-k1` | program, first | the order: the content of `start` with the goal and the tools |
| `may/start-1` | program, after the order is saved | the permit: `KEY=` and `TREE=`, one line each |
| `ask/start-1` | program, after the permit is saved | `KEY=` |
| `ask/stop-1` | program | `KEY=` |
| `done/ready-1` | unit | another text at each start of the process manager |
| `done/start-1` | unit | the permit of the run that began |
| `done/ended-1` | unit | `KEY=`, `RESULT=` and `CODE=`, the words of the process manager |
| `done/stop-1` | unit | the stop that was carried out |
| `done/gone-1` | unit | the permit of a run that had no end when the process manager started |
| `workers/k1/left.json` | worker | the model, the cost so far and at its end the reply |

The name of an order has the key of its run, so an old one never stands in the way of
the next run in the place. The units take it away at the end of the run. When the
program is killed while it writes, a file with a hidden name (`.….new`) can stay in
`may` or in `ask`. Nobody reads it.

A worker replaces `left.json` as a whole. Its reply has the form of `finished` and is
`answered` or `failed`. How a unit ended is for the units to say, so any other reply
counts as none, and so does an answer without a cost. A run without an answer can
leave a `reason` instead, the one of the last line of its record. `deadline`,
`output-limit` and `tool-denied` are then a `failed`, any other counts as no reply:

```json
{"model":"code","used":300,"reply":{"answered":{"fields":[{"name":"summary","value":{"text":"Two files changed."}}]}}}
```

The permit and the requests hold names, never a path. The order holds what the caller
sent, so nobody may put a credential into a goal. A run that needs the gateway gets the
gateway's ticket for that run, never the key of the provider. Only the user of the
program can read the folders.

The [units](workforce/units) are templates for the process manager of one user. The
name of the place stands after the `@`. The files are in
`entaxis/agents/workforce` below the user's folder for state (`XDG_STATE_HOME`), and
`base` of the capability `files` names the same folder.

| Unit | Begins | Does |
|---|---|---|
| `agents-place-open@` | once, with the process manager | removes the order of `done/start`, moves `done/start` to `done/gone`, writes `done/ready` |
| `agents-place@` | when `ask/start` appears | takes `ask/start` away, moves `may/start` to `done/start`, runs the worker |
| `agents-place-ended@`, `agents-place-failed@` | after every end of the worker's unit | writes `done/ended`, then removes the order and `done/start` |
| `agents-place-halt@` | when `ask/stop` appears | removes `ask/start` and `may/start`, stops the worker's unit, removes the order, moves `ask/stop` to `done/stop` |

- **The program.** `agents-place@.service` runs `agents-worker place` from the folder
  `WORKER_BIN`, behind walls that [In a place](#in-a-place) names. It finds `KEY`, `TREE`
  and `WORKER_PLACES`, the folder of the files, in its environment.
- **The claim.** Without a permit the worker's unit begins nothing, and it takes the
  permit away first. A program that was killed can write the request twice, and the
  second one finds no permit. The unit also refuses a key that was used.
- **The lock.** The process manager runs the worker's unit once at a time. The unit
  begins only after the unit `ended` is through, so an end never gets the name of
  the next run.
- **The mark.** A restart of the unit `open` has to stop the worker first. Otherwise
  it would call a running worker gone.
- **The end.** It comes from the unit `ended`. The last command of the worker's own
  unit (`ExecStopPost=`) does not run after a kill of the whole unit. There are two
  units for it with the same content: with one unit for success and failure the
  process manager does not say how the worker ended.
  When `done/ended` names a run, no process of it is left. Its order goes a moment later
  and `done/start` last. Only then the unit of the next worker begins.
- **The limit of starts.** 20 in 60 seconds for each unit, also for those that wait
  for a file, never none. One worker needs two starts at most, the second for a
  request that was written twice, so ten workers can follow each other in a minute.
  The default of 5 in 10 seconds refused some of them. A place whose files cannot be
  moved stops after 20 starts and answers no more. After the repair it needs `systemctl --user reset-failed` for its units and a
  restart of `agents-place-open@`. This bound is for a request that nobody can take
  away. It is no limit for all runs of a caller: that is `total`, a person sets it,
  and without it the entry `caller` does not open.
- **The longest run.** `longestTask` and 60 seconds.

A place that gives no answer for `patience`, 30 seconds, is `silent`. Its run reads
`unknown`, the request is not written again, and the workspace stays taken. A late
answer settles both, and so does the answer to a `stop`. This is also the end when the
process manager dies after it took the request and before it took the permit.

After a start of the program the 30 seconds begin with the first connection at `caller`,
so a place has time to answer the first look. Without a caller no place becomes
`silent`.

A place where the program cannot write is `unwritable`. When the order was already
there, it stays in `may` until somebody removes it. A place with a file that no run of
the program has is `foreign`, until that file is gone. Both get no other run,
and a start of the units takes both faults away. A place with a file that cannot be
read is `unreadable` until a look goes through. The request `broken` lists each of
these places, also one that is not installed: its `ready` is `null`.

A kill of the worker's unit from outside reads `stopped`, also with `KILL`: the unit
`ended` saw the end. A worker that was killed together with the process manager reads
`lost` after the next start.

Tried with these units, a process manager of its own and a harmless program in place
of the worker, three times with the same result:

- A request began the worker of its permit. A request without a permit began nothing.
- 10 of 10 stops ended a running worker. 20 of 20 stops in the same moment as their
  request left nothing running and no file behind.
- 10 of 10 kills of the whole unit with `KILL` gave an end.
- 20 of 20 workers waited until the end of the one before was written.
- 5 of 5 restarts of `agents-place-open@` stopped the worker first, and its end was
  written.
- A request that nobody can take away began 20 starts and no more. After the repair
  the place worked again.
- After a kill of the process manager and the worker the next start called the run
  gone.

`task errand:placed` runs the served program and its caller with these units. It
does so once more with a kill of the program while the worker runs: the worker goes
on, and the program that starts next stops it and starts the second one. Then it
places a start and a stop that nobody can take away, and counts 20 starts for each.

`task place:work` runs the served program, these units, the native worker, a gateway and a
synthetic model together. A `reviewer` without tools answers and changes nothing in the
workspace. While the model is asked for a run, the task kills the worker, the program,
the process manager with all that it started, and the gateway, and it lets a run meet its
deadline, its ceiling and its limit of memory. It counts the requests at the model: a used
key starts nothing. After all that and one more start of the program, it still knows to
the millionth what is left of `total`. Without the gateway an order asks no model and
costs nothing. The kill of the process manager stands for a restart of the machine.

Not tried: a reboot of the machine, a folder that cannot be written, and a real model.
`task native:host-check` runs the native worker with an order and a local model, without
the units. The [scenarios and the search](../cases/workforcePlaces.spec) take these rules
as given and put a kill of the program between any two steps.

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
  Do not start the worker. Send `finished` with `{"failed":"unavailable"}` and the
  cost 0. No model was asked.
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
{"status":{"key":"k1","goal":"7bfde6a063e90f46df62e723d0141324fd168e07760d22b3fecd5d345f2b1e5d","model":"code","used":300,"measured":true,"stopping":false,"end":{"released":"completed"},"late":null}}
```

This is the answer to `result` after a release. The content cannot be read again.
A second `release` of the same key answers `"done"`. A worker whose end nobody saw
answers `unfinished`.

`held` is the most workers whose content is kept, with those that still run. It is
twice `capacity` if you set none. Below `capacity` or above 16 every `start`
answers `invalid-limit`, so set `held` when `capacity` is above 8. At that number a
new `start` answers `unreleased` and stores nothing. Release an ended worker, then
send the same start again. A `start` that repeats a known key is still answered.

16 workers with the longest order and the longest result fit in the default memory
of the host, 256 MiB. Each one makes every request slower, so release early. After a
release the store still keeps a short entry for each key, without the goal and the
result.

## Values

- An enum member without content is its name as text: `"end":"unknown"`.
- An enum member with content is an object with one member:
  `"value":{"text":"Two files changed."}`.
- An absent value is `null` in an answer. In a request it can be `null` or left out.
- The order of members has no meaning.
- A request uses the same forms, with one exception. The replies `exited` and
  `stopped` are sent as `{"exited":true}` and `{"stopped":true}`.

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
real connections with certificates. The second process answers with the result that
the first one stored. Then it starts the program four more times, each with a caller
that gets no answer:

- without a certificate;
- with one from the root of the supervisor;
- without one, and `clientCertificate` is `optional`;
- without one, and the listener has no `clientCa`.

The host turns the first two away, the program the others. The [questions and
answers](../cases/workforceRestart.spec) and the
[recorded scenarios](../cases/workforceService.spec) are in `cases/`. The task needs
`entaxis-host-run` and `openssl` on the path and the ports 7541 and 7542. It makes
its certificates below `build/`, and they expire after a day.

```sh
task errand
task errand:killed
```

`errand` runs the program with one place and a [caller](../cases/workforceErrand.spec)
on a real connection. The caller orders a worker, reads its state and its record while
it runs, stops it and releases it. Then it orders a second worker in the same place
and reads its answer. File moves in the task take the part of the units.
`errand:killed` does the same with a kill of the program at one rename after the
other, in its store and in the folders of the place, and checks that each worker began
once. It needs `strace`. `task errand:killed ONLY=renameat2:1` runs one kill.

## The native worker

`agents-worker` runs one task of Work in a systemd user unit, or one order of the
program above [in a place](#in-a-place).

| Command | What it does |
|---|---|
| `probe` | checks the roles, the gateway and the model of each role |
| `start <task.json>` | starts a task and returns |
| `run <task.json>` | starts a task, waits and prints the outcome |
| `running` | prints the keys of the running workers |
| `outcome <key>` | prints the state or the result |
| `activity <key>` | prints what the worker did so far |
| `stop <key>` | stops the worker |
| `place` | runs the order of a place, only as the program of its unit |

`probe` prints `ready`, or a reason and ends with 1. For each role it asks the
gateway for the model and then sends it a request as a worker does, with a quote
that no gateway gave. A gateway that can read the request refuses only the quote,
before it asks a model, so the probe costs nothing. The reason `gateway-mismatch`
means that the running gateway cannot read the requests of this worker, as an older
one may not. Start the gateway of the worker's version then. When `AGENTS_MODEL` is
set, it takes the place of the model of every role, in the probe and in a run.

`activity` prints one line of JSON for each event, in order. [Its
specification](native/activity.spec) sets the form and the limits. `at` is the
time in milliseconds since 1970.

```json
{"at":1766480000000,"event":{"run_begun":{"limits":{"cents":100,"deadline":1800,"turns":64},"model":"code"}}}
{"at":1766480000010,"event":{"turn_begun":{"turn":1}}}
{"at":1766480002300,"event":{"remarked":{"turn":1}}}
{"at":1766480002310,"event":{"turn_ended":{"cents":0.0011,"input":91,"output":9,"thinking":4,"turn":1}}}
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
- `thinking` is the part of `output` that the model spent on thinking. It is `null`
  when the provider does not count it and when the gateway is older than the worker.
- `null` is what nobody measured. When a charge is lost, all four numbers are
  `null`. When a request is refused before it is billed, the cost is 0 and the
  tokens are `null`.
- `tool_ended` with `"ok":false` is an error of the tool. `ok` is `null` when the
  run ended before the worker had the result. When the tools of three replies in a
  row break before they give a result, the run ends with the reason
  `sandbox-failed`, as on a machine where no sandbox starts.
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
- Refused replies are paid out of the limit of the run, never on top of it. Before
  each call, also one that replaces a reply, the worker sets aside the highest price
  of a call on its route. When the rest of the limit does not cover that price, the
  run sends nothing more and ends with the reason `no-route`, in a place with
  `over-budget`. A bill above the highest price ends the run with `invalid-charge`, and
  its cost is `null`.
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
command or with the request `record` of the program above. Both give whole lines
only, even while one is being written. A
killed worker leaves what it had, and its unit adds `run_ended`. A power failure
can lose the last lines. A run that cannot write its record ends with
`state-write`.

A key is used once: a second `start` answers `already-started`, and the record
stays as it is. No command removes an outcome. Removing the directory of an ended
worker removes the outcome and the record together. The key is then free, and
its next run starts a new record.

### In a place

`agents-place@.service` starts the worker with bubblewrap. The worker sees the system's
programs in `/usr` and the paths below, and nothing else of the machine:

| Setting | Value in the unit | The worker may |
|---|---|---|
| `WORKER_BIN` | `~/.local/lib/entaxis/agents` | read: `agents-worker`, and `agents-tool` beside it |
| `WORKER_ROLES` | `~/.config/entaxis/agents/worker-roles.json` | read |
| `WORKER_GATEWAY` | `entaxis-model` in the folder of the user's sockets | read all of it, and connect to `gateway.sock` in it |
| `WORKER_PLACES` | `~/.local/state/entaxis/agents/workforce` | read `may/order-<key>`, and write in `workers/<key>`, both of its run |
| `WORKER_TREES` | `~/.local/state/entaxis/agents/trees` | write in the one workspace of its run, but not change its `.git` |

- Of the home folder it sees only these paths, so a key file elsewhere in it is not
  there. The same holds for the key folders of other services.
- It has no network. The socket of the gateway is its only way out.
- It gets no new rights, sees no other process and none of the process manager's
  variables.
- `/tmp`, `/dev/shm`, `~/.local/state` and the folders above its own take files, which
  are gone after the run.
- Put no key into a folder that a setting names: the worker can read all of it.
- `WORKER_PLACES` keeps its value: the other units name the same folder.
- With a systemd before 254 these units look for the state in `~/.config`, not in
  `~/.local/state`.
- The tools of the worker need a system whose loader lies in `/usr/lib`. On another one
  a run ends with `sandbox-failed`.

The unit also holds each worker to 8 GB of memory without swap, four processors, 2,048
processes and 3,060 seconds. No number has to be filled in. A drop-in may set another
path or a lower limit:

```ini
[Service]
Environment=WORKER_TREES=/srv/agents/trees
MemoryMax=4G
```

Before the walls the unit asks `agents-worker held`, which reads memory, swap,
processors and processes from the kernel. When one of these limits is too high, taken
out or not readable, no worker starts, and the run ends as an order that cannot run. It
also looks for the workspace. A drop-in that writes the lines `ExecStartPre=` anew can
leave this step out. Then nothing looks at the limits.

`task place:check` runs a program in the place that tries to get out. Then it runs the
worker with a gateway and a model of its own: up to an answer, to its deadline, to the
longest run and to its limit of memory. At the end it raises each limit once.
`-- --with PROGRAM` runs another program there. It prints what that program wrote, how
it ended and which files it left.

- `WORKER_TREES` is the folder of the workspaces. `TREE` is the name of one of them.
- `WORKER_ROLES` gives each role its model, its tools and its highest limits, as in
  [`worker-roles.json`](../cases/worker-roles.json). Its names are `agent` and
  `reviewer`. The limits of memory, processor and processes in it do not count here:
  the unit sets them.
- The run gets the tools of its order and `finish`, no other. Without a tool that
  writes, its sandbox cannot write in the workspace.
- `ceiling` is in millionths of a dollar and `duration` in seconds. The worker looks at
  its deadline before each model call. When it passes during a call, the program above
  stops the worker.

The unit first creates `workers/<key>`. When that folder is there, the key was used: the
unit ends without a change, also when the folder is empty. An order that the worker cannot run ends as `unavailable` with the
cost 0, and no model was asked. The reason is the last line of its record, `run_ended`,
and stands in `left.json` and in the journal of the unit:

| Reason | The order |
|---|---|
| `missing-input`, `invalid-input` | is not there, or has another form. A field of the kind `texts` is one. |
| `wrong-task` | is for another run or another workspace. |
| `unknown-role`, `unknown-tool` | names a role that `WORKER_ROLES` does not have, or a tool that the role does not have. |
| `over-ceiling`, `over-deadline` | asks for more than the role may use, or for less than one model call can cost. |
| `not-a-worktree` | names a workspace that is not there or no worktree. |
| `no-roles` | finds no file `WORKER_ROLES`, or one that cannot be read. |
| `install-agents-tool` | finds no `agents-tool` beside the worker. |
| `gateway-not-running`, `model-unknown` | finds no gateway, or no route for the model of the role. |
| `limits-not-held` | came to a unit whose limits are not in force. |

A run that began and has no answer reads like this. Whether a model was paid is not in
the word but in `used` and `measured`. With `measured` true `used` is the cost, also when
it is 0. With `measured` false nobody knows the cost: `used` is only the last one that the
worker reported, and the whole `ceiling` counts.

| Last reason of the record | The caller reads |
|---|---|
| `deadline` | `timeout` |
| `over-budget`: the rest of the `ceiling` does not cover another call | `overBudget` |
| `output-limit` | `outputLimit` |
| `tool-denied` | `toolDenied` |
| `provider-busy-…` | `rateLimited` |
| `context-full`, `gateway-frame-too-large`, `provider-http-413`: the request is too large, and the next try would meet the same | `invalidOutput` |
| any other `gateway-…` or `provider-…`, `charge-unknown`, `missing-usage`, a reply that broke off, `sandbox-…`, `state-…` | `unavailable` |
| any other | `invalidOutput` |

A worker that was killed cannot write `run_ended`, so its record ends with what it did
last. Then the end of its unit decides, and the last cost in `left.json` counts:

- The limit of memory: `{"limited":"memory"}` in the mode `supervised` with `memory` in
  `sets` and `bounds`, else `invalidOutput`.
- The longest run of the unit: `timeout`.
- A stop or a kill: `stopped`. A kill together with the process manager: `lost`.

Without a `left.json` no model was asked, because the worker writes the cost 0 before its
first call. The cost is 0 then. A unit that ended by itself reads `unavailable`: it found
no worker, or could not make the folder of the run.

An answer never has a `change`: the caller takes it from the workspace.

### Install a place

Take all files and the gateway from one commit. `task native:build` makes the programs in
`build/bin`:

| File | Goes to |
|---|---|
| `agents-worker`, `agents-tool` | `~/.local/lib/entaxis/agents/` |
| from [`units`](workforce/units): `agents-place-open@.service`, `agents-place@.path`, `agents-place@.service`, `agents-place-ended@.service`, `agents-place-failed@.service`, `agents-place-halt@.path`, `agents-place-halt@.service` | `~/.config/systemd/user/` |
| the roles, in the form of [`worker-roles.json`](../cases/worker-roles.json) | `~/.config/entaxis/agents/worker-roles.json` |

The units need one value of yours, `WORKER_GATEWAY`, and only when another gateway has the
default socket. In `/usr/bin` they need `bwrap` from bubblewrap, `awk`, `setpriv` and
`timeout`.

These values have to be filled in. Parameters are those of the `Service` in
[`program.spec`](workforce/program.spec), and bindings are the file for
`entaxis-host-run`:

| Value | Stands in | Default | Without it |
|---|---|---|---|
| `places` | parameters | none | the program waits for a supervisor outside and starts no worker. `1` is one worker at a time |
| `limits` | parameters | the role `implementer` without tools, 1,000,000 a run | an order for a role without an entry of its own, such as `agent`, is refused as `unknown-role` |
| `mode` | parameters | `recorded` | nothing asks what the place stops, and the end at the limit of memory reads `invalidOutput` |
| `hazards`, `bounds`, `stops`, `sets` | parameters | empty | in the mode `supervised` no worker starts, and the caller reads `unavailable` |
| `digest`, `owner`, `base` of `files`, `root` of `records` | bindings | none | the program does not start. `base` is the folder `workforce` of step 1, as a whole path |
| `address`, `certificate`, `key` and `clientCa` of `caller` | bindings | none | without `address` the program does not start, without one of the others nobody gets an answer |
| `args` | bindings | empty | the program runs until somebody stops it. The example ends after three seconds |
| `model` of each role | roles | `code` in the example | it is the name of a route. One that the gateway does not have ends each run as `model-unknown`, cost 0 |
| `WORKER_GATEWAY` | drop-in for `agents-place@.service` | `entaxis-model` in the folder of the user's sockets | the workers use the gateway at the default socket, with its routes and its key. See step 2 |

The owner of the money and the key decides these:

| Value | Stands in | Default | Without it |
|---|---|---|---|
| `total`, for all runs together | parameters | none | the entry `caller` does not open, and nothing starts |
| `ceiling` of one run | `limits`, and each order | 1,000,000 in the role above, none in an order | an order without it is `unreadable`, one above `limits` is refused as `over-ceiling`. The roles have a `ceiling` too, in cents: 2,000 in the example |
| the model, its `context`, `output` and prices | route of the gateway | none | the gateway does not start |
| `effort`: `none`, `low`, `high` or `max` | route of the gateway | none | the provider decides how much the model thinks. That is paid as output |
| the key | `credential` of the gateway: an entry of the keychain or a file | none | the gateway does not start |

- `total` and `ceiling` are in millionths of a dollar: 200000 is 20 cents.
- A store keeps its first `total`. Another one needs an empty store, which has forgotten
  the costs and the keys, so take off what was spent before.
- The highest price of one call, `context` and `output` at their prices, has to fit into
  `ceiling`. Otherwise each run ends as `over-ceiling` with the cost 0.

To put it in:

1. Make the folders, all with the mode 700. In `trees` each workspace is a Git worktree
   under the name that the order has as `workspace`.

   ```sh
   umask 077
   mkdir -p ~/.local/state/entaxis/agents/workforce/{ask,done,may,workers} ~/.local/state/entaxis/agents/trees
   ```

2. Start the gateway. The units look for its default socket, `entaxis-model/gateway.sock`
   in the folder of the user's sockets. When another gateway has that socket, a second one
   there ends as `gateway-already-running`, and the workers would use the first one with
   its routes and its key. In that case give theirs a folder of its own:

   ```sh
   build/bin/agents-gateway --config routes.json --socket "$XDG_RUNTIME_DIR/entaxis-workers/gateway.sock"
   ```

   Name that folder in `~/.config/systemd/user/agents-place@.service.d/gateway.conf`:

   ```ini
   [Service]
   Environment=WORKER_GATEWAY=%t/entaxis-workers
   ```

   - The gateway makes the folder with the mode 700. One that is there already needs that
     mode.
   - The worker sees the whole folder. Only `gateway.sock` and the `gateway.owner` of the
     gateway may be in it, so never name the folder of all the user's sockets.
   - The socket has to have the name `gateway.sock`.
   - Give its route a name that the other gateway does not have, and use that name as
     `model` in the roles. When the drop-in is missing, each run then ends as
     `model-unknown` with the cost 0.
3. Copy the files and ask the gateway for each role. `ready` is the right answer, and no
   model is asked. At the default socket leave `AGENTS_GATEWAY` out:

   ```sh
   WORKER_ROLES=~/.config/entaxis/agents/worker-roles.json \
   AGENTS_GATEWAY="$XDG_RUNTIME_DIR/entaxis-workers/gateway.sock" \
   ~/.local/lib/entaxis/agents/agents-worker probe
   ```

   This asks the gateway that you name here. It does not look at the drop-in.

4. Start the place. `done/ready-1` is there then, and no worker runs yet:

   ```sh
   systemctl --user daemon-reload
   systemctl --user enable --now agents-place-open@1.service
   ```

5. Put your parameters into [`program.spec`](workforce/program.spec).
   [`workforceInstall.spec`](../cases/workforceInstall.spec) is an example with one
   worker at a time, 20 cents for a run of `agent`, 10 cents for one of `reviewer`, which
   has no tools, and 300 cents for all. Copy `hazards`, `stops`, `bounds` and `sets` as
   they are: `task check` does not find a mistyped name in them. The program compares
   `hazards` with `stops` and `bounds` with `sets`. With a mistyped name in one list, no
   worker starts, and the caller reads `unavailable`. Nothing notices the same mistake in
   both. Then build the program:

   ```sh
   task workforce:build
   sha256sum build/workforce/cir/agents.wasm
   ```

6. Write `bindings.json` after [`rehearsal-bindings.json`](../cases/rehearsal-bindings.json)
   with the values of the first table. `digest` is `sha256:` and the sum from step 5. `dir`
   of `owner` and `root` of `records` are folders of yours with the mode 700, made before
   the start and outside `workforce`. [Who may ask](#who-may-ask) says what the
   certificates decide. The task `certificates` in `Taskfile.yml` shows how to make them,
   but its own end after one day. The host opens the address of `supervisor` too, but with
   `places` nobody gets an answer there.
7. Start the program:

   ```sh
   entaxis-host-run --bindings bindings.json build/workforce/cir/agents.wasm
   ```

   `{"broken":{}}` answers `{"broken":[]}` when it has found the place. The first `start`
   is the first request that can cost something.

The place ends when the user logs out, unless `loginctl enable-linger` is set. There is
no unit for the gateway or the program here.

To take it away again:

1. Send no `start` any more. Send `stop` for each key that `running` names, until it
   answers `{"running":[]}`.
2. Stop the program.
3. Run `systemctl --user disable --now agents-place-open@1.service`. It also stops a worker
   that still runs. Wait until `done/start-1` is gone.
4. Remove the seven units and the folder `agents-place@.service.d` of step 2. Then run
   `systemctl --user daemon-reload` and `systemctl --user reset-failed 'agents-place*'`.
5. Remove the two programs and the roles. Stop a gateway that only the workers used. One
   at the default socket can have other clients.
6. Keep the store of the program and the folder `workers`. Both know which keys were used.

`task place:installed` follows these steps, in and out, in a home folder of its own and with
a synthetic model. Another gateway has the default socket there, and its model is never
asked. Before it writes anything it refuses the user's own home folder and
process manager, also behind a link; `task place:own` shows that. **Not tried:** a run with
a real model.
