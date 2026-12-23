systems 2

package live;

/// The editor and its status stay pinned. Only the transcript scrolls.
/// The terminal measures wrapped rows in cells and uses up to draftLimit
/// rows for the draft, leaving the rest of the pane for the transcript.
struct ChatLayout {
    width: Int;
    inset: Int;
    pane: Int;
    draftLimit: Int;
    menuRows: Int;
    headerGap: Int;
    compact: Bool;
    hints: String;
}

extend system Repl {
    query layout(cols: Int, rows: Int, menu: Int) -> ChatLayout {
        require cols >= 16, rows >= 8, menu >= 0 else too-small;
        let compact = cols < 60 || rows < 16;
        let width: Int = min(108, cols - (if compact { 2 } else { 6 }));
        let inset: Int = floor((cols - width) / 2);
        let gap = if compact { 0 } else { 1 };
        let options: Int = min(menu, min(7, rows - 8 - gap));
        let pane = rows - 5 - gap - options;
        let lines: Int = min(if compact { 3 } else { 7 }, pane - 2);
        ChatLayout {
            width: width,
            inset: inset,
            pane: pane,
            draftLimit: lines,
            menuRows: options,
            headerGap: gap,
            compact: compact,
            hints: if menu > 0 { "↑↓ choose   Enter select   Esc close" }
                else if compact { "Enter sends   / commands" }
                else { "Enter sends   Ctrl+J newline   / commands" },
        }
    }

    scenario screen-layout {
        step layout(40, 12, 0) expect {
            result.width == 38;
            result.pane == 7;
            result.draftLimit == 3;
            result.compact;
        };
        step layout(40, 12, 9) expect { result.menuRows == 4; result.draftLimit == 1; };
        step layout(80, 24, 0) expect { result.width == 74; result.pane == 18; !result.compact; };
        step layout(120, 40, 18) expect { result.width == 108; result.inset == 6; result.menuRows == 7; };
        step layout(15, 20, 1) refused(too-small);
    }
}
