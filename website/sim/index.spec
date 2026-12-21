/// A support agent that runs in the page. The compiled module decides. This file holds the whole
/// view. A browser host copies values into it: `data-value` names a stored field or a host value,
/// `data-when` shows an element while a value matches, `data-send` lists the words a button sends,
/// `data-do` asks the host for a new or a dead process, `data-each` repeats its first child for
/// each trace line or emitted event.
package agents-sim;
use entaxis-ui-kit, entaxis-ui-kit-web, entaxis-ui-styles, html;

/// Static documents of the simulation.
domain pages;

/// A button and the words it sends.
struct Choice {
    label: String,
    words: String,
}

/// What the page says while the module stands at one step.
struct Step {
    when: String,
    title: String,
    recorded: Bool,
    text: String,
    choices: List<Choice>,
}

/// A feature of the list and the words that open its simulation.
struct Feature {
    id: String,
    title: String,
    text: String,
    start: String,
}

/// The meaning of a refusal while the module stands at certain steps.
struct Refusal {
    when: String,
    label: String,
}

/// A name of the module and its words on the page.
struct Name {
    id: String,
    label: String,
}

/// The corner radius of the site.
fn site_theme(base: entaxis-ui-kit::KitTheme) -> entaxis-ui-kit::KitTheme {
    put(base, "radius", 10)
}

/// The page frame, the step at hand and the run beside it.
fn stage_rules() -> List<String> {
    [
        css_rule(
            ":root",
            [
                ["color-scheme", "light dark"],
                ["--line", "color-mix(in srgb,var(--kit-ink) 16%,transparent)"],
                ["--soft", "color-mix(in srgb,var(--kit-ink) 72%,transparent)"],
            ],
        ),
        css_rule(
            "header,main,footer",
            [
                ["box-sizing", "border-box"],
                ["max-width", "72rem"],
                ["margin-inline", "auto"],
                ["padding", "1rem clamp(1rem,4vw,3rem)"],
            ],
        ),
        css_rule(
            "header",
            [
                ["display", "flex"],
                ["justify-content", "space-between"],
                ["align-items", "center"],
                ["gap", "1rem"],
            ],
        ),
        css_rule("header p,footer p,.quiet", [["margin", "0"]]),
        css_rule("#brand", [["font-weight", "700"], ["font-size", "1.25rem"]]),
        css_rule(
            "main",
            [
                ["display", "grid"],
                ["gap", "clamp(2rem,5vw,3rem)"],
                ["padding-block", "clamp(1rem,3vw,2rem) clamp(2rem,5vw,3rem)"],
            ],
        ),
        css_rule("main>*,#stage>*,#evidence>*", [["min-width", "0"]]),
        css_rule("footer", [["border-top", "1px solid var(--line)"]]),
        css_rule(".kit-paragraph", [["max-width", "68ch"]]),
        css_rule(".quiet", [["color", "var(--soft)"], ["font-size", ".9rem"]]),
        css_rule(
            "#stage,#evidence",
            [["display", "grid"], ["gap", "1.5rem"], ["align-items", "stretch"]],
        ),
        css_rule("#evidence", [["align-items", "start"]]),
        css_rule(
            "@media (min-width:60rem)",
            css_rule("#stage", [["grid-template-columns", "3fr 2fr"]])
                + css_rule("#evidence", [["grid-template-columns", "1fr 1fr"], ["gap", "3rem"]]),
        ),
        css_rule(
            "#stage>.kit-card",
            [
                ["border", "1px solid var(--line)"],
                ["padding", "1.25rem"],
                ["gap", ".75rem"],
                ["width", "100%"],
            ],
        ),
        css_rule("#controls", [["min-height", "21rem"]]),
        css_rule(".step", [["gap", ".75rem"]]),
        css_rule("[hidden]", [["display", "none !important"]]),
        css_rule("#feature", [["margin", "0"], ["min-height", "1.9rem"]]),
        css_rule("#features", [["gap", "1.25rem"]]),
        css_rule(
            "#features ul",
            [
                ["display", "grid"],
                ["grid-template-columns", "repeat(auto-fit,minmax(min(17rem,100%),1fr))"],
                ["gap", "1rem"],
                ["width", "100%"],
                ["margin", "0"],
                ["padding", "0"],
                ["list-style", "none"],
            ],
        ),
        css_rule(
            "#features .kit-card",
            [["border", "1px solid var(--line)"], ["padding", "1.25rem"]],
        ),
        css_rule("#features h3", [["font-size", "1.2rem"]]),
        css_rule(
            ".open",
            [
                ["display", "flex"],
                ["align-items", "center"],
                ["gap", ".75rem"],
                ["margin", "auto 0 0"],
                ["padding-top", ".5rem"],
            ],
        ),
        css_rule(
            ".unseen",
            [
                ["position", "absolute"],
                ["width", "1px"],
                ["height", "1px"],
                ["overflow", "hidden"],
                ["clip-path", "inset(50%)"],
            ],
        ),
        css_rule("#stage", [["scroll-margin-top", "1rem"]]),
        css_rule(
            "#tools",
            [
                ["margin-top", "auto"],
                ["padding-top", "1rem"],
                ["border-top", "1px solid var(--line)"],
                ["width", "100%"],
            ],
        ),
        css_rule("button", [["font", "inherit"]]),
        css_rule("#notice", [["min-height", "3.2em"]]),
        css_rule("#notice p", [["margin", "0"], ["max-width", "68ch"]]),
        css_rule("#run dl", [["display", "grid"], ["width", "100%"], ["margin", "0"]]),
        css_rule(
            "#run dl>div",
            [
                ["display", "flex"],
                ["justify-content", "space-between"],
                ["gap", "1rem"],
                ["padding", ".5rem 0"],
                ["border-top", "1px solid var(--line)"],
            ],
        ),
        css_rule("#stage>#run", [["gap", "0"]]),
        css_rule("#run h2", [["margin-bottom", ".75rem"]]),
        css_rule("#run dl dt", [["color", "var(--soft)"]]),
        css_rule("#run dl dd", [["margin", "0"], ["font-weight", "600"], ["text-align", "end"]]),
    ]
}

