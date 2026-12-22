systems 2

package runtime;

use agents;

/// Shows everything a run holds, so that a comparison sees the state after each step.
extend system RecordedRun {
    query whole() -> Checkpoint? {
        checkpoint
    }
}

instance recorded { system: RecordedRun; }

/// A setup that this version does not support. Only the suite differs from `codingSetup`.
instance changed {
    system: RecordedRun;
    params: {
        setup: {
            revision: 1,
            role: "coder",
            workspace: "memory",
            backend: "recorded",
            profile: {
                model: "recorded/retry-v1",
                instructions: "Check the original rule. Propose a change. Check the same patch before reporting.",
                tools: ["proposePatch", "retryMatrix"],
                maxTurns: 4,
            },
            prompt: "Retry a 503 once. Never retry a 404.",
            suite: 2,
            candidate: "first503",
        },
    };
}
