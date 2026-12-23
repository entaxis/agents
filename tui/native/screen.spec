systems 2

package live;

/// Both presentations resolve the same page and focus before drawing.
/// A pointer activates the same action as its keyboard shortcut.
enum LivePage { chat, agents, settings }
enum PageFocus { editor, choices, sessions, palette, waiting, review, settings }
enum ScreenAction { agents, stats, settings, theme, back, create, cancel, send, select, save, approve, deny, attend, reset, record }

struct Button {
    action: ScreenAction;
    label: String;
    shortcut: String;
}

struct Suggestion {
    command: String;
    label: String;
}

/// The sub-agents of a chat. `open`: the page shows one of them.
enum Subagents { none, some, open }

/// The options that a menu shows, from `first` on.
struct MenuPage {
    first: Int;
    shown: Int;
    /// The last row when more options follow.
    more: String?;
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
    /// The way to the chats that want something from the user.
    attention: Button?;
    decisions: List<Button>;
    primary: Button;
    /// The label of the button that looks like the answer to `Enter`.
    lead: String?;
    width: Int;
    sidebar: Int;
    stats: Int;
    inset: Int;
    pane: Int;
    draftLimit: Int;
    menuRows: Int;
    headerGap: Int;
    compact: Bool;
    /// The keys of this page. Without room for all of them the last ones are
    /// left out. No key name is cut.
    hints: List<String>;
    /// Keys that work on every chat page, after `hints` and the cost.
    more: List<String>;
}

