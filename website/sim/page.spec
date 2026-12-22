/// Six stories about one support agent that play in the page, one after another. The compiled
/// module tells each story by its own clock. This file holds the view of a story and what the page
/// does with the process. A browser host copies what the module emits and stores into it:
/// `data-value` and `data-vars` name stored fields, `data-when` shows an element while a value
/// matches, `data-auto` acts on the process once a value matches, and `data-each` repeats its first
/// child.
package agents-sim;
use agents-brand, agents-picture, entaxis-ui-kit, entaxis-ui-kit-web, entaxis-ui-styles, html;

/// Static documents of the simulation.
domain pages;

/// A story of the module. The page plays them in this order.
struct Story {
    word: String,
    label: String,
    title: String,
    intro: String,
    ending: agents-picture::Ending,
}

/// A text for the time in which the values match. A stored value can stand in it.
struct Caption {
    when: String,
    text: String,
    value: String,
    after: String,
}

/// Names of the module and their words on the page.
struct Name {
    on: String,
    label: String,
}

/// The end of a story whose result is a fixed text.
fn ending(word: String, stored: String, text: String,
    counts: List<agents-picture::Count>) -> agents-picture::Ending {
    {
        when: "simulation:act=end simulation:story=" + word,
        stored: stored,
        text: text,
        counts: counts,
    }
}

/// The stories, their titles and their results. The module plays the same words.
fn stories() -> List<Story> {
    let session = bot() + ".session:";
    let answer = bot() + ".session.agent:answer";
    let calls = {value: bot() + ".issues:issues.length", unit: " tool call"};
    [
        {
            word: "crash",
            label: "Crash",
            title: "An agent that survives a crash",
            intro: "The process of this agent will stop during a tool call. Will it call the \
                tool twice?",
            ending: ending("crash", answer, "", [{value: "host:crashes", unit: " crash"}, calls]),
        },
        {
            word: "tools",
            label: "Tools",
            title: "An agent that uses only granted tools",
            intro: "This agent may read issue 42 and nothing else. The model will ask for more.",
            ending: ending(
                "tools",
                answer,
                "",
                [{value: "host:refusals", unit: " requests refused"}, calls],
            ),
        },
        {
            word: "evidence",
            label: "Proof",
            title: "A task closes only with evidence",
            intro: "The model will answer without a look at the issue. Does that close the task?",
            ending: ending(
                "evidence",
                "",
                "The task stays open",
                [
                    {value: inbox() + ":results.length", unit: " tasks closed"},
                    {value: calls.value, unit: " tool calls"},
                ],
            ),
        },
        {
            word: "budget",
            label: "Budget",
            title: "An agent that stays within budget",
            intro: "This run may cost 10 units, a made-up currency. The model will try to cost \
                more.",
            ending: ending(
                "budget",
                answer,
                "",
                [{value: session + "spent", unit: " of 10 units spent"}],
            ),
        },
        {
            word: "duplicate",
            label: "Repeats",
            title: "A repeated message becomes one task",
            intro: "One chat message arrives three times, and two workers want it.",
            ending: ending(
                "duplicate",
                inbox() + ":entries.length",
                " task",
                [
                    {value: inbox() + ":results.length", unit: " result"},
                    {value: "host:refusals", unit: " refusals"},
                ],
            ),
        },
        {
            word: "access",
            label: "Access",
            title: "An agent that stops when access ends",
            intro: "Somebody withdraws the access of this agent while a tool call runs.",
            ending: ending(
                "access",
                "",
                "No answer was given",
                [calls, {value: session + "messages.length", unit: " results used"}],
            ),
        },
    ]
}

/// One sentence for an act of some stories, while the process runs.
fn told(words: String, act: String, text: String) -> Caption {
    read(words, act, text, "", "")
}

/// The same with a stored value between two texts.
fn read(words: String, act: String, text: String, value: String, after: String) -> Caption {
    {
        when: "simulation:act=" + act + " simulation:story=" + words + " host:state=running",
        text: text,
        value: value,
        after: after,
    }
}

