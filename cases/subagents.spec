systems 2

package native;

use agentic-sdk;

fn part(title: String) -> agentic-sdk::DelegatedWork {
    agentic-sdk::DelegatedWork {title: title, instruction: "Read your files and report."}
}

fn on(tool: agentic-sdk::Tool, target: String) -> Act { Act {tool: tool, target: target, to: null} }

fn moving(path: String, to: String) -> Act { Act {tool: agentic-sdk::Tool.move_file, target: path, to: to} }

/// A text of `size` characters.
fn long(size: Int) -> String { fold(range(size), "", |text, i| text + "x") }

extend system Delegation {
    /// Two parts are read at the same time, and the chat gets both answers.
    scenario two-read-and-answer {
        step begin([part("Gateway"), part("Clients")], 100, 0);
        step expect { next == 0; };
        step start(1) refused(no-place);
        step start(0);
        step start(1);
        step expect { next == null; busy == 2; };
        step reserve(0, 10);
        step reserve(1, 10);
        step expect { held == 20; };
        step settle(1, 4);
        step act(1, on(agentic-sdk::Tool.read_file, "tui/README.md"));
        step view() expect {
            result.rows[0].state == "working";
            result.rows[1].doing == Doing {tool: agentic-sdk::Tool.read_file, target: "tui/README.md"};
            result.rows[1].calls == 1;
            result.spent == 4;
            result.held == 10;
        };
        step acted(1, true);
        step settle(0, 6);
        step finish(0, "It keeps the keys.");
        step report() refused(not-ended);
        step reserve(1, 10);
        step settle(1, 5);
        step finish(1, "They draw.");
        step report() expect {
            result.ok;
            result.output == "[1] Gateway: done\nIt keeps the keys.\n\n[2] Clients: done\nThey draw.";
        };
        expect { ended; spent == 15; held == 0; all(state.members, |m| m.changed == []); }
    }

    /// The fourth part waits for a place.
    scenario three-at-once {
        step begin(map(range(4), |i| part("Part " + str(i))), 100, 0);
        step start(0);
        step start(1);
        step start(2);
        step expect { next == null; };
        step start(3) refused(no-place);
        step reserve(3, 1) refused(not-working);
        step fail(1, "invalid-provider-result");
        step expect { next == 3; };
        step start(3);
        expect { busy == 3; }
    }

    scenario wrong-tasks {
        step begin([], 10, 0) refused(invalid-tasks);
        step begin([part("Same"), part("Same")], 10, 0) refused(invalid-tasks);
        step begin(map(range(agentic-sdk::delegated_work_cap() + 1), |i| part("Part " + str(i))), 10, 0) refused(invalid-tasks);
        step begin([part("One")], -1, 0) refused(invalid-budget);
        step begin([part("One")], 10, -1) refused(invalid-budget);
        step part() refused(not-started);
        step limits() expect { result.tasks == 6; result.atOnce == 3; result.characters == 24000; };
        step begin([part("One")], 10, 0);
        step begin([part("One")], 10, 0) refused(already-started);
        step part() expect { result == 24000; };
        expect { len(state.members) == 1; !ended; }
    }

    /// The question of one does not stop the reads of another one. The next
    /// question comes only after the first change has run.
    scenario one-question-at-a-time {
        step begin([part("Start"), part("Usage"), part("Limits")], 100, 0);
        step start(0);
        step start(1);
        step start(2);
        step act(1, on(agentic-sdk::Tool.write_file, "docs/usage.md"));
        step act(0, on(agentic-sdk::Tool.write_file, "docs/start.md"));
        step act(2, on(agentic-sdk::Tool.read_file, "README.md"));
        step acted(2, true);
        step expect { holder == 1; state.asking == [1, 0]; };
        step view() expect {
            result.rows[0].state == "waits to ask you";
            result.rows[1].state == "asks you";
            result.rows[2].state == "working";
            map(result.rows, |r| r.asks) == [false, true, false];
        };
        step acted(0, true) refused(not-asked);
        step finish(0, "Early") refused(outstanding);
        step acted(1, true);
        step expect { holder == 0; };
        step acted(0, false);
        step finish(0, "You denied the file.");
        step finish(1, "The page is written.");
        step finish(2, "Nothing to add.");
        step report() expect {
            result.output == "[1] Start: done\nYou denied the file.\n\n[2] Usage: done\nChanged files, which stay as they are: docs/usage.md\nThe page is written.\n\n[3] Limits: done\nNothing to add.";
        };
        expect { state.asking == []; }
    }

    /// Only the reads are named, so a tool that comes later asks as well.
    scenario every-change-asks {
        step begin([part("One"), part("Two")], 100, 0);
        step start(0);
        step start(1);
        step act(0, on(agentic-sdk::Tool.run_check, "test"));
        step act(1, on(agentic-sdk::Tool.delete_file, "new.txt"));
        step act(1, on(agentic-sdk::Tool.delete_file, "other.txt")) refused(outstanding);
        step act(0, on(agentic-sdk::Tool.delegate, "")) refused(outstanding);
        step acted(0, false);
        step act(0, on(agentic-sdk::Tool.delegate, "")) refused(tool-denied);
        expect { state.asking == [1]; }
    }

    /// Both want to change the same text. The first change runs before the
    /// second one is compared with the file, so the second one finds the new
    /// text and fails. The tool compares, and only a change that ran counts.
    scenario same-file {
        step begin([part("One"), part("Two")], 100, 0);
        step start(0);
        step start(1);
        step act(0, on(agentic-sdk::Tool.edit_file, "notes.txt"));
        step act(1, on(agentic-sdk::Tool.edit_file, "notes.txt"));
        step acted(1, true) refused(not-asked);
        step acted(0, true);
        step acted(1, false);
        step act(1, on(agentic-sdk::Tool.read_file, "notes.txt"));
        step acted(1, true);
        step act(1, on(agentic-sdk::Tool.edit_file, "notes.txt"));
        step acted(1, true);
        expect { map(state.members, |m| places(m.changed)) == [["notes.txt"], ["notes.txt"]]; }
    }

    /// The person and the chat read where a file went. Two changes of one file
    /// name it once.
    scenario moved-file {
        step begin([part("Move")], 100, 0);
        step start(0);
        step act(0, on(agentic-sdk::Tool.write_file, "a.md"));
        step acted(0, true);
        step act(0, on(agentic-sdk::Tool.edit_file, "a.md"));
        step acted(0, true);
        step act(0, moving("a.md", "docs/b.md"));
        step view() expect {
            result.rows[0].state == "asks you";
            result.rows[0].doing == Doing {tool: agentic-sdk::Tool.move_file, target: "a.md → docs/b.md"};
            result.rows[0].changed == ["a.md"];
        };
        step acted(0, true);
        step view() expect { result.rows[0].changed == ["a.md", "a.md → docs/b.md"]; };
        step act(0, moving("docs/b.md", "c.md"));
        step acted(0, false);
        step finish(0, "It is there.");
        step report() expect {
            result.output == "[1] Move: done\nChanged files, which stay as they are: a.md, a.md → docs/b.md\nIt is there.";
        };
    }

    /// A call waits while the bill of another one can make room, and its
    /// sub-agent stops when nothing can.
    scenario budget-ends {
        step begin([part("One"), part("Two")], 25, 0);
        step start(0);
        step start(1);
        step reserve(0, 10);
        step reserve(1, 10);
        step settle(0, 8);
        step reserve(0, 10) refused(no-room-yet);
        step settle(1, 9);
        step reserve(0, 10) refused(over-budget);
        step fail(0, "over-budget");
        step finish(1, "Half of it.");
        step report() expect {
            result.ok;
            result.output == "[1] One: stopped, the budget of the chat covers no other call; raise it in /settings\n\n[2] Two: done\nHalf of it.";
        };
        expect { spent == 17; held == 0; }
    }

    /// Not even one call fits. The chat still has the call that it kept back.
    scenario budget-for-none {
        step begin([part("One")], 19, 10);
        step start(0);
        step reserve(0, 10) refused(over-budget);
        step fail(0, "over-budget");
        step report() expect { !result.ok; };
        expect { spent == 0; state.members[0].meter.calls == 0; }
    }

    /// A call without a bill can have cost everything that it held.
    scenario unknown-charge {
        step begin([part("One"), part("Two")], 25, 0);
        step start(0);
        step start(1);
        step reserve(0, 10);
        step fail(0, "charge-unknown");
        step reserve(1, 10);
        step settle(1, 10);
        step reserve(1, 10) refused(over-budget);
        step view() expect { result.spent == 10; result.held == 10; result.rows[0].units == 10; };
        expect { lost == 10; }
    }

    scenario one-fails {
        step begin([part("One"), part("Two"), part("Three")], 100, 0);
        step start(0);
        step start(1);
        step start(2);
        step act(0, on(agentic-sdk::Tool.write_file, "a.md"));
        step acted(0, true);
        step fail(0, "invalid-provider-result");
        step fail(2, "turn-limit");
        step finish(1, " ") refused(invalid-answer);
        step finish(1, "Done.");
        step finish(1, "Again.") refused(not-working);
        step report() expect {
            result.ok;
            result.output == "[1] One: failed, invalid-provider-result\nChanged files, which stay as they are: a.md\n\n[2] Two: done\nDone.\n\n[3] Three: stopped, it used all its model calls";
        };
        expect { ended; }
    }

    /// The chat paid for what a sub-agent read. It learns how far that one came,
    /// so it can give away the rest alone. An answer says that by itself.
    scenario one-fails-after-its-reads {
        step begin([part("One"), part("Two")], 100, 0);
        step start(0);
        step start(1);
        step reserve(0, 10);
        step settle(0, 5);
        step reserve(0, 10);
        step settle(0, 5);
        step act(0, on(agentic-sdk::Tool.list_files, "src"));
        step acted(0, true);
        step act(0, on(agentic-sdk::Tool.read_file, "src/a.rs"));
        step acted(0, true);
        step act(0, on(agentic-sdk::Tool.read_file, "src/none.rs"));
        step acted(0, false);
        step act(0, on(agentic-sdk::Tool.write_file, "notes.md"));
        step acted(0, true);
        step act(1, on(agentic-sdk::Tool.read_file, "src/b.rs"));
        step acted(1, true);
        step fail(0, "the provider local has no room now");
        step finish(1, "It is short.");
        step report() expect {
            result.output == "[1] One: failed, the provider local has no room now\nChanged files, which stay as they are: notes.md\nRead in 2 model calls, and not reported: src, src/a.rs\n\n[2] Two: done\nIt is short.";
        };
    }

    /// The call failed as a whole, and the chat still learns what is different.
    scenario failed-subagents-report-changes {
        step begin([part("One"), part("Two")], 100, 0);
        step start(0);
        step start(1);
        step act(0, on(agentic-sdk::Tool.edit_file, "a.md"));
        step acted(0, true);
        step act(1, moving("b.md", "c.md"));
        step acted(1, true);
        step act(1, on(agentic-sdk::Tool.delete_file, "d.md"));
        step acted(1, false);
        step act(1, on(agentic-sdk::Tool.read_file, "e.md"));
        step acted(1, true);
        step fail(0, "invalid-provider-result");
        step changes() refused(not-ended);
        step fail(1, "turn-limit");
        step report() expect { !result.ok; };
        step changes() expect { result == [on(agentic-sdk::Tool.edit_file, "a.md"), moving("b.md", "c.md")]; };
    }

    /// A bill still comes for the call that was open. A file stays.
    scenario cancelled {
        step begin(map(range(4), |i| part("Part " + str(i))), 100, 0);
        step cancel();
        step cancel() refused(ended);
        expect { ended; all(state.members, |m| m.state == SubagentState.cancelled); }
    }

    scenario cancelled-at-work {
        step cancel() refused(ended);
        step begin(map(range(4), |i| part("Part " + str(i))), 100, 0);
        step start(0);
        step start(1);
        step act(0, on(agentic-sdk::Tool.write_file, "a.md"));
        step acted(0, true);
        step reserve(0, 10);
        step act(1, on(agentic-sdk::Tool.write_file, "b.md"));
        step cancel();
        step cancel() refused(halted);
        step expect { next == null; !ended; };
        step settle(0, 3);
        step reserve(0, 10) refused(cancelled);
        step fail(0, "cancelled");
        step fail(1, "cancelled");
        step view() expect {
            map(result.rows, |r| r.state) == ["cancelled", "cancelled", "cancelled", "cancelled"];
            all(result.rows, |r| r.ended);
            result.rows[0].changed == ["a.md"];
            result.rows[1].changed == [];
            result.spent == 3;
            result.ended;
        };
        expect { state.asking == []; }
    }

    /// The time of the prompt ends while a question waits. What is finished
    /// still reaches the chat.
    scenario time-ends-at-a-question {
        step begin(map(range(4), |i| part("Part " + str(i))), 100, 0);
        step start(0);
        step start(1);
        step start(2);
        step finish(0, "All read.");
        step act(1, on(agentic-sdk::Tool.write_file, "b.md"));
        step expire();
        step expect { next == null; };
        step fail(1, "approval-timeout");
        step fail(2, "cancelled");
        step report() expect {
            result.ok;
            startswith(result.output, "[1] Part 0: done\nAll read.\n\n[2] Part 1: stopped, the time of the prompt was over");
        };
        expect { ended; state.members[3].state == SubagentState.stopped(DelegateLimit.time); }
    }

    /// A short answer leaves its room to the longer ones. A cut one keeps its
    /// beginning and says what is missing.
    scenario shared-room {
        step begin([part("One"), part("Two"), part("Three")], 100, 0);
        step start(0);
        step start(1);
        step start(2);
        step finish(0, "x");
        step finish(1, long(answerRoom()));
        step finish(2, "end");
        step report() expect {
            endswith(split(result.output, "\n\n")[1], "x\n[shortened: 4 more characters]");
            endswith(result.output, "[3] Three: done\nend");
        };
        expect {
            answerParts([10, 10, 10], 30) == [10, 10, 10];
            answerParts([1, 100, 100], 31) == [1, 15, 15];
            answerParts([100, 2, 9, 100], 40) == [14, 2, 9, 14];
            answerParts([], 30) == [];
            answerParts([0, 50], 30) == [0, 30];
        }
    }
}

