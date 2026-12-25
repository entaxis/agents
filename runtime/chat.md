# Live chat in a terminal or a GPU window

The Linux client keeps several chats open. Native runs the Entaxis
session. Codex and Claude Code use their installed programs. Each needs
a compatible route in the model gateway. Changing the agent or route
opens a new chat, so a different model never gets the previous one by
accident. The chat before stays open and saved.

## Open the client

Run from the Agents repository. On first launch the task reads the
routing contract from Systems `58e39445` and the sandbox contract
from Work `cdcb139` in sibling repositories. The task reads the Git
objects directly. It does not change either checkout. A managed tree
uses the siblings of its primary checkout. To override that location
pass `ROOT=/path/to/collection` or specify `SYSTEMS_REPO` and
`WORK_REPO`. The two commits may only be available locally.

```sh
task tui
```

Use `task gpu` for a native window, or `task agents:gpu` to start on the
agent overview. The GPU build adds the optional Cargo feature `gpu`.
It needs a graphical session and a wgpu adapter. The terminal build
works without display libraries.

Both use [the same generated screen](../tui/native/screen.spec),
[conversation](../tui/native/repl.spec) and [session navigation](../tui/native/sessions.spec).
The screen resolves the page, focus, actions, labels and layout for
the current size. The window measures text and draws shapes in pixels.
The terminal wraps text in cells. Both use the same local conversation
controller and gateway. The recorded examples under `tui/screen` are
separate from these live pages.

A turn that ends with an error stays in the conversation: the next prompt
carries the error, the tools that ran and their newest results, so you can
ask what went wrong. A refused tool call shows its target and the reason.
Nothing runs, and the agent reads the rule that its reply breaks and tries
again, up to three times in a turn. Each try is charged. A cancelled turn adds
nothing.