/// What the page says about the process itself.
fn process_captions() -> List<Caption> {
    let act = "simulation:act=crash host:state=running host:process";
    [
        {when: "host:state=loading", text: "Loading the agent.", value: "", after: ""},
        {
            when: "host:state=failed",
            text: "The agent could not run in this browser.",
            value: "",
            after: "",
        },
        {
            when: act + "=1",
            text: "The result is still on its way when the process crashes.",
            value: "",
            after: "",
        },
        {
            when: "host:state=crashed",
            text: "The process is gone. Its stored records stay.",
            value: "",
            after: "",
        },
        {
            when: act + "!=1",
            text: "A new process starts and loads the records.",
            value: "",
            after: "",
        },
    ]
}

/// The acts that several stories share. The first story explains each part of the picture.
fn shared_captions() -> List<Caption> {
    let others = "tools|evidence|budget|access";
    let all = "crash|" + others;
    let ceiling = bot() + ".session:reservation.ceiling";
    let spent = bot() + ".session:spent";
    let lease = inbox() + ":subscription.lease";
    [
        told(
            "duplicate|" + all,
            "deliver",
            "A chat message asks: is issue 42 open? It waits in the inbox.",
        ),
        read(
            "crash|duplicate",
            "claim",
            "A worker takes the task for ",
            lease,
            " time steps. The orange ring shows the time left.",
        ),
        told("crash", "assign", "The worker starts an agent for this task."),
        read(
            others,
            "claim|assign",
            "A worker takes the task for ",
            lease,
            " time steps and starts an agent.",
        ),
        read(
            "crash",
            "reserve simulation:turn=1",
            "Before a model call the agent sets aside the most it can cost: ",
            ceiling,
            " of its 10 units.",
        ),
        told(
            "crash",
            "prepare|send simulation:turn=1",
            "The model client checks the question and sends it to the model, an outside service.",
        ),
        read(
            "crash",
            "bill simulation:turn=1",
            "The model reports the real price: ",
            spent,
            " units. The rest is free again.",
        ),
        told(
            "tools|evidence|access",
            "reserve|prepare|send|bill simulation:turn=1",
            "The agent asks the model. It pays from a budget of 10 units, a made-up currency.",
        ),
        told(
            "crash|budget|access",
            "ask",
            "The model wants to read issue 42. The agent may do that.",
        ),
        told(
            all,
            "read",
            "The tool client sends the call to the issue tracker, an outside service.",
        ),
        told("tools|budget", "result", "The issue tracker answers: issue 42 is open."),
        told(
            "crash|tools",
            "reserve|prepare|send|bill simulation:turn=2",
            "The model gets the tool result in a second call, paid from the same budget.",
        ),
        told(
            "crash|tools|budget",
            "answer",
            "The model answers, and the tool result supports it.",
        ),
        told("crash|tools|budget", "complete", "The worker closes the task with this answer."),
    ]
}

