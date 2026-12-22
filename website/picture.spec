/// The picture of a support agent: its parts, its messages and its stored records. `data-on` names
/// the events that light an element, `data-value` and `data-vars` name stored fields and
/// `data-when` shows an element while a value matches. A browser host fills them. Without a host
/// the picture stands still.
package agents-picture;
use entaxis-ui-styles, html;

/// Where the words of a node stand.
enum Side { above, below, right }

/// A node of the picture. `on` lists the events that belong to it and `record` its stored records.
struct Place {
    id: String,
    label: String,
    note: String,
    icon: String,
    inside: Bool,
    on: String,
    cell: String,
}

/// A message between two nodes and the events that carry it.
struct Edge {
    id: String,
    source: String,
    target: String,
    on: String,
}

/// A group of stored records. `home` is the node that owns it.
struct Store {
    id: String,
    label: String,
    home: String,
    records: List<String>,
}

/// Why a node refuses, read from a stored record. `cell` holds the reason.
struct Reason {
    node: String,
    cell: String,
    on: String,
    when: String,
    before: String,
    value: String,
    after: String,
}

/// A number read from the host or a record, with its unit.
struct Count {
    value: String,
    unit: String,
}

/// The last picture of a story: a stored text or a fixed one, and what was counted.
struct Ending {
    when: String,
    stored: String,
    text: String,
    counts: List<Count>,
}

/// The center of a node in one drawing.
struct Spot {
    id: String,
    x: Int,
    y: Int,
    side: Side,
}

/// A rectangle of a drawing.
struct Box {
    x: Int,
    y: Int,
    w: Int,
    h: Int,
}

/// One drawing of the same system.
struct Layout {
    id: String,
    w: Int,
    h: Int,
    r: Int,
    mark: Int,
    spots: List<Spot>,
    frame: Box,
    title: Box,
    outside: Box,
    outside_word: String,
    shelf: Box,
    bar: Box?,
}

/// The agent inside the worker.
fn bot() -> String {
    "simulation.desk.worker.bot"
}

/// The inbox of the desk.
fn inbox() -> String {
    "simulation.desk.inbox"
}

/// The nodes of the picture. The recorded replies enter at the model and the tool.
fn places() -> List<Place> {
    let b = bot();
    [
        {
            id: "chat",
            label: "Chat",
            note: "recorded",
            icon: "M-10 -8H10V5H-1L-6 10V5H-10Z",
            inside: false,
            on: "simulation.desk.redeliver simulation.desk.inbox.revoke",
            cell: "",
        },
        {
            id: "inbox",
            label: "Inbox",
            note: "",
            icon: "M-10 1L-6 -8H6L10 1V8H-10ZM-10 1H-4L-2 4H2L4 1H10",
            inside: true,
            on: inbox() + ".*",
            cell: "inbox",
        },
        {
            id: "worker",
            label: "Worker",
            note: "",
            icon: "M0 -10A4.5 4.5 0 1 1 0 -1A4.5 4.5 0 1 1 0 -10M-9 10C-9 4 -5 2 0 2S9 4 9 10",
            inside: true,
            on: "simulation.desk.worker.dispatch simulation.desk.worker.invalidate \
                simulation.desk.worker.close",
            cell: "worker",
        },
        {
            id: "agent",
            label: "Agent",
            note: "",
            icon: "M9 -3A9.5 9.5 0 0 0 -8 -5M-9 3A9.5 9.5 0 0 0 8 5M9 -9V-3H3M-9 9V3H-3",
            inside: true,
            on: b + ".session.* " + b + ".launch " + b + ".cancelRun",
            cell: "agent",
        },
        {
            id: "router",
            label: "Model client",
            note: "",
            icon: "M-9 0H9M3 -6L9 0L3 6",
            inside: true,
            on: b + ".router.*",
            cell: "model",
        },
        {
            id: "broker",
            label: "Tool client",
            note: "",
            icon: "M0 -10L9 -6V1C9 6 4 9 0 10C-4 9 -9 6 -9 1V-6Z",
            inside: true,
            on: b + ".broker.*",
            cell: "tool",
        },
        {
            id: "model",
            label: "Model",
            note: "recorded",
            icon: "M0 -11L3 -3L11 0L3 3L0 11L-3 3L-11 0L-3 -3Z",
            inside: false,
            on: b + ".chats.* " + b + ".bill " + b + ".requestIssue " + b + ".answerAt",
            cell: "",
        },
        {
            id: "tool",
            label: "Issue tracker",
            note: "recorded",
            icon: "M-9 -8H9V8H-9ZM-9 -3H9M-4 -3V8",
            inside: false,
            on: b + ".issues.* " + b + ".statusReceived",
            cell: "",
        },
    ]
}

/// The nodes inside the process, or the ones outside.
fn placed(inside: Bool) -> List<Place> {
    filter(places(), |p| p.inside == inside)
}

