/// The public website of Entaxis Agents, one static landing page.
#[reads_outside(["../listings/lookup.txt", "../listings/lookup.jsonl"])]
package agents-website;
layer world;
use agents-brand, agents-picture, entaxis-ui, entaxis-ui-jsx, entaxis-ui-author,
    entaxis-ui-publication, entaxis-ui-document, entaxis-ui-kit, entaxis-ui-kit-web,
    entaxis-ui-styles, html;

/// Static documents of this project.
domain pages;

/// Source and output shown on the page.
struct Listings {
    review: String,
    source: String,
    steps: String,
    start: String,
}

/// One line of the trace `spec sim` writes for examples/lookup.json.
struct TraceLine {
    step: Int,
    event: String,
    outcome: String,
    to: String,
    refusal: String?,
}

/// Equal columns that wrap when one would be narrower than `least`.
fn columns(least: String) -> List<String> {
    ["grid-template-columns", "repeat(auto-fit,minmax(min(" + least + ",100%),1fr))"]
}

/// The brand and the layout of this page.
fn site_rules() -> List<String> {
    brand_rules() + picture_rules() + still_rules() + region_rules() + header_rules()
        + section_rules()
        + card_rules()
        + code_rules()
}

/// Page width and the space around the three regions.
fn region_rules() -> List<String> {
    [
        css_rule("html", [["scroll-padding-top", "1rem"]]),
        css_rule(
            "body",
            [[
                "background-image",
                "radial-gradient(64rem 28rem at 18% 0%,rgba(153,217,189,.085),transparent 70%)",
            ]],
        ),
        css_rule(
            "main",
            [
                ["box-sizing", "border-box"],
                ["width", "min(calc(100% - 2rem),76rem)"],
                ["max-width", "none"],
                ["margin-inline", "auto"],
                ["padding", "clamp(1.75rem,4vw,3.25rem) 0"],
            ],
        ),
    ]
}

/// The site bar, its links and the skip link that appears on keyboard focus.
fn header_rules() -> List<String> {
    [
        css_rule("#menu", [["gap", "0 1.5rem"]]),
        css_rule(
            "#menu a,#try",
            [["display", "inline-flex"], ["align-items", "center"], ["min-height", "44px"]],
        ),
        css_rule(
            "#menu a",
            [
                ["color", "var(--muted)"],
                ["font", "560 .9rem/1.35 var(--sans)"],
                ["text-decoration", "none"],
            ],
        ),
        css_rule("#menu a:hover", [["color", "var(--kit-ink)"]]),
        css_rule(
            "#skip",
            [
                ["position", "absolute"],
                ["left", "1rem"],
                ["top", "-10rem"],
                ["padding", ".75rem 1rem"],
                ["background", "var(--kit-surface)"],
            ],
        ),
        css_rule("#skip:focus", [["top", ".5rem"], ["z-index", 1]]),
    ]
}