/// What only one story has.
fn own_captions() -> List<Caption> {
    [
        told(
            "crash",
            "readAgain",
            "The same call comes again. The tool client refuses it: its record says the call was \
                sent.",
        ),
        told("crash", "result", "The result of the first call arrives."),
        told("crash", "end", "The process crashed once. The tool was called once."),
        told(
            "tools",
            "askOrder",
            "The model asks for an order. The agent was not given that tool, so it refuses.",
        ),
        told(
            "tools",
            "askOther",
            "The model asks for issue 43. The agent may read only issue 42, so it refuses.",
        ),
        told("tools", "ask", "Now the model asks for issue 42. That is allowed."),
        told("tools", "end", "Two requests were refused. Only the granted one reached the tool."),
        told("evidence", "answer", "The model answers that issue 42 is open. Nobody looked."),
        told(
            "evidence",
            "complete",
            "The worker refuses to close the task: no tool result supports the answer.",
        ),
        told("evidence", "wait", "The time of worker one runs out."),
        told("evidence", "claimAgain", "Worker two takes the same task and can try again."),
        told("evidence", "end", "An answer alone does not close a task."),
        told(
            "budget",
            "billHigh",
            "The model charges 7 units. Only 6 were set aside, so the agent refuses.",
        ),
        told(
            "budget",
            "reserve|prepare|send simulation:turn=1",
            "Before a model call the agent sets aside the most it can cost, here 6 units.",
        ),
        told("budget", "bill", "The corrected charge of 6 units is accepted. 4 units are left."),
        told(
            "budget",
            "reserveHigh",
            "The next call could cost 6 units. Only 4 are left, so the agent refuses it.",
        ),
        told(
            "budget",
            "reserveLow|prepare|send simulation:turn=2",
            "Another provider costs at most 4 units. That fits.",
        ),
        told("budget", "billAll", "The call cost 4 units. The budget is used up."),
        told("budget", "end", "The run never spent more than its 10 units."),
        told(
            "duplicate",
            "deliverAgain simulation:time=1",
            "The same message arrives again. The inbox knows it and adds nothing.",
        ),
        told(
            "duplicate",
            "deliverChanged",
            "A changed copy arrives: another sender, no issue. The inbox refuses it.",
        ),
        told(
            "duplicate",
            "claimTwo",
            "Worker two wants the same task. The inbox refuses: worker one has it.",
        ),
        told("duplicate", "wait", "Worker one does not finish. Its time runs out."),
        told("duplicate", "claimAgain", "Now worker two may take the task."),
        told(
            "duplicate",
            "finishOne",
            "Worker one reports too late. The inbox refuses its result.",
        ),
        told("duplicate", "finishTwo", "Worker two reports its result. The task is done."),
        told(
            "duplicate",
            "deliverAgain simulation:time!=1",
            "The message arrives once more. There is still one task.",
        ),
        told("duplicate", "end", "Three equal messages became one task with one result."),
        told("access", "revoke", "The access is withdrawn. Inbox, worker and agent stop at once."),
        told(
            "access",
            "result",
            "The tool result still arrives. The stopped tool client refuses it.",
        ),
        told("access", "complete", "The worker cannot close the task any more."),
        told("access", "end", "After the withdrawal no result was used and no answer given."),
    ]
}

/// All texts below the title. At most one of them matches.
fn captions() -> List<Caption> {
    process_captions() + map(stories(), |s| told(s.word, "open|install", s.intro))
        + shared_captions()
        + own_captions()
}

/// The words of the event stream. The first name that matches counts.
fn names() -> List<Name> {
    [
        {on: bot() + ".session.agent.*", label: "conversation"},
        {on: bot() + ".session.*", label: "session"},
    ]
        + map(places(), |p| {on: p.on, label: lower(p.label)})
        + [
            {on: bot() + "*", label: "agent"},
            {on: "simulation.desk.*", label: "desk"},
            {on: "host.*", label: "process"},
            {on: "simulation.*", label: "story"},
        ]
}

/// The parts of the agent, each with its own stored record.
fn parts() -> List<Name> {
    let b = bot();
    [
        {on: "simulation", label: "story"},
        {on: "simulation.desk", label: "desk"},
        {on: "simulation.desk.inbox", label: "inbox"},
        {on: "simulation.desk.worker", label: "worker"},
        {on: b, label: "agent"},
        {on: b + ".session", label: "run and budget"},
        {on: b + ".session.agent", label: "conversation"},
        {on: b + ".router", label: "model client"},
        {on: b + ".broker", label: "tool client"},
        {on: b + ".chats", label: "model (recorded)"},
        {on: b + ".issues", label: "issue tracker (recorded)"},
        {on: b + ".orders", label: "order tool (not used here)"},
    ]
}

/// The words of the stories after one of them, as one condition.
fn after(word: String) -> String {
    let all = map(stories(), |s| s.word);
    let at = filter(range(len(all)), |i| all[i] == word)[0];
    "simulation:story=" + join_with(map(range(len(all) - at - 1), |i| all[at + 1 + i]), "|")
}

/// The story that plays after another one.
fn next_word(word: String) -> String {
    let all = map(stories(), |s| s.word);
    let at = filter(range(len(all)), |i| all[i] == word)[0];
    if at + 1 < len(all) { all[at + 1] } else { all[0] }
}

