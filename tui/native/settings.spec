systems 2

package live;

/// What a person can change on the settings page. Access has two choices: no
/// setting lets an agent change a file without asking.
enum Setting { calls, budget, agent, model, access, theme, effects, motion, text, microphone, output }

/// Where a value comes from. A start option wins over a stored value. The
/// default stands in for a stored value that is not valid.
enum Origin { standard, stored, start, dropped }

/// One line of the settings file, or one start option.
struct Entry {
    name: String;
    text: String;
}

struct Choice {
    setting: Setting;
    text: String;
    /// What the settings file holds, also while a start option wins.
    saved: String?;
    origin: Origin;
}

struct Span {
    least: Int;
    most: Int;
}

/// A setting has a list of choices, or a number in a span. The steps of a
/// number are its choices, and any other number in the span is valid too.
struct Rule {
    setting: Setting;
    name: String;
    label: String;
    standard: String;
    span: Span?;
    choices: List<String>;
    when: String;
}

fn rules() -> List<Rule> {
    [
        Rule {
            setting: Setting.calls, name: "calls", label: "Model calls per prompt", standard: "64",
            span: Span {least: 1, most: 128}, choices: ["1", "2", "4", "8", "16", "24", "32", "48", "64", "96", "128"],
            when: "from the next prompt",
        },
        Rule {
            setting: Setting.budget, name: "budget", label: "Budget of a chat", standard: "25",
            span: Span {least: 1, most: 1000000}, choices: ["5", "10", "25", "50", "100", "200", "500", "1000", "2000", "5000", "10000"],
            when: "from the next prompt",
        },
        Rule {
            setting: Setting.agent, name: "agent", label: "Agent", standard: "native",
            span: null, choices: ["native", "codex", "claude"], when: "in the next chat",
        },
        Rule {
            setting: Setting.model, name: "model", label: "Model route", standard: "code",
            span: null, choices: [], when: "in the next chat",
        },
        Rule {
            setting: Setting.access, name: "access", label: "Access", standard: "ask",
            span: null, choices: ["read", "ask"], when: "in the next chat",
        },
        Rule {
            setting: Setting.theme, name: "theme", label: "Theme", standard: "terminal",
            span: null, choices: ["terminal", "dark", "warm", "light", "mono"], when: "at once",
        },
        Rule {
            setting: Setting.effects, name: "effects", label: "Effects", standard: "on",
            span: null, choices: ["on", "off"], when: "at once in the window",
        },
        Rule {
            setting: Setting.motion, name: "motion", label: "Motion", standard: "on",
            span: null, choices: ["on", "off"], when: "at once in the window",
        },
        Rule {
            setting: Setting.text, name: "text", label: "Text size", standard: "100",
            span: Span {least: 70, most: 250}, choices: ["70", "80", "90", "100", "110", "125", "150", "175", "200", "250"],
            when: "at once in the window",
        },
        Rule {
            setting: Setting.microphone, name: "microphone", label: "Microphone", standard: systemDevice(),
            span: null, choices: [], when: "from the next recording",
        },
        Rule {
            setting: Setting.output, name: "output", label: "Sound output", standard: systemDevice(),
            span: null, choices: [], when: "from the next sound",
        },
    ]
}

fn ruleOf(setting: Setting) -> Rule {
    filter(rules(), |r| r.setting == setting)[0]
}

fn number(text: String) -> Int {
    parse_number(text)
}

fn takesDevice(setting: Setting) -> Bool {
    setting == Setting.microphone || setting == Setting.output
}

