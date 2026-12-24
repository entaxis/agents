systems 2

package live;

use agentic-sdk;

/// Small sizes for the rule in `runtime/native/context.spec`. Each round has
/// one call of 10. The line that takes the place of a result has 5. `made`
/// holds what the sub-agents of the call changed.
struct Done {
    action: agentic-sdk::WorkspaceAction;
    ok: Bool;
    size: Int;
    made: List<agentic-sdk::WorkspaceAction>;
}

struct Past {
    calls: Int;
    results: List<Done>;
}

fn weighed(action: agentic-sdk::WorkspaceAction, size: Int) -> Past {
    Past {calls: 10, results: [Done {action: action, ok: true, size: size, made: []}]}
}

fn partOf(path: String, offset: Int, size: Int) -> Past {
    weighed(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: path, offset: offset, limit: 9}), size)
}

fn readOf(path: String, size: Int) -> Past { partOf(path, 0, size) }

fn editOf(path: String, size: Int) -> Past {
    weighed(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: path, before: "x", after: "y"}), size)
}

fn outlineOfFile(path: String, size: Int) -> Past {
    weighed(agentic-sdk::WorkspaceAction.outline(agentic-sdk::FileOutline {path: path}), size)
}

fn listOf(path: String, size: Int) -> Past {
    weighed(agentic-sdk::WorkspaceAction.list_files(agentic-sdk::ListFiles {path: path}), size)
}

fn createOf(path: String) -> Past {
    weighed(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: path, content: "x"}), 10)
}

fn deleteOf(path: String) -> Past {
    weighed(agentic-sdk::WorkspaceAction.delete_file(agentic-sdk::DeleteFile {path: path}), 10)
}

fn deleteFolderOf(path: String) -> Past {
    weighed(agentic-sdk::WorkspaceAction.delete_folder(agentic-sdk::DeleteFolder {path: path}), 10)
}

fn moveOf(path: String, to: String) -> Past {
    weighed(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: path, to: to}), 10)
}

fn folderOf(path: String) -> Past {
    weighed(agentic-sdk::WorkspaceAction.create_folder(agentic-sdk::CreateFolder {path: path}), 10)
}

/// Sub-agents did in this call what the given rounds do.
fn handedOn(rounds: List<Past>) -> Past {
    let tasks = [agentic-sdk::DelegatedWork {title: "Part", instruction: "Work."}];
    Past {calls: 10, results: [Done {
        action: agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: tasks}), ok: true, size: 10,
        made: map(rounds, |r| r.results[0].action),
    }]}
}

fn failedCall(round: Past) -> Past {
    let entry = round.results[0];
    Past {calls: round.calls, results: [Done {action: entry.action, ok: false, size: entry.size, made: entry.made}]}
}

fn grouped(rounds: List<Past>) -> Past {
    Past {calls: 10 * len(rounds), results: flatten(map(rounds, |r| r.results))}
}

fn fileOf(action: agentic-sdk::WorkspaceAction) -> String? {
    match action {
        agentic-sdk::WorkspaceAction.read_file(details) => details.path,
        agentic-sdk::WorkspaceAction.outline(details) => details.path,
        agentic-sdk::WorkspaceAction.edit_file(details) => details.path,
        agentic-sdk::WorkspaceAction.write_file(details) => details.path,
        _ => null,
    }
}

/// The path that is empty after this call, with all that was below it.
fn emptied(action: agentic-sdk::WorkspaceAction) -> String? {
    match action {
        agentic-sdk::WorkspaceAction.delete_file(details) => details.path,
        agentic-sdk::WorkspaceAction.delete_folder(details) => details.path,
        agentic-sdk::WorkspaceAction.move_file(details) => details.path,
        _ => null,
    }
}

/// Whether a file is in a folder or deeper below it. A path can start with `.`.
fn isBelow(path: String, folder: String) -> Bool {
    let file = filter(split(path, "/"), |s| s != ".");
    let place = filter(split(folder, "/"), |s| s != ".");
    len(file) > len(place) && slice(file, 0, len(place)) == place
}

/// Whether something came or went below `folder` through this call.
fn moves(move: agentic-sdk::WorkspaceAction, folder: String) -> Bool {
    match move {
        agentic-sdk::WorkspaceAction.write_file(details) => isBelow(details.path, folder),
        agentic-sdk::WorkspaceAction.delete_file(details) => isBelow(details.path, folder),
        agentic-sdk::WorkspaceAction.create_folder(details) => isBelow(details.path, folder),
        agentic-sdk::WorkspaceAction.delete_folder(details) => isBelow(details.path, folder),
        agentic-sdk::WorkspaceAction.move_file(details) => isBelow(details.path, folder) || isBelow(details.to, folder),
        _ => false,
    }
}