/// Column widths, type sizes and the distance between sections.
fn section_rules() -> List<String> {
    [
        css_rule("#content", [["gap", "clamp(3rem,7vw,5rem)"]]),
        css_rule("#content>.Column", [["width", "100%"]]),
        css_rule("#hero", [columns("24rem"), ["gap", "2rem 3rem"], ["align-items", "start"]]),
        css_rule("#pitch", [["gap", "1.5rem"]]),
        css_rule("#title", [["font-size", "clamp(2.25rem,5vw,3.5rem)"], ["line-height", 1.08]]),
        css_rule("#lead", [["font-size", "1.2rem"]]),
        css_rule("#actions", [["gap", "1rem 1.5rem"], ["align-items", "center"]]),
        css_rule(".kit-paragraph", [["max-width", "68ch"]]),
        css_rule(
            "#benefits-title,#example-title,#status-title,#start-title",
            [["font-size", "1.95rem"]],
        ),
        css_rule("#benefit-cards,#status-cards", [columns("15rem"), ["align-items", "stretch"]]),
        css_rule("#example-code", [columns("26rem"), ["align-items", "stretch"]]),
        css_rule(
            "@media (min-width:64rem)",
            css_rule("#example-code", [["grid-template-columns", "5fr 4fr"]])
                + css_rule("#status-cards", [["grid-template-columns", "repeat(2,minmax(0,1fr))"]])
                + css_rule("#start-body", [["grid-template-columns", "1fr 1fr"]])
                + css_rule("#still", [["grid-template-columns", "minmax(0,2fr) 1fr"]]),
        ),
        css_rule("#start-body", [["gap", "1rem 3rem"], ["align-items", "start"]]),
        css_rule(
            "#still",
            [["display", "grid"], ["gap", ".75rem 3rem"], ["width", "100%"], ["margin", "0"]],
        ),
        css_rule(
            "#still .picture",
            [
                ["border", "1px solid var(--line)"],
                ["border-radius", "var(--panel-radius)"],
                ["overflow", "hidden"],
            ],
        ),
        css_rule(
            "#still figcaption",
            [
                ["align-self", "center"],
                ["max-width", "68ch"],
                ["text-wrap", "pretty"],
                ["color", "var(--muted)"],
            ],
        ),
        css_rule(".Grid>*,.Column>*", [["min-width", 0]]),
    ]
}

/// Cards with an even border. Their collections are bulleted lists.
fn card_rules() -> List<String> {
    [
        css_rule(
            ".Column.kit-card",
            [
                ["border", "1px solid var(--line)"],
                ["padding", "1.35rem"],
                ["transition", "border-color .16s ease"],
            ],
        ),
        css_rule(
            ".Column.kit-card:hover",
            [["border-color", "rgba(153,217,189,.45)"]],
        ),
        css_rule(".kit-card .kit-subheading", [["font-size", "1.2rem"]]),
        css_rule(
            ".kit-card .kit-collection",
            [
                ["display", "block"],
                ["box-sizing", "border-box"],
                ["padding-inline-start", "1.1rem"],
                ["list-style", "disc"],
            ],
        ),
        css_rule(".kit-card .kit-collection>li+li", [["margin-top", ".55rem"]]),
    ]
}

/// Listings keep their line breaks and scroll sideways on a narrow screen.
fn code_rules() -> List<String> {
    [
        css_rule(
            ".code-panel",
            [["box-shadow", "0 12px 32px rgba(0,0,0,.22)"]],
        ),
        css_rule(
            ".code-panel .code",
            [["white-space", "pre"], ["overflow-x", "auto"], ["overflow-wrap", "normal"]],
        ),
        css_rule(
            "@media (max-width:45.99rem)",
            css_rule(".code-panel .code", [["font-size", ".72rem"], ["padding", "1rem .8rem"]]),
        ),
        css_rule(
            ".code-panel .code:focus-visible",
            [["outline", "2px solid #6ce3c3"], ["outline-offset", "-4px"]],
        ),
    ]
}

/// Fill a column with spaces.
fn padded(text: String, width: Int) -> String {
    text + join_with(map(range(max(0, width - len(text))), |i| " "), "")
}

/// The number, event and outcome of a step, then the next phase or the refusal.
fn step_line(line: TraceLine) -> String {
    padded(str(line.step), 4) + padded(line.event, 15) + padded(line.outcome, 10)
        + default(line.refusal, line.to)
}

examples step_line {
    case(
        {step: 6, event: "reportLookup", outcome: "refused", to: "waitingModel", refusal: "late"},
    ) => "6   reportLookup   refused   late";
}

/// The review is a copy of what `coding-agent --print` writes for the finished recorded run.
fn listings() -> Listings {
    {
        review: "ENTAXIS   /   Coding agent   /   r1   #22\nReady for review\nRetry a 503 once. \
            Never retry a 404.\n\nPATCH    retry.go\n- return n == 0 && status >= 400\n+ return \
            n == 0 && status == 503\n\nCHECK         BASE    PATCH   RESULT\nFirst 503     retr\
            y   retry   pass\nSecond 503    stop    stop    pass\nFirst 404     retry   sto\
            p    pass\n\n4 model turns    3 tool replies\nRecorded    In memory    No files \
            changed",
        source: trim(lookup_source()),
        steps: join_with(map(lookup_trace(), |line| step_line(line)), "\n"),
        start: "task demo\ntask tui:preview\ntask gpu:preview\ntask install\nentaxis-chat [path]\nentaxis-window [path]",
    }
}