examples next_word {
    case("crash") => "tools";
    case("access") => "crash";
}

/// The page, the chooser, the title and the caption.
fn page_rules() -> List<String> {
    [
        css_rule("[hidden]", [["display", "none !important"]]),
        css_rule(
            "main",
            [
                ["display", "grid"],
                ["gap", ".75rem"],
                ["box-sizing", "border-box"],
                ["width", "min(calc(100% - 2rem),76rem)"],
                ["max-width", "none"],
                ["margin-inline", "auto"],
                ["padding", ".75rem 0 3rem"],
            ],
        ),
        css_rule("main>*,#stage>*,#side>*", [["min-width", "0"]]),
        css_rule(
            "#stories",
            [
                ["display", "grid"],
                ["grid-template-columns", "repeat(6,minmax(0,1fr))"],
                ["gap", ".5rem"],
            ],
        ),
        css_rule(
            "#stories button",
            [
                ["display", "grid"],
                ["align-content", "center"],
                ["gap", ".35rem"],
                ["min-height", "44px"],
                ["padding", "0"],
                ["border", "0"],
                ["background", "transparent"],
                ["color", "var(--muted)"],
                ["font", "560 .8rem/1.2 var(--sans)"],
                ["white-space", "nowrap"],
                ["text-align", "start"],
                ["cursor", "pointer"],
            ],
        ),
        css_rule(
            "#stories button:hover,#stories button:has(.playing:not([hidden]))",
            [["color", "var(--kit-ink)"]],
        ),
        css_rule(
            "#stories .segment",
            [
                ["display", "block"],
                ["height", "5px"],
                ["border-radius", "3px"],
                ["overflow", "hidden"],
                ["background", "#44594f"],
            ],
        ),
        css_rule(
            "#stories .segment span",
            [["display", "block"], ["height", "100%"], ["background", "var(--kit-accent)"]],
        ),
        css_rule(
            "#stories .segment .playing",
            [
                ["width", "calc(100%*(var(--beat) + 1)/max(1,var(--length)))"],
                ["transition", "width .8s"],
            ],
        ),
        css_rule(
            "#title",
            [
                ["display", "flex"],
                ["align-items", "center"],
                ["justify-content", "space-between"],
                ["gap", ".75rem"],
                ["min-height", "44px"],
            ],
        ),
        css_rule(
            "#title .kit-heading",
            [
                ["margin", "0"],
                ["font-size", "clamp(1.05rem,2vw,1.35rem)"],
                ["line-height", "1.2"],
                ["color", "var(--kit-accent)"],
                ["text-wrap", "balance"],
            ],
        ),
        css_rule(
            "#caption",
            [
                ["margin", "0"],
                ["min-height", "3.9em"],
                ["font-size", "1.15rem"],
                ["line-height", "1.3"],
                ["text-wrap", "balance"],
                ["color", "var(--kit-ink)"],
            ],
        ),
        css_rule("#controls", [["display", "flex"], ["gap", ".5rem"], ["flex", "none"]]),
        css_rule(
            "#controls button",
            [
                ["min-height", "44px"],
                ["min-width", "4.25rem"],
                ["padding", "0 .75rem"],
                ["border", "1px solid var(--line)"],
                ["border-radius", "var(--button-radius)"],
                ["background", "transparent"],
                ["color", "var(--kit-ink)"],
                ["font", "560 .9rem/1 var(--sans)"],
                ["cursor", "pointer"],
            ],
        ),
        css_rule("#controls button:hover", [["background", "var(--tint)"]]),
        css_rule("#stage", [["display", "grid"], ["gap", "1rem"], ["align-items", "start"]]),
        css_rule("#side", [["display", "grid"], ["gap", "1rem"]]),
        css_rule(
            ".panel",
            [
                ["border", "1px solid var(--line)"],
                ["border-radius", "var(--panel-radius)"],
                ["background", "var(--kit-surface)"],
            ],
        ),
        css_rule("#picture", [["overflow", "hidden"]]),
        css_rule(
            "@media (max-width:45.99rem)",
            css_rule("#picture", [["margin-inline", "-.5rem"]])
                + css_rule("#side .budget", [["display", "none"]]),
        ),
        css_rule(
            "@media (min-width:46rem)",
            css_rule("#caption", [["font-size", "1.5rem"], ["min-height", "2.6em"]]),
        ),
        css_rule(
            "@media (min-width:68rem)",
            css_rule("#stage", [["grid-template-columns", "minmax(0,1fr) 22rem"]]),
        ),
        css_rule(".quiet", [["color", "var(--muted)"], ["font-size", ".9rem"], ["margin", "0"]]),
        css_rule("h2", [["margin", "0"], ["font-size", "1rem"]]),
    ]
}