/// Requests, records and the event log.
fn evidence_rules() -> List<String> {
    [
        css_rule(".refusal:not(:empty)::before", [["content", "\": \""]]),
        css_rule(
            ".rows",
            [["list-style", "none"], ["margin", "0"], ["padding", "0"], ["width", "100%"]],
        ),
        css_rule(
            ".rows>li",
            [
                ["padding", ".55rem 0 .55rem .75rem"],
                ["border-bottom", "1px solid var(--line)"],
                ["border-inline-start", "3px solid transparent"],
            ],
        ),
        css_rule(".rows>li.changed", [["border-inline-start-color", "var(--kit-accent)"]]),
        css_rule(
            "#evidence li[data-record]",
            [["display", "flex"], ["justify-content", "space-between"], ["gap", "1rem"]],
        ),
        css_rule("#evidence details", [["margin-top", ".35rem"]]),
        css_rule(
            "#evidence summary",
            [["min-height", "28px"], ["cursor", "pointer"], ["color", "var(--kit-accent)"]],
        ),
        css_rule(
            "#evidence .content",
            [
                ["margin", ".35rem 0 0"],
                ["white-space", "pre-wrap"],
                ["overflow-wrap", "anywhere"],
                ["font", ".82rem/1.5 \"SFMono-Regular\",Consolas,\"Liberation Mono\",monospace"],
            ],
        ),
        css_rule(".code-panel", [["max-height", "26rem"], ["overflow-y", "auto"]]),
        css_rule(
            ".code-panel:focus-visible",
            [["outline", "3px solid var(--kit-accent)"], ["outline-offset", "3px"]],
        ),
        css_rule(
            "#log ol",
            [["list-style", "none"], ["margin", "0"], ["padding", "1rem 1.25rem"]],
        ),
        css_rule(
            "#log ol>li",
            [
                ["display", "grid"],
                ["grid-template-columns", "2.5rem minmax(0,1fr) minmax(0,1fr) 14rem"],
                ["gap", "0 1rem"],
            ],
        ),
        css_rule(
            "#log ol>li[data-first=true]",
            [
                ["margin-top", ".6rem"],
                ["padding-top", ".6rem"],
                ["border-top", "1px solid #33515b"],
            ],
        ),
        css_rule(
            "#log ol>li[hidden]+li",
            [["margin-top", "0"], ["padding-top", "0"], ["border-top", "0"]],
        ),
        css_rule("#log .outcome", [["text-align", "end"]]),
        css_rule("#log .outcome", [["text-align", "end"]]),
        css_rule("#log ol [data-outcome=refused] .outcome", [["color", "#ffd1a2"]]),
        css_rule("#log ol [data-outcome=moved] .outcome", [["color", "#70ebc7"]]),
        css_rule(
            "@media (max-width:40rem)",
            css_rule("#log ol", [["padding", "1rem"]])
                + css_rule("#log ol>li", [["grid-template-columns", "2rem auto minmax(0,1fr)"]])
                + css_rule(
                    "#log ol .part",
                    [["grid-column", "2/-1"], ["grid-row", "2"], ["color", "#9cc2c9"]],
                ),
        ),
        css_rule(
            "#facts ul",
            [["margin", "0"], ["padding-inline-start", "1.2rem"], ["max-width", "68ch"]],
        ),
        css_rule("#facts li+li", [["margin-top", ".5rem"]]),
    ]
}