/// The description search engines and link previews show.
fn summary() -> String {
    "An SDK for AI agent sessions in Go and Rust. It names the next model or tool call and \
        refuses replies that do not fit."
}

/// Check the page tree and both themes before writing a file.
#[domain(pages)]
system Site {
    state {
        files: Map<String, String> = {};
        trees: Map<String, entaxis-ui::PageNode> = {};
        definitions: Map<String, Map<String, String>> = {};
    }

    operation build() {
        let d = ui_document(
            "Entaxis Agents",
            brand_theme(),
            filter(
                jsx_components("agents-website"),
                |c| c.name != "SitePage" && c.name != "Still",
            ),
            "Landing",
            {listings: listings()},
        );
        let theme = kit_css(d.theme);
        require d.view.code == "" && valid_page(d.view.root, [], []) else invalid-view;
        require document_supported(d.view.root) else unsupported-page;
        require len(d.view.root.children) == 2 else missing-region;
        require theme.code == "" else invalid-theme;
        update {
            trees: {"index.html": d.view.root},
            definitions: {"index.html": d.view.definitions},
            files: {
                "index.html": SitePage(d.title, summary(), d.view.root),
                "theme.css": join_with([theme.css, document_layout()] + site_rules(), "\n"),
                "mark.svg": brand_icon(),
            },
        }
    }

    scenario publish {
        step build();
        expect {
            contains(state.files["index.html"], "<main>");
            contains(state.files["index.html"], "class=\"mark\"");
            !contains(state.files["theme.css"], "prefers-color-scheme");
            len(state.trees) == 1;
        }
    }
}

/// The menu and the content of the checked tree join the landmarks of the page.
component SitePage(title: String, summary: String, root: entaxis-ui::PageNode) {
    let parts = root.children[1].children;
    <doctype />
    {"\n"}
    <html lang="en">
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta name="description" content={summary} />
        <title>{title}</title>
        <link rel="icon" href="mark.svg" />
        <link rel="stylesheet" href="theme.css" />
      </head>
      <body>
        <header>
          <div class="bar">
            <BrandName href="#content" />
            <nav aria-label="Page">
              <DocumentNode n={root.children[0]} />
            </nav>
          </div>
        </header>
        <main>
          <div id="content" class="Column">
            <DocumentNode n={let.parts[0]} />
            <Still />
            <Each of={range(len(let.parts) - 1)} as="i">
              <DocumentNode n={let.parts[i + 1]} />
            </Each>
          </div>
        </main>
        <footer>
          <BrandFooter href="#content" />
        </footer>
      </body>
    </html>
}

/// One moment of the crash simulation, drawn from the same source and without a program.
component Still() {
    <figure id="still">
      <div class="picture still">
        <Drawing l={wide_layout()} endings={[]} />
        <Drawing l={tall_layout()} endings={[]} />
      </div>
      <figcaption>A moment from a simulation of a support agent. The process crashed during a tool call and started again from its stored records. The tool client refuses to make the same call a second time.</figcaption>
    </figure>
}

/// The menu, then the content.
component Landing(listings: Listings) {
    <Column id="page">
      <Row id="menu">
        <TextLink id="skip" href="#content">Skip to content</TextLink>
        <TextLink id="to-example" href="#example">Example</TextLink>
        <TextLink id="to-status" href="#status">What works</TextLink>
        <TextLink id="to-start" href="#start">Start</TextLink>
      </Row>
      <Column id="content">
        <Hero review={listings.review} />
        <Benefits />
        <Example source={listings.source} steps={listings.steps} />
        <Status />
        <Start commands={listings.start} />
      </Column>
    </Column>
}

