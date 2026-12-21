systems 2

package agents;

enum Phase { idle, waitingModel, waitingTool, completed, failed, cancelled }

struct Call {
    tool: String;
    input: String;
}

struct Exchange {
    call: Call;
    output: String;
}

struct ModelRequest {
    run: String;
    turn: Int;
    model: String;
    instructions: String;
    prompt: String;
    tools: List<String>;
    history: List<Exchange>;
}

struct ToolRequest {
    run: String;
    turn: Int;
    call: Call;
}

enum Dispatch { none, model(ModelRequest), tool(ToolRequest) }

system AgentSession {
    params {
        model: String = "default";
        instructions: String = "";
        tools: List<String> = [];
        maxTurns: Int = 4;
    }

    state {
        #[lifecycle]
        #[terminal(completed, failed, cancelled)]
        phase: Phase = Phase.idle;
        run: String? = null;
        prompt: String? = null;
        history: List<Exchange> = [];
        pending: Call? = null;
        answer: String? = null;
        error: String? = null;
    }

    let active = state.phase == Phase.waitingModel || state.phase == Phase.waitingTool;
    let currentTurn = len(state.history) + 1;
    // A tool call always needs another model turn to consume its result.
    let nextRequest = if state.phase == Phase.waitingModel {
        Dispatch.model(ModelRequest {
            run: state.run,
            turn: currentTurn,
            model: params.model,
            instructions: params.instructions,
            prompt: state.prompt,
            tools: if currentTurn < params.maxTurns { params.tools } else { [] },
            history: state.history,
        })
    } else if state.phase == Phase.waitingTool {
        Dispatch.tool(ToolRequest {run: state.run, turn: currentTurn, call: state.pending})
    } else {
        Dispatch.none
    };

    invariant (state.phase == Phase.idle) == (state.run == null);
    invariant (state.phase == Phase.idle) == (state.prompt == null);
    invariant (state.phase == Phase.waitingTool) == (state.pending != null);
    invariant (state.phase == Phase.completed) == (state.answer != null);
    invariant (state.phase == Phase.failed) == (state.error != null);
    invariant state.phase == Phase.idle || currentTurn <= params.maxTurns;
    invariant active == (nextRequest != Dispatch.none);
    invariant state.pending == null || contains(params.tools, state.pending.tool);

    operation start(run: String, prompt: String) {
        require state.phase == Phase.idle else already-started;
        require params.maxTurns > 0 else invalid-limit;
        require trim(params.model) != "" else invalid-model;
        require all(params.tools, |name| trim(name) != "" && trim(name) == name),
            len(set(params.tools)) == len(params.tools) else invalid-tools;
        require trim(run) != "", trim(prompt) != "" else invalid-start;
        update { phase: Phase.waitingModel, run: run, prompt: prompt };
    }

    operation requestTool(run: String, turn: Int, tool: String, arguments: String) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require contains(params.tools, tool) else tool-denied;
        require turn < params.maxTurns else turn-limit;
        update { phase: Phase.waitingTool, pending: Call {tool: tool, input: arguments} };
    }

    operation toolResult(run: String, turn: Int, tool: String, output: String) {
        require state.phase == Phase.waitingTool else not-waiting-tool;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require tool == state.pending.tool else wrong-tool;
        update {
            phase: Phase.waitingModel,
            history: append(state.history, Exchange {call: state.pending, output: output}),
            pending: null,
        };
    }

    operation finish(run: String, turn: Int, text: String) {
        require state.phase == Phase.waitingModel else not-waiting-model;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require trim(text) != "" else empty-answer;
        update { phase: Phase.completed, answer: text };
    }

    operation fail(run: String, turn: Int, phase: Phase, reason: String) {
        require active else inactive;
        require run == state.run else wrong-run;
        require turn == currentTurn else wrong-turn;
        require phase == state.phase else wrong-phase;
        require trim(reason) != "" else empty-reason;
        update { phase: Phase.failed, pending: null, error: reason };
    }

    operation cancel(run: String) {
        require active else inactive;
        require run == state.run else wrong-run;
        update { phase: Phase.cancelled, pending: null };
    }

    query dispatch() -> Dispatch { nextRequest }

    // Enumerate a two-turn run, including foreign and late replies.
    explore {
        inputs: {
            start: {run: ["r"], prompt: ["question"]},
            requestTool: {run: ["r", "other"], turn: [1, 2], tool: ["lookup", "delete"], arguments: ["42"]},
            toolResult: {run: ["r", "other"], turn: [1, 2], tool: ["lookup", "delete"], output: ["ok"]},
            finish: {run: ["r", "other"], turn: [1, 2], text: ["done"]},
            fail: {run: ["r"], turn: [1, 2], reason: ["offline"]},
            cancel: {run: ["r", "other"]},
        };
    }

    property can-finish {
        params: {tools: ["lookup"], maxTurns: 2};
        formula: "AG ({let.active} -> EF {state.phase == \"completed\"})";
    }

    property cannot-reopen {
        params: {tools: ["lookup"], maxTurns: 2};
        formula: "AG ({state.phase == \"completed\" || state.phase == \"failed\" || state.phase == \"cancelled\"} -> AG {!let.active})";
    }

    property tool-needs-another-turn {
        params: {tools: ["lookup"], maxTurns: 2};
        formula: "AG ({state.phase == \"waitingTool\"} -> {let.currentTurn < params.maxTurns})";
    }

    variant lookup { params: {tools: ["lookup"]}; }

    scenario invalid-start {
        step start(" ", "question") refused(invalid-start);
        step start("r", " ") refused(invalid-start);
        step cancel("r") refused(inactive);
        step fail("r", 1, Phase.waitingModel, "offline") refused(inactive);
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

    scenario invalid-tool-name {
        given { params: {tools: ["lookup", " "]} }
        step start("r", "question") refused(invalid-tools);
        expect { state.phase == Phase.idle; }
    }

    scenario duplicate-tool {
        given { params: {tools: ["lookup", "lookup"]} }
        step start("r", "question") refused(invalid-tools);
        expect { state.phase == Phase.idle; }
    }

    scenario answer-without-tools {
        step start("r", "What is 2 + 2?");
        step start("other", "Replace the prompt.") refused(already-started);
        step requestTool("r", 1, "lookup", "2 + 2") refused(tool-denied);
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
        given { params: {model: "direct", instructions: "Answer briefly.", tools: ["lookup"], maxTurns: 1} }
        step start("r", "Question");
        step expect {
            nextRequest == Dispatch.model(ModelRequest {
                run: "r", turn: 1, model: "direct", instructions: "Answer briefly.",
                prompt: "Question", tools: [], history: [],
            });
        };
        step requestTool("r", 1, "lookup", "42") refused(turn-limit);
        step finish("r", 1, "Done.");
        expect { state.phase == Phase.completed; len(state.history) == 0; }
    }

    #[variant(lookup)]
    scenario resume {
        step start("r", "Find the order.");
        step requestTool("r", 1, "lookup", "42");
        step expect {
            nextRequest == Dispatch.tool(ToolRequest {
                run: "r", turn: 1, call: Call {tool: "lookup", input: "42"},
            });
        };
        step toolResult("r", 1, "lookup", "shipped");
        step toolResult("r", 1, "lookup", "duplicate") refused(not-waiting-tool);
        step expect {
            nextRequest == Dispatch.model(ModelRequest {
                run: "r", turn: 2, model: "default", instructions: "", prompt: "Find the order.",
                tools: ["lookup"],
                history: [Exchange {call: Call {tool: "lookup", input: "42"}, output: "shipped"}],
            });
        };
        step finish("r", 2, "Order 42 shipped.");
        expect { state.answer == "Order 42 shipped."; nextRequest == Dispatch.none; }
    }

    #[variant(lookup)]
    scenario reject-foreign-replies {
        step start("r", "Find the order.");
        step requestTool("other", 1, "lookup", "42") refused(wrong-run);
        step requestTool("r", 2, "lookup", "42") refused(wrong-turn);
        step requestTool("r", 1, "delete", "42") refused(tool-denied);
        step requestTool("r", 1, "lookup", "42");
        step requestTool("r", 1, "lookup", "43") refused(not-waiting-model);
        step finish("r", 1, "early") refused(not-waiting-model);
        step toolResult("other", 1, "lookup", "foreign") refused(wrong-run);
        step toolResult("r", 2, "lookup", "future") refused(wrong-turn);
        step toolResult("r", 1, "delete", "unrelated") refused(wrong-tool);
        expect {
            state.pending == Call {tool: "lookup", input: "42"};
            len(state.history) == 0;
        }
    }

    #[variant(lookup)]
    scenario same-tool-twice {
        step start("r", "Find two orders.");
        step requestTool("r", 1, "lookup", "42");
        step toolResult("r", 1, "lookup", "shipped");
        step requestTool("r", 2, "lookup", "43");
        step toolResult("r", 1, "lookup", "shipped") refused(wrong-turn);
        step toolResult("r", 2, "lookup", "pending");
        expect {
            currentTurn == 3;
            state.history == [
                Exchange {call: Call {tool: "lookup", input: "42"}, output: "shipped"},
                Exchange {call: Call {tool: "lookup", input: "43"}, output: "pending"},
            ];
        }
    }

    scenario last-turn {
        given { params: {tools: ["lookup"], maxTurns: 2} }
        step start("r", "Find the order.");
        step requestTool("r", 1, "lookup", "42");
        step toolResult("r", 1, "lookup", "pending");
        step expect {
            nextRequest == Dispatch.model(ModelRequest {
                run: "r", turn: 2, model: "default", instructions: "", prompt: "Find the order.",
                tools: [], history: state.history,
            });
        };
        step requestTool("r", 2, "lookup", "43") refused(turn-limit);
        step finish("r", 2, "Pending.");
        expect { state.phase == Phase.completed; currentTurn == 2; }
    }

    scenario model-failure {
        step start("r", "Question");
        step fail("other", 1, Phase.waitingModel, "offline") refused(wrong-run);
        step fail("r", 2, Phase.waitingModel, "offline") refused(wrong-turn);
        step fail("r", 1, Phase.waitingModel, " ") refused(empty-reason);
        step fail("r", 1, Phase.waitingModel, "offline");
        step start("r", "retry") refused(already-started);
        expect { state.phase == Phase.failed; state.error == "offline"; }
    }

    #[variant(lookup)]
    scenario tool-failure {
        step start("r", "Question");
        step requestTool("r", 1, "lookup", "42");
        step fail("r", 1, Phase.waitingModel, "late failure") refused(wrong-phase);
        step fail("r", 1, Phase.waitingTool, "offline");
        step toolResult("r", 1, "lookup", "late") refused(not-waiting-tool);
        expect { state.error == "offline"; state.pending == null; len(state.history) == 0; }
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
        step requestTool("r", 1, "lookup", "42");
        step cancel("r");
        step toolResult("r", 1, "lookup", "late") refused(not-waiting-tool);
        expect { state.phase == Phase.cancelled; state.pending == null; nextRequest == Dispatch.none; }
    }
}
