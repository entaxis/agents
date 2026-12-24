systems 2

package native;

use agents;

fn workspacePolicy(role: Role) -> Requirements {
    Requirements {
        actor: Actor {tenant: 8, role: role}, revision: 7, alias: "assist", region: Region.eu,
        classification: Classification.standard, context: 2400, maxOutput: 400,
        structured: false, routes: [Route.primary], budget: 10, expires: 60,
    }
}

fn workspaceOffers(role: Role) -> List<Offer> {
    [Offer {
        actor: Actor {tenant: 8, role: role}, revision: 7, alias: "assist", route: Route.primary,
        region: Region.eu, restricted: false, tools: true, structured: false, pinned: true,
        context: 4096, output: 512, ceiling: Ceiling.guaranteed(4), expires: 50,
    }]
}

fn workspaceReply(turn: Int, id: String, action: agents::WorkspaceAction) -> WorkspaceCompletion {
    WorkspaceCompletion {
        id: attempt(turn, turn), complete: true, projection: Projection.accepted,
        calls: [agents::WorkspaceCall {id: id, action: action}],
    }
}

fn resultOf(output: String) -> agents::WorkspaceResult {
    agents::WorkspaceResult {ok: true, output: output}
}

fn listRoot() -> agents::WorkspaceAction {
    agents::WorkspaceAction.list_files(agents::ListFiles {path: "."})
}

fn outlineOf(path: String) -> agents::WorkspaceAction {
    agents::WorkspaceAction.outline(agents::Outline {path: path})
}

fn parallelCalls() -> List<agents::WorkspaceCall> {
    [
        agents::WorkspaceCall {id: "list", action: listRoot()},
        agents::WorkspaceCall {id: "read", action: agents::WorkspaceAction.read_file(agents::ReadFile {path: "file", offset: 0, limit: 1})},
    ]
}

fn parallelReply(calls: List<agents::WorkspaceCall>) -> WorkspaceCompletion {
    WorkspaceCompletion {id: attempt(1, 1), complete: true, projection: Projection.accepted, calls: calls}
}

fn parallelResults() -> List<agents::WorkspaceObservation> {
    [
        agents::WorkspaceObservation {call: parallelCalls()[0], result: resultOf("file")},
        agents::WorkspaceObservation {call: parallelCalls()[1], result: agents::WorkspaceResult {ok: false, output: "missing"}},
    ]
}