/// The dark sheet differs from the light one only in its root variables.
fn site_css(light: String, dark: String) -> String {
    light + form_styles() + document_layout() + "\n@media (prefers-color-scheme:dark) {\n"
        + split(dark, "\nbody {")[0]
        + "\n}\n"
        + join_with(stage_rules() + evidence_rules(), "")
}

/// The features a visitor can try. `start` opens each at its first decision.
fn features() -> List<Feature> {
    let claimed = "install mention claim assign";
    let answered = claimed + " reserve prepare send bill";
    [
        {
            id: "recovery",
            title: "Continue after a crash",
            text: "A new process reads the stored records and goes on. It does not call the tool \
                twice.",
            start: "try-recovery",
        },
        {
            id: "tools",
            title: "Only the granted tools",
            text: "The model can ask for anything. The agent reads only what it was granted.",
            start: "try-tools " + answered,
        },
        {
            id: "evidence",
            title: "No answer without evidence",
            text: "A task closes only when a tool result supports the answer.",
            start: "try-evidence " + answered,
        },
        {
            id: "budget",
            title: "A price before every model call",
            text: "The agent reserves the price first. It does not send a call that is over the \
                budget.",
            start: "try-budget " + claimed,
        },
        {
            id: "duplicate",
            title: "One mention, one task",
            text: "A mention that arrives twice stays one task. Only one worker holds it at a \
                time.",
            start: "try-duplicate",
        },
        {
            id: "access",
            title: "Stop when access is withdrawn",
            text: "The run stops at once, even while a tool result is on its way.",
            start: "try-access " + answered + " ask read",
        },
    ]
}

/// The steps every feature shares, in their order.
fn shared_steps() -> List<Step> {
    [
        {
            when: "simulation:step=mention",
            title: "A mention arrives",
            recorded: true,
            text: "A team member asks the agent: is issue 42 open?",
            choices: [{label: "Deliver the mention", words: "install mention"}],
        },
        {
            when: "simulation:step=claim",
            title: "A worker claims the task",
            recorded: false,
            text: "The claim is a lease. No other worker can take the task while it lasts.",
            choices: [{label: "Claim the task", words: "claim assign"}],
        },
        {
            when: "simulation:step=question simulation:feature!=budget",
            title: "The agent asks the model",
            recorded: false,
            text: "It reserves the price of the call first, then sends the question.",
            choices: [{label: "Send the question", words: "reserve prepare send"}],
        },
        {
            when: "simulation:step=charge simulation:feature!=budget",
            title: "The provider charges 3 units",
            recorded: true,
            text: "The question is out. The agent books the charge before it accepts a reply.",
            choices: [{label: "Report the charge", words: "bill"}],
        },
        {
            when: "simulation:step=reply",
            title: "The model replies",
            recorded: true,
            text: "Choose the reply. This agent may read issue 42 only.",
            choices: [
                {label: "Ask to read issue 42", words: "ask"},
                {label: "Ask to read issue 43", words: "ask-other"},
                {label: "Answer without reading", words: "answer"},
            ],
        },
        {
            when: "simulation:step=tool",
            title: "The agent calls the tool",
            recorded: false,
            text: "The request passed the check. Now the agent reads the issue.",
            choices: [{label: "Read issue 42", words: "read"}],
        },
        {
            when: "simulation:step=result simulation:feature!=access",
            title: "The tool replies",
            recorded: true,
            text: "The call is out and the result is not back. This is a good moment to crash \
                the agent.",
            choices: [{label: "Return the result", words: "result"}],
        },
        {
            when: "simulation:step=followup simulation:feature!=budget",
            title: "The agent asks the model again",
            recorded: false,
            text: "This time the question includes the tool result.",
            choices: [{label: "Send the question", words: "reserve prepare send"}],
        },
        {
            when: "simulation:step=followupCharge",
            title: "The provider charges 2 units",
            recorded: true,
            text: "The agent adds the charge to the same run.",
            choices: [{label: "Report the charge", words: "bill"}],
        },
        {
            when: "simulation:step=answer",
            title: "The model answers",
            recorded: true,
            text: "The reply is “Issue 42 is open.”",
            choices: [{label: "Return the answer", words: "answer"}],
        },
        {
            when: "simulation:step=finish",
            title: "The worker finishes the task",
            recorded: false,
            text: "The task closes only with a tool result behind the answer.",
            choices: [{label: "Finish the task", words: "complete"}],
        },
        {
            when: "simulation:step=done",
            title: "The task is done",
            recorded: false,
            text: "The answer rests on one tool call. Start over, or choose another feature \
                above.",
            choices: [],
        },
    ]
}