/// The messages of the picture. The receiving event moves the message.
fn edges() -> List<Edge> {
    let b = bot();
    [
        {
            id: "mention",
            source: "chat",
            target: "inbox",
            on: inbox() + ".receive " + inbox() + ".revoke",
        },
        {
            id: "claim",
            source: "worker",
            target: "inbox",
            on: inbox() + ".claim " + inbox() + ".finish",
        },
        {
            id: "assign",
            source: "inbox",
            target: "worker",
            on: "simulation.desk.worker.dispatch simulation.desk.worker.invalidate",
        },
        {id: "launch", source: "worker", target: "agent", on: b + ".launch " + b + ".cancelRun"},
        {id: "price", source: "agent", target: "router", on: b + ".router.prepare"},
        {
            id: "ask",
            source: "agent",
            target: "router",
            on: b + ".router.infer " + b + ".router.stop",
        },
        {id: "request", source: "router", target: "model", on: b + ".chats.request"},
        {
            id: "reply",
            source: "model",
            target: "router",
            on: b + ".router.bill " + b + ".router.complete",
        },
        {
            id: "accept",
            source: "router",
            target: "agent",
            on: b + ".session.settle " + b + ".session.receive",
        },
        {id: "check", source: "agent", target: "broker", on: b + ".broker.prepare"},
        {
            id: "call",
            source: "agent",
            target: "broker",
            on: b + ".broker.invoke " + b + ".broker.stop",
        },
        {id: "lookup", source: "broker", target: "tool", on: b + ".issues.issue_status"},
        {id: "result", source: "tool", target: "broker", on: b + ".broker.complete"},
        {id: "observe", source: "broker", target: "agent", on: b + ".session.observe"},
    ]
}

/// The stored records, one group for each node inside the process.
fn stores() -> List<Store> {
    let w = "simulation.desk.worker";
    [
        {id: "inbox", label: "Inbox", home: "inbox", records: [inbox()]},
        {id: "worker", label: "Worker", home: "worker", records: [w]},
        {
            id: "agent",
            label: "Agent",
            home: "agent",
            records: [bot() + ".session", bot() + ".session.agent"],
        },
        {id: "model", label: "Model", home: "router", records: [bot() + ".router"]},
        {id: "tool", label: "Tool", home: "broker", records: [bot() + ".broker"]},
    ]
}

/// A group of records by its name.
fn store(id: String) -> Store {
    filter(stores(), |s| s.id == id)[0]
}

/// The stored fields that explain a refusal.
fn reasons() -> List<Reason> {
    let b = bot();
    let session = b + ".session";
    let i = inbox();
    [
        {
            node: "broker",
            cell: "tool",
            on: b + ".broker.prepare",
            when: "host:state=running",
            before: "call ",
            value: b + ".broker:pending.id.number",
            after: b + ".broker:pending.stage",
        },
        {
            node: "broker",
            cell: "tool",
            on: b + ".broker.complete",
            when: b + ".broker:stopped=true",
            before: "stopped",
            value: "",
            after: "",
        },
        {
            node: "agent",
            cell: "agent",
            on: session + ".receive",
            when: "host:state=running",
            before: "",
            value: "",
            after: "",
        },
        {
            node: "agent",
            cell: "agent",
            on: session + ".settle",
            when: "host:state=running",
            before: "aside ",
            value: session + ":reservation.ceiling",
            after: "",
        },
        {
            node: "agent",
            cell: "agent",
            on: session + ".reserve",
            when: "host:state=running",
            before: "spent ",
            value: session + ":spent",
            after: "",
        },
        {
            node: "worker",
            cell: "agent",
            on: "simulation.desk.worker.close",
            when: "simulation.desk.worker:withdrawn=false",
            before: "results: ",
            value: session + ":messages.length",
            after: "",
        },
        {
            node: "worker",
            cell: "worker",
            on: "simulation.desk.worker.close",
            when: "simulation.desk.worker:withdrawn=true",
            before: "withdrawn",
            value: "",
            after: "",
        },
        {
            node: "inbox",
            cell: "inbox",
            on: i + ".receive",
            when: "host:state=running",
            before: "tasks: ",
            value: i + ":entries.length",
            after: "",
        },
        {
            node: "inbox",
            cell: "inbox",
            on: i + ".claim " + i + ".finish",
            when: "host:state=running",
            before: "held: ",
            value: i + ":claims.0.worker",
            after: "",
        },
    ]
}

/// The picture for a wide screen.
fn wide_layout() -> Layout {
    {
        id: "wide",
        w: 840,
        h: 474,
        r: 34,
        mark: 0 - 25,
        spots: [
            {id: "chat", x: 58, y: 184, side: Side.below},
            {id: "inbox", x: 196, y: 184, side: Side.below},
            {id: "worker", x: 330, y: 184, side: Side.below},
            {id: "agent", x: 464, y: 184, side: Side.below},
            {id: "router", x: 610, y: 98, side: Side.below},
            {id: "broker", x: 610, y: 256, side: Side.below},
            {id: "model", x: 772, y: 98, side: Side.below},
            {id: "tool", x: 772, y: 256, side: Side.below},
        ],
        frame: {x: 128, y: 24, w: 550, h: 322},
        title: {x: 146, y: 50, w: 0, h: 0},
        outside: {x: 772, y: 42, w: 0, h: 0},
        outside_word: "Outside services",
        shelf: {x: 128, y: 410, w: 550, h: 54},
        bar: null,
    }
}