extend system Repl {
    query layout(cols: Int, rows: Int, menu: Int, details: Bool, browsing: Bool, busy: Bool, palette: Bool, approval: Bool, outputs: Bool, needs: Int, settings: Bool, resets: Bool, subagents: Subagents) -> ChatLayout {
        require cols >= 16, rows >= 8, menu >= 0 else too-small;
        require needs >= 0 else bad-count;
        require !approval || busy else no-pending-action;
        let compact = cols < 60 || rows < 16;
        let sidebar = if (details || browsing) && !settings && cols >= 108 && rows >= 20 { 33 } else { 0 };
        let stats = if !details || browsing || settings || sidebar > 0 || menu > 0 || rows < 11 { 0 }
            else if compact { 3 } else { 5 };
        let width: Int = min(108, cols - sidebar - (if compact { 2 } else { 6 }));
        let inset: Int = floor((cols - width - sidebar) / 2);
        let gap = if compact { 0 } else { 1 };
        let options: Int = min(menu, min(7, rows - 8 - gap));
        let pane = rows - 5 - gap - options - stats;
        let lines: Int = min(if compact { 3 } else { 7 }, pane - 2);
        let focus = if palette { PageFocus.palette }
            else if settings { PageFocus.settings }
            else if browsing { PageFocus.sessions }
            else if approval { PageFocus.review }
            else if busy { PageFocus.waiting }
            else if menu > 0 { PageFocus.choices }
            else { PageFocus.editor };
        let theme = Button {action: ScreenAction.theme, label: "Theme", shortcut: "F4"};
        let back = Button {action: ScreenAction.back, label: "Back", shortcut: "Esc"};
        let create = Button {action: ScreenAction.create, label: "New chat", shortcut: "Ctrl+N"};
        let chats = Button {action: ScreenAction.agents, label: "Chats", shortcut: "Ctrl+O"};
        let inspect = Button {action: ScreenAction.stats, label: "Activity", shortcut: "Ctrl+T"};
        let adjust = Button {action: ScreenAction.settings, label: "Settings", shortcut: "F5"};
        let reset = Button {action: ScreenAction.reset, label: "Reset all", shortcut: resetKey()};
        let confirm = Button {action: ScreenAction.reset, label: "Reset now", shortcut: resetKey()};
        // The page of a sub-agent covers the chat, and `Esc` leaves only the page.
        let visiting = subagents == Subagents.open && !palette && !settings && !browsing;
        let leave = Button {action: ScreenAction.back, label: "Back to the chat", shortcut: "Esc"};
        let keep = Button {action: ScreenAction.back, label: "Keep", shortcut: "Esc"};
        let allow = Button {action: ScreenAction.approve, label: "Allow once", shortcut: "Ctrl+Y"};
        let deny = Button {action: ScreenAction.deny, label: "Deny", shortcut: "Ctrl+X"};
        let common: List<String> = (if outputs { ["Ctrl+E output"] } else { [] })
            + (if subagents == Subagents.none { [] } else { ["F6 sub-agents"] })
            + [chats.shortcut + " chats", inspect.shortcut + " activity", theme.shortcut + " theme", adjust.shortcut + " settings"];
        let primary = if palette { Button {action: ScreenAction.save, label: "Save", shortcut: "Enter"} }
            else if settings { Button {action: ScreenAction.select, label: "Change", shortcut: "Enter"} }
            else if browsing { Button {action: ScreenAction.select, label: "Open", shortcut: "Enter"} }
            else if visiting { leave }
            else if busy { Button {action: ScreenAction.cancel, label: "Cancel", shortcut: "Esc"} }
            else if menu > 0 { Button {action: ScreenAction.select, label: "Select", shortcut: "Enter"} }
            else { Button {action: ScreenAction.send, label: "Send", shortcut: "Enter"} };
        ChatLayout {
            page: if settings { LivePage.settings } else if browsing { LivePage.agents } else { LivePage.chat },
            focus: focus,
            title: if settings { adjust.label } else if browsing { chats.label } else { "Entaxis" },
            greeting: if palette { "Choose a theme" } else { "What should we work on?" },
            placeholder: if approval { "Review this action" } else if busy { "Waiting for reply…" } else { "Ask anything…" },
            welcome: [
                Suggestion {command: "/agent", label: "Choose an agent"},
                Suggestion {command: "/model", label: "Choose a route"},
                Suggestion {command: "/chats", label: "Switch chats"},
            ],
            // A double click on `Reset all` ends on `Keep`, which takes its place.
            toolbar: if palette { [back] } else if settings && resets { [confirm, keep] } else if settings { [back, reset] }
                else if browsing { [back, create, adjust, theme] } else { [chats, inspect, adjust, theme] },
            attention: if needs == 0 || palette { null }
                else { Button {action: ScreenAction.attend, label: str(needs) + (if needs == 1 { " needs you" } else { " need you" }), shortcut: "Ctrl+G"} },
            decisions: if focus == PageFocus.review { [allow, deny] } else { [] },
            primary: primary,
            lead: if focus == PageFocus.review || visiting { null } else { primary.label },
            width: width, sidebar: sidebar, stats: stats,
            inset: inset,
            pane: pane,
            draftLimit: lines,
            menuRows: options,
            headerGap: gap,
            compact: compact,
            hints: if palette { ["↑↓ preview", "Enter save", "Esc cancel"] }
                else if settings && resets { [confirm.shortcut + " reset now", "Esc keep"] }
                else if settings && compact { ["↑↓", "←→ change", reset.shortcut + " reset", "Esc"] }
                else if settings { ["↑↓ choose", "←→ change", reset.shortcut + " reset all", "Esc back"] }
                else if browsing && compact { ["↑↓", "Enter open", "n new", "x stop", "Esc"] }
                else if browsing { ["↑↓ choose", "Enter open", "n new chat", "x cancel turn", "Esc back"] }
                else if approval { [allow.shortcut + " allow once", deny.shortcut + " deny", "Esc cancel turn"] }
                else if visiting { ["Esc back to the chat"] }
                else if busy { ["Esc cancels"] }
                else if menu > 0 && compact { ["↑↓", "Tab fill", "Enter select", "Esc close"] }
                else if menu > 0 { ["↑↓ choose", "Tab complete", "Enter select", "Esc close"] }
                else { ["Enter sends", "/ menu"] },
            more: if focus == PageFocus.editor || focus == PageFocus.waiting { common } else { [] },
        }
    }

    scenario screen-layout {
        step layout(40, 12, 0, false, false, false, false, false, false, 0, false, false, Subagents.none) expect {
            result.page == LivePage.chat;
            result.focus == PageFocus.editor;
            result.primary.action == ScreenAction.send;
            result.welcome[0].command == "/agent";
            result.width == 38;
            result.pane == 7;
            result.draftLimit == 3;
            result.compact;
        };
        step layout(40, 12, 9, true, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.menuRows == 4; result.draftLimit == 1; result.stats == 0; result.focus == PageFocus.choices; };
        step layout(40, 12, 0, true, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.stats == 3; result.pane == 4; };
        step layout(80, 24, 0, false, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.width == 74; result.pane == 18; !result.compact; };
        step layout(80, 24, 0, true, false, true, false, false, false, 0, false, false, Subagents.none) expect { result.stats == 5; result.pane == 13; result.focus == PageFocus.waiting; result.primary.action == ScreenAction.cancel; };
        step layout(120, 40, 18, false, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.width == 108; result.inset == 6; result.menuRows == 7; };
        step layout(120, 40, 0, true, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.width == 81; result.sidebar == 33; };
        step layout(120, 40, 0, false, true, true, false, false, false, 0, false, false, Subagents.none) expect { result.page == LivePage.agents; result.focus == PageFocus.sessions; result.toolbar[1].action == ScreenAction.create; };
        step layout(120, 40, 5, false, true, true, true, false, false, 0, false, false, Subagents.none) expect { result.focus == PageFocus.palette; result.primary.action == ScreenAction.save; };
        step layout(15, 20, 1, false, false, false, false, false, false, 0, false, false, Subagents.none) refused(too-small);
    }

    /// The options of a menu in its rows. When more than one follows below,
    /// the last row says so. A palette is as high as its options.
    query options(menu: Int, selected: Int, rows: Int, palette: Bool) -> MenuPage {
        require menu >= 0, selected >= 0, rows >= 0 else bad-count;
        let below: Int = menu - max(rows - 1, selected + 1);
        if !palette && rows > 1 && menu > rows && below > 1 {
            MenuPage {first: max(0, selected + 2 - rows), shown: rows - 1, more: str(below) + " more, keep typing or press ↓"}
        }
        else if below <= 1 { MenuPage {first: max(0, menu - rows), shown: min(menu, rows), more: null} }
        else { MenuPage {first: max(0, selected + 1 - rows), shown: min(menu, rows), more: null} }
    }

    scenario a-menu-says-what-follows {
        step options(12, 0, 7, false) expect { result.first == 0; result.shown == 6; result.more == "6 more, keep typing or press ↓"; };
        step options(12, 5, 7, false) expect { result.first == 0; result.more == "6 more, keep typing or press ↓"; };
        step options(12, 6, 7, false) expect { result.first == 1; result.shown == 6; result.more == "5 more, keep typing or press ↓"; };
        step options(12, 9, 7, false) expect { result.first == 4; result.more == "2 more, keep typing or press ↓"; };
        step options(12, 10, 7, false) expect { result.first == 5; result.shown == 7; result.more == null; };
        step options(12, 11, 7, false) expect { result.first == 5; result.shown == 7; result.more == null; };
        step options(8, 0, 7, false) expect { result.first == 0; result.shown == 6; result.more == "2 more, keep typing or press ↓"; };
        step options(7, 3, 7, false) expect { result.first == 0; result.shown == 7; result.more == null; };
        step options(12, 4, 1, false) expect { result.first == 4; result.shown == 1; result.more == null; };
        step options(5, 0, 3, true) expect { result.first == 0; result.shown == 3; result.more == null; };
        step options(5, 0, 0, true) expect { result.shown == 0; };
        step options(5, 0, -1, false) refused(bad-count);
    }

    /// The text rows of each card in the overview, next to its fixed rows.
    /// Few chats leave room to read along. Many keep one row each and scroll.
    query cards(rows: Int, fixed: Int, chats: Int) -> Int {
        require rows >= 0, fixed >= 0, chats > 0 else bad-count;
        let share: Int = floor(rows / chats);
        max(1, min(12, share - fixed))
    }

    scenario cards-share-the-page {
        step cards(35, 3, 1) expect { result == 12; };
        step cards(35, 3, 4) expect { result == 5; };
        step cards(35, 3, 12) expect { result == 1; };
        step cards(0, 3, 1) expect { result == 1; };
        step cards(35, 3, 0) refused(bad-count);
    }

    scenario chats-that-need-the-user {
        step layout(80, 24, 0, false, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.attention == null; };
        step layout(80, 24, 0, false, false, true, false, true, false, 1, false, false, Subagents.none) expect { result.attention.label == "1 needs you"; };
        step layout(80, 24, 0, false, true, false, false, false, false, 2, false, false, Subagents.none) expect {
            result.attention.label == "2 need you";
            result.attention.shortcut == "Ctrl+G";
        };
        step layout(80, 24, 5, false, false, false, true, false, false, 2, false, false, Subagents.none) expect { result.attention == null; };
    }

    /// The page covers the chat and the overview. Its turn goes on behind it,
    /// so a decision has to be asked for in the header.
    scenario settings-page {
        step layout(80, 24, 0, true, false, true, false, true, false, 1, true, false, Subagents.none) expect {
            result.page == LivePage.settings;
            result.focus == PageFocus.settings;
            result.title == "Settings";
            result.stats == 0;
            result.decisions == [];
            result.attention.label == "1 needs you";
            map(result.toolbar, |b| b.action) == [ScreenAction.back, ScreenAction.reset];
        };
        step layout(80, 24, 0, false, false, false, false, false, false, 0, true, true, Subagents.none) expect {
            map(result.toolbar, |b| b.label) == ["Reset now", "Keep"];
            result.hints == ["Ctrl+L reset now", "Esc keep"];
        };
        step layout(120, 40, 0, true, true, false, false, false, false, 0, true, false, Subagents.none) expect { result.page == LivePage.settings; result.sidebar == 0; };
        step layout(80, 24, 5, false, false, false, true, false, false, 0, true, false, Subagents.none) expect { result.page == LivePage.settings; result.focus == PageFocus.palette; };
        step layout(80, 24, 0, false, false, false, false, false, false, 0, false, false, Subagents.none) expect { result.toolbar[2].shortcut == "F5"; result.more[len(result.more) - 1] == "F5 settings"; };
    }

    /// The turn goes on behind the page of a sub-agent. A question of the chat
    /// is asked for in the header, and `Esc` does not cancel the turn.
    scenario subagent-page {
        step layout(80, 24, 0, false, false, true, false, false, true, 1, false, false, Subagents.open) expect {
            result.page == LivePage.chat;
            result.primary.label == "Back to the chat";
            result.primary.action == ScreenAction.back;
            result.hints == ["Esc back to the chat"];
            result.more[0] == "Ctrl+E output";
            result.more[1] == "F6 sub-agents";
            result.attention.label == "1 needs you";
            result.decisions == [];
            result.lead == null;
        };
        step layout(80, 24, 0, false, false, true, false, false, false, 0, false, false, Subagents.some) expect {
            result.primary.action == ScreenAction.cancel;
            result.hints == ["Esc cancels"];
            result.more[0] == "F6 sub-agents";
        };
        step layout(80, 24, 0, false, false, false, false, false, false, 0, true, false, Subagents.open) expect { result.primary.label == "Change"; };
    }

    scenario review-actions {
        step layout(80, 24, 0, false, false, true, false, true, false, 0, false, false, Subagents.none) expect {
            result.focus == PageFocus.review;
            result.decisions[0].action == ScreenAction.approve;
            result.decisions[1].action == ScreenAction.deny;
            result.lead == null;
            result.primary.action == ScreenAction.cancel;
            result.hints[0] == "Ctrl+Y allow once";
            result.more == [];
        };
        step layout(80, 24, 0, false, false, true, false, false, true, 0, false, false, Subagents.none) expect { result.hints == ["Esc cancels"]; result.more[0] == "Ctrl+E output"; };
        step layout(80, 24, 0, false, true, true, false, true, false, 0, false, false, Subagents.none) expect { result.decisions == []; };
        step layout(80, 24, 5, false, false, true, true, true, false, 0, false, false, Subagents.none) expect { result.decisions == []; };
        step layout(80, 24, 0, false, false, false, false, true, false, 0, false, false, Subagents.none) refused(no-pending-action);
    }
}
