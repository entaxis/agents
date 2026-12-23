systems 2

package live;

use agents;

/// Small sizes for the rule in `runtime/native/context.spec`. Each round has
/// one call of 10. The line that takes the place of a result has 5.
fn weighed(action: agents::WorkspaceAction, size: Int) -> Weight {
    Weight {calls: 10, results: [Piece {action: action, ok: true, whole: size, line: 5}]}
}

fn partOf(path: String, offset: Int, size: Int) -> Weight {
    weighed(agents::WorkspaceAction.read_file(agents::ReadFile {path: path, offset: offset, limit: 9}), size)
}

fn readOf(path: String, size: Int) -> Weight { partOf(path, 0, size) }

fn editOf(path: String, size: Int) -> Weight {
    weighed(agents::WorkspaceAction.edit_file(agents::EditFile {path: path, before: "x", after: "y"}), size)
}

fn outlineOfFile(path: String, size: Int) -> Weight {
    weighed(agents::WorkspaceAction.outline(agents::Outline {path: path}), size)
}

fn listOf(path: String, size: Int) -> Weight {
    weighed(agents::WorkspaceAction.list_files(agents::ListFiles {path: path}), size)
}

fn createOf(path: String) -> Weight {
    weighed(agents::WorkspaceAction.write_file(agents::WriteFile {path: path, content: "x"}), 10)
}

fn deleteOf(path: String) -> Weight {
    weighed(agents::WorkspaceAction.delete_file(agents::DeleteFile {path: path}), 10)
}

fn failedCall(round: Weight) -> Weight {
    let entry = round.results[0];
    Weight {calls: round.calls, results: [Piece {action: entry.action, ok: false, whole: entry.whole, line: entry.line}]}
}

fn grouped(rounds: List<Weight>) -> Weight {
    Weight {calls: 10 * len(rounds), results: flatten(map(rounds, |r| r.results))}
}