/// What the project is, beside the output of its coding demo.
component Hero(review: String) {
    <Grid id="hero">
      <Stack id="pitch">
        <Badge id="stage">In development</Badge>
        <Heading id="title">An agent SDK that checks every step</Heading>
        <Paragraph id="lead">Entaxis Agents tells your Go or Rust program which model or tool to call next. Your program makes the call and reports the result. A result for the wrong run, turn or tool is refused, and the refusal has a name.</Paragraph>
        <Inline id="actions">
          <LinkButton id="see" href="#example">See an example</LinkButton>
          <TextLink id="try" href="#start">How to start</TextLink>
        </Inline>
      </Stack>
      <Stack id="demo">
        <Code id="review" filename="Coding demo, finished run" language="Output">{review}</Code>
        <Paragraph id="review-note">The agent was asked to fix a retry rule. The original rule also retried a 404. The patch passes all three checks. The model replies are recorded and no file is changed.</Paragraph>
      </Stack>
    </Grid>
}

/// Four properties of the session.
component Benefits() {
    <Stack id="benefits">
      <Subheading id="benefits-title">What the session does for you</Subheading>
      <Grid id="benefit-cards">
        <InfoCard id="next" title_id="next-title" text_id="next-text" title="Gives one next step">Ask the session what to do. It returns one model request, one tool request or nothing. Asking twice returns the same request.</InfoCard>
        <InfoCard id="refuse" title_id="refuse-title" text_id="refuse-text" title="Refuses what does not fit">A duplicate result, a wrong turn or a tool you did not grant is refused by name. The session stays as it was.</InfoCard>
        <InfoCard id="resume" title_id="resume-title" text_id="resume-text" title="Continues after a crash">Save the session state and load it again. The pending request is still there. Your program must make sure a side effect does not run twice.</InfoCard>
        <InfoCard id="keys" title_id="keys-title" text_id="keys-text" title="Keeps keys out">The session makes no calls and holds no credentials. Your program authorizes tools, stores data and talks to the model.</InfoCard>
      </Grid>
    </Stack>
}

/// The lookup example from the repository, its source and its steps.
component Example(source: String, steps: String) {
    <Stack id="example">
      <Subheading id="example-title">Example: where is order 42?</Subheading>
      <Paragraph id="example-lead">The agent may use one tool, lookup, and gets two model turns. This file is the whole setup. The rules of the session are written in Entaxis Spec, a language whose compiler checks them, simulates them and generates the Go and Rust code.</Paragraph>
      <Grid id="example-code">
        <Code id="setup" filename="examples/lookup.spec" language="Spec">{source}</Code>
        <Code id="steps" filename="Steps of the run" language="Output">{steps}</Code>
      </Grid>
      <Paragraph id="example-note">Step 6 reports the tool result a second time. The session refuses it with not-waiting-tool and nothing changes. Step 8 ends the run with the answer “Order 42 shipped.” An outcome of moved changes the phase, answered returns a value such as a dispatch without changing it, and refused declines the step with the named reason. The example supplies the model replies and the order status. The simulator, the Go program and the Rust program give the same ten steps.</Paragraph>
    </Stack>
}