#[extends(agentic-sdk::NativeSession)]
system NativeSession {
    /// What the sub-agents cost is gone for the chat too.
    scenario delegate-spends-the-budget {
        given { params: {
            needs: workspacePolicy(agentic-sdk::ActorRole.coder), workspace: agentic-sdk::WorkspaceAccess.ask, max_turns: 4, delegates: true,
            served: append(agentic-sdk::workspace_tool_grants(agentic-sdk::WorkspaceAccess.ask, agentic-sdk::ActorRole.coder), agentic-sdk::Tool.delegate),
        } }
        step start("r", "Write the documentation.", 1);
        step reserve("r", 1, workspaceOffers(agentic-sdk::ActorRole.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { contains(modelRequest.tools, agentic-sdk::Tool.delegate); };
        step settle(charge(attempt(1, 1), agentic-sdk::RouteTier.primary, 2));
        step bookDelegated(attempt(1, 1), "d", 1) refused(not-sent);
        step receiveWorkspace(workspaceReply(1, "d", agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [part("One"), part("Two")]})), 7, 4);
        step bookDelegated(attempt(1, 1), "d", 1) refused(not-sent);
        step sendWorkspace(attempt(1, 1), "d", 7, 5);
        step bookDelegated(attempt(1, 1), "other", 1) refused(wrong-call);
        step bookDelegated(attempt(1, 1), "d", 9) refused(invalid-charge);
        step bookDelegated(attempt(1, 1), "d", 5);
        step observeWorkspace(attempt(1, 1), "d", agentic-sdk::Tool.delegate, resultOf("Two answers."), 7, 6);
        step workspaceCounts() expect { last(result).tool == agentic-sdk::Tool.delegate; last(result).dispatched == 1; };
        step reserve("r", 2, workspaceOffers(agentic-sdk::ActorRole.coder), 7) refused(no-route);
        expect { state.spent == 2; state.delegated == 5; phase == agentic-sdk::AgentRunPhase.waitingModel; }
    }

    /// Read-only work is shared as well. Nobody writes.
    scenario delegate-read-only {
        given { params: {
            needs: workspacePolicy(agentic-sdk::ActorRole.coder), workspace: agentic-sdk::WorkspaceAccess.read, max_turns: 3, delegates: true,
            served: append(agentic-sdk::read_tools(), agentic-sdk::Tool.delegate),
        } }
        step start("r", "Explain the project.", 1);
        step reserve("r", 1, workspaceOffers(agentic-sdk::ActorRole.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { modelRequest.tools == append(agentic-sdk::read_tools(), agentic-sdk::Tool.delegate); };
        step settle(charge(attempt(1, 1), agentic-sdk::RouteTier.primary, 1));
        expect { phase == agentic-sdk::AgentRunPhase.waitingModel; }
    }

    /// The run of a sub-agent and every other caller get no `delegate`.
    scenario one-level {
        given { params: {
            needs: workspacePolicy(agentic-sdk::ActorRole.coder), workspace: agentic-sdk::WorkspaceAccess.ask, max_turns: 3,
            served: append(agentic-sdk::workspace_tool_grants(agentic-sdk::WorkspaceAccess.ask, agentic-sdk::ActorRole.coder), agentic-sdk::Tool.delegate),
        } }
        step start("r", "Read your files.", 1);
        step reserve("r", 1, workspaceOffers(agentic-sdk::ActorRole.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { !contains(modelRequest.tools, agentic-sdk::Tool.delegate); };
        step settle(charge(attempt(1, 1), agentic-sdk::RouteTier.primary, 1));
        step receiveWorkspace(workspaceReply(1, "d", agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: [part("One")]})), 7, 4) refused(tool-denied);
        expect { state.workspace_pending == null; }
    }

    /// A gateway from before `delegate` knows outline, and the chat goes on.
    scenario gateway-without-delegate {
        given { params: {
            needs: workspacePolicy(agentic-sdk::ActorRole.coder), workspace: agentic-sdk::WorkspaceAccess.ask, max_turns: 3, delegates: true,
            served: agentic-sdk::workspace_tool_grants(agentic-sdk::WorkspaceAccess.ask, agentic-sdk::ActorRole.coder),
        } }
        step start("r", "Write the documentation.", 1);
        step reserve("r", 1, workspaceOffers(agentic-sdk::ActorRole.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { contains(modelRequest.tools, agentic-sdk::Tool.outline); !contains(modelRequest.tools, agentic-sdk::Tool.delegate); };
        expect { state.delegated == 0; }
    }
}
