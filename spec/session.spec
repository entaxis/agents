systems 2

package agents;

type RunId = String;
type Turn = Int;
type ModelName = String;
type Instructions = String;
type Prompt = String;
type Answer = String;
type ToolGrants = List<Tool>;

enum Phase { idle, waitingModel, waitingTool, completed, failed, cancelled }

enum Failure { unavailable, timeout, invalidOutput, denied }

struct AgentProfile {
    model: ModelName;
    instructions: Instructions;
    tools: ToolGrants;
    maxTurns: Turn;
}

struct Exchange {
    call: Call;
    reply: ToolReply;
}

struct SessionState {
    phase: Phase;
    run: RunId?;
    prompt: Prompt?;
    history: List<Exchange>;
    checks: List<CheckReceipt>;
    pending: Call?;
    answer: Answer?;
    error: Failure?;
}

struct ModelRequest {
    run: RunId;
    turn: Turn;
    model: ModelName;
    instructions: Instructions;
    prompt: Prompt;
    tools: ToolGrants;
    history: List<Exchange>;
}

struct ToolRequest {
    run: RunId;
    turn: Turn;
    call: Call;
}

enum Dispatch { none, model(ModelRequest), tool(ToolRequest) }

system AgentSession {
    params {
        model: ModelName = "default";
        instructions: Instructions = "";
        tools: ToolGrants = [];
        maxTurns: Turn = 4;
    }

    state {
        #[lifecycle]
        #[terminal(completed, failed, cancelled)]
        phase: Phase = Phase.idle;
        run: RunId? = null;
        prompt: Prompt? = null;
        history: List<Exchange> = [];
        checks: List<CheckReceipt> = [];
        pending: Call? = null;
        answer: Answer? = null;
        error: Failure? = null;
    }

    let profile = AgentProfile {
        model: params.model,
        instructions: params.instructions,
        tools: params.tools,
        maxTurns: params.maxTurns,
    };
    let active = state.phase == Phase.waitingModel || state.phase == Phase.waitingTool;
    let currentTurn = len(state.history) + 1;
    // A tool call always needs another model turn to consume its result.
    let nextRequest = if state.phase == Phase.waitingModel {
        Dispatch.model(ModelRequest {
            run: state.run,
            turn: currentTurn,
            model: profile.model,
            instructions: profile.instructions,
            prompt: state.prompt,
            tools: if currentTurn < profile.maxTurns { profile.tools } else { [] },
            history: state.history,
        })
    } else if state.phase == Phase.waitingTool {
        Dispatch.tool(ToolRequest {run: state.run, turn: currentTurn, call: state.pending})
    } else {
        Dispatch.none
    };

    invariant type_problems(SessionState {
        phase: state.phase, run: state.run, prompt: state.prompt, history: state.history,
        checks: state.checks, pending: state.pending, answer: state.answer, error: state.error,
    }, SessionState) == [];
    invariant (state.phase == Phase.idle) == (state.run == null);
    invariant (state.phase == Phase.idle) == (state.prompt == null);
    invariant (state.phase == Phase.waitingTool) == (state.pending != null);
    invariant (state.phase == Phase.completed) == (state.answer != null);
    invariant (state.phase == Phase.failed) == (state.error != null);
    invariant state.phase == Phase.idle || currentTurn <= params.maxTurns;
    invariant active == (nextRequest != Dispatch.none);
    invariant state.pending == null || match state.pending {
        Call.reads(calls) => readBatch(calls) && all(calls, |c| contains(params.tools, workspaceTool(c.action))),
        _ => contains(params.tools, requested(state.pending)),
    };
    invariant len(set(map(state.checks, |item| item.invocation.turn))) == len(state.checks);
    invariant len(state.checks) == len(filter(state.history, |entry| requested(entry.call) == Tool.retryMatrix));
    invariant all(state.checks, |item| item.invocation.run == state.run && item.invocation.turn > 0
        && item.invocation.turn < currentTurn && validReceipt(item)
        && state.history[item.invocation.turn - 1] == Exchange {
            call: Call.retryMatrix(item.invocation), reply: ToolReply.retryMatrix(grade(item.results)),
        });
    invariant all(state.history, |entry| match entry.call {
        Call.reads(calls) => match entry.reply {
            ToolReply.reads(items) => matchingReads(calls, items),
            _ => false,
        },
        _ => requested(entry.call) == answered(entry.reply),
    });

    operation start(run: RunId, prompt: Prompt) {
        require state.phase == Phase.idle else already-started;
        require type_problems(profile, AgentProfile) == [] else invalid-profile;
        require params.maxTurns > 0 else invalid-limit;
        require trim(params.model) != "" else invalid-model;
        require len(set(params.tools)) == len(params.tools) else invalid-tools;
        require trim(run) != "", trim(prompt) != "" else invalid-start;
        update { phase: Phase.waitingModel, run: run, prompt: prompt };
    }

    operation finish(run: RunId, turn: Turn, text: Answer) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require trim(text) != "" else empty-answer;
        update { phase: Phase.completed, answer: text };
    }

    operation fail(run: RunId, turn: Turn, phase: Phase, reason: Failure) {
        require active else inactive;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require phase == state.phase else wrong-phase;
        update { phase: Phase.failed, pending: null, error: reason };
    }

    operation cancel(run: RunId) {
        require active else inactive;
        require run == state.run else wrong-run;
        update { phase: Phase.cancelled, pending: null };
    }

    query dispatch() -> Dispatch { nextRequest }

    // Enumerate a two-turn run, including foreign and late replies.
    explore {
        inputs: {
            start: {run: ["r"], prompt: ["question"]},
            // The input language cannot construct tagged payloads. Exercise
            // empty lists here and complete typed batches in workspace.spec.
            requestReads: {run: ["r", "other"], turn: [1, 2], calls: [[]]},
            reportReads: {run: ["r", "other"], turn: [1, 2], observations: [[]]},
            requestListFiles: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "."}]},
            requestReadFile: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file", offset: 0, limit: 1}]},
            requestSearch: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: ".", query: "term"}]},
            requestEditFile: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file", before: "a", after: "b"}]},
            requestWriteFile: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file", content: "value"}]},
            requestRunCheck: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{task: "test"}]},
            requestDeleteFile: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file"}]},
            requestOutline: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file"}]},
            requestCreateFolder: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file"}]},
            requestDeleteFolder: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file"}]},
            requestMoveFile: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{path: "file", to: "other"}]},
            requestDelegate: {run: ["r", "other"], turn: [1, 2], id: ["c1"], details: [{tasks: [{title: "Part", instruction: "Read."}]}]},
            reportWorkspace: {run: ["r", "other"], turn: [1, 2], id: ["c1", "other"], report: [{
                tool: "list_files", result: {ok: true, output: "file"},
            }]},
            requestLookup: {run: ["r", "other"], turn: [1, 2], order: [42]},
            reportLookup: {run: ["r", "other"], turn: [1, 2]},
            requestPatch: {run: ["r", "other"], turn: [1, 2], change: [{file: "f", before: "a", after: "b"}]},
            reportPatch: {run: ["r", "other"], turn: [1, 2], patch: [{id: "p"}]},
            requestChecks: {run: ["r", "other"], turn: [1, 2], patch: [{id: "p"}], rule: ["first503"]},
            reportChecks: {receipt: [{
                invocation: {run: "r", turn: 1, call: "sha256:218b439c1f247e25a1cdba9c67f7b3abfc15f8880bf01b52cea98c4d0e21990b", attempt: 1,
                    target: {patch: {id: "p"}, rule: "first503", base: {sha256: "sha256:6b5bad57ebda898dafb47bf35d219c8c54bb53e108610bd06c7533e93cbb6975"},
                        content: {sha256: "sha256:ba4b35614f95ce2c11159a4920fecea04d3ea1ae6d3b73f05016201ad4e87e3b"}, suite: 1}},
                results: {first503: "retry", second503: "stop", first404: "stop"},
            }]},
            requestIssue: {run: ["r", "other"], turn: [1, 2], issue: [42]},
            reportIssue: {run: ["r", "other"], turn: [1, 2]},
            finish: {run: ["r", "other"], turn: [1, 2], text: ["done"]},
            fail: {run: ["r"], turn: [1, 2]},
            cancel: {run: ["r", "other"]},
        };
    }

    property can-finish {
        params: {tools: [Tool.lookup], maxTurns: 2};
        formula: "AG ({let.active} -> EF {state.phase == \"completed\"})";
    }

    property cannot-reopen {
        params: {tools: [Tool.lookup], maxTurns: 2};
        formula: "AG ({state.phase == \"completed\" || state.phase == \"failed\" || state.phase == \"cancelled\"} -> AG {!let.active})";
    }

    property tool-needs-another-turn {
        params: {tools: [Tool.lookup], maxTurns: 2};
        formula: "AG ({state.phase == \"waitingTool\"} -> {let.currentTurn < params.maxTurns})";
    }

    property workspace-can-finish {
        params: {tools: [Tool.list_files], maxTurns: 2};
        formula: "EF {state.phase == \"waitingTool\"} && AG ({let.active} -> EF {state.phase == \"completed\"})";
    }

    variant lookup { params: {tools: [Tool.lookup]}; }

    scenario invalid-start {
        step start(" ", "question") refused(invalid-start);
        step start("r", " ") refused(invalid-start);
        step cancel("r") refused(inactive);
        step fail("r", 1, Phase.waitingModel, Failure.unavailable) refused(inactive);
        expect { state.phase == Phase.idle; nextRequest == Dispatch.none; }
    }

    scenario invalid-limit {
        given { params: {maxTurns: 0} }
        step start("r", "question") refused(invalid-limit);
        expect { state.phase == Phase.idle; }
    }

    scenario invalid-model {
        given { params: {model: " "} }
        step start("r", "question") refused(invalid-model);
        expect { state.phase == Phase.idle; }
    }

    scenario duplicate-tool {
        given { params: {tools: [Tool.lookup, Tool.lookup]} }
        step start("r", "question") refused(invalid-tools);
        expect { state.phase == Phase.idle; }
    }

    scenario answer-without-tools {
        step start("r", "What is 2 + 2?");
        step start("other", "Replace the prompt.") refused(already-started);
        step requestLookup("r", 1, 42) refused(tool-denied);
        step finish("other", 1, "four") refused(wrong-run);
        step finish("r", 2, "four") refused(wrong-turn);
        step finish("r", 1, " ") refused(empty-answer);
        step finish("r", 1, "four");
        step finish("r", 1, "five") refused(not-waiting-model);
        step cancel("r") refused(inactive);
        expect {
            state.phase == Phase.completed;
            state.prompt == "What is 2 + 2?";
            state.answer == "four";
            len(state.history) == 0;
        }
    }

    scenario single-turn {
        given { params: {model: "direct", instructions: "Answer briefly.", tools: [Tool.lookup], maxTurns: 1} }
        step start("r", "Question");
        step expect {
            nextRequest == Dispatch.model(ModelRequest {
                run: "r", turn: 1, model: "direct", instructions: "Answer briefly.",
                prompt: "Question", tools: [], history: [],
            });
        };
        step requestLookup("r", 1, 42) refused(turn-limit);
        step finish("r", 1, "Done.");
        expect { state.phase == Phase.completed; len(state.history) == 0; }
    }

    #[variant(lookup)]
    scenario resume {
        step start("r", "Find the order.");
        step requestLookup("r", 1, 42);
        step expect {
            nextRequest == Dispatch.tool(ToolRequest {
                run: "r", turn: 1, call: Call.lookup(42),
            });
        };
        step reportLookup("r", 1, OrderStatus.shipped);
        step reportLookup("r", 1, OrderStatus.shipped) refused(not-waiting-tool);
        step expect {
            nextRequest == Dispatch.model(ModelRequest {
                run: "r", turn: 2, model: "default", instructions: "", prompt: "Find the order.",
                tools: [Tool.lookup],
                history: [Exchange {call: Call.lookup(42), reply: ToolReply.lookup(OrderStatus.shipped)}],
            });
        };
        step finish("r", 2, "Order 42 shipped.");
        expect { state.answer == "Order 42 shipped."; nextRequest == Dispatch.none; }
    }

    #[variant(lookup)]
    scenario reject-foreign-replies {
        step start("r", "Find the order.");
        step requestLookup("other", 1, 42) refused(wrong-run);
        step requestLookup("r", 2, 42) refused(wrong-turn);
        step requestIssue("r", 1, 42) refused(tool-denied);
        step requestLookup("r", 1, 42);
        step requestLookup("r", 1, 43) refused(not-waiting-model);
        step finish("r", 1, "early") refused(not-waiting-model);
        step reportLookup("other", 1, OrderStatus.shipped) refused(wrong-run);
        step reportLookup("r", 2, OrderStatus.shipped) refused(wrong-turn);
        step reportIssue("r", 1, IssueStatus.closed) refused(wrong-tool);
        expect {
            state.pending == Call.lookup(42);
            len(state.history) == 0;
        }
    }

    #[variant(lookup)]
    scenario same-tool-twice {
        step start("r", "Find two orders.");
        step requestLookup("r", 1, 42);
        step reportLookup("r", 1, OrderStatus.shipped);
        step requestLookup("r", 2, 43);
        step reportLookup("r", 1, OrderStatus.shipped) refused(wrong-turn);
        step reportLookup("r", 2, OrderStatus.pending);
        expect {
            currentTurn == 3;
            state.history == [
                Exchange {call: Call.lookup(42), reply: ToolReply.lookup(OrderStatus.shipped)},
                Exchange {call: Call.lookup(43), reply: ToolReply.lookup(OrderStatus.pending)},
            ];
        }
    }

    scenario last-turn {
        given { params: {tools: [Tool.lookup], maxTurns: 2} }
        step start("r", "Find the order.");
        step requestLookup("r", 1, 42);
        step reportLookup("r", 1, OrderStatus.pending);
        step expect {
            nextRequest == Dispatch.model(ModelRequest {
                run: "r", turn: 2, model: "default", instructions: "", prompt: "Find the order.",
                tools: [], history: state.history,
            });
        };
        step requestLookup("r", 2, 43) refused(turn-limit);
        step finish("r", 2, "Pending.");
        expect { state.phase == Phase.completed; currentTurn == 2; }
    }

    scenario invalid-payload {
        given { params: {tools: [Tool.lookup, Tool.proposePatch]} }
        step start("r", "Suggest a patch.");
        step requestLookup("r", 1, 0) refused(invalid-call);
        step requestPatch("r", 1, Patch {file: "f", before: "a", after: "a"}) refused(invalid-call);
        step requestPatch("r", 1, Patch {file: "f", before: "a", after: "b"});
        step reportPatch("r", 1, PatchRef {id: " "}) refused(invalid-reply);
        step reportLookup("r", 1, OrderStatus.shipped) refused(wrong-tool);
        expect { state.phase == Phase.waitingTool; len(state.history) == 0; }
    }

    scenario model-failure {
        step start("r", "Question");
        step fail("other", 1, Phase.waitingModel, Failure.unavailable) refused(wrong-run);
        step fail("r", 2, Phase.waitingModel, Failure.unavailable) refused(wrong-turn);
        step fail("r", 1, Phase.waitingModel, Failure.unavailable);
        step start("r", "retry") refused(already-started);
        expect { state.phase == Phase.failed; state.error == Failure.unavailable; }
    }

    #[variant(lookup)]
    scenario tool-failure {
        step start("r", "Question");
        step requestLookup("r", 1, 42);
        step fail("r", 1, Phase.waitingModel, Failure.timeout) refused(wrong-phase);
        step fail("r", 1, Phase.waitingTool, Failure.unavailable);
        step reportLookup("r", 1, OrderStatus.shipped) refused(not-waiting-tool);
        expect { state.error == Failure.unavailable; state.pending == null; len(state.history) == 0; }
    }

    scenario cancel-model {
        step start("r", "Question");
        step cancel("other") refused(wrong-run);
        step cancel("r");
        step finish("r", 1, "late") refused(not-waiting-model);
        expect { state.phase == Phase.cancelled; nextRequest == Dispatch.none; }
    }

    #[variant(lookup)]
    scenario cancel-tool {
        step start("r", "Question");
        step requestLookup("r", 1, 42);
        step cancel("r");
        step reportLookup("r", 1, OrderStatus.shipped) refused(not-waiting-tool);
        expect { state.phase == Phase.cancelled; state.pending == null; nextRequest == Dispatch.none; }
    }
}
