systems 2

package live;

use agentic-sdk;

fn smallQuote(context: Int) -> Quote {
    Quote {alias: "code", context: context, output: 8, ceiling: 1, revision: 1}
}

fn readOnce() -> agentic-sdk::SessionExchange {
    agentic-sdk::SessionExchange {
        call: agentic-sdk::Call.workspace(agentic-sdk::WorkspaceCall {
            id: "c1", action: agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "a", offset: 0, limit: 9}),
        }),
        reply: agentic-sdk::ToolReply.workspace(agentic-sdk::WorkspaceReport {
            tool: agentic-sdk::Tool.read_file, result: agentic-sdk::WorkspaceResult {ok: true, output: "text"},
        }),
    }
}

/// Request number `turn` of a prompt. The history needs one entry to count
/// as begun.
fn asked(turn: Int, tools: agentic-sdk::ToolGrants) -> agentic-sdk::ModelRequest {
    agentic-sdk::ModelRequest {
        run: "r", turn: turn, model: "code", instructions: "", prompt: "Look", tools: tools,
        history: if turn == 1 { [] } else { [readOnce()] },
    }
}

fn reading() -> agentic-sdk::ToolGrants { [agentic-sdk::Tool.read_file] }

fn noteField() -> List<Field> { [Field {name: "note", kind: Kind.text, required: true}] }

extend system ModelClient {
    scenario a-chat-reads-that-its-calls-run-out {
        step project(asked(1, reading()), smallQuote(1000), [], [], 1, 64, "") expect { result.prompt == "Look"; };
        step project(asked(56, reading()), smallQuote(1000), [], [], 56, 64, "") expect { result.prompt == "Look"; };
        step project(asked(57, reading()), smallQuote(1000), [], [], 57, 64, "") expect {
            result.prompt == "Look\n\n[Note: 8 model calls are left, this one included. The last one offers no tool.]";
        };
        step project(asked(63, reading()), smallQuote(1000), [], [], 63, 64, "") expect { result.prompt == noted("Look", [ending(2, 64, false)]); };
        step project(asked(64, []), smallQuote(1000), [], [], 64, 64, "") expect {
            result.prompt == "Look\n\n[Note: This is the last model call for this prompt, and it offers no tool."
                + " Answer now, as text: what you found, what you changed and what is left to do.]";
        };
    }

    /// A task ends with a finish. Each of its calls offers its tools.
    scenario a-task-reads-that-its-calls-run-out {
        step project(asked(56, reading()), smallQuote(1000), [], noteField(), 56, 64, "") expect { result.prompt == "Look"; };
        step project(asked(57, reading()), smallQuote(1000), [], noteField(), 57, 64, "") expect {
            result.prompt == "Look\n\n[Note: 8 model calls are left, this one included. Only finish counts in the last one.]";
        };
        step project(asked(64, reading()), smallQuote(1000), [], noteField(), 64, 64, "") expect {
            result.prompt == "Look\n\n[Note: This is the last model call for this task. The result of any other tool"
                + " can no longer be used, so only finish ends the task. Call finish now, and report what is done and what is not.]";
        };
    }

    /// Two replies before this one were refused, so turn 62 is call 64.
    scenario a-refused-reply-uses-a-call-of-a-task {
        step project(asked(62, reading()), smallQuote(1000), [], noteField(), 64, 64, "") expect { result.prompt == noted("Look", [ending(1, 64, true)]); };
    }

    scenario a-small-limit-only-names-the-last-call {
        step project(asked(6, reading()), smallQuote(1000), [], [], 6, 8, "") expect { result.prompt == "Look"; };
        step project(asked(7, reading()), smallQuote(1000), [], [], 7, 8, "") expect { result.prompt == noted("Look", [ending(2, 8, false)]); };
        step project(asked(1, reading()), smallQuote(1000), [], [], 1, 2, "") expect { result.prompt == "Look"; };
        step project(asked(2, []), smallQuote(1000), [], [], 2, 2, "") expect { result.prompt == noted("Look", [ending(1, 2, false)]); };
        step project(asked(1, []), smallQuote(1000), [], [], 1, 1, "") expect { result.prompt == "Look"; };
    }

    scenario a-refusal-comes-before-the-end {
        step project(asked(2, reading()), smallQuote(1000), [], [], 2, 64, "No.") expect { result.prompt == "Look\n\n[Note: No.]"; };
        step project(asked(2, []), smallQuote(1000), [], [], 2, 2, "No.") expect { result.prompt == noted("Look", ["No.", ending(1, 2, false)]); };
    }

    scenario an-earlier-answer-leaves-room {
        step project(asked(1, []), smallQuote(48), [{prompt: "a", answer: "0123456789"}, {prompt: "b", answer: "0123456789x"}], [], 1, 1, "") expect {
            result.previous[0].answer == "0123456789";
            result.previous[1].answer == "0123456789 [shortened to fit context]";
        };
    }
}