/// The event stream, the budget and the details.
fn reading_rules() -> List<String> {
    [
        css_rule(
            "#stream",
            [
                ["padding", ".8rem 1rem"],
                ["overflow", "hidden"],
                ["min-height", "17.2rem"],
                ["box-sizing", "border-box"],
            ],
        ),
        css_rule("ol", [["list-style", "none"], ["margin", "0"], ["padding", "0"]]),
        css_rule("#stream ol", [["margin-top", ".6rem"]]),
        css_rule(
            "#stream li",
            [
                ["display", "grid"],
                ["grid-template-columns", "auto minmax(0,1fr) auto"],
                ["align-items", "baseline"],
                ["gap", "0 .6rem"],
                ["padding", ".16rem 0 .16rem .6rem"],
                ["border-inline-start", "3px solid var(--line)"],
                ["font-size", ".8rem"],
                ["line-height", "1.4"],
            ],
        ),
        css_rule("#stream li+li", [["margin-top", ".15rem"]]),
        css_rule("#stream .event", [["font", ".78rem/1.4 var(--mono)"]]),
        css_rule(
            "#stream .way",
            [
                ["color", "var(--muted)"],
                ["overflow", "hidden"],
                ["text-overflow", "ellipsis"],
                ["white-space", "nowrap"],
            ],
        ),
        css_rule("#stream .outcome", [["color", "var(--muted)"]]),
        css_rule(
            "#stream li[data-fresh]",
            [["border-color", "var(--kit-accent)"], ["animation", "appear .4s ease-out both"]],
        ),
        css_rule(
            "#stream li[data-outcome=refused],#stream li[data-outcome=stopped]",
            [["border-color", "var(--stop)"]],
        ),
        css_rule(
            "#stream li[data-outcome=refused] .outcome,#stream li[data-outcome=stopped] .outcome",
            [["color", "var(--stop)"], ["font-weight", "600"]],
        ),
        css_rule("#stream li[data-outcome=moved] .outcome", [["display", "none"]]),
        css_rule(
            "main:has(.closing:not([hidden])) #stream \
                li:is([data-event=invalidate],[data-event=finish]):not([data-outcome=refused])",
            [["opacity", ".5"]],
        ),
        css_rule(".refusal:not(:empty)::before", [["content", "\": \""]]),
        css_rule(".source:not(:has([data-name]:not([hidden])))+.arrow", [["display", "none"]]),
        css_rule(
            "#readings",
            [
                ["display", "grid"],
                ["grid-template-columns", "repeat(auto-fit,minmax(min(20rem,100%),1fr))"],
                ["gap", ".7rem 2.5rem"],
                ["padding", ".8rem 1rem"],
            ],
        ),
        css_rule(
            ".track",
            [
                ["display", "flex"],
                ["height", "18px"],
                ["margin", ".6rem 0 .5rem"],
                ["border-radius", "9px"],
                ["overflow", "hidden"],
                ["background", "var(--kit-background)"],
                ["border", "1px solid #547a6d"],
            ],
        ),
        css_rule(
            ".track .spent",
            [
                ["width", "calc(var(--spent)*10%)"],
                ["background", "var(--kit-accent)"],
                ["transition", "width .6s"],
            ],
        ),
        css_rule(
            ".track .held",
            [
                ["width", "calc(var(--held)*10%)"],
                ["background", "repeating-linear-gradient(135deg,#f0bc86 0 5px,#7a5a38 5px 9px)"],
                ["transition", "width .6s"],
            ],
        ),
        css_rule(".budget:not(:has(.open:not([hidden])))", [["--held", "0 !important"]]),
        css_rule(
            ".budget p,.totals",
            [["display", "flex"], ["flex-wrap", "wrap"], ["gap", ".2rem 1rem"], ["margin", "0"]],
        ),
        css_rule(".budget p", [["font-size", ".9rem"]]),
        css_rule(
            ".budget p>span",
            [
                [
                    "counter-reset",
                    "spent var(--spent) held var(--held) free calc(10 - var(--spent) - \
                        var(--held))",
                ],
            ],
        ),
        css_rule(
            ".budget .n-spent::after",
            [["content", "\" \" counter(spent)"], ["font-weight", "650"]],
        ),
        css_rule(
            ".budget .n-held::after",
            [["content", "\" \" counter(held)"], ["font-weight", "650"]],
        ),
        css_rule(
            ".budget .n-free::after",
            [["content", "\" \" counter(free)"], ["font-weight", "650"]],
        ),
        css_rule(
            ".n-spent::before,.n-held::before",
            [
                ["content", "\"\""],
                ["display", "inline-block"],
                ["width", ".7em"],
                ["height", ".7em"],
                ["margin-inline-end", ".4em"],
                ["border-radius", "2px"],
                ["background", "var(--kit-accent)"],
            ],
        ),
        css_rule(".n-held::before", [["background", "#f0bc86"]]),
        css_rule(".totals", [["margin-top", ".6rem"]]),
        css_rule(".totals dt", [["color", "var(--muted)"], ["font-size", ".9rem"]]),
        css_rule(
            ".totals dd",
            [["margin", "0"], ["font-weight", "650"], ["white-space", "nowrap"]],
        ),
        css_rule(
            "#details>summary",
            [
                ["min-height", "44px"],
                ["cursor", "pointer"],
                ["align-content", "center"],
                ["color", "var(--kit-accent)"],
            ],
        ),
        css_rule("#details h2", [["margin", "1.25rem 0 .5rem"]]),
        css_rule(
            "#details ol",
            [["max-height", "22rem"], ["overflow-y", "auto"], ["padding", ".75rem 1rem"]],
        ),
        css_rule(
            "#details li",
            [
                ["display", "grid"],
                ["grid-template-columns", "repeat(auto-fit,minmax(9rem,1fr))"],
                ["gap", "0 1rem"],
                ["padding", ".2rem 0"],
                ["font", ".8rem/1.5 var(--mono)"],
                ["overflow-wrap", "anywhere"],
            ],
        ),
        css_rule(
            "#details .content",
            [["white-space", "pre-wrap"], ["grid-column", "1/-1"], ["color", "var(--muted)"]],
        ),
        css_rule(
            "#facts ul",
            [
                ["margin", ".5rem 0 0"],
                ["padding-inline-start", "1.2rem"],
                ["max-width", "72ch"],
                ["color", "var(--muted)"],
            ],
        ),
        css_rule("#facts li+li", [["margin-top", ".35rem"]]),
    ]
}

