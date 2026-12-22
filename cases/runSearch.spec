systems 2

package runtime;

use agents;

/// Every order of two owners, one resume, a cancel, an interrupt and lost results over a whole recorded run.
/// A decision names a revision from a short list. The states at every other revision must stay as they are.
/// Nobody reads back the staged patch. A result for another action must not settle it.
extend system RecordedRun {
    explore {
        actions: ["start", "resume", "cancel", "interrupt", "lost", "readBack", "advance"];
        inputs: {
            start: {owner: [7, 8], request: ["a"], expected: [0], run: ["r"], prompt: ["Retry a 503 once. Never retry a 404."], paused: [true, false]},
            resume: {owner: [7], request: ["b"], expected: [1, 3, 4, 10, 13, 16, 19, 22], single: [true, false]},
            cancel: {owner: [7], request: ["a", "c"], expected: [3, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 17, 18, 20, 21, 23, 24]},
            interrupt: {owner: [7], request: ["d"], since: [1, 5]},
            readBack: {call: [
                "sha256:d27e68cb55e652ab7a2f7cbe1c0a6c5e596edd0955aac57c975fa70c2e3c1379", "sha256:218b439c1f247e25a1cdba9c67f7b3abfc15f8880bf01b52cea98c4d0e21990b",
                "sha256:4337a3f49df3d1fd290067d357cb0526c3515f3ffb800d4216dc0a389e75d002", "sha256:1d13f0b22dd198c9fd379858836e614ed7c825447e84f0b7ff343c446b2a9095",
                "sha256:a46ea1347ced75d9903790396330159fba3d03f6dd9fb541b7e24d08840cc624", "sha256:bf7923f0b798410e89e27b4ae7d94134c16b344a2cef632d8f9da37c50605e6d",
            ]},
        };
    }

    property run-stays-valid {
        formula: "AG invariants";
    }

    property a-request-counts-once {
        formula: "AG {all([\"a\", \"b\", \"c\", \"d\"], |id| len(filter(state.events, |entry| entry.request == id)) <= 1)}";
    }

    property an-old-revision-changes-nothing {
        formula: "AG {all(state.events, |entry| (entry.kind != \"resumed\" || contains([2, 5, 11, 14, 17, 20, 23], entry.cursor)) && (entry.request != \"c\" || !contains([2, 3, 5, 11, 17, 20, 23], entry.cursor)))}";
    }

    property an-interrupt-never-overrides-a-decision {
        formula: "AG {all(state.events, |stop| stop.request != \"d\" || any([1, 5], |since| since < stop.cursor && all(state.events, |entry| entry.cursor <= since || entry.cursor >= stop.cursor || entry.kind == \"dispatched\" || entry.kind == \"received\" || entry.kind == \"applied\")))}";
    }

    property another-owner-has-no-say {
        formula: "AG ({state.owner == 8} -> AG {state.owner == 8 && all(state.events, |entry| entry.request == null || entry.request == \"a\")})";
    }

    property the-journal-keeps-every-event {
        formula: "AG {all(state.events, |entry| state.events[entry.cursor - 1] == entry)}";
    }

    property an-action-runs-once {
        formula: "AG {all([\"dispatched\", \"received\", \"applied\"], |kind| len(set(map(filter(state.events, |entry| str(entry.kind) == kind), |entry| entry.ticket.call))) == len(filter(state.events, |entry| str(entry.kind) == kind)))}";
    }

    property only-a-known-result-is-applied {
        formula: "AG {all(state.events, |entry| entry.kind != \"applied\" || len(filter(state.events, |known| known.cursor < entry.cursor && known.ticket == entry.ticket && (known.kind == \"received\" || known.kind == \"reconciled\"))) == 1)}";
    }

    property a-lost-result-stays-open {
        formula: "AG {all(state.events, |entry| entry.kind != \"uncertain\" || state.unresolved == entry.ticket || any(state.events, |known| known.kind == \"reconciled\" && known.ticket == entry.ticket))}";
    }

    property a-result-settles-only-its-own-action {
        formula: "AG {all(state.events, |entry| entry.kind != \"reconciled\" || entry.ticket.action != \"stage\")}";
    }

    /// `advance` refuses a stored result without its check or its patch. No command stores one.
    property a-stored-result-is-complete {
        formula: "AG {state.observed == null || ((state.observed.receipt != null) == contains([\"checkBaseline\", \"checkPatch\"], str(let.action)) && (state.observed.patch != null) == (let.action == \"stage\"))}";
    }

    property a-resume-needs-a-pause {
        formula: "AG {all(state.events, |entry| entry.kind != \"resumed\" || entry.cursor == 2 || state.events[entry.cursor - 2].kind == \"reconciled\")}";
    }

    property a-lost-result-blocks-the-run {
        formula: "AG ({state.unresolved != null} -> AX {state.unresolved != null || state.events[let.revision - 1].kind == \"reconciled\"})";
    }

    property a-cancelled-run-keeps-its-open-action {
        formula: "AG {let.agentPhase != \"cancelled\" || state.unresolved != null || all(state.events, |sent| sent.kind != \"dispatched\" || any(state.events, |known| known.ticket == sent.ticket && (known.kind == \"received\" || known.kind == \"reconciled\")))}";
    }

    property a-cancelled-run-stays-cancelled {
        formula: "AG ({let.agentPhase == \"cancelled\"} -> AG {let.agentPhase == \"cancelled\" && all(state.events, |entry| entry.kind != \"cancelled\" || all(state.events, |later| later.cursor <= entry.cursor || later.kind == \"reconciled\"))})";
    }

    property a-completed-run-stays-completed {
        formula: "AG ({let.agentPhase == \"completed\"} -> AG {let.agentPhase == \"completed\" && state.events[let.revision - 1].kind == \"applied\" && state.events[let.revision - 1].ticket.action == \"finish\"})";
    }

    property a-completed-run-is-verified {
        formula: "AG ({let.agentPhase == \"completed\"} -> {let.verified && len(parts.agent.checks) == 2 && len(filter(state.events, |entry| entry.kind == \"applied\")) == 7})";
    }

    property a-paused-start-waits {
        formula: "AG ({let.revision == 1 && state.mode == \"paused\"} -> AX {let.revision == 1 || state.events[1].kind == \"resumed\" || state.events[1].kind == \"cancelled\"})";
    }

    property one-step-is-one-step {
        formula: "AG ({state.mode == \"single\"} -> AX {state.mode != \"continuous\"})";
    }

    property the-user-can-always-end-it {
        formula: "AG ({state.owner == 7 && let.active} -> EF {!let.active})";
    }

    property the-user-can-always-finish-it {
        formula: "AG ({state.owner == 7 && let.active && let.revision > 7 && (state.unresolved == null || state.unresolved.action != \"stage\") && all(state.events, |entry| entry.request != \"b\")} -> EF {let.agentPhase == \"completed\"})";
    }

    property a-lost-result-can-be-recovered {
        formula: "EF ({state.unresolved != null && let.active} && EF {let.agentPhase == \"completed\"})";
    }

    property an-interrupt-can-stop-it {
        formula: "EF {any(state.events, |entry| entry.request == \"d\")}";
    }

    property a-cancel-can-leave-a-result-open {
        formula: "EF ({state.unresolved != null && let.agentPhase == \"cancelled\"} && EF {state.unresolved == null})";
    }

    property a-single-step-can-pause {
        formula: "EF {let.revision == 3 && state.mode == \"paused\" && state.events[1].kind == \"resumed\"}";
    }
}
