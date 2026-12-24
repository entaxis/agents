systems 2

package coding;

use runtime;
use agentic-sdk;

fn progressed(revision: runtime::Revision, mode: runtime::Mode) -> runtime::Status {
    runtime::Status {
        run: "r1", revision: revision, setup: runtime::codingSetup(), mode: mode, stage: runtime::Stage.ready,
        pending: runtime::ticketFor("r1", 1, runtime::Action.baseline), unresolved: null,
        metrics: agentic-sdk::RunMetrics {phase: agentic-sdk::AgentRunPhase.waitingModel, modelTurns: 1, toolReplies: 0, waitingTools: 0},
        change: null, checks: [], verified: false, answer: null,
    }
}

extend system Terminal {
    scenario cancelWhileRunning {
        step attach(progressed(2, runtime::Mode.continuous));
        step press(Key.cancel);
        step attach(progressed(3, runtime::Mode.continuous));
        step attach(progressed(5, runtime::Mode.continuous));
        step expect { state.confirming; current == 5; };
        step press(Key.confirm);
        expect { state.intent == Intent.interrupt; frame.asked == 2; !state.confirming; }
    }

    /// A single step accepts no interrupt. The run takes a cancel at the revision on the screen.
    scenario cancelDuringSingleStep {
        step attach(progressed(2, runtime::Mode.single));
        step press(Key.cancel);
        step expect { state.confirming; frame.asked == 2; };
        step press(Key.confirm);
        expect { state.intent == Intent.cancel; frame.revision == 2; }
    }

    scenario cancelFromChatWhileRunning {
        step attach(progressed(2, runtime::Mode.continuous));
        step press(Key.chat);
        step insert("/cancel");
        step attach(progressed(4, runtime::Mode.continuous));
        step press(Key.enter);
        step expect { state.confirming; frame.asked == 4; len(state.replies) == 0; };
        step press(Key.escape);
        expect { !state.confirming; state.intent == Intent.idle; state.chat; }
    }

    scenario pausedPromptExpires {
        step attach(progressed(2, runtime::Mode.paused));
        step press(Key.cancel);
        step attach(progressed(4, runtime::Mode.paused));
        step expect { !state.confirming; };
        step press(Key.confirm);
        step expect { state.intent == Intent.idle; };
        step press(Key.cancel);
        step attach(progressed(5, runtime::Mode.continuous));
        step expect { !state.confirming; };
        step press(Key.cancel);
        step attach(progressed(6, runtime::Mode.paused));
        expect { !state.confirming; state.intent == Intent.idle; }
    }
}
