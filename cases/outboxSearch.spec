systems 2

package outboxSearch;

use desk;
use inbound;
use agentic-sdk;

enum Offer { short, long, successor, refused }
enum Answer { unknown, failed, made, other }
enum Loss { lease, neighbour, installation }

fn receipt(reply: Answer, intent: agentic-sdk::Intent) -> agentic-sdk::TicketReceipt {
    agentic-sdk::TicketReceipt {
        intent: intent,
        outcome: match reply {
            Answer.unknown => agentic-sdk::TicketOutcome.unknown,
            Answer.failed => agentic-sdk::TicketOutcome.failed,
            Answer.made => agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.created(desk::issue("OPS", 43))),
            Answer.other => agentic-sdk::TicketOutcome.success(agentic-sdk::Proof.created(desk::issue("OPS", 44))),
        },
    }
}

/// A search cannot list a value that holds a create or post action. So this owner takes short names and builds the values.
/// It keeps its own record of what was sent and stopped, and never reads that from the outbox.
/// The review ends at 5, the first lease at 6 and the binding at 40.
system OutboxSearch {
    part outbox: agentic-sdk::Outbox { subscription: inbound::support(), capacity: 2 };

    state {
        reserved: Bool = false;
        sent: Int = 0;
        stopped: Bool = false;
        late: Bool = false;
        clock: agentic-sdk::InboundInstant = 0;
    }

    let action: agentic-sdk::Action = desk::creation("OPS", agentic-sdk::IssueKind.bug);
    let first: agentic-sdk::Intent = desk::gate(desk::support(), action, true).intent;
    let second: agentic-sdk::Intent = agentic-sdk::intent(agentic-sdk::context(desk::snapshot(2), "E1", "other", 7, 6, desk::support()), action);
    let journal: Bool = len(parts.outbox.issued) == 1;
    let open: Bool = parts.outbox.let.outstanding == 1;
    let confirmed: Bool = parts.outbox.let.verified == 1;
    let failed: Bool = parts.outbox.let.failed == 1;

    event Reserving { source: agentic-sdk::EventId; review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; at: agentic-sdk::InboundInstant; }
    event Issuing { id: agentic-sdk::EffectId; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Recording { receipt: agentic-sdk::TicketReceipt; }
    event Returning { receipt: agentic-sdk::TicketReceipt; }
    event Confirming { receipt: agentic-sdk::TicketReceipt; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Losing { change: agentic-sdk::InboundChange; }
    event Restricting { id: agentic-sdk::EffectId; at: agentic-sdk::InboundInstant; withdraw: Bool; }

    deliver {
        Reserving: [outbox.reserve];
        Issuing: [outbox.issue];
        Recording: [outbox.record];
        Returning: [outbox.returned];
        Confirming: [outbox.confirm];
        Losing: [outbox.invalidate];
        Restricting: [outbox.restrict];
    }

    operation reserve(offer: Offer, at: agentic-sdk::InboundInstant) {
        let review = agentic-sdk::TicketReview {
            intent: if offer == Offer.successor { second } else { first },
            allowed: offer != Offer.refused,
            expires: if offer == Offer.short { 5 } else { 50 },
        };
        emit Reserving {source: "E1", review: review, snapshot: desk::snapshot(if offer == Offer.successor { 2 } else { 1 }), at: at};
        update { reserved: true, clock: at };
    }

    /// Accepted means that the outbox released the action to the connector.
    operation issue(generation: agentic-sdk::Epoch, reduced: Bool, at: agentic-sdk::InboundInstant) {
        emit Issuing {
            id: first.id, snapshot: desk::snapshot(generation), binding: if reduced { desk::readOnly() } else { desk::support() }, at: at,
        };
        update { sent: state.sent + 1, late: state.late || state.stopped || at < state.clock, clock: at };
    }

    operation record(reply: Answer, later: Bool) {
        emit Recording {receipt: receipt(reply, if later { second } else { first })};
        update {};
    }

    operation returned(reply: Answer, later: Bool) {
        emit Returning {receipt: receipt(reply, if later { second } else { first })};
        update {};
    }

    operation confirm(reply: Answer, later: Bool, at: agentic-sdk::InboundInstant) {
        emit Confirming {receipt: receipt(reply, if later { second } else { first }), binding: desk::support(), at: at};
        update { clock: at };
    }

    operation lose(loss: Loss, at: agentic-sdk::InboundInstant) {
        emit Losing {
            change: agentic-sdk::InboundChange {
                at: at, released: if loss == Loss.lease { "E1" } else { if loss == Loss.neighbour { "E2" } else { null } },
                disabled: loss == Loss.installation,
            },
        };
        update { stopped: state.stopped || loss == Loss.installation || loss == Loss.lease && state.reserved, clock: if at > state.clock { at } else { state.clock } };
    }

    operation restrict(withdraw: Bool, at: agentic-sdk::InboundInstant) {
        emit Restricting {id: first.id, at: at, withdraw: withdraw};
        update { stopped: state.stopped || withdraw && state.reserved, clock: if at > state.clock { at } else { state.clock } };
    }

    explore {
        actions: ["reserve", "issue", "record", "returned", "confirm", "lose", "restrict", "outbox.restart"];
        inputs: {
            reserve: {offer: ["short", "long", "successor", "refused"], at: [2, 5, 6]},
            issue: {generation: [1, 2], reduced: [false, true], at: [2, 5, 6]},
            record: {reply: ["unknown", "failed", "made", "other"], later: [false, true]},
            returned: {reply: ["unknown", "failed", "made", "other"], later: [false, true]},
            confirm: {reply: ["failed", "made", "other"], later: [false, true], at: [6, 40]},
            lose: {loss: ["lease", "neighbour", "installation"], at: [2]},
            restrict: {withdraw: [false, true], at: [5]},
        };
    }

    property journal-stays-valid { formula: "AG invariants"; }
    property sent-at-most-once { formula: "AG {state.sent <= 1}"; }
    property nothing-is-sent-after-a-stop { formula: "AG {!state.late}"; }
    property every-send-is-journaled { formula: "AG {(state.sent == 1) == let.journal}"; }
    property sent-only-while-approved-and-leased {
        formula: "AG {all(parts.outbox.issued, |sent| all(parts.outbox.reservations, |held| held.review.allowed && sent.at < held.review.expires && sent.at < held.review.intent.scope.expires))}";
    }
    property the-first-reservation-stays { formula: "AG ({any(parts.outbox.reservations, |held| held.review.intent == let.first)} -> AG {all(parts.outbox.reservations, |held| held.review.intent == let.first)})"; }
    property confirmed-stays-confirmed { formula: "AG ({let.confirmed} -> AG {let.confirmed && !let.failed})"; }
    property failed-stays-failed { formula: "AG ({let.failed} -> AG {let.failed && !let.confirmed})"; }
    property an-open-effect-can-be-settled { formula: "AG ({let.open} -> (EF {let.confirmed} && EF {let.failed}))"; }
    property a-lookup-can-settle-an-unknown-effect {
        formula: "AG ({let.open && len(parts.outbox.observations) == 1 && !state.stopped && parts.outbox.clock < 40} -> EX {len(parts.outbox.reconciled) == 1})";
    }
    property a-lookup-needs-authority {
        formula: "AG ({state.stopped && len(parts.outbox.reconciled) == 0} -> AG {len(parts.outbox.reconciled) == 0})";
    }
    property no-lookup-after-the-binding-ends { formula: "AG ({len(parts.outbox.reconciled) == 0} -> AX {len(parts.outbox.reconciled) == 0 || state.clock < 40})"; }
    property the-clock-never-goes-back { formula: "AG {parts.outbox.clock == state.clock}"; }
    property can-send { formula: "EF {state.sent == 1}"; }
    property can-be-stopped-first { formula: "EF {state.stopped && state.reserved && state.sent == 0}"; }
    property a-neighbour-stops-nothing { formula: "AG ({state.reserved && !state.stopped} -> {len(parts.outbox.withdrawn) == 0 && !parts.outbox.disabled})"; }
    property successor-can-reserve { formula: "EF {any(parts.outbox.reservations, |held| held.review.intent == let.second)}"; }
}

fn deskOf(event: agentic-sdk::EventId) -> agentic-sdk::Snapshot {
    let messages = [desk::incoming(), inbound::mention("E2", "U1", agentic-sdk::InboundOrigin.member, "11.000", null)];
    agentic-sdk::Snapshot {
        subscription: inbound::support(),
        entries: map(messages, |m| agentic-sdk::InboundEntry {message: m, position: if m.event == "E1" { 1 } else { 2 }, run: agentic-sdk::route_run_id(inbound::support(), m)}),
        claims: map(messages, |m| agentic-sdk::InboundLease {event: m.event, worker: "triage", generation: 1, expires: 6}),
        results: [], clock: 1, expired: 0, revoked: false,
    }
}

fn effectOf(event: agentic-sdk::EventId) -> agentic-sdk::Intent {
    agentic-sdk::intent(agentic-sdk::context(deskOf(event), event, "triage", 7, 1, desk::support()), desk::creation("OPS", agentic-sdk::IssueKind.bug))
}

/// Two effects of two mentions share one journal. What happens to one never moves the other.
system OutboxPairSearch {
    params { capacity: Int = 2; }
    part outbox: agentic-sdk::Outbox { subscription: inbound::support(), capacity: params.capacity };

    state {
        sent: List<agentic-sdk::EventId> = [];
        held: List<agentic-sdk::EventId> = [];
        stopped: List<agentic-sdk::EventId> = [];
        late: Bool = false;
    }

    let totals: List<Int> = [parts.outbox.let.outstanding, parts.outbox.let.verified, parts.outbox.let.failed];
    let one: agentic-sdk::EffectId = effectOf("E1").id;
    let two: agentic-sdk::EffectId = effectOf("E2").id;

    event Reserving { source: agentic-sdk::EventId; review: agentic-sdk::TicketReview; snapshot: agentic-sdk::Snapshot; at: agentic-sdk::InboundInstant; }
    event Issuing { id: agentic-sdk::EffectId; snapshot: agentic-sdk::Snapshot; binding: agentic-sdk::TicketBinding; at: agentic-sdk::InboundInstant; }
    event Recording { receipt: agentic-sdk::TicketReceipt; }
    event Returning { receipt: agentic-sdk::TicketReceipt; }
    event Losing { change: agentic-sdk::InboundChange; }
    event Restricting { id: agentic-sdk::EffectId; at: agentic-sdk::InboundInstant; withdraw: Bool; }

    deliver {
        Reserving: [outbox.reserve];
        Issuing: [outbox.issue];
        Recording: [outbox.record];
        Returning: [outbox.returned];
        Losing: [outbox.invalidate];
        Restricting: [outbox.restrict];
    }

    operation reserve(event: agentic-sdk::EventId) {
        emit Reserving {source: event, review: agentic-sdk::TicketReview {intent: effectOf(event), allowed: true, expires: 5}, snapshot: deskOf(event), at: 2};
        update { held: append(state.held, event) };
    }

    operation issue(event: agentic-sdk::EventId) {
        emit Issuing {id: effectOf(event).id, snapshot: deskOf(event), binding: desk::support(), at: 2};
        update { sent: append(state.sent, event), late: state.late || contains(state.stopped, event) };
    }

    operation record(event: agentic-sdk::EventId, reply: Answer) {
        emit Recording {receipt: receipt(reply, effectOf(event))};
        update {};
    }

    operation returned(event: agentic-sdk::EventId, reply: Answer) {
        emit Returning {receipt: receipt(reply, effectOf(event))};
        update {};
    }

    operation lose(event: agentic-sdk::EventId) {
        emit Losing {change: agentic-sdk::InboundChange {at: 2, released: event, disabled: false}};
        update { stopped: if contains(state.held, event) && !contains(state.stopped, event) { append(state.stopped, event) } else { state.stopped } };
    }

    operation withdraw(event: agentic-sdk::EventId) {
        emit Restricting {id: effectOf(event).id, at: 2, withdraw: true};
        update { stopped: if contains(state.held, event) && !contains(state.stopped, event) { append(state.stopped, event) } else { state.stopped } };
    }

    explore {
        actions: ["reserve", "issue", "record", "returned", "lose", "withdraw", "outbox.restart"];
        inputs: {
            reserve: {event: ["E1", "E2"]},
            issue: {event: ["E1", "E2"]},
            record: {event: ["E1", "E2"], reply: ["unknown", "made", "other"]},
            returned: {event: ["E1", "E2"], reply: ["failed"]},
            lose: {event: ["E1", "E2"]},
            withdraw: {event: ["E1"]},
        };
    }

    property pair-stays-valid { formula: "AG invariants"; }
    property each-is-sent-at-most-once { formula: "AG {len(set(state.sent)) == len(state.sent)}"; }
    property a-stopped-effect-is-never-sent { formula: "AG {!state.late}"; }
    property only-the-named-effect-is-stopped {
        formula: "AG {contains(parts.outbox.withdrawn, let.one) == contains(state.stopped, \"E1\") && contains(parts.outbox.withdrawn, let.two) == contains(state.stopped, \"E2\")}";
    }
    property a-stop-leaves-the-other-free { formula: "AG ({state.stopped == [\"E1\"] && state.held == [\"E1\", \"E2\"] && !contains(state.sent, \"E2\")} -> EX {contains(state.sent, \"E2\")})"; }
    property the-totals-add-up { formula: "AG {let.totals[0] >= 0 && let.totals[0] + let.totals[1] + let.totals[2] == len(state.sent)}"; }
    property one-issue-proves-one-effect {
        formula: "AG {all(parts.outbox.let.evidence, |a| all(parts.outbox.let.evidence, |b| a.intent.id == b.intent.id || a.outcome != b.outcome || a.outcome == \"unknown\" || a.outcome == \"failed\"))}";
    }
    property both-can-be-confirmed { formula: "EF {let.totals == [0, 2, 0]}"; }
    property both-can-end-differently { formula: "EF {let.totals == [0, 1, 1]}"; }
    property a-full-journal-takes-no-second-effect { params: {capacity: 1}; formula: "AG {len(state.held) <= 1}"; }
    property a-full-journal-still-sends { params: {capacity: 1}; formula: "EF {len(state.sent) == 1}"; }
}