/// The picture for a narrow screen, with the budget in it.
fn tall_layout() -> Layout {
    {
        id: "tall",
        w: 360,
        h: 542,
        r: 27,
        mark: 20,
        spots: [
            {id: "chat", x: 40, y: 34, side: Side.right},
            {id: "inbox", x: 58, y: 154, side: Side.below},
            {id: "worker", x: 180, y: 154, side: Side.above},
            {id: "agent", x: 292, y: 154, side: Side.above},
            {id: "router", x: 92, y: 300, side: Side.above},
            {id: "broker", x: 226, y: 300, side: Side.right},
            {id: "model", x: 92, y: 398, side: Side.right},
            {id: "tool", x: 226, y: 398, side: Side.right},
        ],
        frame: {x: 4, y: 76, w: 352, h: 268},
        title: {x: 282, y: 66, w: 0, h: 0},
        outside: {x: 30, y: 394, w: 0, h: 0},
        outside_word: "Outside",
        shelf: {x: 4, y: 454, w: 352, h: 44},
        bar: {x: 4, y: 528, w: 352, h: 10},
    }
}

/// Both drawings. A style rule shows the one that fits.
fn layouts() -> List<Layout> {
    [wide_layout(), tall_layout()]
}

/// The center of a node in one drawing.
fn spot(layout: Layout, id: String) -> Spot {
    filter(layout.spots, |s| s.id == id)[0]
}

/// The box of a group of records on the shelf.
fn cell(layout: Layout, id: String) -> Box {
    let s = layout.shelf;
    let step = s.w / 5;
    let i = filter(range(5), |i| stores()[i].id == id)[0];
    {x: s.x + i * step, y: s.y, w: step - 6, h: s.h}
}

/// The reads or the writes of the records of a group.
fn touches(kind: String, store: Store) -> String {
    join_with(map(store.records, |r| kind + ".instances/" + r), " ")
}

/// Everything that lights a node: its events and the read of its records after a restart.
fn node_events(p: Place) -> String {
    let own = filter(stores(), |s| s.id == p.cell);
    join_with([p.on] + map(own, |s| touches("read", s)), " ")
}

/// A dashed ring marks what is outside the process.
fn node_class(p: Place) -> String {
    if p.inside { "node" } else { "node outside" }
}

/// The words of a node stand on their side of it.
fn word_x(l: Layout, s: Spot) -> String {
    if s.side == Side.right { str(l.r + 8) } else { "0" }
}

/// The line of a word above, below or beside its node.
fn word_y(l: Layout, s: Spot, line: Int) -> String {
    if s.side == Side.right {
        str(18 * line - 4)
    } else if s.side == Side.above {
        str(18 * line - l.r - 30)
    } else {
        str(l.r + 20 + 18 * line)
    }
}

/// Words beside a node start there, the others are centered on it.
fn word_anchor(s: Spot) -> String {
    if s.side == Side.right { "start" } else { "middle" }
}

/// The link from a refusing node to its reason starts below the words of the node.
fn link_y(l: Layout, s: Spot) -> Int {
    if s.side == Side.below { s.y + l.r + 48 } else { s.y + l.r }
}

/// A comma between two counts.
fn gap(i: Int) -> String {
    if i == 0 { "" } else { ", " }
}

/// A length of a drawing.
fn px(n: Int) -> String {
    str(n) + "px"
}

/// The way of a message as two variables.
fn way(selector: String, dx: Int, dy: Int) -> String {
    css_rule(selector, [["--dx", px(dx)], ["--dy", px(dy)]])
}

/// The way from a group of records to its node.
fn store_way(layout: Layout, store: Store, up: Bool) -> String {
    let c = cell(layout, store.id);
    let s = spot(layout, store.home);
    let dx = s.x - c.x - c.w / 2;
    let dy = s.y - c.y;
    let name = "." + layout.id + (if up { " .up-" } else { " .down-" }) + store.id;
    if up { way(name, dx, dy) } else { way(name, 0 - dx, 0 - dy) }
}

/// The place of every node and the way of every message in one drawing.
fn layout_rules(layout: Layout) -> List<String> {
    map(
        layout.spots,
        |s| css_rule(
            "." + layout.id + " .at-" + s.id,
            [["transform", "translate(" + px(s.x) + "," + px(s.y) + ")"]],
        ),
    )
        + map(
            edges(),
            |e| way(
                "." + layout.id + " .way-" + e.id,
                spot(layout, e.target).x - spot(layout, e.source).x,
                spot(layout, e.target).y - spot(layout, e.source).y,
            ),
        )
        + [
            css_rule(
                "." + layout.id + " .icon",
                [["transform", "scale(" + str(layout.r / 28.0) + ")"]],
            ),
            css_rule(
                "." + layout.id + " .mark-at",
                [
                    [
                        "transform",
                        "translate(" + px(layout.mark) + ","
                            + px(max(layout.mark, 0 - layout.mark))
                            + ")",
                    ],
                ],
            ),
            css_rule("." + layout.id + " .hold", [["--round", px((layout.r + 6) * 44 / 7)]]),
        ]
        + map(stores(), |s| store_way(layout, s, true))
        + map(stores(), |s| store_way(layout, s, false))
}

/// All rules of the picture, for both drawings.
fn picture_rules() -> List<String> {
    ground_rules() + wire_rules() + node_rules() + process_rules() + record_rules()
        + motion_rules()
        + layout_rules(wide_layout())
        + layout_rules(tall_layout())
}

