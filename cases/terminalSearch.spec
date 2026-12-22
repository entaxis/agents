systems 2

package coding;

/// Every order of six saved states of one run, one foreign run and the review keys.
/// The search leaves the chat out. Its replies would grow without a useful end. `cases/terminal.spec` covers it.
extend system Terminal {
    explore {
        actions: ["attach", "press"];
        inputs: {
            attach: {snapshot: [
                {run: "r1", revision: 1, mode: "paused", stage: "ready", pending: {run: "r1", turn: 1, action: "baseline", call: "baseline", attempt: 1}, unresolved: null,
                    metrics: {phase: "waitingModel", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
                {run: "r1", revision: 2, mode: "single", stage: "ready", pending: {run: "r1", turn: 1, action: "baseline", call: "baseline", attempt: 1}, unresolved: null,
                    metrics: {phase: "waitingModel", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
                {run: "r1", revision: 2, mode: "continuous", stage: "ready", pending: {run: "r1", turn: 1, action: "baseline", call: "baseline", attempt: 1}, unresolved: null,
                    metrics: {phase: "waitingModel", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
                {run: "r1", revision: 3, mode: "continuous", stage: "ready", pending: {run: "r1", turn: 1, action: "baseline", call: "baseline", attempt: 1}, unresolved: null,
                    metrics: {phase: "waitingModel", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
                {run: "r1", revision: 3, mode: "paused", stage: "ready", pending: {run: "r1", turn: 1, action: "baseline", call: "baseline", attempt: 1}, unresolved: null,
                    metrics: {phase: "waitingModel", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
                {run: "r1", revision: 4, mode: "paused", stage: "ready", pending: null, unresolved: null,
                    metrics: {phase: "cancelled", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
                {run: "r2", revision: 4, mode: "paused", stage: "ready", pending: {run: "r1", turn: 1, action: "baseline", call: "baseline", attempt: 1}, unresolved: null,
                    metrics: {phase: "waitingModel", modelTurns: 1, toolReplies: 0, waitingTools: 0}, change: null, checks: [], verified: false, answer: null,
                    setup: {revision: 1, role: "coder", workspace: "memory", backend: "recorded", prompt: "Retry a 503 once. Never retry a 404.", suite: 1, candidate: "first503",
                    profile: {model: "recorded/retry-v1", instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                        tools: ["proposePatch", "retryMatrix"], maxTurns: 4}}},
            ]},
            press: {key: ["enter", "step", "inspect", "cancel", "confirm", "escape", "quit"]},
        };
    }

    property terminal-stays-valid {
        formula: "AG invariants";
    }

    property a-paused-confirmation-names-the-revision-on-screen {
        formula: "AG {(!state.confirming || !let.paused || state.asked == let.current) && (state.intent != \"cancel\" || state.asked == let.current && !let.running)}";
    }

    property an-open-question-outlives-only-automatic-progress {
        formula: "AG {!state.confirming || state.asked == let.current || state.snapshot.mode == \"continuous\"}";
    }

    property nothing-is-cancelled-without-a-question {
        formula: "AG ({!state.confirming && state.intent != \"cancel\" && state.intent != \"interrupt\"} -> AX {state.intent != \"cancel\" && state.intent != \"interrupt\"})";
    }

    property a-running-run-is-interrupted-from-what-was-seen {
        formula: "AG {state.intent != \"interrupt\" || state.asked > 0 && state.asked <= let.current}";
    }

    property an-interrupt-goes-only-to-a-run-that-accepts-it {
        formula: "AG {state.intent != \"interrupt\" || state.snapshot.mode == \"continuous\"}";
    }

    property an-ended-run-gets-no-command {
        formula: "AG {state.snapshot == null || let.active || !state.confirming && (state.intent == \"idle\" || state.intent == \"detach\")}";
    }

    property the-screen-never-goes-back {
        formula: "AG ({let.current == 2} -> AG {let.current >= 2}) && AG ({let.current == 3} -> AG {let.current >= 3}) && AG ({let.current == 4} -> AG {let.current == 4})";
    }

    property only-the-chosen-run-is-shown {
        formula: "AG {state.snapshot == null || state.snapshot.run == \"r1\"}";
    }

    property the-user-can-always-leave {
        formula: "AG EF {state.intent == \"detach\"}";
    }

    property a-paused-run-can-be-cancelled {
        formula: "EF {state.intent == \"cancel\"}";
    }

    property a-running-run-can-be-interrupted-later {
        formula: "EF {state.intent == \"interrupt\" && state.asked == 2 && let.current == 3}";
    }

    property a-run-can-be-resumed {
        formula: "EF {state.intent == \"resume\"} && EF {state.intent == \"step\"} && EF {state.intent == \"start\"}";
    }
}