/// Whether the change `by` makes the result of `action` old.
fn makesOld(by: agentic-sdk::WorkspaceAction, action: agentic-sdk::WorkspaceAction) -> Bool {
    let gone = emptied(by);
    let target = match action { agentic-sdk::WorkspaceAction.list_files(details) => details.path, _ => fileOf(action) };
    gone != null && target != null && isBelow(target + "/x", gone)
        || match action {
            agentic-sdk::WorkspaceAction.list_files(details) => moves(by, details.path),
            _ => fileOf(by) != null && fileOf(by) == fileOf(action),
        }
}

/// What is different after this call. A sub-agent can have changed a file in a
/// call that failed.
fn changesOf(done: Done) -> List<agentic-sdk::WorkspaceAction> {
    (if done.ok && !contains(agentic-sdk::read_tools(), agentic-sdk::workspace_action_tool(done.action)) { [done.action] } else { [] }) + done.made
}

/// `later` holds the results after this one. This is what `again` and
/// `changed` mean. `Room::fit` finds the same in one pass.
fn piece(entry: Done, later: List<Done>) -> Piece {
    Piece {
        tool: agentic-sdk::workspace_action_tool(entry.action), ok: entry.ok, saves: entry.size - 5, age: len(later),
        again: any(later, |d| d.ok && d.action == entry.action),
        changed: any(later, |d| any(changesOf(d), |by| makesOld(by, entry.action))),
    }
}

fn told(rounds: List<Past>) -> List<Weight> {
    map(range(len(rounds)), |i| {
        let own: List<Done> = rounds[i].results;
        let after: List<Done> = flatten(map(slice(rounds, i + 1, len(rounds)), |r| r.results));
        Weight {
            size: rounds[i].calls + sum(map(own, |d| d.size)),
            results: map(range(len(own)), |k| piece(own[k], flatten([slice(own, k + 1, len(own)), after]))),
        }
    })
}