/// Keep what runs apart from what is simulated and what is still in progress.
component Status() {
    <Stack id="status">
      <Subheading id="status-title">What works today</Subheading>
      <Grid id="status-cards">
        <Card id="runs">
          <Subheading id="runs-title">Runs today</Subheading>
          <Collection id="runs-list" label="Runs today">
            <Paragraph id="runs-sdk">The session SDK, generated for Go and Rust.</Paragraph>
            <Paragraph id="runs-clients">Native Linux terminal (entaxis-chat) and wgpu/Vulkan GPU (entaxis-window) clients with reviewed edits, @path Tab-completion, Ctrl+F search, /changes, /export, sub-agents and cancellable project checks. --batch runs parallel workers with --batch-dry-run and live --status, and --watch <DIR> draws a live batch dashboard. /sh runs confined bwrap commands in the workspace with secrets masked, and /context plus --context-kib cap Spec-governed context. --trace writes a JSON trace of a headless run, and --trace-report prints KPI summaries across trace files per model. MCP tools are reachable through /mcp, --mcp-list and --mcp-call.</Paragraph>
            <Paragraph id="runs-sandbox">A Bubblewrap workspace sandbox for file tools and vendor agents, plus a local host (agentsd) that keeps runs going while clients attach and detach. run_check also runs inside a bwrap-confined writable copy of the project with scrubbed env, no network, PID isolation and masked home credentials. An env-isolated MCP stdio client with explicit tool allowlists starts each server under setpriv with an explicit environment, piped stdio, bounded response lines and poll(2)-guarded request timeouts; /mcp, --mcp-list and --mcp-call expose configured servers.</Paragraph>
          </Collection>
        </Card>
        <Card id="gateway">
          <Subheading id="gateway-title">Requires a routes file</Subheading>
          <Collection id="gateway-list" label="Requires a routes file">
            <Paragraph id="gateway-text">Launching entaxis-window or entaxis-chat auto-starts the local agents-gateway from your routes file and sends prompts to the selected model route. Offline demos and previews need no gateway.</Paragraph>
          </Collection>
        </Card>
        <Card id="simulated">
          <Subheading id="simulated-title">Recorded or simulated</Subheading>
          <Collection id="simulated-list" label="Recorded or simulated">
            <Paragraph id="simulated-model">The model replies and tool results in task demo, task tui:preview and task gpu:preview.</Paragraph>
            <Paragraph id="simulated-services">Model charges, Slack mentions, Jira drafts and thread replies, agent teams and resident agents in Spec scenarios.</Paragraph>
            <Paragraph id="simulated-task">The recorded coding example has no filesystem tool, provider call or credential access. It changes no files.</Paragraph>
          </Collection>
        </Card>
        <Card id="proposed">
          <Subheading id="proposed-title">Still in progress</Subheading>
          <Collection id="proposed-list" label="Still in progress">
            <Paragraph id="proposed-confine">User-approved custom Taskfile targets and confined MCP tool bindings.</Paragraph>
            <Paragraph id="proposed-live">Live integrations with outside services such as Slack and Jira.</Paragraph>
            <Paragraph id="proposed-deploy">Deployment and automatic tuning.</Paragraph>
          </Collection>
        </Card>
      </Grid>
    </Stack>
}

/// Commands from the README, with the access they need.
component Start(commands: String) {
    <Stack id="start">
      <Subheading id="start-title">How to start</Subheading>
      <Grid id="start-body">
        <Stack id="start-text">
          <Paragraph id="start-access">The source repository is private today. You need Task, jq, Go, Rust with Cargo and access to the private Entaxis repositories: the systems and work checkouts beside this one, or ROOT, SYSTEMS_REPO and WORK_REPO for another location. Run the commands from the repository root. The first task you run installs the pinned Spec compiler, so the recorded examples work on a fresh checkout.</Paragraph>
          <Paragraph id="start-note">The first command builds and runs the order example without a gateway or account. The two previews open a temporary sample workspace with a scripted model; the GPU preview needs a graphical session and a wgpu adapter.</Paragraph>
          <Paragraph id="start-live">For live chat on Linux, run task install to place entaxis-chat and entaxis-window in ~/.local/bin. Then run entaxis-chat [path] for the terminal UI or entaxis-window [path] for the GPU desktop window: both need zero flags, default to the current folder, and auto-start agents-gateway when your routes file is present. Use /agent to choose Native, Codex or Claude Code, and /model to choose a route.</Paragraph>
        </Stack>
        <Code id="commands" filename="Terminal" language="Shell">{commands}</Code>
      </Grid>
    </Stack>
}

/// `task website` copies examples/lookup.spec here.
data-input lookup_source {
    file: "../listings/lookup.txt";
}

/// `task website` writes the trace of examples/lookup.json here.
data-input lookup_trace {
    file: "../listings/lookup.jsonl";
}