/// The ground, the type and the choice of the drawing.
fn ground_rules() -> List<String> {
    [
        css_rule(
            ".picture",
            [
                ["--hop", ".55s"],
                ["--idle", "#547a6d"],
                ["--lit", "#dcf6e9"],
                ["--hold", "#f0bc86"],
                [
                    "background",
                    "radial-gradient(circle,#75988626 1px,transparent 1px) 0 0/16px \
                        16px,var(--kit-surface)",
                ],
            ],
        ),
        css_rule(".picture [hidden]", [["display", "none !important"]]),
        css_rule(".picture [data-on]", [["--wait", "calc(var(--at,0)*var(--hop))"]]),
        css_rule(".picture svg", [["display", "block"], ["width", "100%"], ["height", "auto"]]),
        css_rule(".picture .wide", [["display", "none"]]),
        css_rule(
            "@media (min-width:46rem)",
            css_rule(".picture .wide", [["display", "block"]])
                + css_rule(".picture .tall", [["display", "none"]]),
        ),
        css_rule(
            ".picture text",
            [
                ["font", "13px var(--sans)"],
                ["fill", "var(--kit-ink)"],
                ["paint-order", "stroke"],
                ["stroke", "var(--kit-surface)"],
                ["stroke-width", "5px"],
                ["stroke-linejoin", "round"],
            ],
        ),
        css_rule(".picture .label", [["font-weight", "600"], ["font-size", "15px"]]),
        css_rule(".picture .tall .label", [["font-size", "14px"]]),
        css_rule(".picture .tall .node text", [["stroke-width", "8px"]]),
        css_rule(".picture .note,.picture .phase", [["fill", "var(--muted)"]]),
    ]
}

/// The wires. The newest hop is strong, the ones before it fade.
fn wire_rules() -> List<String> {
    [
        css_rule(".wire", [["stroke", "var(--idle)"], ["stroke-width", "1.5"]]),
        css_rule(
            ".waits",
            [["stroke", "var(--hold)"], ["stroke-width", "2.5"], ["stroke-dasharray", "3 7"]],
        ),
        css_rule(
            ".edge .lit",
            [["stroke", "var(--lit)"], ["stroke-width", "3.5"], ["opacity", "0"]],
        ),
        css_rule(".edge .dot", [["fill", "#f4f8e9"], ["opacity", "0"]]),
        css_rule(
            ".edge[data-live] .lit",
            [
                [
                    "animation",
                    "appear .15s linear calc(var(--wait) + var(--hop)*.8) both,fade .3s linear \
                        calc(var(--wait) + var(--hop)*2) forwards",
                ],
            ],
        ),
        css_rule(
            ".edge[data-live][data-last] .lit",
            [["animation", "appear .15s linear calc(var(--wait) + var(--hop)*.8) both"]],
        ),
        css_rule(
            ".edge[data-live] .dot",
            [["animation", "travel var(--hop) ease-in-out var(--wait) both"]],
        ),
        css_rule(
            ".edge[data-live=refused] .lit",
            [["stroke", "var(--stop)"], ["stroke-dasharray", "6 6"]],
        ),
        css_rule(
            ".edge[data-live=refused] .dot",
            [
                ["fill", "var(--stop)"],
                ["animation-name", "bounce"],
                ["animation-duration", "1.1s"],
            ],
        ),
    ]
}

/// The nodes, the mark of a refusal and the time a worker holds its task.
fn node_rules() -> List<String> {
    [
        css_rule(
            ".disc",
            [["fill", "#213d34"], ["stroke", "var(--idle)"], ["stroke-width", "1.5"]],
        ),
        css_rule(
            ".outside .disc",
            [["fill", "var(--kit-background)"], ["stroke-dasharray", "4 4"]],
        ),
        css_rule(
            ".icon",
            [
                ["fill", "none"],
                ["stroke", "var(--muted)"],
                ["stroke-width", "1.7"],
                ["stroke-linecap", "round"],
                ["stroke-linejoin", "round"],
            ],
        ),
        css_rule(
            ".node[data-live] .disc",
            [
                [
                    "animation",
                    "wake .25s ease-out var(--wait) both,rest .3s linear calc(var(--wait) + \
                        var(--hop)*1.2) forwards",
                ],
            ],
        ),
        css_rule(
            ".node[data-live] .icon",
            [
                [
                    "animation",
                    "ink .25s ease-out var(--wait) both,unink .3s linear calc(var(--wait) + \
                        var(--hop)*1.2) forwards",
                ],
            ],
        ),
        css_rule(
            ".node[data-live][data-last] .disc",
            [["animation", "wake .25s ease-out var(--wait) both"]],
        ),
        css_rule(
            ".node[data-live][data-last] .icon",
            [["animation", "ink .25s ease-out var(--wait) both"]],
        ),
        css_rule(".node[data-live=read]", [["--wait", "calc(var(--at,0)*var(--hop) + .8s)"]]),
        css_rule(".node[data-live=refused][data-last] .disc", [["animation-name", "halt"]]),
        css_rule(".stop", [["opacity", "0"]]),
        css_rule(
            ".node[data-live=refused] .stop",
            [["animation", "appear .25s ease-out var(--wait) both"]],
        ),
        css_rule(".picture .stop text", [["font-weight", "650"], ["fill", "var(--stop)"]]),
        css_rule(
            ".stop circle",
            [["fill", "#101c19"], ["stroke", "var(--stop)"], ["stroke-width", "2"]],
        ),
        css_rule(
            ".stop path",
            [["stroke", "var(--stop)"], ["stroke-width", "2.6"], ["stroke-linecap", "round"]],
        ),
        css_rule(
            ".inside:has(.at-worker>[data-live=refused]) \
                .hold-word,.inside:has(.at-agent>[data-live=refused]) .phase-word",
            [["display", "none"]],
        ),
        css_rule(
            ".hold",
            [
                ["--clock", "max(var(--seen),var(--time))"],
                ["fill", "none"],
                ["stroke", "var(--hold)"],
                ["stroke-width", "2"],
                ["stroke-linecap", "round"],
                ["opacity", ".65"],
                [
                    "stroke-dasharray",
                    "max(0px,calc(var(--round)*(var(--ends) - var(--clock))/5)) 400px",
                ],
                ["transform", "rotate(-90deg)"],
                ["transition", "stroke-dasharray .6s,opacity .3s,stroke-width .3s"],
            ],
        ),
        css_rule(
            "svg:has(.taking:not([hidden])) .hold",
            [["opacity", "1"], ["stroke-width", "4"]],
        ),
        css_rule(".picture .hold-word", [["fill", "var(--hold)"]]),
    ]
}