One prompt can use 64 model calls. [Settings](#settings) or `--max-turns` change that, up to 128. The
agent reads how many are left before the last ones, and the last one offers
no tool, so it has to answer. A prompt that ends without an answer because
its model calls, its hour, the context or the budget are used up shows `Stopped
at a limit` and the reason. After the first three, send `continue`: the next
prompt knows what this one read and changed. The budget holds for the whole
chat. Start a new one with `/new`, or raise the budget with `/settings` or
`--budget-cents`.

`@path` in a prompt adds that file of the project, such as `@README.md`: up
to eight files, and the first 8 KiB of each. A name that the agent may not
read and a link to one stay as typed. `/compact` replaces all but the two
newest exchanges with a short summary. No model writes it, so it costs
nothing. Ctrl+F finds text in the window.

The client saves each chat with content below
`~/.local/state/entaxis/agents/sessions`, readable for you alone. `--resume`
opens the chats of the project again, up to 16 of them. The chat that was in
front at the end is in front again. If it was still empty, the chat used
before it is. A chat that another window or terminal has open stays there,
and the new one says so.

A prompt is saved when you send it, and each step of its turn when it ends.
If the app stops in a turn, the chat opens again with the prompt, the tools
that ran and the cost, and says that the turn did not end. An open model
call counts with its whole reservation.

A chat whose route is gone from the gateway opens too. `/model` goes on with
it on another route.

When a chat cannot be saved, its status says why, and so does the app when
it ends. `--resume` says why a chat does not open, and it names a file that it
cannot read. Both stay where they are.

Both show a reply as Markdown: headings, nested and numbered lists, task
lists, tables, quotes, notes such as `> [!WARNING]`, links, rules and code
with colors. A table that is too wide for the terminal turns into one
labelled line per cell. In the window, `Copy` on a code card copies its
source, and a click on a web link opens the browser after the pointer has
shown its address.

From a checkout, the workspace defaults to that checkout. A prebuilt
copy outside a checkout opens without workspace tools. Set
`WORKSPACE=/path/to/git-worktree` to choose a project. To build explicitly
from checked out contracts use `task native:build SYSTEMS_REPO=/path/to/systems WORK_REPO=/path/to/work`.
It generates the bindings in three parts: `task native:generate:client` reads only this repository,
`native:generate:routing` needs `SYSTEMS_REPO`, and `native:generate:work` needs `WORK_REPO`.
Use `task tui -- --print` to inspect the initial screen without sending
a prompt. `task tui:vendors` tests installed Codex and Claude Code clients
against a temporary loopback server without a provider account.

To try the editor, rendering and a sandboxed file read offline, run
`task tui:preview` or `task gpu:preview`. It opens a temporary sample workspace. Ask what is
in `sample.txt`. The `preview` model returns a fixed example for any prompt.
This mode exposes just the sample route.

In another terminal, start the gateway with a private routing file if
one is not running. Both processes use the same local socket. To pick
a different socket, set `AGENTS_GATEWAY` to its absolute path for both.

```sh
build/bin/agents-gateway --config /path/to/routes.json --check
build/bin/agents-gateway --config /path/to/routes.json
```

The check validates configuration without loading credentials. Only the
gateway opens provider credentials. Keep its file and the credentials
outside any workspace the agents can read.

A credential goes only into the header that signs in at its provider, never
into the body of a request. As a second check the gateway searches each reply
for it before the reply leaves. That search does not find a credential that a
model writes in another code, such as base64, or splits over two arguments.

## Review edits and run checks yourself

Open the installed client with a Git worktree. The footer shows
`ask before changes` when Native can propose edits. A checkout containing
the running tool stays read-only. This keeps edits from replacing the tool
that carries them out. Use an installed copy outside the target or select a
different worktree.

```sh
task tui WORKSPACE=/path/to/project
task gpu WORKSPACE=/path/to/project -- --read-only
```

Reads run without a prompt. Native can propose creating a file or a folder,
replacing one exact match, and moving or deleting a file or a folder. Scroll to
review the quoted lines.
A new file can bring new folders. The question names each one. You get no
question for an edit whose text is not in the file exactly once, nor for a new
file whose path is taken. The model reads the reason instead. A file whose lines
end in CRLF keeps these line ends in an edit.
Ctrl+Y allows only that action. Ctrl+X denies it and tells the model, and its
row reads `denied by you`. A call that a tool or the app refuses reads
`refused`, and one that went wrong reads `failed`. Both show why. The
window also offers `Allow once` and `Deny` beside the editor. Esc cancels
the turn. Opening another chat leaves the decision with its original one.

The model can write text beside a change. The page shows it as a quote under
`The model wrote beside its change`. Only the lines below it are what you
approve. The text is no part of the change and does not go back to the model.
Several changes in one reply are refused.

A reply that uses all the output tokens of the route is cut off. A text without
a call stays: it is the answer, it is paid once, and the line below it names the
limit. Send `continue` to get the rest. The report of a sub-agent stays in the
same way, and the agent reads that it was cut off. A call that was cut off does
not run. The page names the limit, and the model tries again with a smaller edit,
up to three times. A gateway from before this refuses the text too, until you
restart it.

Each delete asks you, and the question says what goes: the lines and the size
of a file, or how many files a folder holds, their size and the first names.
A first line with `!` warns you when Git does not hold this exact content, so
that nobody can restore it. Without that line `git restore` brings it back.

What you saw is what goes. When the file or anything in the folder changes
before the delete, all of it stays. When the name is in use again by then, the
content stays beside it as `.deleted-by-agent-…`, and the answer names it. It
also stays there when the app stops in the middle of a delete.

A new file and the new folders of its path get their names in one step. When
the app stops before that, the unfinished part stays beside them as
`.agent-…`. An edit can leave such a file too. The app removes neither name
later, because something of yours can be in it. A listing tells the agent what
they are, so that it tells you. A move makes its new folders first. When the
app stops right after that, they stay empty.

Native gets a refusal, and you get no question, for the project folder, for
`.git` and secrets and a folder that holds one, for a path through a symbolic
link, for a file with a second hard link, and for a folder with more than 1000
files and folders or 256 MiB. A symbolic link in a folder goes itself. What it
names stays. A move has the same limits. It never takes the place of something
that exists.

A gateway from before a tool still works: the client then leaves out the tool
that the gateway does not know. Restart the gateway to get it. `delete_file`,
`outline`, `create_folder`, `delete_folder`, `move_file` and `delegate` came
later than the others. For [sub-agents](#hand-parts-of-the-work-to-sub-agents)
the chat says this in a note.

The app runs no checks, tests or builds, and it offers Native no tool for
them. Native reads the project, names the command, such as `task check`, and
asks you to run it in a terminal. Paste the output into the chat when Native
should go on with it. A worker whose role names `run_check` is refused. Where an
older chat shows such a call, the command stands below its row, with a `Copy`
button in the window:

- `check`: `task check`
- `test`: `task test`
- `build`: `task build`
- `validate`: `spec check`

A script that uses `-p` or a pipe reads why a prompt ended on the error output:
the words of the page, and behind them the bare reason in brackets, such as
`(gateway-not-running)`.

Use `--read-only` to offer just the read tools. Piped input and one-shot
`-p` requests default to read-only. In those two modes `--write` grants
Native the change tools without an interactive approval, but never
`delete_file`, `create_folder`, `delete_folder` or `move_file`.
Vendor agents stay read-only.

## Choose an agent and model

1. Type `/agent` and press Enter. Choose Native, Codex or Claude Code
   and confirm a compatible route.
2. Use `/model` to change the route. The name in the header is the
   gateway alias. Each alias maps to a model and one or more upstreams.
   Once a chat has a prompt, another agent or route opens a new chat with a
   budget of its own. Ctrl+O shows both.
3. Type a question. Enter sends it. Ctrl+J adds a line. Esc requests
   cancellation while the agent is busy.

You can write the next prompt while an answer runs or an approval waits. The
draft stays in the prompt line, and the status says so. Enter sends it when
the turn has ended. Only the keys and the buttons of an approval answer it.
Enter does not, so none of the buttons looks like the default.

Type `/` to see commands. The last row says how many more follow. Up and
Down highlight a match. Tab fills the composer without running the command.
For example, type `/mo` and press Tab to see model aliases compatible with
the current agent.
Type the start of an alias and press Tab again to finish the name.
Enter applies the selection. Esc closes the menu. Outside menus, Up
and Down recall prompts. Paste inserts text without sending it.

`/usage` shows spending. `/reset` clears the chat and keeps
spending. `/quit` leaves the terminal. The chat history lasts for this
process. For the persistent recorded run see [Local coding run](README.md).

## Read earlier messages

Use the mouse wheel or drag the scrollbar beside the transcript.
Page Up and Page Down move by the visible height of the transcript.
Ctrl+Home jumps to the first message. Ctrl+End returns to the latest
message and follows the reply as it arrives. Home and End still move
the cursor in the draft. The editor stays in place while you scroll.
In terminals that capture the mouse, hold Shift to select text with
the terminal's own controls.

The scrollbar marks your prompts, the actions that needed your decision
and the errors. Click a mark to go there. In the window, point at a mark
to see what it is.

Click a tool row to read the output that came back. Click it again or press
Esc to close it, and the page returns to where it was. Ctrl+E opens the newest
output and steps to older ones. A long
output is cut and says how much it shows. In the window, `Copy` on the
output takes all of it.

The last line names the keys. A narrow page leaves out the last ones, and
`/help` lists them all.

## Change the theme

Press F4 or enter `/theme`. Move through the choices to preview the
colors. Esc restores the previous theme. Enter saves the selection
for all chats, the agent overview and activity panels.

Use `/theme terminal` for the terminal's own background, `/theme dark`
or `/theme warm` for a dark surface, `/theme light` for a light surface
and `/theme mono` to turn colors off. The saved choice lives in
`$XDG_STATE_HOME/entaxis/agents/theme`, normally
`~/.local/state/entaxis/agents/theme`.

The window uses a dark blue background for `terminal`. The terminal
honors `NO_COLOR`. Select `mono` for a monochrome window. Use Ctrl+wheel
or Ctrl+plus and Ctrl+minus to change the text size. Ctrl+0 restores the
default size. The setting `Text size` keeps it for the next start.

The window draws light behind the page and around a running prompt. It
draws frames only while something moves, and fewer when it has no focus.
The settings `Effects` and `Motion` turn the light and every movement off.
For one start set `ENTAXIS_MOTION=off`:

```sh
ENTAXIS_MOTION=off task gpu
```

`task gpu:gallery` draws the pages as pictures into `build/gallery`
without opening a window. It needs a GPU and the programs of
`task tests:compile`.

## Settings

Press F5, enter `/settings` or click `Settings` in the header. A running turn
goes on behind the page. Up and Down choose a row, Left and Right change its
value, and Enter takes the next one. Ctrl+L sets everything back to the
defaults after a question above the list: Ctrl+L again resets, and Esc keeps
every setting.
Ctrl+R records only in the chat and changes nothing here. Esc goes back.

| Setting | Values | Default | Counts |
|---|---|---|---|
| Model calls per prompt | 1 to 128 | 64 | from the next prompt |
| Budget of a chat | USD 0.01 to 10,000 | USD 0.25 | from the next prompt |
| Agent, Model route | the routes the gateway names | Native, `code` | in the next chat |
| Access | Ask before changes, Read only | Ask before changes | in the next chat |
| Theme, Effects, Motion, Text size | | `terminal`, on, on, 100 % | at once |
| Microphone, Sound output | the connected devices | the system's default | from the next recording or sound |

The budget cannot go below what a chat has spent and reserved. No value lets
an agent change a file without asking. Effects, motion and text size belong to
the window.

The values are in `settings` beside the saved theme. The app does not use a
place inside the project, where an agent could write it. An unknown or invalid
value falls back to the default, and the page says so. A start option such as
`--max-turns` wins for that start, and its row says `Set at start`. A chat from
a script (`--prompt` or a pipe) takes the start options and the defaults only.

Below the settings the page shows what holds now: what a tool, an approved
change and a vendor agent can read and write, whether they have a network, the
agents and their routes, the gateway, and the app itself. The rules of the
sandbox come from the words that start it. A gateway from before this page does
not report the provider, the prices and the limit of a route. The page says so
until that gateway is restarted with a newer build.

## Record and play sound

In an open chat, in the window or the terminal:

1. Enter `/audio` and choose a microphone and an output. Without a choice the
   client uses the system's default. The [settings](#settings) keep the choice.
2. Press Ctrl+R, or click `Record` beside `Send`, and speak.
3. Press Ctrl+R again, or click `Stop`.
4. Enter `/audio` and choose `Play the recording`. `Play a test tone` tries the
   output without a recording.

A red mark, the length and a moving level stay on the page while the
microphone is open. The first recording of a client also says that it stays in
memory and never leaves this computer. When the microphone is muted or turned
down, the row says after three seconds that there is almost no sound. The client
never changes a volume. A chosen device that is not connected is named and never
replaced by a different one.

The microphone also closes after two minutes, when the device goes away, when
you open the overview, the settings or the theme list, when the window is
minimized and when the client ends.

The recording is mono, 16 kHz, 16 bit. It is only in the memory of the client,
never in a file. It is not sent anywhere and not shown to the agent, and nothing
turns it into text yet. `/audio` deletes it, the next recording replaces it, and
it is gone when the client ends.

No reply, tool or pasted text can start a recording. A client that was started
with `--drive` does not record at all: the keys of a program look like those of
a person.

This needs PipeWire and its tools `pw-record`, `pw-play` and `pw-dump`.
[The plan for voice](../design/audio.md) names what comes next.

Two tasks test it. `task tests:compile` builds the test programs, here or on a
build server. `task audio:test` compiles nothing: it starts these programs on a
machine that runs the clients. Each test starts a PipeWire of its own and
checks both directions with a tone there. It never connects to your sound
service. The task also checks that a program of the agent reaches no sound
device. A tone with holes is reported as `device ran dry`: the computer gave
the test too little CPU.

## Work with several agents

Start with `task agents` or press Ctrl+O in a chat. The overview lists
each chat's first prompt, agent, model, latest activity and cost.
With few chats each card also shows text: the end of a reply that still
runs, the start of a finished one, or the action that waits for you.
Arrow keys move the selection. Enter opens it. Esc returns to the
previous chat. Press `n` to create a chat, or `x` to cancel the
current turn of the selected one.

Ctrl+N opens a new chat even while a reply is streaming. It starts with the
agent, model and access of the [settings](#settings). Choose
`/agent` or `/model` there to use a different backend. A new chat
shares the selected workspace. Each chat has its own history, draft,
scroll position and budget. The overview adds the charges of all
chats, and its activity panel names the chat that it shows. Exit with `q`
in the overview after running requests have settled.

The header counts the chats that need you. Ctrl+G opens the most urgent
one: first a chat that waits for your decision, then a failed turn, then
a reply you have not read. Press it again to visit the next one. A dot
marks these chats in the overview. The window also shows the count in its
title, and asks the desktop for attention when a turn stops while you
work elsewhere.

## Inspect a turn

Ctrl+T shows or hides activity, including during a reply. Wide terminals
show one bar for each model call and tool on the time of the turn, the
first visible text time, how many of its model calls the prompt used, tokens
and the budget reservation beside the chat. The window adds the cost of each
call. Narrow terminals show a shorter summary above the input. The time a
turn waits for your decision is a step of its own and no part of the tool. Turn times compare
the last 20 prompts in this chat without that wait. The gateway reports token counts
when usage arrives. Time to first text is available for streamed
responses. Timings use the local clock and include gateway latency.

Use `/chats`, `/new` and `/activity` for the same controls while idle.
F3 opens the overview and F2 toggles activity. The old names `/agents` and
`/stats` still work.

A cost shows two digits below one cent and whole cents above. The activity
panel and `/usage` show it in full.

## Read a file

`read_file` takes a path and returns the whole file, up to 1,000 lines or
32 KiB. A result ends with a whole line. Its first line is not part of the
file and says what follows, for example `[lines 1 to 126 of 126]`. When more
lines follow, it names the offset of the rest. A read past the end says how
many lines the file has. A line that is longer than a result is cut, and the
first line says so.

The row of a read shows the lines that it got, for example
`read_file  AGENTS.md  ✓  lines 1 to 126 of 126  4ms`. Workers read the
same way.

## See what a file holds

`list_files` shows the size and the lines of each file and the number of
entries in each folder. A binary file and one over 1 MiB show their size only.
After 32 MiB of text it stops counting lines and says so.

```text
[3 entries: size, lines, path]
           2 entries  sdk/cases/
  1.9 KiB   61 lines  sdk/README.md
120.4 KiB          -  sdk/logo.png
```

`outline` shows the structure of one file without its text. Each row gives the
lines of an item in the words of a read, then the offset and the limit that
read them with `read_file`:

```text
[69 lines, 2.4 KiB, 2 items. Each row: lines, offset, limit, item. Give offset and limit to read_file as they are]
1 to 69    0  69  # Start
13 to 41  12  29    ## Install
```

It knows Markdown, Spec, Rust, Go, TypeScript and JavaScript, Python, YAML,
JSON and TOML. A half-written file has an outline too: when brackets do not
match, the indentation says where an item ends. A file with too many items
leaves out the deepest ones first, and the first line of the result says so.
The row of the call shows the number of items.

## Search the project

A search shows each line that matches, and of a long line the part around the
match. The first line of the result counts the matches. When not all of them
fit into 16 KiB, it says how to ask for the rest: `skip:87 text` leaves out the
first 87.

A search stops after 4096 files and folders or 32 MiB of text, and says where.
The result also names what was left out:

- files over 1 MiB, files that are not UTF-8 and files with a second hard link
- a part of each folder with more than 4096 entries
- folders of builds and caches, such as `target`, `build` and `node_modules`. A
  search of such a folder itself works.

It does not name pictures and other binaries, nor `.git` and secrets, which no
tool opens.

The text is literal, and upper and lower case differ. `i:text` finds both, and
`glob:*.rs text` searches only files with such a name. To find a text that starts
like one of these, put `glob:* ` in front of it.

## Read several files at once

On a compatible Chat Completions route, ask Native to read several
files in parallel. For example, try “Read README.md and AGENTS.md
in parallel and compare the build instructions.” The model decides
whether to group the calls.

A group can contain two to eight independent `list_files`, `read_file`,
`search` or `outline` calls. Native checks the entire group before starting any
tool. Each tool runs in its own sandbox. It is stopped after 30 seconds, and
it ends with the app, also when the app is killed. The agent then reads that a
look changed nothing and how to ask for less, or that a part of a change may be
done. A tool that breaks does not end the turn: the agent reads that it gave no
result. If it broke while it looked at what a change would meet, nobody is
asked. When the tools of three replies in a row only break, the turn ends,
because the agent can do nothing more. Check then that bubblewrap can start a
sandbox. The next model request includes all the results in the order requested,
with the original call IDs.
Activity counts each tool separately. The group uses one model turn.

A tool gets three open handles from the app: its call, a place for its answer
and an error output that nobody reads. The program of Claude Code or Codex gets
the same three. Right before the start the app marks every other file and
connection that it holds open, and a marked one stays with the app.

**Limit:** the app does several things at once. A handle that another thread
opens without the mark, after the app has marked the others and before the tool
has started, still reaches the tool.

If the next request has no room on the route, the gateway sends less of
the chat. Your scrollback and the session stay complete. Every result is
sent whole, or as one line that names the tool, the path and the lines
and says why the text is gone. It is never cut in the middle. The rule is
`fit` in `runtime/native/context.spec`:

1. The newest results stay whole. These go first, in this order: a result
   that a later call of the same kind replaces, a read of a file that
   changed after it, also through a sub-agent, then the oldest result.
2. Changes, failures and refusals keep their text, and so does a result
   that is no longer than its line.
3. A result that has no room even alone says so. The model then asks for
   a smaller part.
4. The oldest prompt and answer pairs go when they leave less than half
   of the room for the results of this prompt.
   A chat also sends no more than its 32 newest pairs. When older ones are
   gone, one line in the prompt says so to the model, and one note in the
   chat says so to you.
5. If the calls and the lines leave no room for the newest round, the
   oldest rounds go as a whole. One line says how many. A call never loses
   its result, and no prompt or answer goes for that round.

The client and the gateway both apply this rule:

| Part | What it knows | Protects a chat against |
|---|---|---|
| Client, before each call | The context and the reply of the route. It leaves room for the definitions of the tools and never sends more than 2 MiB, one message to the gateway | A gateway from before this rule. It cuts all results of a long chat to one short length |
| Gateway, before it sends the packet | The exact size on the wire of the route | A client from before this rule |

So a new client works with a gateway that still runs an older version. It
keeps the newest round whole as well. It does not know the wire of the
route, so it can remove one more of the older results, and at most two more
of the oldest rounds, than the gateway would.

A worker does not apply the rule: a task that has no room ends with
`context-full`.

The gateway checks the serialized request size, including JSON escaping,
after reserving room for the reply. The activity panel totals tokens
across all model calls for your prompt. Only a prompt that has no room
with the instructions alone is refused, before that call incurs a charge.

## Hand parts of the work to sub-agents

A question that needs many files can fill the context of a chat before its
answer. Native can then hand parts of the work to sub-agents with one
`delegate` call. Each one starts with its own instruction and an empty history.
What it reads stays with it, and the chat gets only its answer. Ask for it, for
example: "Write the user guide of this project. List the files, then let one
sub-agent write each section."

The chat shows a row for each sub-agent: its title, its state, its model calls,
its cost and what it does now. Below it stand the files that it changed, or the
reason why it stopped. Click a row to see all that it read and wrote. F6 opens
the first one, then the next one, and then the chat again. Esc goes back to the
chat and does not cancel the turn. The activity panel lists the sub-agents too.

A sub-agent has the workspace, the model route and the rights of its chat. In a
read-only chat it only reads. Each change needs your decision in the chat, one
at a time, and the question ends with the sub-agent that asks, for example
`asked by sub-agent 2, Guide`. The others go on meanwhile. Two edits of one file
come one after the other, and the second one has to match the file as it is
then.

These limits hold, and [delegation.spec](../sdk/delegation.spec) is their source:

- One call has one to six tasks. Three run at the same time.
- Each one can use as many model calls as a prompt of the chat.
- All of them spend from the budget of the chat. A call that has no room waits
  for the bill of another one, or its sub-agent stops. One call always stays for
  the chat, so that it can use the answers.
- All answers together have 24,000 characters. A longer one keeps its beginning
  and says how much is missing. A long result belongs in a file.
- A prompt has one hour, also while a question waits for you. The sub-agents end
  five minutes before it, so that the chat can still use what is ready.
- A sub-agent has no sub-agents.

Esc in the chat cancels all of them. A file that one has written stays, and its
row names it. When a sub-agent fails, the chat reads why, which files it changed
and which ones it had read.

Only the terminal client and the window offer sub-agents, because only they can
show them. One-shot `-p` requests, piped input, workers and the vendor agents
have none.

## Use a client from a program

Start either client with `--drive NAME` to let a program see and use it.
The start takes a terminal of its own, and each request is one command in
another one:

```sh
task gpu -- --drive me                                     # start
build/bin/entaxis-window drive me snapshot                 # read the page
build/bin/entaxis-window drive me type "What is in here?"  # write
build/bin/entaxis-window drive me key Enter                # send
build/bin/entaxis-window drive me wait idle --within 600   # wait for the end
build/bin/entaxis-window drive me picture page.png         # take a picture
build/bin/entaxis-window drive me key Ctrl+D               # stop
```

`task tui -- --drive me` starts the terminal client instead. The requests stay
the same.

The program sees the page as a person does, and its input takes the same
way: events of the window, or bytes in the pseudo terminal of the terminal
client. These are the requests:

| Request | Effect |
|---|---|
| `snapshot` | Print the page: every message, the draft with its cursor, the status, the chats and the parts |
| `picture FILE.png` | Save the frame of the window. The terminal prints its cells |
| `click PART`, `focus PART` | Use a part of the page by its name, or only select it |
| `point X Y` | Click a point of the window, or a column and row |
| `type TEXT`, `key KEY` | Enter a text, or a key such as `Enter`, `PageUp` or `Ctrl+N` |
| `scroll N`, `resize W H` | Turn the wheel, up with a positive number, or change the size |
| `wait SIGN [VALUE]` | Return when the page shows the sign, such as `answered`, `review` or `text VALUE` |

The snapshot ends with the names of the parts. A button has the name that a
person reads on it, such as `1 needs you`. The others have a number:

- `Chat 2`: a card of the overview
- `Output 1`: the row of a tool call, which opens and closes its output
- `Sub-agent 1`: the row of a sub-agent, which opens its page
- `Prompt mark 1`, `Action mark 1`, `Failure mark 1`: a mark on the scrollbar
- `Copy`, `Copy 2`: the buttons in view, from the top
- `Step 3 · read_file a.rs`: the bar of a step, which takes no click
- `Model calls per prompt`, `Budget of a chat`: a row of the settings page. A
  click takes the next value. `focus` and the keys `Left` and `Right` go both ways

A part that is out of view has no name yet. Scroll to it first.

A request prints the page after its input took effect. A picture right after
an input can show the page while it still moves. Take another one then.
`--json` prints all of it as data, and `wait --within SECONDS` sets the limit. A refusal or a sign
that does not come ends with 1.

Remote control is off without the option. The client then listens on a
socket in `$XDG_RUNTIME_DIR/entaxis-drive`, which only the same user can
open, and shows `Remote control` for as long as it runs. A program cannot
approve or deny a change: the approval stays with the person. It also cannot
raise the model calls or the budget, or allow changes where the settings say
read only. Only a client that also starts with `--test-project` takes these
from a program, and its sign says so. Use that for a throwaway project.

Without a terminal, `entaxis-chat --native --drive NAME` runs on a pseudo
terminal of its own with 120 columns and 40 rows.

The scenarios of a person are in [drive.spec](../tui/native/drive.spec), one
source for both clients. `task drive:check` runs them against the programs in
`build/bin` with a synthetic model service, a real gateway, a new project
and a display of its own through `Xvfb`. It keeps the last picture of each in
`build/drive`. `task drive:check -- two-chats` runs one of them, and
`task drive:check -- --by-hand window` starts a client with the same service
and prints the command to use it.

## Model routes

Native can use Chat Completions, Responses and Messages. A Codex route
needs Responses. A Claude Code route needs Messages. A model served on
RunPod is an upstream. Choose the protocol the endpoint serves. For
example, a Chat Completions endpoint can supply a Native route named
`runpod-code`. A provider name alone does not establish protocol support.

For a private HTTPS endpoint, set the upstream's `base_url` to the API
root, without the operation or a trailing slash. Set `wire` to
`chat-completions`, `responses` or `messages`. For file credentials use
`{"kind":"file","path":"/absolute/private/file"}`. Keep that file
readable only by the gateway owner. Set the route's actual upstream model
ID, context and output limits, and rates in millionths of a US dollar per
million tokens. The gateway uses them to bound a turn before it sends a
prompt. A missing charge can keep a reservation open.

A call that finds no gateway costs nothing. A gateway that starts again in the
middle of a turn gives a new quote, and the turn goes on when a call costs no
more than before. Otherwise the turn ends and says what changed.

A provider that answers 429 has billed nothing, and neither has OpenRouter when
it answers 503. The client sends such a call again after 2, 5, 15 and 45
seconds, and also when it finds no gateway. The status line shows why it waits,
and Esc ends the turn. Every other error can hide a charge, so the client never
sends that call again.

A route for Native needs a `context` of more than 8,192. The client counts
a byte as a token. It keeps the reply free, 2,048 for the request around
the chat, and 512 for each tool on offer. With a reply of 512 and eight
tools, 8,192 leaves 1,536 bytes for the chat, and its oldest rounds go
after a few calls. The gateway starts with such a route. A prompt that has
no room at all ends with `Context full`.

Native streams Chat Completions. Its other wires display a complete
answer in one step. For Codex and Claude Code the gateway previews text
as it arrives, then releases the validated response to the CLI once
usage is known. Cancellation suppresses the rest of the preview and
waits for that charge. Tool activity appears inline. The transcript
never runs terminal commands from an answer.

Before the first call of a turn the app asks the gateway for the price and
the tools. A busy gateway can answer late. A cancel ends this wait at once and
costs nothing. After 140 seconds without an answer the turn ends with
`Gateway unavailable`. The gateway runs eight model calls at the same time, and
one more waits. A cancel ends this wait too, and the call costs nothing. A call
that already runs when its app cancels or ends goes on to its bill. It no longer
counts as one of the eight, but no more than 32 calls run in all.

A reply can take 30 minutes. The gateway gives it up after two minutes
without a new piece, or after ten when the provider sends the answer in one
step. The text that came stays on the page and ends with `The reply broke off
here.`, and the turn names the reason. Its charge is not known then, so the
reservation stays.

When the provider refuses a request, nothing is charged. The page names the
route and what to check: the price cap, the no-data condition, the parameters,
the model, the key or the credits. OpenRouter may use only the one host of the
route, so the turn ends when this host asks more than the cap.
The page shows a code too, such as `provider-http-404-no-host` when no host may
take the request. The text of the provider is neither shown nor kept, and the
model gets the code only.

A route can bound how much its model thinks. `"effort"` is `none`, `low`,
`high` or `max`, and the gateway sends it with each request. Thinking is
paid as output and counts against the route's `output`. Without the setting
the provider decides. The gateway refuses another word with
`unknown-effort`, and the setting on a Messages upstream with
`effort-not-on-messages`. For Codex the route's setting replaces the one of
the client. When a provider counts the thinking, the gateway prints a line
for each reply: `usage code input 91 output 9 thinking 7`.

A model gets back what it thought before each tool call, with the text it
wrote beside that call, as its provider sent both. No other model and no
other upstream gets it. The app holds it in memory for one prompt. It is in
no saved chat, log, view or question to you, so the next prompt and a chat
opened with `--resume` go on without it. It counts against the `context` of
the route and goes together with the oldest calls. A worker keeps its calls
and gives up only its oldest thoughts. When a provider refuses the thoughts,
the gateway sends the request once more without them. The app and the gateway
must both be new enough. With an older one, a model starts to think again
after each call.

### Example configuration

This example expects a gateway serving a Responses endpoint under
`/v1` on loopback. Replace the port, model, limits and prices with
the gateway operator's values. The zero rates are for a free local
test service. No endpoint starts when the file is checked.

```json
{
  "version": 1,
  "upstreams": [
    {
      "name": "local",
      "base_url": "http://127.0.0.1:4100/v1",
      "wire": "responses",
      "credential": {"kind": "local"}
    }
  ],
  "routes": [
    {
      "alias": "code",
      "model": "local-code",
      "upstreams": ["local"],
      "context": 131072,
      "output": 4096,
      "limit": 0,
      "prompt_micros_per_million": 0,
      "completion_micros_per_million": 0
    }
  ]
}
```

Add a Messages upstream and a second route for Claude Code. The
terminal needs only the public aliases. Restart the gateway after
editing its routing file and reopen `/model` to refresh the list.