/// Offers, charges and a charge that never came.
fn budget_steps() -> List<Step> {
    [
        {
            when: "simulation:step=question simulation:feature=budget",
            title: "The agent needs a price",
            recorded: true,
            text: "This run may spend 10 units. Choose what the provider offers for the first \
                question.",
            choices: [
                {label: "Offer 6 units", words: "reserve-6"},
                {label: "Offer 11 units", words: "reserve-11"},
                {label: "Offer without a price", words: "reserve-unpriced"},
            ],
        },
        {
            when: "simulation:step=priced|followupPriced",
            title: "The price is reserved",
            recorded: false,
            text: "The question has not left yet.",
            choices: [{label: "Send the question", words: "prepare send"}],
        },
        {
            when: "simulation:step=charge simulation:feature=budget",
            title: "The provider charges the call",
            recorded: true,
            text: "The question is out and 6 units stay reserved. Choose the charge.",
            choices: [
                {label: "Charge 3 units", words: "bill"},
                {label: "Charge 6 units", words: "bill-6"},
                {label: "Charge 7 units", words: "bill-7"},
                {label: "Send no charge", words: "missing"},
            ],
        },
        {
            when: "simulation:step=uncertain",
            title: "The charge is missing",
            recorded: true,
            text: "The agent does not guess. The 6 units stay reserved until the charge arrives.",
            choices: [
                {label: "Return the reply anyway", words: "ask"},
                {label: "Ask the model again", words: "reserve-6"},
                {label: "Send the charge of 3 units", words: "bill"},
            ],
        },
        {
            when: "simulation:step=followup simulation:feature=budget",
            title: "The agent needs another price",
            recorded: true,
            text: "The second question must fit into what is left of the 10 units.",
            choices: [
                {label: "Offer 6 units", words: "reserve-6"},
                {label: "Offer 4 units", words: "reserve-4"},
            ],
        },
    ]
}

/// A repeated mention, two workers and a lease that ends.
fn duplicate_steps() -> List<Step> {
    [
        {
            when: "simulation:step=again",
            title: "The same mention arrives again",
            recorded: true,
            text: "Chat services repeat a message when they miss the reply. The inbox already \
                has this one.",
            choices: [
                {label: "Deliver it again", words: "mention"},
                {label: "Deliver it with another author", words: "mention-changed"},
            ],
        },
        {
            when: "simulation:step=compete",
            title: "Two workers want the task",
            recorded: false,
            text: "There is still one task. The page plays both workers. Choose who claims it \
                first.",
            choices: [
                {label: "Worker one claims", words: "claim"},
                {label: "Worker two claims", words: "claim-two"},
            ],
        },
        {
            when: "simulation:step=held",
            title: "One worker holds the task",
            recorded: true,
            text: "Its lease ends at time 6. Let the other worker try, or let the lease end.",
            choices: [
                {label: "The other worker claims too", words: "rival"},
                {label: "Let the lease end", words: "expire"},
                {label: "The worker reports its result", words: "finish-first"},
            ],
        },
        {
            when: "simulation:step=expired",
            title: "The lease has ended",
            recorded: true,
            text: "The first worker did not finish in time.",
            choices: [
                {label: "It reports its result late", words: "finish-first"},
                {label: "The other worker claims", words: "rival"},
            ],
        },
        {
            when: "simulation:step=taken",
            title: "The other worker has the task",
            recorded: true,
            text: "This is the second claim of the same task.",
            choices: [
                {label: "The first worker reports late", words: "finish-first"},
                {label: "The new worker reports its result", words: "finish-second"},
            ],
        },
        {
            when: "simulation:step=settled",
            title: "The task is finished",
            recorded: true,
            text: "The inbox keeps one task and one result.",
            choices: [
                {label: "Deliver the mention again", words: "mention"},
                {label: "Let a worker claim it again", words: "rival"},
            ],
        },
    ]
}