/// The process, its crash and the end of a story.
fn process_rules() -> List<String> {
    [
        css_rule(
            ".frame",
            [
                ["fill", "#14292380"],
                ["stroke", "#668b7d"],
                ["stroke-width", "1.25"],
                ["transition", "stroke .3s,fill .3s"],
            ],
        ),
        css_rule(".picture .frame-word", [["fill", "var(--muted)"], ["font-weight", "600"]]),
        css_rule(".inside", [["transition", "opacity .45s ease-in,transform .45s ease-in"]]),
        css_rule(
            "svg:has(.down:not([hidden])) .inside",
            [["opacity", "0"], ["transform", "translateY(14px)"]],
        ),
        css_rule("svg:has(.ending:not([hidden])) .inside", [["opacity", ".06"]]),
        css_rule("svg:has(.ending:not([hidden])) :is(.edge,.why,.reason)", [["display", "none"]]),
        css_rule(
            "svg:has(.down:not([hidden])) .frame",
            [
                ["stroke", "var(--stop)"],
                ["stroke-width", "2.5"],
                ["stroke-dasharray", "7 7"],
                ["fill", "transparent"],
            ],
        ),
        css_rule(
            ".picture .down text",
            [["font", "600 21px var(--sans)"], ["fill", "var(--stop)"]],
        ),
        css_rule(
            ".picture .down text+text",
            [["font", "15px var(--sans)"], ["fill", "var(--kit-ink)"]],
        ),
        css_rule(".ending", [["animation", "appear .5s ease-out both"]]),
        css_rule(
            ".picture .ending .result",
            [["font", "650 34px var(--sans)"], ["letter-spacing", "-.03em"], ["fill", "#f4f8e9"]],
        ),
        css_rule(".picture .tall .result", [["font-size", "26px"]]),
        css_rule(
            ".picture .ending .counts",
            [["font", "600 17px var(--sans)"], ["fill", "var(--kit-accent)"]],
        ),
        css_rule(
            "svg:has(.closing:not([hidden])) \
                .edge:is([data-event=invalidate],[data-event=finish]):not([data-live=refused])",
            [["opacity", ".4"]],
        ),
    ]
}

/// The shelf of records and the thin bar of the budget.
fn record_rules() -> List<String> {
    let kept = "svg:has(.down:not([hidden])) ";
    [
        css_rule(
            ".cell .ground",
            [["fill", "#213d34"], ["stroke", "var(--idle)"], ["stroke-width", "1.5"]],
        ),
        css_rule(".picture .cell text", [["font-size", "13px"], ["stroke", "none"]]),
        css_rule(".picture .tall .cell text", [["font-size", "12px"]]),
        css_rule(".picture .cell .version", [["fill", "var(--kit-ink)"]]),
        css_rule(
            ".cell[data-live] .ground",
            [["animation", "store .3s ease-out calc(var(--wait) + var(--hop)) both"]],
        ),
        css_rule(
            ".picture .cell[data-live] .version",
            [["animation", "light .3s ease-out calc(var(--wait) + var(--hop)) both"]],
        ),
        css_rule(
            kept + ".cell:has(.kept:not([hidden])) .ground",
            [["animation", "keep .4s ease-out .7s both"]],
        ),
        css_rule(kept + ".cell:has(.kept:not([hidden])) .version", [["display", "none"]]),
        css_rule(
            kept + ".cell:has(.kept:not([hidden])) text:not(.kept)",
            [["animation", "dark .4s ease-out .7s both"]],
        ),
        css_rule(
            ".picture .cell .kept",
            [["font-weight", "650"], ["opacity", "0"], ["animation", "appear .4s .7s both"]],
        ),
        css_rule(
            kept + ".cell .kept:not([hidden])",
            [["animation", "appear .4s ease-out .7s both,dark .4s ease-out .7s both"]],
        ),
        css_rule(".store .dot", [["fill", "var(--kit-accent)"], ["opacity", "0"]]),
        css_rule(
            ".store[data-live] .dot",
            [["animation", "travel .7s ease-in-out var(--wait) both"]],
        ),
        css_rule(".store.up[data-live] .dot", [["animation-duration", ".9s"]]),
        css_rule(".why,.reason", [["opacity", "0"]]),
        css_rule(
            ".why[data-live=refused],.reason[data-live=refused]",
            [["animation", "appear .3s ease-out calc(var(--wait) + .7s) both"]],
        ),
        css_rule(
            ".why line,.reason rect",
            [["fill", "#213d34"], ["stroke", "var(--stop)"], ["stroke-width", "2.5"]],
        ),
        css_rule(".why line", [["stroke-width", "1.75"], ["stroke-dasharray", "2 5"]]),
        css_rule(
            ".picture .reason text",
            [["font", "600 13px var(--sans)"], ["fill", "var(--stop)"], ["stroke", "none"]],
        ),
        css_rule(".picture .tall .reason text", [["font-size", "11.5px"]]),
        css_rule(
            ".picture .reason .owner",
            [["font", "13px var(--sans)"], ["fill", "var(--kit-ink)"]],
        ),
        css_rule(".picture .tall .reason .owner", [["font-size", "12px"]]),
        css_rule(".meter .ground", [["fill", "#101c19"], ["stroke", "var(--idle)"]]),
        css_rule(
            ".meter .spent,.meter .held",
            [
                ["fill", "var(--kit-accent)"],
                ["transform-box", "fill-box"],
                ["transform", "scaleX(calc(var(--spent)/10))"],
                ["transition", "transform .6s"],
            ],
        ),
        css_rule(
            ".meter .held",
            [
                ["fill", "var(--hold)"],
                [
                    "transform",
                    "translateX(calc(var(--spent)*10%)) scaleX(calc(var(--held)*var(--open)/10))",
                ],
            ],
        ),
        css_rule(".meter", [["--open", "0"]]),
        css_rule(".meter:has(.open:not([hidden]))", [["--open", "1"]]),
    ]
}