extend system ModelIngress {
    scenario the-newest-results-stay-whole {
        // The calls and lines take 55, so 45 are left. That is one read.
        step fit(100, 10, 5, [], [readOf("a", 50), readOf("b", 50), readOf("c", 50)])
            expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.room, Shown.room, Shown.whole]}; };
        step fit(145, 10, 5, [], [readOf("a", 50), readOf("b", 50), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
        step fit(300, 10, 5, [], [readOf("a", 50), readOf("b", 50), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.whole, Shown.whole]; };
        // A result that is no longer than its line stays, however old it is.
        step fit(100, 10, 5, [], [readOf("a", 5), readOf("b", 50), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.room, Shown.whole]; };
        // An old failure keeps its words, and a newer read goes.
        step fit(145, 10, 5, [], [failedCall(readOf("a", 50)), readOf("b", 50), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.room, Shown.whole]; };
        // The oldest read would fit. It goes all the same, before a newer one.
        step fit(120, 10, 5, [], [readOf("a", 10), readOf("b", 60), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.room, Shown.whole]; };
        // In a group the last call is the newest.
        step fit(120, 10, 5, [], [grouped([readOf("a", 50), readOf("b", 50), readOf("c", 50)])])
            expect { result.shown == [Shown.room, Shown.room, Shown.whole]; };
    }

    scenario a-later-call-replaces-an-earlier-one {
        // The same read again: the older copy goes, the read between them stays.
        step fit(145, 10, 5, [], [readOf("a", 50), readOf("b", 50), readOf("a", 50)])
            expect { result.shown == [Shown.newer, Shown.whole, Shown.whole]; };
        // Another part of the same file is another read.
        step fit(145, 10, 5, [], [readOf("a", 50), readOf("b", 50), partOf("a", 50, 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
        // A failed read replaces nothing and keeps its words.
        step fit(145, 10, 5, [], [readOf("a", 50), readOf("b", 50), failedCall(readOf("a", 50))])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
    }

    scenario a-change-makes-the-older-reads-of-its-file-old {
        step fit(165, 10, 5, [], [readOf("b", 50), readOf("a", 50), editOf("a", 10), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // The old text stays while there is room. The next change needs it.
        step fit(220, 10, 5, [], [readOf("b", 50), readOf("a", 50), editOf("a", 10), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.whole, Shown.whole, Shown.whole]; };
        // A refused change changed nothing. Its words stay.
        step fit(205, 10, 5, [], [readOf("b", 50), readOf("a", 50), failedCall(editOf("a", 50)), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        // A read after the change holds the new text.
        step fit(125, 10, 5, [], [editOf("a", 10), readOf("b", 50), readOf("a", 50)])
            expect { result.shown == [Shown.whole, Shown.room, Shown.whole]; };
    }

    /// An outline is a read of its file.
    scenario an-outline-gets-old-like-a-read {
        step fit(145, 10, 5, [], [outlineOfFile("a", 50), readOf("b", 50), outlineOfFile("a", 50)])
            expect { result.shown == [Shown.newer, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], [readOf("b", 50), outlineOfFile("a", 50), editOf("a", 10), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // An outline and a read of the same file are two calls. Both stay.
        step fit(145, 10, 5, [], [readOf("b", 50), outlineOfFile("a", 50), readOf("a", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
    }

    scenario a-listing-is-old-when-a-file-below-it-comes-or-goes {
        step fit(165, 10, 5, [], [readOf("b", 50), listOf("src", 50), createOf("src/deep/new"), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], [readOf("b", 50), listOf(".", 50), deleteOf("src/old"), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], [readOf("b", 50), listOf("./src", 50), deleteOf("src/old"), readOf("c", 50)])
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // Another folder, an edit, a refused call and an earlier one leave it.
        step fit(165, 10, 5, [], [readOf("b", 50), listOf("src", 50), createOf("srcs/new"), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], [readOf("b", 50), listOf("src", 50), editOf("src/a", 10), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], [readOf("b", 50), listOf("src", 50), failedCall(createOf("src/new")), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], [readOf("b", 50), createOf("src/new"), listOf("src", 50), readOf("c", 50)])
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
    }

    /// The agent reads that it has to ask for less, and does not ask again.
    scenario a-result-that-never-fits-says-so {
        step fit(100, 10, 5, [], [readOf("a", 30), readOf("b", 200)]) expect { result.shown == [Shown.whole, Shown.large]; };
        step fit(25, 10, 5, [], [readOf("a", 200)]) expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.large]}; };
        step fit(70, 10, 5, [], [readOf("a", 50)]) expect { result.shown == [Shown.whole]; };
        step fit(69, 10, 5, [], [readOf("a", 50)]) expect { result.shown == [Shown.large]; };
    }

    scenario earlier-exchanges-share-the-room {
        step fit(100, 74, 5, [12, 14], []) expect { result == Fit {earlier: 0, rounds: 0, shown: []}; };
        step fit(100, 80, 5, [12, 14], []) expect { result.earlier == 1; };
        step fit(100, 90, 5, [12, 14], []) expect { result.earlier == 2; };
        // 145 are left and the reads want 135. Half of the room is for them.
        step fit(200, 10, 5, [40, 40, 40], [readOf("a", 50), readOf("b", 50), readOf("c", 50)])
            expect { result == Fit {earlier: 2, rounds: 0, shown: [Shown.room, Shown.whole, Shown.whole]}; };
        // The newest result goes before every earlier exchange.
        step fit(200, 10, 5, [30], [readOf("a", 150)]) expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.whole]}; };
        step fit(200, 10, 5, [40], [readOf("a", 150)]) expect { result == Fit {earlier: 1, rounds: 0, shown: [Shown.whole]}; };
    }

    scenario the-oldest-rounds-go-as-a-whole {
        // The lines alone have no room for one round of the four.
        step fit(65, 10, 5, [20], [readOf("a", 50), readOf("b", 50), readOf("c", 50), readOf("d", 50)])
            expect { result == Fit {earlier: 1, rounds: 1, shown: [Shown.large, Shown.large, Shown.large]}; };
        // Two go here, so that the newest result has room beside the lines.
        step fit(90, 10, 5, [], [readOf("a", 50), readOf("b", 50), readOf("c", 50), readOf("d", 50)])
            expect { result == Fit {earlier: 0, rounds: 2, shown: [Shown.room, Shown.whole]}; };
        // A change with a long text leaves with its round, and the ones before.
        step fit(65, 10, 5, [], [readOf("a", 5), Weight {calls: 100, results: editOf("a", 5).results}, readOf("b", 5)])
            expect { result == Fit {earlier: 0, rounds: 2, shown: [Shown.whole]}; };
    }

    /// Only the instructions and the prompt can be too large for a route.
    scenario a-prompt-that-fits-is-never-refused {
        step fit(15, 10, 5, [90], [readOf("a", 50), readOf("b", 50)]) expect { result == Fit {earlier: 1, rounds: 2, shown: []}; };
        step fit(10, 10, 5, [90], []) expect { result.earlier == 1; };
        step fit(9, 10, 5, [], []) refused(context-full);
        step fit(-1, 0, 0, [], []) refused(invalid-size);
    }
}