/// Access ends while the tool works.
fn access_steps() -> List<Step> {
    [
        {
            when: "simulation:step=result simulation:feature=access",
            title: "The tool result is on its way",
            recorded: true,
            text: "The agent has called the tool and waits. Withdraw its access now, or let the \
                result arrive.",
            choices: [
                {label: "Withdraw access", words: "revoke"},
                {label: "Return the result", words: "result"},
            ],
        },
        {
            when: "simulation:step=withdrawn",
            title: "Access is withdrawn",
            recorded: true,
            text: "The run has stopped. Try to go on.",
            choices: [
                {label: "Return the result", words: "result"},
                {label: "Ask the model again", words: "reserve"},
                {label: "Finish the task", words: "complete"},
            ],
        },
    ]
}

/// What each refusal means at the step where it happens.
fn refusals() -> List<Refusal> {
    [
        {
            when: "host:refusal=tool-denied",
            label: "This agent has no permission to read issue 43. Choose another reply.",
        },
        {
            when: "host:refusal=missing-evidence",
            label: "No tool result supports this answer, so the task stays open. Start over and \
                let the agent read the issue.",
        },
        {
            when: "host:refusal=no-route",
            label: "A call needs a guaranteed price that the budget still covers. Nothing was \
                sent.",
        },
        {
            when: "host:refusal=outstanding",
            label: "The last reservation is still open. The agent starts no other call.",
        },
        {
            when: "host:refusal=invalid-charge",
            label: "The charge is higher than the reserved price. The agent does not book it.",
        },
        {
            when: "host:refusal=closed simulation:step=uncertain",
            label: "The charge is still missing. The agent takes no reply before it arrives.",
        },
        {
            when: "host:refusal=closed simulation:step=withdrawn",
            label: "The agent has no access any more. It does not take the result.",
        },
        {
            when: "host:refusal=closed simulation:step!=uncertain|withdrawn",
            label: "The agent already did this. It does not do it twice.",
        },
        {
            when: "host:refusal=not-waiting",
            label: "The run has stopped. It asks no more questions.",
        },
        {when: "host:refusal=disabled", label: "Access is already withdrawn."},
        {
            when: "host:refusal=conflicting",
            label: "The inbox knows this event with its first author. It keeps that version.",
        },
        {when: "host:refusal=already-claimed", label: "A worker already holds the task."},
        {
            when: "host:refusal=expired",
            label: "The lease of this worker has ended. The inbox does not take its result.",
        },
        {
            when: "host:refusal=stale simulation:step=taken",
            label: "The task belongs to the other worker now.",
        },
        {
            when: "host:refusal=stale simulation:step=withdrawn",
            label: "The task cannot close after access is withdrawn.",
        },
        {
            when: "host:refusal=stale simulation:step!=taken|withdrawn",
            label: "The task is already closed.",
        },
        {
            when: "host:refusal=unavailable",
            label: "The task is finished. No worker can claim it again.",
        },
        {when: "host:refusal=missing", label: "The agent no longer waits for this message."},
        {when: "host:refusal=used", label: "The worker already has this task."},
        {
            when: "host:refusal=not-reserved",
            label: "This question already went out. The agent does not send it twice.",
        },
        {when: "host:refusal=already-open", label: "This feature is already open."},
    ]
}

/// The parts of the agent, each with its own stored record.
fn parts() -> List<Name> {
    let bot = "simulation.desk.worker.bot";
    [
        {id: "simulation", label: "page input"},
        {id: "simulation.desk", label: "support desk"},
        {id: "simulation.desk.inbox", label: "inbox"},
        {id: "simulation.desk.worker", label: "worker"},
        {id: bot, label: "agent loop"},
        {id: bot + ".session", label: "run and budget"},
        {id: bot + ".session.agent", label: "conversation"},
        {id: bot + ".router", label: "model client"},
        {id: bot + ".broker", label: "tool client"},
        {id: bot + ".chats", label: "model (recorded)"},
        {id: bot + ".issues", label: "issue tracker (recorded)"},
        {id: bot + ".orders", label: "order tool (not used here)"},
    ]
}