/// The movements. Each one starts with an event of the module.
fn motion_rules() -> List<String> {
    [
        css_rule("@keyframes appear", "from{opacity:0}to{opacity:1}"),
        css_rule("@keyframes fade", "to{opacity:.45}"),
        css_rule(
            "@keyframes travel",
            "0%{opacity:0;transform:none}15%{opacity:1}85%{opacity:1}100%{opacity:0;transform:t\
                ranslate(var(--dx),var(--dy))}",
        ),
        css_rule(
            "@keyframes bounce",
            "0%{opacity:0;transform:none}8%{opacity:1}40%{transform:translate(calc(var(--dx)*.7\
                2),calc(var(--dy)*.72))}60%{transform:translate(calc(var(--dx)*.5),calc(var(--d\
                y)*.5))}100%{opacity:1;transform:translate(calc(var(--dx)*.5),calc(var(--dy)*.5\
                ))}",
        ),
        css_rule("@keyframes wake", "to{fill:#99d9bd;stroke:#dcf6e9;stroke-width:3}"),
        css_rule("@keyframes rest", "to{fill:#3d6757;stroke:#7fb39e;stroke-width:1.5}"),
        css_rule("@keyframes halt", "to{fill:#f3a08f;stroke:#ffd9d0;stroke-width:3}"),
        css_rule("@keyframes ink", "to{stroke:#101c19}"),
        css_rule("@keyframes unink", "to{stroke:#e6eee6}"),
        css_rule("@keyframes store", "to{fill:#2f5c4c;stroke:#99d9bd}"),
        css_rule("@keyframes keep", "to{fill:#99d9bd;stroke:#dcf6e9;stroke-width:3}"),
        css_rule("@keyframes light", "to{fill:#f4f8e9}"),
        css_rule("@keyframes dark", "to{fill:#101c19}"),
        css_rule("[data-still] *", [["animation-play-state", "paused !important"]]),
        css_rule(
            "@media (prefers-reduced-motion:reduce)",
            css_rule(".picture .dot", [["display", "none"]])
                + css_rule(
                    "*",
                    [
                        ["animation-duration", ".01s !important"],
                        ["animation-delay", "0s !important"],
                        ["transition", "none !important"],
                    ],
                ),
        ),
    ]
}

/// One moment without a host: the second call of a tool is refused.
fn still_rules() -> List<String> {
    [
        css_rule(".still .frame-word [data-value]", [["display", "none"]]),
        css_rule(
            ".still .edge-check .lit",
            [["opacity", "1"], ["stroke", "var(--stop)"], ["stroke-dasharray", "6 6"]],
        ),
        css_rule(
            ".still .at-broker .disc",
            [["fill", "#f3a08f"], ["stroke", "#ffd9d0"], ["stroke-width", "3"]],
        ),
        css_rule(".still .at-broker .icon", [["stroke", "#101c19"]]),
        css_rule(".still .at-broker .stop", [["opacity", "1"]]),
        css_rule(".still .why-0", [["opacity", "1"]]),
        css_rule(".still .reason-0", [["opacity", "1"]]),
        css_rule(".still .meter,.still .reason text:not(.owner)", [["display", "none"]]),
    ]
}

/// A wire and the message that travels on it.
component Message(e: Edge, a: Spot, b: Spot) {
    <g class={"edge edge-" + e.id} data-on={e.on} data-hop="true">
      <line class="lit" x1={str(a.x)} y1={str(a.y)} x2={str(b.x)} y2={str(b.y)} />
      <circle class={"dot way-" + e.id} cx={str(a.x)} cy={str(a.y)} r="7" />
    </g>
}

/// A call without its reply yet, read from the stored stage of the call.
component Waiting(a: Spot, b: Spot, when: String) {
    <line class="waits" x1={str(a.x)} y1={str(a.y)} x2={str(b.x)} y2={str(b.y)} data-when={when} hidden="true" />
}

