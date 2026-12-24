systems 2

package runtime;

use agentic-sdk;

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

/// What can be wrong with a stored result.
enum Damage { intent, evidence, patch }

/// A run whose stored result can be damaged and repaired. No command of a real run does either.
#[extends(RecordedRun)]
system DamagedRun {
    operation damage(kind: Damage) {
        require state.observed != null else nothing-stored;
        update {
            observed: Observation {
                ticket: if kind == Damage.intent { ticketFor("other", turn, action) } else { state.observed.ticket },
                receipt: if kind == Damage.evidence { null } else { state.observed.receipt },
                change: state.observed.change,
                patch: if kind == Damage.patch { null } else { state.observed.patch },
                answer: state.observed.answer,
            },
        };
    }

    operation repair() {
        require state.observed != null else nothing-stored;
        update { observed: observe(ticket, params.setup, parts.agent.pending, verified) };
    }

    /// Each damaged result is refused and changes nothing. The repaired run finishes with the usual answer.
    scenario damagedResults {
        step start(7, "begin", 0, "r", "Retry a 503 once. Never retry a 404.", false);
        step repair() refused(nothing-stored);
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step damage(Damage.intent);
        step advance() refused(wrong-intent);
        step repair();
        step damage(Damage.evidence);
        step advance() refused(missing-check);
        step expect { revision == 6; len(parts.agent.checks) == 0; };
        step repair();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step damage(Damage.patch);
        step advance() refused(invalid-patch);
        step expect { revision == 12; };
        step repair();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance();
        step advance() refused(stopped);
        expect { revision == 22; verified; status.metrics.phase == agentic-sdk::AgentRunPhase.completed; status.answer == "Retry the first 503. Stop on a repeated 503 or a 404. Ready for review."; }
    }
}

instance damaged { system: DamagedRun; }