/// Check both themes before writing a file.
#[domain(pages)]
system Site {
    state {
        files: Map<String, String> = {};
    }

    operation build() {
        let light = kit_css(site_theme(kit_theme()));
        let dark = kit_css(site_theme(kit_dark_theme()));
        require light.code == "" && dark.code == "" else invalid-theme;
        update {
            files: {"index.html": SimulationPage(), "theme.css": site_css(light.css, dark.css)},
        }
    }

    scenario publish {
        step build();
        expect {
            contains(state.files["index.html"], "<main id=\"simulation\"");
            contains(state.files["index.html"], "data-send=\"reserve prepare send\"");
            all(
                features(),
                |f| contains(state.files["index.html"], "data-send=\"" + f.start + "\""),
            );
            contains(state.files["theme.css"], "prefers-color-scheme:dark");
        }
    }
}

/// One feature with the button that opens its simulation.
component FeatureCard(f: Feature) {
    <li class="Column kit-card">
      <h3 class="kit-subheading">{f.title}</h3>
      <p class="kit-paragraph">{f.text}</p>
      <p class="open">
        <a class="kit-link" href="#stage" data-do="reset" data-send={f.start}>
          <span>Try it</span>
          <span class="unseen">{": " + f.title}</span>
        </a>
        <span class="kit-badge" data-when={"simulation:feature=" + f.id} hidden="true">Open below</span>
      </p>
    </li>
}

/// The features list. Every entry runs the same compiled module.
component FeatureList() {
    <section id="features" class="Column" aria-labelledby="features-title">
      <h2 id="features-title" class="kit-subheading">Six features you can try</h2>
      <ul>
        <Each of={features()} as="f">
          <FeatureCard f={f} />
        </Each>
      </ul>
    </section>
}

/// The text and the choices of one step.
component StepPanel(s: Step) {
    <div class="Column step" data-when={s.when + " host:state=running|busy"} hidden="true">
      <h2 class="kit-subheading">{s.title}</h2>
      <p class="kit-paragraph">{s.text}</p>
      <div class="Row">
        <Each of={s.choices} as="c">
          <button type="button" class="kit-submit" data-send={c.words}>{c.label}</button>
        </Each>
      </div>
      <If test={s.recorded}>
        <p class="quiet">Recorded data</p>
      </If>
    </div>
}

/// What the page says while no process runs.
component Interludes() {
    <div class="Column step" data-when="host:state=loading">
      <h2 class="kit-subheading">Loading the agent</h2>
      <p class="kit-paragraph">The browser is compiling it.</p>
    </div>
    <div class="Column step" data-when="host:state=failed" hidden="true">
      <h2 class="kit-subheading">The agent could not run</h2>
      <p class="kit-paragraph" data-value="host:error" />
    </div>
    <div class="Column step" data-when="host:state=crashed" hidden="true">
      <h2 class="kit-subheading">The agent is down</h2>
      <p class="kit-paragraph">Its memory is gone. A new process gets the stored records and nothing else.</p>
      <div class="Row">
        <button type="button" class="kit-submit" data-do="start">Start a new process</button>
      </div>
    </div>
}

/// One line about the last action.
component Notice() {
    <div id="notice" role="status" aria-live="polite">
      <p data-when="host:did=send host:refusal=" hidden="true">
        <strong>{"Accepted. "}</strong>
        <span>{"Records changed: "}</span>
        <span data-value="host:changed" />
      </p>
      <p data-when="host:did=send host:refusal!=" hidden="true">
        <strong>
          <span>{"Refused: "}</span>
          <span data-value="host:refusal" />
          <span>{". "}</span>
        </strong>
        <Each of={refusals()} as="r">
          <span data-when={r.when}>{r.label}</span>
        </Each>
      </p>
      <p data-when="host:did=crash" hidden="true">
        <span data-value="host:records" />
        <span>{" records remain."}</span>
      </p>
      <p data-when="host:did=start" hidden="true">
        <span>{"Process "}</span>
        <span data-value="host:process" />
        <span>{" continues from "}</span>
        <span data-value="host:records" />
        <span>{" records. Go on, or send the last message again."}</span>
      </p>
    </div>
}