extend system NativeSession {
    scenario parallel-reads {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 3} }
        step start("r", "Inspect files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step receiveReads(parallelReply(parallelCalls()), 7, 4) refused(not-settled);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receiveReads(parallelReply(parallelCalls()), 8, 4) refused(revoked);
        step receiveReads(WorkspaceCompletion {
            id: attempt(1, 1), complete: false, projection: Projection.accepted, calls: parallelCalls(),
        }, 7, 4) refused(partial);
        step receiveReads(parallelReply(parallelCalls() + parallelCalls()), 7, 4) refused(invalid-batch);
        step receiveReads(parallelReply(append(parallelCalls(), agents::WorkspaceCall {
            id: "change", action: agents::WorkspaceAction.write_file(agents::WriteFile {path: "new", content: "x"}),
        })), 7, 4) refused(invalid-batch);
        step receiveReads(parallelReply(append(parallelCalls(), agents::WorkspaceCall {
            id: "check", action: agents::WorkspaceAction.run_check(agents::RunCheck {task: agents::CheckTask.test}),
        })), 7, 4) refused(invalid-batch);
        step receiveReads(parallelReply(parallelCalls()), 7, 4);
        step measurements() expect { result.waitingTools == 2; result.modelTurns == 1; };
        step observeReads(attempt(1, 1), parallelResults(), 7, 5) refused(not-sent);
        step sendReads(attempt(1, 1), reverse(parallelCalls()), 7, 5) refused(wrong-call);
        step sendReads(attempt(1, 1), parallelCalls(), 7, 5);
        step sendReads(attempt(1, 1), parallelCalls(), 7, 5) refused(not-prepared);
        step observeReads(AttemptId {run: "other", turn: 1, number: 1}, parallelResults(), 7, 6) refused(wrong-call);
        step observeReads(attempt(1, 1), reverse(parallelResults()), 7, 6) refused(wrong-results);
        step observeReads(attempt(1, 1), [parallelResults()[0]], 7, 6) refused(wrong-results);
        step observeReads(attempt(1, 1), parallelResults(), 7, 6);
        step observeReads(attempt(1, 1), parallelResults(), 7, 6) refused(not-sent);
        step measurements() expect { result.waitingTools == 0; result.toolReplies == 2; result.modelTurns == 2; };
        step reserve("r", 2, workspaceOffers(Role.coder), 7);
        step sendModel(attempt(2, 2), 7, 8);
        step expect {
            agents::workspaceIds(modelRequest.history) == ["list", "read"];
            modelRequest.history[0].reply == agents::ToolReply.reads(parallelResults());
        };
        step settle(charge(attempt(2, 2), Route.primary, 1));
        step receiveWorkspace(workspaceReply(2, "read", listRoot()), 7, 9) refused(reused-id);
        step receive(answer(attempt(2, 2), "Done."), 7, 9);
        expect { phase == agents::Phase.completed; state.spent == 4; state.attempts == 2; }
    }

    scenario parallel-narrow-grant {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 2,
            allowedWorkspace: [agents::Tool.list_files],
        } }
        step start("r", "Inspect files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receiveReads(parallelReply(parallelCalls()), 7, 4) refused(tool-denied);
        expect { state.readsPending == null; phase == agents::Phase.waitingModel; state.spent == 3; }
    }

    /// Interim case exercising the controller, the agent part and the public
    /// request projection. The host supplies one typed reply per action.
    scenario workspace-rounds {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.ask, maxTurns: 7,
            served: workspaceTools(WorkspaceAccess.ask, Role.coder),
        } }
        step start("r", "Make the change and take the new file back.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 6);
        step sendModel(attempt(1, 1), 7, 7);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.list_files(agents::ListFiles {path: "."})), 7, 8);
        step sendWorkspace(attempt(1, 1), "c1", 7, 9);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("ok"), 7, 10);
        step reserve("r", 2, workspaceOffers(Role.coder), 12);
        step sendModel(attempt(2, 2), 7, 13);
        step settle(charge(attempt(2, 2), Route.primary, 1));
        step receiveWorkspace(workspaceReply(2, "c2", agents::WorkspaceAction.read_file(agents::ReadFile {path: "file", offset: 0, limit: 1})), 7, 14);
        step sendWorkspace(attempt(2, 2), "c2", 7, 15);
        step observeWorkspace(attempt(2, 2), "c2", agents::Tool.read_file, resultOf("ok"), 7, 16);
        step reserve("r", 3, workspaceOffers(Role.coder), 18);
        step sendModel(attempt(3, 3), 7, 19);
        step settle(charge(attempt(3, 3), Route.primary, 1));
        step receiveWorkspace(workspaceReply(3, "c3", agents::WorkspaceAction.search(agents::Search {path: ".", query: "term"})), 7, 20);
        step sendWorkspace(attempt(3, 3), "c3", 7, 21);
        step observeWorkspace(attempt(3, 3), "c3", agents::Tool.search, resultOf("ok"), 7, 22);
        step reserve("r", 4, workspaceOffers(Role.coder), 24);
        step sendModel(attempt(4, 4), 7, 25);
        step settle(charge(attempt(4, 4), Route.primary, 1));
        step receiveWorkspace(workspaceReply(4, "c4", agents::WorkspaceAction.edit_file(agents::EditFile {path: "file", before: "a", after: "b"})), 7, 26);
        step sendWorkspace(attempt(4, 4), "c4", 7, 27);
        step observeWorkspace(attempt(4, 4), "c4", agents::Tool.edit_file, resultOf("ok"), 7, 28);
        step reserve("r", 5, workspaceOffers(Role.coder), 30);
        step sendModel(attempt(5, 5), 7, 31);
        step settle(charge(attempt(5, 5), Route.primary, 1));
        step receiveWorkspace(workspaceReply(5, "c5", agents::WorkspaceAction.write_file(agents::WriteFile {path: "file", content: "value"})), 7, 32);
        step sendWorkspace(attempt(5, 5), "c5", 7, 33);
        step observeWorkspace(attempt(5, 5), "c5", agents::Tool.write_file, resultOf("ok"), 7, 34);
        step reserve("r", 6, workspaceOffers(Role.coder), 36);
        step sendModel(attempt(6, 6), 7, 37);
        step settle(charge(attempt(6, 6), Route.primary, 1));
        step receiveWorkspace(workspaceReply(6, "c6", agents::WorkspaceAction.delete_file(agents::DeleteFile {path: "file"})), 7, 38);
        step sendWorkspace(attempt(6, 6), "c6", 7, 39);
        step observeWorkspace(attempt(6, 6), "c6", agents::Tool.delete_file, resultOf("ok"), 7, 40);
        step reserve("r", 7, workspaceOffers(Role.coder), 42);
        step sendModel(attempt(7, 7), 7, 43);
        step expect {
            modelRequest.tools == [];
            modelRequest.turn == 7;
            agents::workspaceIds(modelRequest.history) == ["c1", "c2", "c3", "c4", "c5", "c6"];
            modelRequest.history[5].reply == agents::ToolReply.workspace(agents::WorkspaceReport {tool: agents::Tool.delete_file, result: resultOf("ok")});
        };
        step settle(charge(attempt(7, 7), Route.primary, 1));
        step receiveWorkspace(workspaceReply(7, "c7", listRoot()), 7, 44) refused(tool-denied);
        step receive(answer(attempt(7, 7), "Checked."), 7, 44);
        step measurements() expect { result.modelTurns == 7; result.toolReplies == 6; result.waitingTools == 0; };
        expect {
            phase == agents::Phase.completed; answer == "Checked.";
            modelRequest == null; state.workspacePending == null; state.spent == 7; reserved == 0;
        }
    }

    scenario workspace-narrow {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write,
            allowedWorkspace: [agents::Tool.read_file], maxTurns: 2,
        } }
        step start("r", "Read only the file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { modelRequest.tools == [agents::Tool.read_file]; };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4) refused(tool-denied);
        step receiveWorkspace(workspaceReply(1, "c2", agents::WorkspaceAction.run_check(agents::RunCheck {task: agents::CheckTask.test})), 7, 4) refused(tool-denied);
        step receiveWorkspace(workspaceReply(1, "c3", agents::WorkspaceAction.read_file(agents::ReadFile {path: "file", offset: 0, limit: 1})), 7, 4);
    }

    scenario workspace-widen {
        given { params: {
            needs: workspacePolicy(Role.reviewer), workspace: WorkspaceAccess.read,
            allowedWorkspace: [agents::Tool.write_file], maxTurns: 2,
        } }
        step start("r", "Review.", 1) refused(invalid-grant);
    }

    scenario workspace-duplicate {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write,
            allowedWorkspace: [agents::Tool.read_file, agents::Tool.read_file], maxTurns: 2,
        } }
        step start("r", "Read.", 1) refused(invalid-grant);
    }

    scenario workspace-readonly {
        given { params: {needs: workspacePolicy(Role.reviewer), workspace: WorkspaceAccess.read, maxTurns: 3} }
        step start("r", "Review the change.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2) refused(no-route);
        step reserve("r", 1, workspaceOffers(Role.reviewer), 2);
        step expect { modelRequest == null; reserved == 4; };
        step sendModel(attempt(1, 1), 7, 3);
        step expect {
            modelRequest.tools == [agents::Tool.list_files, agents::Tool.read_file, agents::Tool.search];
            modelRequest.prompt == "Review the change.";
        };
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4) refused(not-settled);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.write_file(agents::WriteFile {path: "file", content: "value"})), 7, 4) refused(tool-denied);
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.edit_file(agents::EditFile {path: "file", before: "a", after: "b"})), 7, 4) refused(tool-denied);
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.run_check(agents::RunCheck {task: agents::CheckTask.test})), 7, 4) refused(tool-denied);
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.write_file(agents::WriteFile {path: "../file", content: "value"})), 7, 4) refused(tool-denied);
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.list_files(agents::ListFiles {path: ".."})), 7, 4) refused(invalid-call);
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4);
        step expect { phase == agents::Phase.waitingTool; state.workspacePending.stage == ToolStage.prepared; };
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 6);
        step reserve("r", 2, workspaceOffers(Role.reviewer), 7);
        step sendModel(attempt(2, 2), 7, 8);
        step expect { agents::workspaceIds(modelRequest.history) == ["c1"]; modelRequest.turn == 2; };
        step settle(charge(attempt(2, 2), Route.primary, 1));
        step receiveWorkspace(workspaceReply(2, "c1", listRoot()), 7, 9) refused(reused-id);
        step receive(answer(attempt(2, 2), "Reviewed."), 7, 9);
        expect { phase == agents::Phase.completed; answer == "Reviewed."; state.spent == 2; }
    }

    scenario workspace-correlation {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 2, served: agents::readTools()} }
        step start("r", "Find files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { modelRequest.tools == workspaceTools(WorkspaceAccess.read, Role.coder); };
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receiveWorkspace(workspaceReply(2, "c1", listRoot()), 7, 4) refused(wrong-attempt);
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 8, 4) refused(revoked);
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 50) refused(expired);
        step receiveWorkspace(WorkspaceCompletion {id: attempt(1, 1), complete: false, projection: Projection.accepted, calls: []}, 7, 4) refused(partial);
        step receiveWorkspace(WorkspaceCompletion {id: attempt(1, 1), complete: true, projection: Projection.unsafe, calls: []}, 7, 4) refused(unsafe-reply);
        step receiveWorkspace(WorkspaceCompletion {
            id: attempt(1, 1), complete: true, projection: Projection.accepted,
            calls: [agents::WorkspaceCall {id: "c1", action: listRoot()}, agents::WorkspaceCall {id: "c2", action: listRoot()}],
        }, 7, 4) refused(invalid-count);
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 5) refused(not-sent);
        step sendWorkspace(attempt(1, 1), "foreign", 7, 5) refused(wrong-call);
        step sendWorkspace(attempt(1, 1), "c1", 8, 5) refused(revoked);
        step sendWorkspace(attempt(1, 1), "c1", 7, 60) refused(expired);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5) refused(not-prepared);
        step observeWorkspace(AttemptId {run: "other", turn: 1, number: 1}, "c1", agents::Tool.list_files, resultOf("file"), 7, 6) refused(wrong-call);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.read_file, resultOf("file"), 7, 6) refused(wrong-tool);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 8, 6) refused(revoked);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 60) refused(expired);
        step missingWorkspace(attempt(1, 1), "c1");
        step sendWorkspace(attempt(1, 1), "c1", 7, 6) refused(not-prepared);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 6);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 6) refused(not-sent);
        expect { state.spent == 3; state.workspacePending == null; phase == agents::Phase.waitingModel; turn == 2; }
    }

    /// A refused call never runs. The same turn asks again and pays again.
    scenario workspace-repair {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 2, repairs: 1} }
        step start("r", "Shorten a file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step discard(attempt(1, 1), 7, 4) refused(not-settled);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.edit_file(agents::EditFile {path: "file", before: "a", after: "a"})), 7, 4) refused(invalid-call);
        step discard(attempt(1, 2), 7, 4) refused(wrong-attempt);
        step discard(attempt(1, 1), 8, 4) refused(revoked);
        step discard(attempt(1, 1), 7, 60) refused(expired);
        step discard(attempt(1, 1), 7, 4) expect {
            phase == agents::Phase.waitingModel; turn == 1; reserved == 0;
            state.spent == 1; state.workspacePending == null;
        };
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4) refused(not-settled);
        step reserve("r", 1, workspaceOffers(Role.coder), 5);
        step sendModel(attempt(1, 2), 7, 6);
        step expect { modelRequest.turn == 1; modelRequest.history == []; };
        step settle(charge(attempt(1, 2), Route.primary, 2));
        step discard(attempt(1, 2), 7, 7) refused(repair-limit);
        step receive(answer(attempt(1, 2), "Nothing to shorten."), 7, 7);
        step discard(attempt(1, 2), 7, 8) refused(not-settled);
        expect { phase == agents::Phase.completed; state.spent == 3; state.discarded == 1; }
    }

    scenario workspace-no-repair {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 2} }
        step start("r", "Find files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step discard(attempt(1, 1), 7, 4) refused(repair-limit);
        expect { state.stage == ModelStage.settled; state.discarded == 0; }
    }

    /// A person who approves each change can also approve a delete.
    scenario delete-asks {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.ask, maxTurns: 3,
            served: workspaceTools(WorkspaceAccess.ask, Role.coder),
        } }
        step start("r", "Undo the new file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { contains(modelRequest.tools, agents::Tool.delete_file); len(modelRequest.tools) == 10; };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.delete_file(agents::DeleteFile {path: "../new.toml"})), 7, 4) refused(invalid-call);
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.delete_file(agents::DeleteFile {path: "new.toml"})), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.delete_file, resultOf("deleted"), 7, 6);
        step workspaceCounts() expect { result[6].tool == agents::Tool.delete_file; result[6].dispatched == 1; result[6].failed == 0; };
        expect { phase == agents::Phase.waitingModel; agents::workspaceIds(parts.agent.history) == ["c1"]; }
    }

    /// The app runs no checks, so it offers the model no tool for one.
    scenario checks-not-offered {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.ask, maxTurns: 3,
            served: workspaceTools(WorkspaceAccess.ask, Role.coder),
        } }
        step start("r", "Test the change.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { !contains(modelRequest.tools, agents::Tool.run_check); };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.run_check(agents::RunCheck {task: agents::CheckTask.test})), 7, 4) refused(tool-denied);
        expect { state.workspacePending == null; }
    }

    /// A caller that names run_check still gets it. The result is the command
    /// for a person, and the turn goes on.
    scenario check-hands-over {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 3,
            allowedWorkspace: [agents::Tool.read_file, agents::Tool.run_check],
        } }
        step start("r", "Test the change.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { modelRequest.tools == [agents::Tool.read_file, agents::Tool.run_check]; };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.run_check(agents::RunCheck {task: agents::CheckTask.test})), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.run_check, agents::WorkspaceResult {
            ok: false, output: "The app runs no checks. Run this yourself: task test",
        }, 7, 6);
        step workspaceCounts() expect { result[5].tool == agents::Tool.run_check; result[5].failed == 1; };
        expect { phase == agents::Phase.waitingModel; agents::workspaceIds(parts.agent.history) == ["c1"]; }
    }

    /// A new folder needs a person like every other change of this kind.
    #[cases([
        {name: "asked", params: {workspace: WorkspaceAccess.ask}},
        {name: "alone", params: {workspace: WorkspaceAccess.write}},
        {name: "reading", params: {workspace: WorkspaceAccess.read}},
    ])]
    scenario folder-needs-a-person {
        given { params: {
            needs: workspacePolicy(Role.coder), maxTurns: 3, served: workspaceTools(WorkspaceAccess.ask, Role.coder),
        } }
        step start("r", "Start the guide.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        expect { all(askedTools(), |t| contains(modelRequest.tools, t) == (params.workspace == WorkspaceAccess.ask)); }
    }

    /// Without a person to ask, no agent deletes anything.
    scenario delete-needs-a-person {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 3,
            served: workspaceTools(WorkspaceAccess.ask, Role.coder),
        } }
        step start("r", "Undo the new file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { !contains(modelRequest.tools, agents::Tool.delete_file); };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.delete_file(agents::DeleteFile {path: "new.toml"})), 7, 4) refused(tool-denied);
        expect { state.workspacePending == null; }
    }

    /// A gateway from before delete_file refuses a request that names it or a
    /// later tool.
    scenario older-gateway {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.ask, maxTurns: 3} }
        step start("r", "Undo the new file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect {
            modelRequest.tools == [
                agents::Tool.list_files, agents::Tool.read_file, agents::Tool.search, agents::Tool.edit_file, agents::Tool.write_file,
            ];
        };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.delete_file(agents::DeleteFile {path: "new.toml"})), 7, 4) refused(tool-denied);
        expect { state.workspacePending == null; }
    }

    /// A gateway that knows delete_file is not new enough for the later tools.
    scenario gateway-without-outline {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.ask, maxTurns: 3,
            served: [
                agents::Tool.list_files, agents::Tool.read_file, agents::Tool.search, agents::Tool.edit_file,
                agents::Tool.write_file, agents::Tool.run_check, agents::Tool.delete_file,
            ],
        } }
        step start("r", "What is in the file?", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect {
            contains(modelRequest.tools, agents::Tool.delete_file);
            all([agents::Tool.outline, agents::Tool.create_folder, agents::Tool.delete_folder, agents::Tool.move_file], |t| !contains(modelRequest.tools, t));
        };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", outlineOf("src/main.rs")), 7, 4) refused(tool-denied);
        expect { state.workspacePending == null; }
    }

    /// Every role that may read gets the outline of a file.
    scenario outline-in-review {
        given { params: {
            needs: workspacePolicy(Role.reviewer), workspace: WorkspaceAccess.read, maxTurns: 3, served: agents::readTools(),
        } }
        step start("r", "What is in the file?", 1);
        step reserve("r", 1, workspaceOffers(Role.reviewer), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { modelRequest.tools == agents::readTools(); contains(modelRequest.tools, agents::Tool.outline); };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", outlineOf("../main.rs")), 7, 4) refused(invalid-call);
        step receiveWorkspace(workspaceReply(1, "c1", outlineOf("src/main.rs")), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.outline, resultOf("0-3  fn main()"), 7, 6);
        step workspaceCounts() expect { result[7].tool == agents::Tool.outline; result[7].dispatched == 1; result[7].failed == 0; };
        expect { phase == agents::Phase.waitingModel; agents::workspaceIds(parts.agent.history) == ["c1"]; }
    }

    scenario outline-beside-reads {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 3, served: agents::readTools(),
        } }
        step start("r", "Compare the files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveReads(parallelReply(append(parallelCalls(), agents::WorkspaceCall {id: "outline", action: outlineOf("a/../b")})), 7, 4) refused(invalid-batch);
        step receiveReads(parallelReply(append(parallelCalls(), agents::WorkspaceCall {id: "outline", action: outlineOf("b")})), 7, 4);
        step measurements() expect { result.waitingTools == 3; };
    }

    scenario workspace-stop {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 2} }
        step start("r", "Write a file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 2));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.write_file(agents::WriteFile {path: "file", content: "value"})), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step cancel("r");
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.write_file, resultOf("written"), 7, 6) refused(not-sent);
        expect { state.workspacePending == null; state.stoppedWorkspace.call.id == "c1"; phase == agents::Phase.cancelled; }
    }

    /// A write without a receipt may have changed the file. Nothing repeats
    /// it, and only its own result lets the run go on.
    scenario workspace-lost-write {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 2, repairs: 1} }
        step start("r", "Write a file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 2));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.write_file(agents::WriteFile {path: "file", content: "value"})), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step missingWorkspace(attempt(1, 1), "c1");
        step sendWorkspace(attempt(1, 1), "c1", 7, 6) refused(not-prepared);
        step receiveWorkspace(workspaceReply(1, "c2", agents::WorkspaceAction.write_file(agents::WriteFile {path: "file", content: "value"})), 7, 6) refused(not-settled);
        step discard(attempt(1, 1), 7, 6) refused(not-settled);
        step reserve("r", 1, workspaceOffers(Role.coder), 6) refused(not-waiting);
        step reserve("r", 2, workspaceOffers(Role.coder), 6) refused(not-waiting);
        step expect { phase == agents::Phase.waitingTool; state.workspacePending.stage == ToolStage.uncertain; };
        step observeWorkspace(attempt(1, 1), "c2", agents::Tool.write_file, resultOf("written"), 7, 7) refused(wrong-call);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.read_file, resultOf("value"), 7, 7) refused(wrong-tool);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.write_file, resultOf("written"), 7, 7);
        step reserve("r", 2, workspaceOffers(Role.coder), 8);
        expect { state.workspacePending == null; turn == 2; state.spent == 2; }
    }

    scenario workspace-counts {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 3} }
        step start("r", "Count files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4);
        step workspaceCounts() expect {
            len(result) == 12; result[0].tool == agents::Tool.list_files;
            result[0].dispatched == 0; result[0].failed == 0;
        };
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step workspaceCounts() expect { result[0].dispatched == 1; result[0].failed == 0; };
        step observeWorkspace(attempt(1, 1), "wrong", agents::Tool.list_files, resultOf("file"), 7, 6) refused(wrong-call);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.read_file, resultOf("file"), 7, 6) refused(wrong-tool);
        step workspaceCounts() expect { result[0].dispatched == 1; result[0].failed == 0; };
        step missingWorkspace(attempt(1, 1), "c1");
        step workspaceCounts() expect { result[0].dispatched == 1; result[0].failed == 0; };
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 7);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("file"), 7, 7) refused(not-sent);
        step workspaceCounts() expect { result[0].dispatched == 1; result[0].failed == 0; };
        step reserve("r", 2, workspaceOffers(Role.coder), 8);
        step sendModel(attempt(2, 2), 7, 9);
        step settle(charge(attempt(2, 2), Route.primary, 3));
        step receiveWorkspace(workspaceReply(2, "c2", listRoot()), 7, 10);
        step sendWorkspace(attempt(2, 2), "c2", 7, 11);
        step observeWorkspace(attempt(2, 2), "c2", agents::Tool.list_files,
            agents::WorkspaceResult {ok: false, output: "no"}, 7, 12);
        step observeWorkspace(attempt(2, 2), "c2", agents::Tool.list_files,
            agents::WorkspaceResult {ok: false, output: "no"}, 7, 12) refused(not-sent);
        step workspaceCounts() expect { result[0].dispatched == 2; result[0].failed == 1; };
    }

    scenario workspace-counts-cancelled {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 2} }
        step start("r", "Write a file.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 2));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.write_file(agents::WriteFile {path: "file", content: "value"})), 7, 4);
        step workspaceCounts() expect { result[4].tool == agents::Tool.write_file; result[4].dispatched == 0; result[4].failed == 0; };
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step workspaceCounts() expect { result[4].dispatched == 1; result[4].failed == 0; };
        step cancel("r");
        step workspaceCounts() expect { result[4].dispatched == 1; result[4].failed == 0; };
    }

    /// Each call of a grouped read counts on its own, like a single call.
    scenario workspace-counts-grouped {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 3} }
        step start("r", "Inspect files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receiveReads(parallelReply(parallelCalls()), 7, 4);
        step workspaceCounts() expect { all(result, |count| count.dispatched == 0 && count.failed == 0); };
        step sendReads(attempt(1, 1), parallelCalls(), 7, 5);
        step workspaceCounts() expect {
            result[0].dispatched == 1; result[1].tool == agents::Tool.read_file; result[1].dispatched == 1;
            sum(map(result, |count| count.dispatched)) == 2; all(result, |count| count.failed == 0);
        };
        step missingReads(attempt(1, 1));
        step workspaceCounts() expect { sum(map(result, |count| count.dispatched)) == 2; };
        step observeReads(attempt(1, 1), parallelResults(), 7, 6);
        step observeReads(attempt(1, 1), parallelResults(), 7, 6) refused(not-sent);
        step workspaceCounts() expect {
            result[0].dispatched == 1; result[0].failed == 0; result[1].dispatched == 1; result[1].failed == 1;
            sum(map(result, |count| count.dispatched)) == 2;
        };
    }

    scenario workspace-counts-grouped-cancelled {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 3} }
        step start("r", "Inspect files.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 3));
        step receiveReads(parallelReply(parallelCalls()), 7, 4);
        step sendReads(attempt(1, 1), parallelCalls(), 7, 5);
        step cancel("r");
        step workspaceCounts() expect {
            result[0].dispatched == 1; result[1].dispatched == 1;
            sum(map(result, |count| count.dispatched)) == 2; all(result, |count| count.failed == 0);
        };
    }

    scenario worker-turn-limit {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read,
            allowedWorkspace: [agents::Tool.read_file], maxTurns: 2,
        } }
        step start("r", "Read then stop.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.read_file(agents::ReadFile {path: "file", offset: 0, limit: 1})), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.read_file, resultOf("ok"), 7, 6);
        step expect { turn == 2; phase == agents::Phase.waitingModel; reserved == 0; };
        step reserve("r", 2, workspaceOffers(Role.coder), 7);
        step sendModel(attempt(2, 2), 7, 8) expect { modelRequest.tools == [agents::Tool.read_file]; };
        step settle(charge(attempt(2, 2), Route.primary, 1));
        step receiveWorkspace(workspaceReply(2, "c2", agents::WorkspaceAction.read_file(agents::ReadFile {path: "file", offset: 1, limit: 1})), 7, 9);
        step sendWorkspace(attempt(2, 2), "c2", 7, 10);
        step observeWorkspace(attempt(2, 2), "c2", agents::Tool.read_file, resultOf("ok"), 7, 11);
        step reserve("r", 3, workspaceOffers(Role.coder), 12) refused(turn-limit);
        expect {
            state.reservation == null; reserved == 0; state.attempts == 2; state.spent == 2;
            modelRequest == null; phase == agents::Phase.waitingModel; turn == 3;
        }
    }

    /// A discarded reply uses one of the calls of a task.
    scenario worker-pays-a-discarded-reply {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read,
            allowedWorkspace: [agents::Tool.read_file], maxTurns: 2, repairs: 3,
        } }
        step start("r", "Read then stop.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step discard(attempt(1, 1), 7, 4) expect { turn == 1; modelCall == 2; };
        step reserve("r", 1, workspaceOffers(Role.coder), 5);
        step sendModel(attempt(1, 2), 7, 6);
        step settle(charge(attempt(1, 2), Route.primary, 1));
        step discard(attempt(1, 2), 7, 7);
        step reserve("r", 1, workspaceOffers(Role.coder), 8) refused(turn-limit);
        expect { state.reservation == null; reserved == 0; state.attempts == 2; state.spent == 2; }
    }

    scenario worker-finishes-in-its-last-turn {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read,
            allowedWorkspace: [agents::Tool.read_file], maxTurns: 2,
        } }
        step start("r", "Read then stop.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", agents::WorkspaceAction.read_file(agents::ReadFile {path: "file", offset: 0, limit: 1})), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.read_file, resultOf("ok"), 7, 6);
        step reserve("r", 2, workspaceOffers(Role.coder), 7);
        step sendModel(attempt(2, 2), 7, 8);
        step settle(charge(attempt(2, 2), Route.primary, 1));
        step receive(answer(attempt(2, 2), "Task completed"), 7, 9);
        expect { phase == agents::Phase.completed; turn == 2; state.spent == 2; reserved == 0; }
    }

    scenario worker-empty-first-turn {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read,
            allowedWorkspace: [], maxTurns: 2,
        } }
        step start("r", "Answer with no tools.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        expect { reserved == 4; state.reservation != null; }
    }

    scenario finish-only-first-turn {
        given { params: {needs: workspacePolicy(Role.coder), maxTurns: 1} }
        step start("r", "Just answer.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receive(answer(attempt(1, 1), "Done."), 7, 4);
        expect { phase == agents::Phase.completed; answer == "Done."; state.spent == 1; reserved == 0; }
    }

    scenario no-reviewer-write {
        given { params: {needs: workspacePolicy(Role.reviewer), workspace: WorkspaceAccess.write, maxTurns: 2} }
        step start("r", "Write a file.", 1) refused(invalid-grant);
        expect { !active; state.spent == 0; }
    }

    scenario no-support-workspace {
        given { params: {needs: testPolicy(), workspace: WorkspaceAccess.read, maxTurns: 2} }
        step start("r", "Read a file.", 1) refused(invalid-grant);
        expect { !active; state.spent == 0; }
    }

    scenario no-mixed-workspace-grants {
        given { params: {
            needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.write, maxTurns: 2,
            grants: [Grant {
                actor: Actor {tenant: 8, role: Role.coder}, revision: 7, resource: Read.issue(42),
                destination: Destination.issues, expires: 49,
            }],
        } }
        step start("r", "Use both.", 1) refused(invalid-grant);
        expect { !active; state.spent == 0; }
    }

    scenario workspace-disabled {
        given { params: {needs: testPolicy(), grants: [issueGrant(7)], maxTurns: 2} }
        step start("r", "Read issue 42.", 1);
        step reserve("r", 1, routes(), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step expect { modelRequest.tools == [agents::Tool.issueStatus]; };
        step settle(charge(attempt(1, 1), Route.primary, 1));
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4) refused(tool-denied);
        step receive(proposal(attempt(1, 1), "c1", Read.issue(42)), 7, 4);
        expect { state.workspacePending == null; state.pending.call.id == "c1"; phase == agents::Phase.waitingTool; }
    }
}