extend system ModelIngress {
    scenario the-newest-results-stay-whole {
        // The calls and lines take 55, so 45 are left. That is one read.
        step fit(100, 10, 5, [], told([readOf("a", 50), readOf("b", 50), readOf("c", 50)]))
            expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.room, Shown.room, Shown.whole]}; };
        step fit(145, 10, 5, [], told([readOf("a", 50), readOf("b", 50), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
        step fit(300, 10, 5, [], told([readOf("a", 50), readOf("b", 50), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.whole, Shown.whole]; };
        // A result that is no longer than its line stays, however old it is.
        step fit(100, 10, 5, [], told([readOf("a", 5), readOf("b", 50), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.room, Shown.whole]; };
        // An old failure keeps its words, and a newer read goes.
        step fit(145, 10, 5, [], told([failedCall(readOf("a", 50)), readOf("b", 50), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.room, Shown.whole]; };
        // The oldest read would fit. It goes all the same, before a newer one.
        step fit(120, 10, 5, [], told([readOf("a", 10), readOf("b", 60), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.room, Shown.whole]; };
        // In a group the last call is the newest.
        step fit(120, 10, 5, [], told([grouped([readOf("a", 50), readOf("b", 50), readOf("c", 50)])]))
            expect { result.shown == [Shown.room, Shown.room, Shown.whole]; };
    }

    scenario a-later-call-replaces-an-earlier-one {
        // The same read again: the older copy goes, the read between them stays.
        step fit(145, 10, 5, [], told([readOf("a", 50), readOf("b", 50), readOf("a", 50)]))
            expect { result.shown == [Shown.newer, Shown.whole, Shown.whole]; };
        // Another part of the same file is another read.
        step fit(145, 10, 5, [], told([readOf("a", 50), readOf("b", 50), partOf("a", 50, 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
        // A failed read replaces nothing and keeps its words.
        step fit(145, 10, 5, [], told([readOf("a", 50), readOf("b", 50), failedCall(readOf("a", 50))]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
    }

    scenario a-change-makes-the-older-reads-of-its-file-old {
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("a", 50), editOf("a", 10), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // The old text stays while there is room. The next change needs it.
        step fit(220, 10, 5, [], told([readOf("b", 50), readOf("a", 50), editOf("a", 10), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.whole, Shown.whole, Shown.whole]; };
        // A refused change changed nothing. Its words stay.
        step fit(205, 10, 5, [], told([readOf("b", 50), readOf("a", 50), failedCall(editOf("a", 50)), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        // A read after the change holds the new text.
        step fit(125, 10, 5, [], told([editOf("a", 10), readOf("b", 50), readOf("a", 50)]))
            expect { result.shown == [Shown.whole, Shown.room, Shown.whole]; };
    }

    /// An outline is a read of its file.
    scenario an-outline-gets-old-like-a-read {
        step fit(145, 10, 5, [], told([outlineOfFile("a", 50), readOf("b", 50), outlineOfFile("a", 50)]))
            expect { result.shown == [Shown.newer, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), outlineOfFile("a", 50), editOf("a", 10), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // An outline and a read of the same file are two calls. Both stay.
        step fit(145, 10, 5, [], told([readOf("b", 50), outlineOfFile("a", 50), readOf("a", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole]; };
    }

    scenario a-listing-is-old-when-a-file-below-it-comes-or-goes {
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src", 50), createOf("src/deep/new"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf(".", 50), deleteOf("src/old"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("./src", 50), deleteOf("src/old"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src", 50), folderOf("src/deep/new"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf(".", 50), deleteFolderOf("src/old"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // Another folder, an edit, a refused call and an earlier one leave it.
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src", 50), createOf("srcs/new"), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src", 50), editOf("src/a", 10), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src", 50), failedCall(createOf("src/new")), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), createOf("src/new"), listOf("src", 50), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
    }

    /// What was read in a folder is old when the folder goes.
    scenario a-deleted-folder-makes-all-below-it-old {
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("src/old/a", 50), deleteFolderOf("./src/old"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src/old", 50), deleteFolderOf("src/old"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("a", 50), deleteOf("a"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("src/older/a", 50), deleteFolderOf("src/old"), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
    }

    /// A move changes the listings on both sides, and leaves nothing behind.
    scenario a-move-makes-both-places-old {
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("src", 50), moveOf("src/a", "docs/a"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("docs", 50), moveOf("src/a", "docs/a"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("src/a", 50), moveOf("src", "lib"), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
    }

    /// What the chat read before is as old as after a change of its own.
    scenario a-change-of-a-sub-agent-makes-the-reads-of-its-chat-old {
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("a", 50), handedOn([editOf("a", 10)]), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("a", 50), handedOn([createOf("d"), deleteOf("a")]), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("src/a", 50), handedOn([moveOf("src", "lib")]), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), listOf("docs", 50), handedOn([moveOf("a", "docs/a")]), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        // No sub-agent answered, and one of them had changed the file.
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("a", 50), failedCall(handedOn([editOf("a", 10)])), readOf("c", 50)]))
            expect { result.shown == [Shown.whole, Shown.changed, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("b", 50), readOf("a", 50), handedOn([editOf("d", 10)]), readOf("c", 50)]))
            expect { result.shown == [Shown.room, Shown.whole, Shown.whole, Shown.whole]; };
    }

    /// The same read after the sub-agents holds the new text. It stays, and the
    /// old text goes. A read from before them never takes its place.
    scenario a-read-after-the-sub-agents-stays {
        step fit(145, 10, 5, [], told([readOf("a", 50), handedOn([editOf("a", 10)]), readOf("a", 50)]))
            expect { result.shown == [Shown.newer, Shown.whole, Shown.whole]; };
        step fit(165, 10, 5, [], told([readOf("a", 50), readOf("a", 50), handedOn([editOf("a", 10)]), readOf("a", 50)]))
            expect { result.shown == [Shown.newer, Shown.newer, Shown.whole, Shown.whole]; };
        // The chat did not read it again: only the newest old text is left.
        step fit(120, 10, 5, [], told([readOf("a", 50), readOf("a", 50), handedOn([editOf("a", 10)]), readOf("b", 50)]))
            expect { result.shown == [Shown.newer, Shown.changed, Shown.whole, Shown.whole]; };
        // Another part of the file holds new text too, and it stays.
        step fit(125, 10, 5, [], told([readOf("a", 50), handedOn([editOf("a", 10)]), partOf("a", 50, 50)]))
            expect { result.shown == [Shown.changed, Shown.whole, Shown.whole]; };
    }

    /// The agent reads that it has to ask for less, and does not ask again.
    scenario a-result-that-never-fits-says-so {
        step fit(100, 10, 5, [], told([readOf("a", 30), readOf("b", 200)])) expect { result.shown == [Shown.whole, Shown.large]; };
        step fit(25, 10, 5, [], told([readOf("a", 200)])) expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.large]}; };
        step fit(70, 10, 5, [], told([readOf("a", 50)])) expect { result.shown == [Shown.whole]; };
        step fit(69, 10, 5, [], told([readOf("a", 50)])) expect { result.shown == [Shown.large]; };
    }

    scenario earlier-exchanges-share-the-room {
        step fit(100, 74, 5, [12, 14], []) expect { result == Fit {earlier: 0, rounds: 0, shown: []}; };
        step fit(100, 80, 5, [12, 14], []) expect { result.earlier == 1; };
        step fit(100, 90, 5, [12, 14], []) expect { result.earlier == 2; };
        // 145 are left and the reads want 135. Half of the room is for them.
        step fit(200, 10, 5, [40, 40, 40], told([readOf("a", 50), readOf("b", 50), readOf("c", 50)]))
            expect { result == Fit {earlier: 2, rounds: 0, shown: [Shown.room, Shown.whole, Shown.whole]}; };
        // No exchange goes for the other results of the newest round.
        step fit(200, 10, 5, [40, 40], told([grouped([readOf("a", 50), readOf("b", 50)])]))
            expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.room, Shown.whole]}; };
        // An older round goes for them.
        step fit(170, 10, 5, [20], told([readOf("a", 50), readOf("b", 50), grouped([readOf("c", 50), readOf("d", 50)])]))
            expect { result == Fit {earlier: 0, rounds: 1, shown: [Shown.room, Shown.whole, Shown.whole]}; };
        // The newest result goes before every earlier exchange.
        step fit(200, 10, 5, [30], told([readOf("a", 150)])) expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.whole]}; };
        step fit(200, 10, 5, [40], told([readOf("a", 150)])) expect { result == Fit {earlier: 1, rounds: 0, shown: [Shown.whole]}; };
    }

    scenario the-oldest-rounds-go-as-a-whole {
        // The lines alone have no room for one round of the four.
        step fit(65, 10, 5, [20], told([readOf("a", 50), readOf("b", 50), readOf("c", 50), readOf("d", 50)]))
            expect { result == Fit {earlier: 1, rounds: 1, shown: [Shown.large, Shown.large, Shown.large]}; };
        // Two go here, so that the newest result has room beside the lines.
        step fit(90, 10, 5, [], told([readOf("a", 50), readOf("b", 50), readOf("c", 50), readOf("d", 50)]))
            expect { result == Fit {earlier: 0, rounds: 2, shown: [Shown.room, Shown.whole]}; };
        // One goes, so that both results of the newest round have room.
        step fit(150, 10, 5, [], told([readOf("a", 50), readOf("b", 50), grouped([readOf("c", 50), readOf("d", 50)])]))
            expect { result == Fit {earlier: 0, rounds: 1, shown: [Shown.room, Shown.whole, Shown.whole]}; };
        // Three results have no room even alone. No round goes for them.
        step fit(160, 10, 5, [], told([readOf("a", 50), grouped([readOf("b", 50), readOf("c", 50), readOf("d", 50)])]))
            expect { result == Fit {earlier: 0, rounds: 0, shown: [Shown.room, Shown.room, Shown.whole, Shown.whole]}; };
        // A change with a long text leaves with its round, and the ones before.
        step fit(65, 10, 5, [], told([readOf("a", 5), Past {calls: 100, results: editOf("a", 5).results}, readOf("b", 5)]))
            expect { result == Fit {earlier: 0, rounds: 2, shown: [Shown.whole]}; };
    }

    /// Only the instructions and the prompt can be too large for a route.
    scenario a-prompt-that-fits-is-never-refused {
        step fit(15, 10, 5, [90], told([readOf("a", 50), readOf("b", 50)])) expect { result == Fit {earlier: 1, rounds: 2, shown: []}; };
        step fit(10, 10, 5, [90], []) expect { result.earlier == 1; };
        step fit(9, 10, 5, [], []) refused(context-full);
        step fit(9, 10, 5, [90], told([readOf("a", 50), readOf("b", 50)])) refused(context-full);
        step fit(-1, 0, 0, [], []) refused(invalid-size);
    }
}