/// Check the theme before writing a file.
#[domain(pages)]
system Site {
    state {
        files: Map<String, String> = {};
    }

    operation build() {
        let theme = kit_css(brand_theme());
        require theme.code == "" else invalid-theme;
        update {
            files: {
                "index.html": SimulationPage(),
                "mark.svg": brand_icon(),
                "theme.css": theme.css + document_layout()
                    + join_with(
                        brand_rules() + page_rules() + picture_rules() + reading_rules(),
                        "",
                    ),
            },
        }
    }

    scenario publish {
        step build();
        expect {
            contains(state.files["index.html"], "<main id=\"simulation\"");
            contains(state.files["index.html"], "class=\"mark\"");
            all(edges(), |e| contains(state.files["index.html"], "data-on=\"" + e.on + "\""));
            all(
                stories(),
                |s| contains(state.files["index.html"], "data-word=\"" + s.word + "\""),
            );
            all(stories(), |s| contains(state.files["index.html"], s.ending.when));
            contains(state.files["theme.css"], "prefers-reduced-motion:reduce");
            !contains(state.files["theme.css"], "prefers-color-scheme");
        }
    }
}

/// The name of a node in the stream.
component Side(field: String) {
    <span data-names={field}>
      <Each of={names()} as="n">
        <span data-name={n.on}>{n.label}</span>
      </Each>
    </span>
}

