systems 2

package live;

/// Both presentations resolve the same page and focus before drawing.
/// A pointer activates the same action as its keyboard shortcut.
enum LivePage { chat, agents }
enum PageFocus { editor, choices, sessions, palette, waiting }
enum ScreenAction { agents, stats, theme, back, create, cancel, send, select, save }

struct Button {
    action: ScreenAction;
    label: String;
    shortcut: String;
}

struct Suggestion {
    command: String;
    label: String;
}

/// The editor and its status stay pinned. Only the transcript scrolls.
/// Each renderer supplies a capacity from its own font and available area.
struct ChatLayout {
    page: LivePage;
    focus: PageFocus;
    title: String;
    greeting: String;
    placeholder: String;
    welcome: List<Suggestion>;
    toolbar: List<Button>;
    primary: Button;
    width: Int;
    sidebar: Int;
    stats: Int;
    inset: Int;
    pane: Int;
    draftLimit: Int;
    menuRows: Int;
    headerGap: Int;
    compact: Bool;
    hints: String;
}

extend system Repl {
    query layout(cols: Int, rows: Int, menu: Int, details: Bool, browsing: Bool, busy: Bool, palette: Bool) -> ChatLayout {
        require cols >= 16, rows >= 8, menu >= 0 else too-small;
        let compact = cols < 60 || rows < 16;
        let sidebar = if (details || browsing) && cols >= 108 && rows >= 20 { 33 } else { 0 };
        let stats = if !details || browsing || sidebar > 0 || menu > 0 || rows < 11 { 0 }
            else if compact { 3 } else { 5 };
        let width: Int = min(108, cols - sidebar - (if compact { 2 } else { 6 }));
        let inset: Int = floor((cols - width - sidebar) / 2);
        let gap = if compact { 0 } else { 1 };
        let options: Int = min(menu, min(7, rows - 8 - gap));
        let pane = rows - 5 - gap - options - stats;
        let lines: Int = min(if compact { 3 } else { 7 }, pane - 2);
        let focus = if palette { PageFocus.palette }
            else if browsing { PageFocus.sessions }
            else if busy { PageFocus.waiting }
            else if menu > 0 { PageFocus.choices }
            else { PageFocus.editor };
        let theme = Button { action: ScreenAction.theme, label: "Theme", shortcut: "F4" };
        let back = Button { action: ScreenAction.back, label: "Back", shortcut: "Esc" };
        let create = Button { action: ScreenAction.create, label: "New chat", shortcut: "Ctrl+N" };
        let agents = Button { action: ScreenAction.agents, label: "Agents", shortcut: "Ctrl+O" };
        let inspect = Button { action: ScreenAction.stats, label: "Activity", shortcut: "Ctrl+T" };
        ChatLayout {
            page: if browsing { LivePage.agents } else { LivePage.chat },
            focus: focus,
            title: if browsing { agents.label } else { "Entaxis" },
            greeting: if palette { "Choose a theme" } else { "What should we work on?" },
            placeholder: if busy { "Waiting for reply…" } else { "Ask anything…" },
            welcome: [
                Suggestion { command: "/agent", label: "Choose an agent" },
                Suggestion { command: "/model", label: "Select a route" },
                Suggestion { command: "/agents", label: "Browse sessions" },
            ],
            toolbar: if palette { [back] } else if browsing { [back, create, theme] } else { [agents, inspect, theme] },
            primary: if palette { Button { action: ScreenAction.save, label: "Save", shortcut: "Enter" } }
                else if browsing { Button { action: ScreenAction.select, label: "Open", shortcut: "Enter" } }
                else if busy { Button { action: ScreenAction.cancel, label: "Cancel", shortcut: "Esc" } }
                else if menu > 0 { Button { action: ScreenAction.select, label: "Select", shortcut: "Enter" } }
                else { Button { action: ScreenAction.send, label: "Send", shortcut: "Enter" } },
            width: width, sidebar: sidebar, stats: stats,
            inset: inset,
            pane: pane,
            draftLimit: lines,
            menuRows: options,
            headerGap: gap,
            compact: compact,
            hints: if palette { "↑↓ preview   Enter save   Esc cancel" }
                else if browsing && compact { "↑↓  Enter open  n new  x stop  Esc" }
                else if browsing { "↑↓ choose   Enter open   n new chat   x cancel turn   Esc back" }
                else if busy { "Esc cancels   ^O agents   ^T stats" }
                else if menu > 0 && compact { "↑↓  Tab fill  Enter select  Esc close" }
                else if menu > 0 { "↑↓ choose   Tab complete   Enter select   Esc close" }
                else if compact { "Enter sends   / menu" }
                else { "Enter sends   / menu   ^O agents   ^T stats   F4 theme" },
        }
    }

    scenario screen-layout {
        step layout(40, 12, 0, false, false, false, false) expect {
            result.page == LivePage.chat;
            result.focus == PageFocus.editor;
            result.primary.action == ScreenAction.send;
            result.welcome[0].command == "/agent";
            result.width == 38;
            result.pane == 7;
            result.draftLimit == 3;
            result.compact;
        };
        step layout(40, 12, 9, true, false, false, false) expect { result.menuRows == 4; result.draftLimit == 1; result.stats == 0; result.focus == PageFocus.choices; };
        step layout(40, 12, 0, true, false, false, false) expect { result.stats == 3; result.pane == 4; };
        step layout(80, 24, 0, false, false, false, false) expect { result.width == 74; result.pane == 18; !result.compact; };
        step layout(80, 24, 0, true, false, true, false) expect { result.stats == 5; result.pane == 13; result.focus == PageFocus.waiting; result.primary.action == ScreenAction.cancel; };
        step layout(120, 40, 18, false, false, false, false) expect { result.width == 108; result.inset == 6; result.menuRows == 7; };
        step layout(120, 40, 0, true, false, false, false) expect { result.width == 81; result.sidebar == 33; };
        step layout(120, 40, 0, false, true, true, false) expect { result.page == LivePage.agents; result.focus == PageFocus.sessions; result.toolbar[1].action == ScreenAction.create; };
        step layout(120, 40, 5, false, true, true, true) expect { result.focus == PageFocus.palette; result.primary.action == ScreenAction.save; };
        step layout(15, 20, 1, false, false, false, false) refused(too-small);
    }
}