/// The name of a device is whatever its maker chose. It has to fit in one line
/// of the settings file.
fn wellFormed(rule: Rule, text: String) -> Bool {
    if rule.span != null { matches_regex(text, "^[1-9][0-9]{0,6}$") && number(text) >= rule.span.least && number(text) <= rule.span.most }
    else if rule.setting == Setting.model { matches_regex(text, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$") }
    else if takesDevice(rule.setting) { matches_regex(text, "^[^\\p{C}\\p{Z}]([^\\p{C}\\p{Zl}\\p{Zp}]{0,198}[^\\p{C}\\p{Z}])?$") }
    else { contains(rule.choices, text) }
}

/// Without a list from the gateway no route can be called unknown.
fn served(agent: String, alias: String, routes: List<RouteInfo>) -> Bool {
    len(routes) == 0 || any(routes, |r| r.alias == alias && compatible(agent, r))
}

fn named(entries: List<Entry>, name: String) -> List<Entry> {
    filter(entries, |e| e.name == name)
}

fn settle(rule: Rule, kept: List<Entry>, given: List<Entry>, routes: List<RouteInfo>, agent: String) -> Choice {
    let stored = named(kept, rule.name);
    let options = named(given, rule.name);
    let sound = len(stored) > 0 && wellFormed(rule, last(stored).text)
        && (rule.setting != Setting.model || served(agent, last(stored).text, routes));
    let saved: String? = if sound { last(stored).text } else { null };
    if len(options) > 0 { Choice {setting: rule.setting, text: last(options).text, saved: saved, origin: Origin.start} }
    else if sound { Choice {setting: rule.setting, text: last(stored).text, saved: saved, origin: Origin.stored} }
    else { Choice {setting: rule.setting, text: rule.standard, saved: null, origin: if len(stored) > 0 { Origin.dropped } else { Origin.standard }} }
}

fn textOf(choices: List<Choice>, setting: Setting) -> String {
    filter(choices, |c| c.setting == setting)[0].text
}

fn startsReadOnly(choices: List<Choice>) -> Bool {
    any(choices, |c| c.setting == Setting.access && c.origin == Origin.start && c.text == "read")
}

fn put_choice(choices: List<Choice>, setting: Setting, text: String) -> List<Choice> {
    map(choices, |c| if c.setting == setting { Choice {setting: setting, text: text, saved: text, origin: Origin.stored} } else { c })
}

/// More model calls, more money, or changes where the chats only read.
fn widens(before: List<Choice>, after: List<Choice>) -> Bool {
    number(textOf(after, Setting.calls)) > number(textOf(before, Setting.calls))
        || number(textOf(after, Setting.budget)) > number(textOf(before, Setting.budget))
        || textOf(before, Setting.access) == "read" && textOf(after, Setting.access) == "ask"
}

/// What a change has to respect. `floor` is the highest sum in millionths of
/// a dollar that one chat has spent or reserved. A driven client is one that
/// acts for a program, and `trial` tells that it is there for a test project.
struct Around {
    floor: Int;
    routes: List<RouteInfo>;
    writable: Bool;
    driven: Bool;
    trial: Bool;
}

struct Preferences {
    choices: List<Choice>;
    unknown: List<String>;
}

/// The settings of the app, shared by its chats. A turn runs with a copy, so
/// a change starts with the next prompt or the next chat.
system Settings {
    state {
        choices: List<Choice> = map(rules(), |r| Choice {setting: r.setting, text: r.standard, saved: null, origin: Origin.standard});
        unknown: List<String> = [];
        /// The page asks whether to reset everything.
        asks: Bool = false;
    }

    let view = Preferences {choices: state.choices, unknown: state.unknown};

    invariant len(state.choices) == len(rules());
    invariant all(state.choices, |c| wellFormed(ruleOf(c.setting), c.text));
    invariant all(state.choices, |c| c.saved == null || wellFormed(ruleOf(c.setting), c.saved));

    /// The settings file and the options at the start of the app.
    operation load(kept: List<Entry>, given: List<Entry>, routes: List<RouteInfo>) {
        require all(given, |e| any(rules(), |r| r.name == e.name && wellFormed(r, e.text))) else invalid-start;
        let agent = settle(ruleOf(Setting.agent), kept, given, routes, "").text;
        update {
            choices: map(rules(), |r| settle(r, kept, given, routes, agent)),
            unknown: map(filter(kept, |e| !any(rules(), |r| r.name == e.name)), |e| e.name),
        };
    }

    /// The value next to the present one. A number stops at its ends.
    query next(setting: Setting, up: Bool, facts: Facts) -> String? {
        let rule = ruleOf(setting);
        let text = textOf(state.choices, setting);
        let agent = textOf(state.choices, Setting.agent);
        let found = devicesOf(setting, facts);
        let steps: List<String> = if setting == Setting.model { map(filter(facts.routes, |r| compatible(agent, r)), |r| r.alias) }
            else if !takesDevice(setting) { rule.choices }
            else if len(found) == 0 && text == rule.standard { [] }
            else { [rule.standard] + map(found, |d| d.name) };
        let above = if rule.span == null { [] } else { filter(steps, |s| number(s) > number(text)) };
        let under = if rule.span == null { [] } else { filter(steps, |s| number(s) < number(text)) };
        let place: Int = if contains(steps, text) { index_of(steps, text) } else { -1 };
        if rule.span != null {
            if up { if len(above) == 0 { null } else { above[0] } } else if len(under) == 0 { null } else { last(under) }
        }
        else if len(steps) == 0 { null }
        else if place == -1 { steps[0] }
        else { steps[mod(place + (if up { 1 } else { len(steps) - 1 }), len(steps))] }
    }

    operation change(setting: Setting, text: String, around: Around) {
        require wellFormed(ruleOf(setting), text) else invalid-setting;
        require setting != Setting.budget || number(text) * 10000 >= around.floor else below-spent;
        require setting != Setting.access || text == "read" || around.writable else project-is-read-only;
        require setting != Setting.access || !startsReadOnly(state.choices) else started-read-only;
        let agent = if setting == Setting.agent { text } else { textOf(state.choices, Setting.agent) };
        let alias = if setting == Setting.model { text } else { textOf(state.choices, Setting.model) };
        let offered = filter(around.routes, |r| compatible(agent, r));
        require setting != Setting.agent && setting != Setting.model || len(offered) > 0 else no-route;
        require setting != Setting.model || served(agent, alias, around.routes) else no-route;
        let changed = put_choice(state.choices, setting, text);
        let choices = if setting == Setting.agent && !served(agent, alias, around.routes) { put_choice(changed, Setting.model, offered[0].alias) }
            else { changed };
        require !around.driven || around.trial || !widens(state.choices, choices) else raising-needs-a-person;
        update { choices: choices, asks: false };
    }

    /// One key must not take all settings, so the reset asks first.
    operation askReset() {
        update { asks: true };
    }

    /// The answer that leaves every setting as it is.
    operation keep() {
        update { asks: false };
    }

    /// Everything back to the defaults. A chat keeps the money it has spent or
    /// reserved, and an app that was started read only stays so.
    operation reset(around: Around) {
        require state.asks else not-confirmed;
        let floor: Int = ceil(around.floor / 10000);
        let locked = startsReadOnly(state.choices);
        let standard: List<Choice> = map(rules(), |r| Choice {
            setting: r.setting,
            text: if r.setting == Setting.budget && floor > number(r.standard) { str(floor) }
                else if r.setting == Setting.access && locked { "read" }
                else { r.standard },
            saved: null,
            origin: if r.setting == Setting.access && locked { Origin.start } else { Origin.standard },
        });
        require !around.driven || around.trial || !widens(state.choices, standard) else raising-needs-a-person;
        update { choices: standard, unknown: [], asks: false };
    }

    /// The lines of the settings file.
    query kept() -> List<Entry> {
        map(filter(state.choices, |c| c.saved != null), |c| Entry {name: ruleOf(c.setting).name, text: c.saved})
    }

    query page(facts: Facts) -> SettingsPage {
        SettingsPage {
            sections: [SettingsSection {title: "You can change", rows: map(state.choices, |c| settingRow(c, facts))}] + factSections(facts),
            asks: state.asks,
            notice: if state.asks { "Reset all settings to their defaults? " + resetKey() + " again resets them, Esc keeps them" }
                else if len(state.unknown) == 0 { "" }
                else { "The settings file names " + join_with(state.unknown, ", ") + ". That has no effect." },
        }
    }

    scenario defaults-and-bounds {
        step kept() expect { result == []; };
        step change(Setting.calls, "128", plain(0)) expect { textOf(view.choices, Setting.calls) == "128"; };
        step change(Setting.calls, "129", plain(0)) refused(invalid-setting);
        step change(Setting.calls, "0", plain(0)) refused(invalid-setting);
        step change(Setting.calls, "one", plain(0)) refused(invalid-setting);
        step change(Setting.budget, "0", plain(0)) refused(invalid-setting);
        step change(Setting.text, "300", plain(0)) refused(invalid-setting);
        step change(Setting.theme, "pink", plain(0)) refused(invalid-setting);
        step change(Setting.effects, "off", plain(0));
        step kept() expect { result == [Entry {name: "calls", text: "128"}, Entry {name: "effects", text: "off"}]; };
        step askReset();
        step reset(plain(0)) expect { textOf(view.choices, Setting.calls) == "64"; };
        step kept() expect { result == []; };
    }

    /// Only the second press resets. Every other key takes the question back.
    scenario reset-asks-first {
        step change(Setting.calls, "96", plain(0));
        step reset(plain(0)) refused(not-confirmed);
        step askReset();
        step page(noFacts()) expect { result.asks; startswith(result.notice, "Reset all settings"); };
        step keep();
        step page(noFacts()) expect { !result.asks; result.notice == ""; };
        step reset(plain(0)) refused(not-confirmed) expect { textOf(view.choices, Setting.calls) == "96"; };
        step askReset();
        step change(Setting.calls, "48", plain(0));
        step reset(plain(0)) refused(not-confirmed);
        step askReset();
        step reset(plain(0)) expect { textOf(view.choices, Setting.calls) == "64"; };
        step reset(plain(0)) refused(not-confirmed);
    }

    scenario next-value-steps-and-wraps {
        step next(Setting.calls, true, noFacts()) expect { result == "96"; };
        step next(Setting.calls, false, noFacts()) expect { result == "48"; };
        step change(Setting.calls, "20", plain(0));
        step next(Setting.calls, true, noFacts()) expect { result == "24"; };
        step next(Setting.calls, false, noFacts()) expect { result == "16"; };
        step change(Setting.calls, "128", plain(0));
        step next(Setting.calls, true, noFacts()) expect { result == null; };
        step next(Setting.motion, true, noFacts()) expect { result == "off"; };
        step next(Setting.theme, false, noFacts()) expect { result == "mono"; };
        step next(Setting.model, true, noFacts()) expect { result == null; };
        step next(Setting.model, true, merge(noFacts(), {routes: plain(0).routes})) expect { result == "large"; };
    }

    /// The budget covers what a chat has spent and what a running turn holds.
    scenario budget-stays-above-spent {
        step change(Setting.budget, "50", plain(300000));
        step change(Setting.budget, "25", plain(300000)) refused(below-spent);
        step change(Setting.budget, "30", plain(300000));
        step askReset();
        step reset(plain(300001)) expect { textOf(view.choices, Setting.budget) == "31"; };
        step askReset();
        step reset(plain(100)) expect { textOf(view.choices, Setting.budget) == "25"; };
    }

    /// No value means changes without asking, in the file, at the start or on
    /// the page. An app that was started read only stays read only.
    scenario access-never-loosens {
        step change(Setting.access, "write", plain(0)) refused(invalid-setting);
        step load([Entry {name: "access", text: "write"}], [], []) expect { textOf(view.choices, Setting.access) == "ask"; };
        step load([], [Entry {name: "access", text: "write"}], []) refused(invalid-start);
        step change(Setting.access, "read", plain(0));
        step change(Setting.access, "ask", merge(plain(0), {writable: false})) refused(project-is-read-only);
        step change(Setting.access, "ask", plain(0));
        step load([Entry {name: "access", text: "ask"}], [Entry {name: "access", text: "read"}], []) expect { textOf(view.choices, Setting.access) == "read"; };
        step change(Setting.access, "ask", plain(0)) refused(started-read-only);
        step askReset();
        step reset(plain(0)) expect { textOf(view.choices, Setting.access) == "read"; };
        step change(Setting.access, "ask", plain(0)) refused(started-read-only);
    }

    scenario stored-values-are-checked {
        step load(
            [Entry {name: "calls", text: "4000"}, Entry {name: "budget", text: "50"}, Entry {name: "shell", text: "on"}, Entry {name: "model", text: "gone"}],
            [Entry {name: "text", text: "125"}],
            plain(0).routes
        ) expect {
            textOf(view.choices, Setting.calls) == "64";
            textOf(view.choices, Setting.budget) == "50";
            textOf(view.choices, Setting.model) == "code";
            view.choices[0].origin == Origin.dropped;
            view.choices[1].origin == Origin.stored;
            view.choices[3].origin == Origin.dropped;
            view.choices[8].origin == Origin.start;
            view.unknown == ["shell"];
        };
        step page(noFacts()) expect {
            result.sections[0].rows[0].value == "64";
            startswith(result.sections[0].rows[0].note, "The stored value is not valid");
            result.sections[0].rows[1].value == "USD 0.50";
            startswith(result.sections[0].rows[8].note, "Set at start");
            contains(result.notice, "shell");
        };
        step load([Entry {name: "model", text: "gone"}], [], []) expect { textOf(view.choices, Setting.model) == "gone"; };
    }

    /// An option holds for one start. The stored value stays in the file.
    scenario start-options-win {
        step load([Entry {name: "calls", text: "64"}], [Entry {name: "calls", text: "2"}], []) expect { textOf(view.choices, Setting.calls) == "2"; };
        step change(Setting.motion, "off", plain(0));
        step kept() expect { result == [Entry {name: "calls", text: "64"}, Entry {name: "motion", text: "off"}]; };
        step change(Setting.calls, "32", plain(0));
        step kept() expect { result == [Entry {name: "calls", text: "32"}, Entry {name: "motion", text: "off"}]; };
    }

    scenario agent-change-picks-served-route {
        step change(Setting.agent, "codex", plain(0)) expect { textOf(view.choices, Setting.model) == "large"; };
        step change(Setting.model, "code", plain(0)) refused(no-route);
        step change(Setting.agent, "claude", plain(0)) refused(no-route);
        step change(Setting.agent, "native", merge(plain(0), {routes: []})) refused(no-route);
        step change(Setting.agent, "native", plain(0)) expect { textOf(view.choices, Setting.model) == "large"; };
        step change(Setting.model, "code", plain(0));
    }

    /// The file holds the name of a device and the page shows its label. A
    /// chosen device that is not there keeps its place.
    scenario a-chosen-device-keeps-its-name {
        step next(Setting.microphone, true, noFacts()) expect { result == null; };
        step next(Setting.microphone, true, desk()) expect { result == "pci"; };
        step next(Setting.microphone, false, desk()) expect { result == "usb"; };
        step page(desk()) expect {
            result.sections[0].rows[9].value == "System default";
            result.sections[0].rows[9].note == "Default Built-in, from the next recording";
        };
        step change(Setting.microphone, "usb", plain(0));
        step change(Setting.output, "old hall", plain(0));
        step change(Setting.output, "hall\naccess ask", plain(0)) refused(invalid-setting);
        step change(Setting.output, "", plain(0)) refused(invalid-setting);
        step kept() expect { result == [Entry {name: "microphone", text: "usb"}, Entry {name: "output", text: "old hall"}]; };
        step page(desk()) expect {
            result.sections[0].rows[9].value == "Desk";
            result.sections[0].rows[10].value == "old hall, not found";
            result.sections[0].rows[10].note == "Default of the system, from the next sound";
        };
        step next(Setting.output, true, desk()) expect { result == "default"; };
        step askReset();
        step reset(plain(0)) expect { textOf(view.choices, Setting.microphone) == "default"; };
    }

    /// A program lowers a limit in any client. It raises one only in a client
    /// that was started for a test project.
    scenario raising-stays-with-the-person {
        step change(Setting.calls, "96", driven(false)) refused(raising-needs-a-person);
        step change(Setting.budget, "50", driven(false)) refused(raising-needs-a-person);
        step change(Setting.calls, "8", driven(false));
        step askReset();
        step reset(driven(false)) refused(raising-needs-a-person);
        step change(Setting.access, "read", driven(false));
        step change(Setting.access, "ask", driven(false)) refused(raising-needs-a-person);
        step change(Setting.theme, "dark", driven(false));
        step change(Setting.calls, "24", driven(true));
        step askReset();
        step reset(driven(true));
    }
}

/// `Ctrl+R` records in the chat, so it is not free here.
fn resetKey() -> String {
    "Ctrl+L"
}

fn plain(floor: Int) -> Around {
    Around {
        floor: floor, writable: true, driven: false, trial: false,
        routes: [RouteInfo {alias: "code", codex: false, claude: false}, RouteInfo {alias: "large", codex: true, claude: false}],
    }
}

fn driven(trial: Bool) -> Around {
    merge(plain(0), {driven: true, trial: trial})
}

/// One row of the page. A row with a setting can change.
struct SettingsRow {
    setting: Setting?;
    label: String;
    value: String;
    note: String;
}

struct SettingsSection {
    title: String;
    rows: List<SettingsRow>;
}

struct SettingsPage {
    sections: List<SettingsSection>;
    asks: Bool;
    notice: String;
}

/// The rules of one sandbox, read from the words that start it.
struct Walls {
    read: List<String>;
    write: List<String>;
    empty: List<String>;
    network: Bool;
}

/// What the gateway tells about a route, without a credential, a header or
/// the place of either. A limit counts tokens, and 0 means that none is set.
struct RouteDetail {
    alias: String;
    model: String;
    upstreams: List<String>;
    provider: String?;
    prompt: Int;
    completion: Int;
    limit: Int;
    used: Int;
}

/// What the app measures when the page opens. Null means that there is
/// nothing to measure, or that the running gateway does not report it.
struct Facts {
    project: String?;
    writable: Bool;
    asks: Bool;
    /// The sandbox of a tool that reads, of an approved change and of a
    /// vendor agent.
    reading: Walls?;
    changing: Walls?;
    vendor: Walls?;
    check: String?;
    agent: Engine;
    alias: String;
    routes: List<RouteInfo>;
    microphones: List<AudioDevice>;
    outputs: List<AudioDevice>;
    socket: String;
    quote: Quote?;
    tools: List<String>?;
    detail: RouteDetail?;
    version: String;
    renderer: String;
    remote: String?;
    trial: Bool;
}

fn row(label: String, value: String) -> SettingsRow {
    SettingsRow {setting: null, label: label, value: value, note: ""}
}

fn joined(items: List<String>, none: String) -> String {
    if len(items) == 0 { none } else { join_with(items, ", ") }
}

fn padded(value: Int, digits: Int) -> String {
    let text = str(value);
    join_with(map(range(digits - len(text)), |i| "0"), "") + text
}

/// Two digits for whole cents, else all six of a millionth of a dollar.
fn dollars(micros: Int) -> String {
    let whole: Int = floor(micros / 1000000);
    let rest = micros - whole * 1000000;
    let cents: Int = floor(rest / 10000);
    "USD " + str(whole) + "." + (if cents * 10000 == rest { padded(cents, 2) } else { padded(rest, 6) })
}

fn agentName(name: String) -> String {
    if name == "native" { "Native" } else if name == "codex" { "Codex" } else { "Claude Code" }
}

fn worded(setting: Setting, text: String) -> String {
    if setting == Setting.budget { dollars(number(text) * 10000) }
    else if setting == Setting.agent { agentName(text) }
    else if setting == Setting.access { if text == "read" { "Read only" } else { "Ask before changes" } }
    else if setting == Setting.effects || setting == Setting.motion { if text == "on" { "On" } else { "Off" } }
    else if setting == Setting.text { text + " %" }
    else { text }
}

fn devicesOf(setting: Setting, facts: Facts) -> List<AudioDevice> {
    if setting == Setting.microphone { facts.microphones } else { facts.outputs }
}

fn deviceLabel(name: String, devices: List<AudioDevice>) -> String {
    let found = filter(devices, |d| d.name == name);
    if name == systemDevice() { "System default" } else if len(found) == 0 { name + ", not found" } else { found[0].label }
}

/// The default in the words of the page. For a device it is the one that the
/// system uses now.
fn usual(rule: Rule, facts: Facts) -> String {
    let preferred = filter(devicesOf(rule.setting, facts), |d| d.preferred);
    if !takesDevice(rule.setting) { worded(rule.setting, rule.standard) }
    else if len(preferred) == 0 { "of the system" }
    else { preferred[0].label }
}

/// A project that holds the running tools stays read only whatever the
/// setting says, and the row shows what counts.
fn settingRow(choice: Choice, facts: Facts) -> SettingsRow {
    let rule = ruleOf(choice.setting);
    let locked = choice.setting == Setting.access && !facts.writable && choice.text == "ask";
    let origin = if locked { "This project cannot take changes. " }
        else if choice.origin == Origin.start { "Set at start. " }
        else if choice.origin == Origin.dropped { "The stored value is not valid. " }
        else { "" };
    SettingsRow {
        setting: choice.setting,
        label: rule.label,
        value: if locked { "Read only" }
            else if takesDevice(choice.setting) { deviceLabel(choice.text, devicesOf(choice.setting, facts)) }
            else { worded(choice.setting, choice.text) },
        note: origin + "Default " + usual(rule, facts) + ", " + rule.when,
    }
}

fn aliasesOf(agent: String, routes: List<RouteInfo>) -> String {
    joined(map(filter(routes, |r| compatible(agent, r)), |r| r.alias), "no route")
}

fn factSections(facts: Facts) -> List<SettingsSection> {
    let silent = "the running gateway does not report this";
    let confinement = if facts.reading == null { [row("Project folder", "none, so the agent has no tools")] }
        else {
            [
                row("Project folder", default(facts.project, "none")),
                row("A tool can read", joined(facts.reading.read, "nothing")),
                row("A tool can write", joined(facts.reading.write, "nothing")),
                row("Empty for a tool", joined(facts.reading.empty, "nothing")),
                row("Network of a tool", if facts.reading.network { "yes" } else { "none" }),
                row("Who approves a change", if facts.asks { "you, each one by itself" } else { "nobody: this chat offers no change" }),
                row("An approved change can write", if facts.changing == null { "nothing" } else { joined(facts.changing.write, "nothing") }),
                row("Checks", default(facts.check, "none")),
            ]
        };
    let vendor = if facts.vendor == null { [] }
        else {
            [
                row("Codex and Claude Code can read", joined(facts.vendor.read, "nothing")),
                row("Codex and Claude Code can write", joined(facts.vendor.write, "nothing")),
                row("Network of Codex and Claude Code", if facts.vendor.network { "yes" } else { "none, only the gateway answers them" }),
            ]
        };
    let gateway = if facts.quote == null { [] }
        else {
            [
                row("Context", str(facts.quote.context) + " tokens"),
                row("Output limit", str(facts.quote.output) + " tokens"),
                row("Highest cost of one call", dollars(facts.quote.ceiling)),
                row("Revision", str(facts.quote.revision)),
                row("Tools", if facts.tools == null { silent } else { joined(facts.tools, "none") }),
            ]
        };
    let detail = facts.detail;
    let route = if facts.quote == null { [] }
        else if detail == null { [row("Provider, prices and limit", silent)] }
        else {
            [
                row("Model", detail.model),
                row("Provider", joined(detail.upstreams, "none") + (if detail.provider == null { "" } else { ", served by " + detail.provider })),
                row("Price of a million tokens", dollars(detail.prompt) + " in, " + dollars(detail.completion) + " out"),
                row("Limit of the route", if detail.limit == 0 { "none, " + str(detail.used) + " tokens used" }
                    else { str(detail.used) + " of " + str(detail.limit) + " tokens used" }),
            ]
        };
    [
        SettingsSection {title: "Confinement of this chat", rows: confinement + vendor},
        SettingsSection {
            title: "Agents",
            rows: [
                row("This chat", agentName(engineName(facts.agent)) + " on " + facts.alias),
                row("Native", aliasesOf("native", facts.routes)),
                row("Codex", aliasesOf("codex", facts.routes)),
                row("Claude Code", aliasesOf("claude", facts.routes)),
            ],
        },
        SettingsSection {
            title: "Model gateway",
            rows: [
                row("Connected", if facts.quote == null && len(facts.routes) == 0 { "no" } else { "yes" }),
                row("Socket", facts.socket),
                row("Route", if facts.quote == null { facts.alias + ", not served" } else { facts.alias }),
            ] + gateway + route,
        },
        SettingsSection {
            title: "This app",
            rows: [
                row("Version", facts.version),
                row("Drawn by", facts.renderer),
                row("Remote control", if facts.remote == null { "off" } else { "on as " + facts.remote + (if facts.trial { ", may approve" } else { "" }) }),
            ],
        },
    ]
}

fn engineName(agent: Engine) -> String {
    if agent == Engine.native { "native" } else if agent == Engine.codex { "codex" } else { "claude" }
}

fn noFacts() -> Facts {
    Facts {
        project: null, writable: true, asks: false, reading: null, changing: null, vendor: null, check: null,
        agent: Engine.native, alias: "code", routes: [], microphones: [], outputs: [], socket: "/run/agents.sock", quote: null, tools: null, detail: null,
        version: "1", renderer: "Terminal", remote: null, trial: false,
    }
}

fn desk() -> Facts {
    merge(noFacts(), {
        microphones: [AudioDevice {name: "pci", label: "Built-in", preferred: true}, AudioDevice {name: "usb", label: "Desk", preferred: false}],
        outputs: [AudioDevice {name: "hdmi", label: "Screen", preferred: false}],
    })
}