extend system NativeSession {
    scenario token-usage-settled {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 4} }
        step start("r", "Measure usage.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step tokenUsage() expect {
            result.input == 0; result.output == 0; result.settled == 0;
            result.pending == true; result.uncertain == false;
            result.input >= 0; result.output >= 0; result.settled >= 0;
        };
        step settle(Charge {id: attempt(1, 1), route: Route.primary, input: -1, output: 100, units: 1}) refused(invalid-usage);
        step tokenUsage() expect {
            result.input == 0; result.output == 0; result.settled == 0;
            result.pending == true; result.uncertain == false;
        };
        step settle(charge(attempt(1, 1), Route.primary, 0));
        step tokenUsage() expect {
            result.input == 700; result.output == 100; result.settled == 1;
            result.pending == false; result.uncertain == false;
            result.input >= 0; result.output >= 0; result.settled >= 0;
        };
        step expect { phase == agents::Phase.waitingModel; state.stage == ModelStage.settled; };
    }

    scenario token-usage-cancel {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 2} }
        step start("r", "Cancel after send.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step tokenUsage() expect {
            result.input == 0; result.output == 0; result.settled == 0;
            result.pending == true; result.uncertain == false;
        };
        step cancel("r");
        step tokenUsage() expect {
            result.input == 0; result.output == 0; result.settled == 0;
            result.pending == false; result.uncertain == true;
            result.input >= 0; result.output >= 0; result.settled >= 0;
        };
    }

    scenario token-usage-totals {
        given { params: {needs: workspacePolicy(Role.coder), workspace: WorkspaceAccess.read, maxTurns: 3} }
        step start("r", "Two measured turns.", 1);
        step reserve("r", 1, workspaceOffers(Role.coder), 2);
        step sendModel(attempt(1, 1), 7, 3);
        step settle(charge(attempt(1, 1), Route.primary, 0));
        step receiveWorkspace(workspaceReply(1, "c1", listRoot()), 7, 4);
        step sendWorkspace(attempt(1, 1), "c1", 7, 5);
        step observeWorkspace(attempt(1, 1), "c1", agents::Tool.list_files, resultOf("ok"), 7, 6);
        step reserve("r", 2, workspaceOffers(Role.coder), 7);
        step sendModel(attempt(2, 2), 7, 8);
        step tokenUsage() expect {
            result.input == 700; result.output == 100; result.settled == 1;
            result.pending == true; result.uncertain == false;
        };
        step settle(charge(attempt(2, 2), Route.primary, 0));
        step tokenUsage() expect {
            result.input == 1400; result.output == 200; result.settled == 2;
            result.pending == false; result.uncertain == false;
            result.input >= 0; result.output >= 0; result.settled >= 0;
        };
    }
}