/// The budget of the run, the calls and the answer, read from the records.
component Readings() {
    let session = bot() + ".session:";
    <section id="readings" class="panel" aria-label="The run now">
      <div class="budget" data-vars={"--spent=" + let.session + "spent --held=" + let.session + "reservation.ceiling"}>
        <h2>Budget: 10 units</h2>
        <span class="open" data-when={let.session + "stage=reserved|sent|uncertain"} hidden="true" />
        <div class="track" aria-hidden="true">
          <div class="spent" />
          <div class="held" />
        </div>
        <p>
          <span class="n-spent">spent</span>
          <span class="n-held">set aside</span>
          <span class="n-free">free</span>
        </p>
      </div>
      <div>
        <h2>This run</h2>
        <dl class="totals">
          <div>
            <dt>Model calls</dt>
            <dd data-value={bot() + ".chats:received.length"} data-empty="0">0</dd>
          </div>
          <div>
            <dt>Tool calls</dt>
            <dd data-value={bot() + ".issues:issues.length"} data-empty="0">0</dd>
          </div>
          <div>
            <dt>Answer</dt>
            <dd data-value={bot() + ".session.agent:answer"} data-empty="–">–</dd>
          </div>
        </dl>
      </div>
    </section>
}

/// The full log, the requests and the records.
component Details() {
    <details id="details">
      <summary>Details: requests, records and the full log</summary>
      <h2>Requests the agent sent</h2>
      <p class="quiet">They stay in this page.</p>
      <ol class="panel" tabindex="0" aria-label="Requests" data-each="emitted" data-events="ChatRequested IssueLookup">
        <li hidden="true">
          <span data-field="event" />
          <span>
            <span>{"process "}</span>
            <span data-field="process" />
          </span>
          <span class="content" data-field="data" />
        </li>
      </ol>
      <h2>Stored records</h2>
      <ol class="panel" tabindex="0" aria-label="Records" data-each="records">
        <li hidden="true">
          <span data-names="id">
            <Each of={parts()} as="p">
              <span data-name={p.on}>{p.label}</span>
            </Each>
          </span>
          <span>
            <span>{"version "}</span>
            <span data-field="version" />
          </span>
        </li>
      </ol>
      <h2>Full log, newest first</h2>
      <ol class="panel" tabindex="0" aria-label="Log" data-each="trace">
        <li hidden="true">
          <span data-field="step" />
          <span data-names="instance">
            <Each of={parts()} as="p">
              <span data-name={p.on}>{p.label}</span>
            </Each>
          </span>
          <span data-field="event" />
          <span>
            <span data-field="outcome" />
            <span class="refusal" data-field="refusal" />
          </span>
        </li>
      </ol>
    </details>
}

/// The newest events of the module.
component Stream() {
    <section id="stream" class="panel" aria-labelledby="stream-title">
      <h2 id="stream-title">Events from the module</h2>
      <ol data-each="events" data-limit="8">
        <li hidden="true">
          <span class="event" data-field="event" />
          <span class="way">
            <span class="source">
              <Side field="sender" />
            </span>
            <span class="arrow">{" → "}</span>
            <Side field="taker" />
          </span>
          <span class="outcome">
            <span data-field="outcome" />
            <span class="refusal" data-field="refusal" />
          </span>
        </li>
      </ol>
    </section>
}

