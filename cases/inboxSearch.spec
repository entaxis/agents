systems 2

package inbound;

use agentic-sdk;

/// Every order of two mentions in one thread, two workers and two attempts, up to time 3.
/// The search also runs `exhaust`, although only the inbox owner may call it.
#[extends(agentic-sdk::MentionInbox)]
system MentionInbox {
    explore {
        actions: ["install", "receive", "claim", "finish", "exhaust", "revoke"];
        inputs: {
            install: {subscription: [{tenant: 8, app: "A1", installation: "I1", workspace: "T1", channel: "C1", member: "U1", revision: 7, capacity: 2, lease: 1, attempts: 2}]},
            receive: {tenant: [8], app: ["A1"], installation: ["I1"], revision: [7], message: [
                {event: "E1", workspace: "T1", channel: "C1", sender: "U1", origin: "member", timestamp: "10.200", thread: null, issue: 42},
                {event: "E2", workspace: "T1", channel: "C1", sender: "U1", origin: "member", timestamp: "11.001", thread: "10.200", issue: 42},
            ]},
            claim: {event: ["E1", "E2"], root: ["10.200"], revision: [7], worker: ["one", "two"], at: [0, 1, 2, 3]},
            finish: {event: ["E1", "E2"], worker: ["one", "two"], generation: [1, 2], revision: [7], at: [0, 1, 2, 3], status: ["open"]},
            exhaust: {event: ["E1", "E2"], worker: ["one", "two"], generation: [2], revision: [7], at: [2, 3]},
            revoke: {revision: [7]},
        };
    }

    property inbox-stays-valid {
        formula: "AG invariants";
    }

    property one-worker-per-thread {
        formula: "AG {len(let.active) <= 1}";
    }

    property a-mention-ends-once {
        formula: "AG ({contains(let.completed, \"E1\")} -> AG {contains(let.completed, \"E1\") && !contains(let.failed, \"E1\")})";
    }

    property thread-keeps-its-order {
        formula: "AG ({len(state.entries) == 2 && contains(let.terminal, state.entries[1].message.event)} -> {contains(let.terminal, state.entries[0].message.event)})";
    }

    property a-lost-worker-can-be-replaced {
        formula: "AG ({let.enabled && state.clock == 0 && len(state.claims) == 1} -> EF {len(let.completed) == 1 && state.expired == 1})";
    }

    property an-expired-lease-cannot-answer {
        formula: "AG ({len(state.results) == 0} -> AX {len(state.results) == 0 || state.clock < state.results[0].claim.expires})";
    }

    property revoked-stays-revoked {
        formula: "AG ({state.revoked} -> AG {state.revoked && len(state.claims) == 0})";
    }
}