/// The step at hand, and the visitor's tools below it.
component Controls() {
    let steps = shared_steps() + budget_steps() + duplicate_steps() + access_steps();
    <section id="controls" class="Column kit-card" aria-label="Next step">
      <p id="feature">
        <Each of={features()} as="f">
          <span class="kit-badge" data-when={"simulation:feature=" + f.id} hidden="true">{f.title}</span>
        </Each>
      </p>
      <Interludes />
      <Each of={let.steps} as="s">
        <StepPanel s={s} />
      </Each>
      <Notice />
      <div id="tools" class="Row">
        <button type="button" class="kit-action" data-do="crash">Crash the agent</button>
        <button type="button" class="kit-action" data-send-value="simulation:last">Send the last message again</button>
        <Each of={features()} as="f">
          <button type="button" class="kit-action" data-do="reset" data-send={f.start} data-when={"simulation:feature=" + f.id} hidden="true">Start over</button>
        </Each>
      </div>
    </section>
}

/// One value of the run.
component Reading(label: String, value: String) {
    <div>
      <dt>{label}</dt>
      <dd data-value={value} data-empty="–">–</dd>
    </div>
}

/// The number of times the agent sent one kind of request.
component Count(label: String, event: String) {
    <div>
      <dt>{label}</dt>
      <dd data-count={event}>0</dd>
    </div>
}

/// Words for the values of one stored field.
component NamedReading(label: String, field: String, names: List<Name>) {
    <div>
      <dt>{label}</dt>
      <dd>
        <Each of={names} as="n">
          <span data-when={field + "=" + n.id} hidden="true">{n.label}</span>
        </Each>
      </dd>
    </div>
}

/// What the run did so far, read from its records.
component RunState() {
    let session = "simulation.desk.worker.bot.session";
    let inbox = "simulation.desk.inbox:";
    let phases = [
        {id: "", label: "–"},
        {id: "idle", label: "Idle"},
        {id: "waitingModel", label: "Waits for the model"},
        {id: "waitingTool", label: "Waits for the tool"},
        {id: "completed", label: "Answered"},
        {id: "failed", label: "Failed"},
        {id: "cancelled", label: "Stopped"},
    ];
    let stages = [
        {id: "|idle", label: "–"},
        {id: "reserved", label: "Not sent"},
        {id: "sent", label: "Expected"},
        {id: "uncertain", label: "Missing"},
        {id: "settled", label: "Booked"},
    ];
    let access = [{id: "|false", label: "Granted"}, {id: "true", label: "Withdrawn"}];
    <section id="run" class="Column kit-card" aria-labelledby="run-title">
      <h2 id="run-title" class="kit-subheading">The run now</h2>
      <dl>
        <Reading label="Process" value="host:process" />
      </dl>
      <dl data-when="simulation:feature!=duplicate">
        <NamedReading label="Agent" field={let.session + ".agent:phase"} names={let.phases} />
        <Count label="Questions sent to the model" event="ChatRequested" />
        <Count label="Tool calls sent" event="IssueLookup" />
      </dl>
      <dl data-when="simulation:feature=budget" hidden="true">
        <Reading label="Price reserved for this call" value={let.session + ":reservation.ceiling"} />
        <NamedReading label="Charge for this call" field={let.session + ":stage"} names={let.stages} />
      </dl>
      <dl data-when="simulation:feature=access" hidden="true">
        <NamedReading label="Access" field={let.inbox + "revoked"} names={let.access} />
      </dl>
      <dl data-when="simulation:feature!=duplicate">
        <Reading label="Units spent" value={let.session + ":spent"} />
        <Reading label="Answer" value={let.session + ".agent:answer"} />
      </dl>
      <dl data-when="simulation:feature=duplicate" hidden="true">
        <Reading label="Tasks in the inbox" value={let.inbox + "entries.length"} />
        <Reading label="Claimed by worker" value={let.inbox + "claims.0.worker"} />
        <Reading label="Claim number" value={let.inbox + "claims.0.generation"} />
        <Reading label="Lease ends at time" value={let.inbox + "claims.0.expires"} />
        <Reading label="Time now" value="simulation:time" />
        <Reading label="Results" value={let.inbox + "results.length"} />
      </dl>
    </section>
}