/// The six stories. The bar of the current one fills with its beats.
component Stories() {
    <nav id="stories" aria-label="Stories" data-vars="--beat=simulation:beat --length=simulation:length">
      <Each of={stories()} as="s">
        <button type="button" data-do="reset" data-word={s.word} title={s.title}>
          <span class="segment" aria-hidden="true">
            <span class="playing" data-when={"simulation:story=" + s.word} hidden="true" />
            <If test={s.word != "access"}>
              <span data-when={after(s.word)} hidden="true" />
            </If>
          </span>
          <span>{s.label}</span>
        </button>
      </Each>
    </nav>
}

/// What runs as compiled code and what is recorded.
component Facts() {
    <section id="facts" aria-labelledby="facts-title">
      <h2 id="facts-title">What is real here</h2>
      <ul>
        <li>The agent is a WebAssembly program compiled from this repository. Its events and records move the picture.</li>
        <li>The chat messages, the model replies, the prices and the issue are recorded test data. No model is called.</li>
        <li>The same program plays all six stories. It refuses by its own rules; the stories only supply what arrives and when.</li>
        <li>The crash is real for the program: the page discards it and starts a new one with the same records.</li>
        <li>A temporary JavaScript host runs the program, counts crashes and refusals, and copies the events into the page.</li>
        <li data-when="host:pauses=false" hidden="true">This browser cannot pause a WebAssembly program, so the agent starts again from its records at every step.</li>
      </ul>
    </section>
}

/// What the page does with the process, and when. After a story it opens the next one.
component Automation() {
    <span hidden="true" data-auto="simulation:act=crash host:process=1 host:state=running" data-after="900" data-do="crash" />
    <span hidden="true" data-auto="host:state=crashed" data-after="3000" data-do="start" />
    <Each of={stories()} as="s">
      <span hidden="true" data-auto={s.ending.when + " host:state=running"} data-after="4600" data-do="reset" data-word={next_word(s.word)} />
    </Each>
}

/// The whole document.
component SimulationPage() {
    let endings = map(stories(), |s| s.ending);
    <doctype />
    {"\n"}
    <html lang="en">
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'" />
        <meta name="description" content="Six short stories about a support agent: crash, tools, evidence, budget, repeats and access. The compiled agent runs in your browser." />
        <title>Six stories about one agent. Entaxis Agents</title>
        <link rel="icon" href="mark.svg" />
        <link rel="stylesheet" href="theme.css" />
        <script src="standin.js" defer="true" />
      </head>
      <body data-module="desk.wasm.gz" data-quiet="simulation" data-first={stories()[0].word}>
        <header>
          <div class="bar">
            <BrandName href="../" />
            <span class="quiet">Simulation</span>
          </div>
        </header>
        <main id="simulation">
          <Stories />
          <div id="title">
            <h1 class="kit-heading">
              <Each of={stories()} as="s">
                <span data-when={"simulation:story=" + s.word} hidden="true">{s.title}</span>
              </Each>
              <span data-when="host:state=loading|failed">Six stories about one agent</span>
            </h1>
            <div id="controls">
              <button type="button" data-do="toggle">
                <span data-when="host:paused=false">Pause</span>
                <span data-when="host:paused=true" hidden="true">Play</span>
              </button>
              <button type="button" data-do="reset">Restart</button>
            </div>
          </div>
          <noscript>
            <p>This simulation needs JavaScript and WebAssembly.</p>
          </noscript>
          <p id="caption">
            <Each of={captions()} as="c">
              <span data-when={c.when} hidden="true">
                <span>{c.text}</span>
                <If test={c.value != ""}>
                  <span data-value={c.value} />
                  <span>{c.after}</span>
                </If>
              </span>
            </Each>
            <span data-value="host:error" />
          </p>
          <div id="stage">
            <div id="picture" class="panel picture">
              <Drawing l={wide_layout()} endings={let.endings} />
              <Drawing l={tall_layout()} endings={let.endings} />
            </div>
            <div id="side">
              <Readings />
              <Stream />
            </div>
          </div>
          <Details />
          <Facts />
          <Automation />
        </main>
        <footer>
          <BrandFooter href="../" />
        </footer>
      </body>
    </html>
}

/// The browser host beside the page.
element script {
    attributes: {src: "url", defer: "bool"};
}
