systems 2

package live;

/// The editor and its status stay pinned. Only the transcript scrolls.
/// The terminal measures wrapped rows in cells and uses up to draftLimit
/// rows for the draft, leaving the rest of the pane for the transcript.
struct ChatLayout {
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
    query layout(cols: Int, rows: Int, menu: Int, details: Bool) -> ChatLayout {
        require cols >= 16, rows >= 8, menu >= 0 else too-small;
        let compact = cols < 60 || rows < 16;
        let sidebar = if details && cols >= 108 && rows >= 20 { 33 } else { 0 };
        let stats = if !details || sidebar > 0 || menu > 0 || rows < 11 { 0 }
            else if compact { 3 } else { 5 };
        let width: Int = min(108, cols - sidebar - (if compact { 2 } else { 6 }));
        let inset: Int = floor((cols - width - sidebar) / 2);
        let gap = if compact { 0 } else { 1 };
        let options: Int = min(menu, min(7, rows - 8 - gap));
        let pane = rows - 5 - gap - options - stats;
        let lines: Int = min(if compact { 3 } else { 7 }, pane - 2);
        ChatLayout {
            width: width, sidebar: sidebar, stats: stats,
            inset: inset,
            pane: pane,
            draftLimit: lines,
            menuRows: options,
            headerGap: gap,
            compact: compact,
            hints: if menu > 0 && compact { "↑↓  Tab fill  Enter select  Esc close" }
                else if menu > 0 { "↑↓ choose   Tab complete   Enter select   Esc close" }
                else if compact { "Enter sends   / menu" }
                else { "Enter sends   / menu   ^O agents   ^T stats   F4 theme" },
        }
    }

    scenario screen-layout {
        step layout(40, 12, 0, false) expect {
            result.width == 38;
            result.pane == 7;
            result.draftLimit == 3;
            result.compact;
        };
        step layout(40, 12, 9, true) expect { result.menuRows == 4; result.draftLimit == 1; result.stats == 0; };
        step layout(40, 12, 0, true) expect { result.stats == 3; result.pane == 4; };
        step layout(80, 24, 0, false) expect { result.width == 74; result.pane == 18; !result.compact; };
        step layout(80, 24, 0, true) expect { result.stats == 5; result.pane == 13; };
        step layout(120, 40, 18, false) expect { result.width == 108; result.inset == 6; result.menuRows == 7; };
        step layout(120, 40, 0, true) expect { result.width == 81; result.sidebar == 33; };
        step layout(15, 20, 1, false) refused(too-small);
    }
}
