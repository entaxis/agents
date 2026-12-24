systems 2

package workforce;

use live;
use agentic-sdk;
use worker-orders;

fn noted(events: List<live::Event>) -> String {
    join_with(map(events, |event| to_json(live::Line {at: 10, event: event}) + "\n"), "")
}

fn turn(number: Int) -> live::Event {
    live::Event.turn_begun(live::Asked {turn: number})
}

fn read(path: String) -> live::Event {
    live::Event.tool_begun(live::Named {turn: 1, call: 1, tool: agentic-sdk::Tool.read_file, target: live::Target.path(path)})
}

fn over() -> live::Event {
    live::Event.run_ended(live::End {reason: "completed"})
}

/// A caller that follows the record of a run. The text is the file as the worker wrote it so far.
system Follower {
    state { page: worker-orders::Page = {lines: [], next: 0, ended: false}; }

    operation look(text: String, from: Int) {
        update { page: agentic-sdk::record_page(text, from) };
    }

    /// The last line is still being written. The caller gets it whole or not at all, and each line once.
    scenario whileItRuns {
        step look("", 0) expect { state.page == worker-orders::Page {lines: [], next: 0, ended: false}; };
        step look(noted([turn(1), read("src/main.rs")]) + "{\"at\":10,\"ev", 0) expect { len(state.page.lines) == 2; state.page.next == 2; !state.page.ended; };
        step look(noted([turn(1), read("src/main.rs")]) + "{\"at\":10,\"ev", 2) expect { state.page == worker-orders::Page {lines: [], next: 2, ended: false}; };
        step look(noted([turn(1), read("src/main.rs"), turn(2)]), 2) expect { state.page.lines == [trim(noted([turn(2)]))]; state.page.next == 3; !state.page.ended; };
        step look(noted([turn(1), read("src/main.rs"), turn(2), over()]), 3) expect { state.page.lines == [trim(noted([over()]))]; state.page.next == 4; state.page.ended; };
        step look(noted([turn(1), read("src/main.rs"), turn(2), over()]), 4) expect { state.page == worker-orders::Page {lines: [], next: 4, ended: true}; };
        step look(noted([turn(1)]), 7) expect { state.page == worker-orders::Page {lines: [], next: 1, ended: false}; };
    }

    /// A page holds 100 lines. The end is told with the last page only.
    scenario inPages {
        step look(noted(map(range(998), |i| turn(i)) + [live::Event.full, over()]), 0) expect { len(state.page.lines) == 100; state.page.next == 100; !state.page.ended; };
        step look(noted(map(range(998), |i| turn(i)) + [live::Event.full, over()]), 100) expect { state.page.lines[0] == trim(noted([turn(100)])); state.page.next == 200; };
        step look(noted(map(range(998), |i| turn(i)) + [live::Event.full, over()]), 950) expect { len(state.page.lines) == 50; state.page.next == 1000; state.page.ended; };
    }

    /// The worker writes no line after the 1000th, so a longer file is not its record.
    scenario neverMoreThanARecord {
        step look(noted(map(range(1100), |i| turn(i))), 990) expect { len(state.page.lines) == 10; state.page.next == 1000; !state.page.ended; };
    }

    /// The name of a file can look like the end of a run.
    scenario aPathIsNoEnd {
        step look(noted([read("\"event\":{\"run_ended\":{}}")]), 0) expect { len(state.page.lines) == 1; !state.page.ended; };
    }
}