/// A node, its name and the mark of a refusal.
component Node(l: Layout, p: Place) {
    let s = spot(l, p.id);
    <g class={"at-" + p.id}>
      <g class={node_class(p)} data-on={node_events(p)}>
        <circle class="disc" cx="0" cy="0" r={str(l.r)} />
        <path class="icon" d={p.icon} />
        <text class="label" x={word_x(l, let.s)} y={word_y(l, let.s, 0)} text-anchor={word_anchor(let.s)}>{p.label}</text>
        <If test={p.note != ""}>
          <text class="note" x={word_x(l, let.s)} y={word_y(l, let.s, 1)} text-anchor={word_anchor(let.s)}>{p.note}</text>
        </If>
        <g class="stop">
          <g class="mark-at">
            <circle cx="0" cy="0" r="10" />
            <path d="M-4 -4L4 4M4 -4L-4 4" />
          </g>
          <text x={word_x(l, let.s)} y={word_y(l, let.s, 1)} text-anchor={word_anchor(let.s)}>refused</text>
        </g>
      </g>
    </g>
}

/// What the agent waits for, read from its record.
component Phase(l: Layout) {
    let field = bot() + ".session.agent:phase=";
    let y = word_y(l, spot(l, "agent"), 1);
    <g class="at-agent phase-word">
      <text class="phase" x="0" y={let.y} text-anchor="middle" data-when={let.field + "waitingModel"} hidden="true">needs the model</text>
      <text class="phase" x="0" y={let.y} text-anchor="middle" data-when={let.field + "waitingTool"} hidden="true">needs the tool</text>
      <text class="phase" x="0" y={let.y} text-anchor="middle" data-when={let.field + "completed"} hidden="true">answered</text>
      <text class="phase" x="0" y={let.y} text-anchor="middle" data-when={let.field + "cancelled"} hidden="true">stopped</text>
    </g>
}

/// The time a worker may keep the task, read from the claim in the inbox.
component Hold(l: Layout) {
    let i = inbox() + ":";
    <g class="at-worker">
      <g data-when={let.i + "claims.length!=|0 " + let.i + "results.length=|0"} data-vars={"--ends=" + let.i + "claims.0.expires --seen=" + let.i + "clock --time=simulation:time"} hidden="true">
        <circle class="hold" cx="0" cy="0" r={str(l.r + 6)} />
        <text class="phase hold-word" x="0" y={word_y(l, spot(l, "worker"), 1)} text-anchor="middle">
          <tspan>{"held by "}</tspan>
          <tspan data-value={let.i + "claims.0.worker"} />
        </text>
      </g>
      <g class="taking" data-when="simulation:act=claim|claimAgain|wait" hidden="true" />
      <g class="closing" data-when="simulation:act=complete" hidden="true" />
    </g>
}

/// One group of stored records.
component Cell(l: Layout, s: Store) {
    let box = cell(l, s.id);
    let middle = str(box.x + box.w / 2);
    let line = str(box.y + box.h - 9);
    <g class="cell" data-on={touches("write", s) + " " + touches("read", s)}>
      <rect class="ground" x={str(let.box.x)} y={str(let.box.y)} width={str(let.box.w)} height={str(let.box.h)} rx="7" />
      <text x={let.middle} y={str(let.box.y + let.box.h / 2 - 4)} text-anchor="middle">{s.label}</text>
      <text class="version" x={let.middle} y={let.line} text-anchor="middle" data-when={"record:" + s.records[0] + "!="} hidden="true">
        <tspan>{"version "}</tspan>
        <tspan data-value={"record:" + s.records[0]} />
      </text>
      <text class="kept" x={let.middle} y={let.line} text-anchor="middle" data-when={"host:state=crashed record:" + s.records[0] + "!="} hidden="true">kept</text>
    </g>
}

/// The records move down when they are written and up when a new process reads them.
component Transfer(l: Layout, s: Store) {
    let box = cell(l, s.id);
    let home = spot(l, s.home);
    <g class="store" data-on={touches("write", s)}>
      <circle class={"dot down-" + s.id} cx={str(let.home.x)} cy={str(let.home.y)} r="5" />
    </g>
    <g class="store up" data-on={touches("read", s)}>
      <circle class={"dot up-" + s.id} cx={str(let.box.x + let.box.w / 2)} cy={str(let.box.y)} r="7" />
    </g>
}

/// The link from a refusing node to the records with the reason.
component Link(l: Layout, i: Int) {
    let r = reasons()[i];
    let s = spot(l, r.node);
    let box = cell(l, r.cell);
    <g class={"why why-" + str(i)} data-on={let.r.on} data-when={let.r.when}>
      <line x1={str(let.s.x)} y1={str(link_y(l, let.s))} x2={str(let.box.x + let.box.w / 2)} y2={str(let.box.y)} />
    </g>
}

/// The records with the reason, and the stored value that says it.
component Because(l: Layout, i: Int) {
    let r = reasons()[i];
    let box = cell(l, r.cell);
    let middle = str(box.x + box.w / 2);
    <g class={"reason reason-" + str(i)} data-on={let.r.on} data-when={let.r.when}>
      <rect x={str(let.box.x)} y={str(let.box.y)} width={str(let.box.w)} height={str(let.box.h)} rx="7" />
      <text class="owner" x={let.middle} y={str(let.box.y + let.box.h / 2 - 4)} text-anchor="middle">{store(let.r.cell).label}</text>
      <text x={let.middle} y={str(let.box.y + let.box.h - 9)} text-anchor="middle">
        <tspan>{let.r.before}</tspan>
        <If test={let.r.value != ""}>
          <tspan data-value={let.r.value} />
        </If>
        <If test={let.r.after != ""}>
          <tspan>{" "}</tspan>
          <tspan data-value={let.r.after} />
        </If>
      </text>
    </g>
}