/// The outgoing requests and the records they were stored with.
component Evidence() {
    <div id="evidence">
      <section class="Column" aria-labelledby="sent-title">
        <h2 id="sent-title" class="kit-subheading">Requests the agent sent</h2>
        <p class="quiet">A live deployment would pass them on. Here they stay in the page.</p>
        <ol class="rows" data-each="emitted" data-events="ChatRequested IssueLookup">
          <li hidden="true">
            <strong data-names="event">
              <span data-name="ChatRequested">Question to the model</span>
              <span data-name="IssueLookup">Tool call: read an issue</span>
            </strong>
            <span class="quiet">
              <span>{", process "}</span>
              <span data-field="process" />
            </span>
            <details>
              <summary>Content</summary>
              <p class="content" data-field="data" />
            </details>
          </li>
        </ol>
      </section>
      <section class="Column" aria-labelledby="records-title">
        <h2 id="records-title" class="kit-subheading">Stored records</h2>
        <p class="quiet">They survive a crash. The last step changed the marked ones.</p>
        <ul class="rows">
          <Each of={parts()} as="p">
            <li data-record={"instances/" + p.id}>
              <span>{p.label}</span>
              <span class="quiet">
                <span>{"version "}</span>
                <span data-version="true">0</span>
              </span>
            </li>
          </Each>
        </ul>
      </section>
    </div>
}

/// The lines the module prints after each commit.
component EventLog() {
    <section id="log" class="Column" aria-labelledby="log-title">
      <h2 id="log-title" class="kit-subheading">Event log</h2>
      <p class="quiet">The agent writes every line. The newest step comes first.</p>
      <div class="code-panel" role="region" aria-labelledby="log-title" tabindex="0">
        <ol data-each="trace">
          <li hidden="true">
            <span data-field="step" />
            <span class="part" data-names="instance">
              <Each of={parts()} as="p">
                <span data-name={p.id}>{p.label}</span>
              </Each>
            </span>
            <span data-field="event" />
            <span class="outcome">
              <span data-field="outcome" />
              <span class="refusal" data-field="refusal" />
            </span>
          </li>
        </ol>
      </div>
    </section>
}

/// What runs as compiled code and what is recorded.
component Facts() {
    <section id="facts" class="Column" aria-labelledby="facts-title">
      <h2 id="facts-title" class="kit-subheading">What is real here</h2>
      <ul>
        <li>The agent is a WebAssembly program, compiled from the source files of this repository. It decides every step, every refusal and every record.</li>
        <li>The mentions, the prices, the model replies, the charges and the results are recorded test data. No model is called. The claims of the workers and the clock follow your clicks.</li>
        <li>A temporary JavaScript host runs the program. It passes your clicks on, keeps the records in this page and copies values into it. Closing the page deletes them.</li>
        <li data-when="host:pauses=false" hidden="true">This browser cannot pause a WebAssembly program. The agent therefore starts again from its records at every step.</li>
      </ul>
    </section>
}

/// The whole document.
component SimulationPage() {
    <doctype />
    {"\n"}
    <html lang="en">
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self' data:" />
        <meta name="description" content="Run a support agent in your browser. Try six features and crash it at any step." />
        <title>Try the agent. Entaxis Agents</title>
        <link rel="icon" href="data:," />
        <link rel="stylesheet" href="theme.css" />
        <script src="standin.js" defer="true" />
      </head>
      <body data-module="desk.wasm.gz">
        <header>
          <p id="brand">Entaxis Agents</p>
          <p class="kit-badge">Simulation</p>
        </header>
        <main id="simulation">
          <div class="Column">
            <h1 class="kit-heading">Try the agent yourself</h1>
            <p class="kit-paragraph">A support agent answers one question about an issue. It runs in this page. Choose a feature, take the steps and crash the agent whenever you like.</p>
            <noscript>
              <p class="kit-paragraph">This simulation needs JavaScript and WebAssembly.</p>
            </noscript>
          </div>
          <FeatureList />
          <div id="stage">
            <Controls />
            <RunState />
          </div>
          <Evidence />
          <EventLog />
          <Facts />
        </main>
        <footer>
          <p>Page built with Entaxis UI.</p>
        </footer>
      </body>
    </html>
}

/// The browser host beside the page.
element script {
    attributes: {src: "url", defer: "bool"};
}