/// The budget as a thin bar, for a screen without room beside the picture.
component Meter(box: Box) {
    let session = bot() + ".session:";
    <g class="meter" data-vars={"--spent=" + let.session + "spent --held=" + let.session + "reservation.ceiling"}>
      <g class="open" data-when={let.session + "stage=reserved|sent|uncertain"} hidden="true" />
      <text class="note" x={str(box.x)} y={str(box.y - 8)}>
        <tspan>{"Budget 10 units, spent "}</tspan>
        <tspan data-value={let.session + "spent"} data-empty="0">0</tspan>
        <tspan data-when={let.session + "stage=reserved|sent|uncertain"} hidden="true">
          <tspan>{", set aside "}</tspan>
          <tspan data-value={let.session + "reservation.ceiling"} />
        </tspan>
      </text>
      <rect class="ground" x={str(box.x)} y={str(box.y)} width={str(box.w)} height={str(box.h)} rx="3" />
      <rect class="spent" x={str(box.x)} y={str(box.y)} width={str(box.w)} height={str(box.h)} />
      <rect class="held" x={str(box.x)} y={str(box.y)} width={str(box.w)} height={str(box.h)} />
    </g>
}

/// The result of a story, large, and what happened on the way.
component Finish(l: Layout, e: Ending) {
    let x = str(l.frame.x + l.frame.w / 2);
    let y = l.frame.y + l.frame.h / 2;
    <g class="ending" data-when={e.when} hidden="true">
      <text class="result" x={let.x} y={str(let.y)} text-anchor="middle">
        <If test={e.stored != ""}>
          <tspan data-value={e.stored} />
        </If>
        <tspan>{e.text}</tspan>
      </text>
      <text class="counts" x={let.x} y={str(let.y + 32)} text-anchor="middle">
        <Each of={range(len(e.counts))} as="i">
          <tspan>{gap(i)}</tspan>
          <tspan data-value={e.counts[i].value} data-empty="0" />
          <tspan>{e.counts[i].unit}</tspan>
        </Each>
      </text>
    </g>
}

/// The process, its neighbors and the records below it.
component Drawing(l: Layout, endings: List<Ending>) {
    let f = l.frame;
    let s = l.shelf;
    let middle = str(l.frame.x + l.frame.w / 2);
    let half = l.frame.y + l.frame.h / 2;
    let b = bot();
    <svg class={l.id} viewBox={"0 0 " + str(l.w) + " " + str(l.h)} role="img" aria-label="A process with inbox, worker, agent, model client and tool client. Chat, model and issue tracker are outside services. The stored records are below.">
      <rect class="frame" x={str(let.f.x)} y={str(let.f.y)} width={str(let.f.w)} height={str(let.f.h)} rx="16" />
      <text class="frame-word" x={str(l.title.x)} y={str(l.title.y)}>
        <tspan>{"Process "}</tspan>
        <tspan data-value="host:process">1</tspan>
      </text>
      <text class="note" x={str(l.outside.x)} y={str(l.outside.y)} text-anchor="middle">{l.outside_word}</text>
      <g class="inside">
        <Each of={edges()} as="e">
          <line class="wire" x1={str(spot(l, e.source).x)} y1={str(spot(l, e.source).y)} x2={str(spot(l, e.target).x)} y2={str(spot(l, e.target).y)} />
        </Each>
        <Waiting a={spot(l, "router")} b={spot(l, "model")} when={let.b + ".session:stage=sent"} />
        <Waiting a={spot(l, "broker")} b={spot(l, "tool")} when={let.b + ".broker:pending.stage=sent " + let.b + ".broker:stopped=false"} />
      </g>
      <Each of={range(len(reasons()))} as="i">
        <Link l={l} i={i} />
      </Each>
      <Each of={edges()} as="e">
        <Message e={e} a={spot(l, e.source)} b={spot(l, e.target)} />
      </Each>
      <Each of={stores()} as="r">
        <Transfer l={l} s={r} />
      </Each>
      <Each of={placed(false)} as="p">
        <Node l={l} p={p} />
      </Each>
      <g class="inside">
        <Each of={placed(true)} as="p">
          <Node l={l} p={p} />
        </Each>
        <Phase l={l} />
        <Hold l={l} />
      </g>
      <g class="down" data-when="host:state=crashed" hidden="true">
        <text x={let.middle} y={str(let.half)} text-anchor="middle">✕ Process crashed</text>
        <text x={let.middle} y={str(let.half + 28)} text-anchor="middle">Its memory is gone.</text>
      </g>
      <text class="label" x={str(let.s.x)} y={str(let.s.y - 12)}>Stored records</text>
      <Each of={stores()} as="r">
        <Cell l={l} s={r} />
      </Each>
      <Each of={range(len(reasons()))} as="i">
        <Because l={l} i={i} />
      </Each>
      <If test={l.bar != null}>
        <Meter box={l.bar} />
      </If>
      <Each of={endings} as="e">
        <Finish l={l} e={e} />
      </Each>
    </svg>
}

/// A part of a text with its own value.
element tspan {
    extends: "paint";
}
