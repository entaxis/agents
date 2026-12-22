systems 2

package desk;

use agents;
use inbound;

fn approval() -> Review {
    gate(support(), creation("OPS", IssueKind.bug), true)
}

fn replacement() -> Review {
    let next = context(snapshot(2), "E1", "other", 7, 6, support());
    Review {intent: intent(next, creation("OPS", IssueKind.bug)), allowed: true, expires: 10}
}

fn receiptFor(number: agents::IssueNumber) -> Receipt {
    createReceipt(Outcome.success(Proof.created(issue("OPS", number))))
}

/// Two mentions in one channel, each held by its own worker.
fn twoMentions() -> inbound::Snapshot {
    let later = inbound::mention("E2", "U1", inbound::Origin.member, "10.250", "10.240");
    let entry = inbound::Entry {message: later, position: 2, run: inbound::runId(inbound::support(), later)};
    let one = snapshot(1);
    inbound::Snapshot {
        subscription: one.subscription, entries: append(one.entries, entry),
        claims: append(one.claims, inbound::Lease {event: "E2", worker: "other", generation: 1, expires: 6}),
        results: [], clock: 1, expired: 0, revoked: false,
    }
}

fn scopeOf(event: inbound::EventId) -> Context {
    context(twoMentions(), event, if event == "E1" { "triage" } else { "other" }, 7, 1, support())
}

fn issueFor(event: inbound::EventId) -> Review {
    Review {intent: intent(scopeOf(event), creation("OPS", IssueKind.bug)), allowed: true, expires: 5}
}

fn replyFor(event: inbound::EventId) -> Review {
    let scope = scopeOf(event);
    Review {intent: intent(scope, Action.post(Reply {destination: scope.thread, issue: projection(agents::IssueStatus.open)})), allowed: true, expires: 5}
}

fn proven(review: Review, proof: Proof) -> Receipt {
    Receipt {intent: review.intent, outcome: Outcome.success(proof)}
}

fn noAnswer(review: Review) -> Receipt {
    Receipt {intent: review.intent, outcome: Outcome.unknown}
}

extend system Outbox {
    scenario noInstallation {
        step reserve("E1", approval(), snapshot(1), 2) refused(denied);
        expect { len(ids) == 0; len(used) == 0; }
    }

    scenario exactApproval {
        given { params: {subscription: inbound::support(), capacity: 1} }
        step reserve("E1", gate(support(), creation("OTHER", IssueKind.bug), true), snapshot(1), 2) refused(denied);
        step reserve("E1", gate(support(), creation("OPS", IssueKind.bug), false), snapshot(1), 2) refused(denied);
        step reserve("E1", gate(policy([Right.ticketRead]), creation("OPS", IssueKind.bug), true), snapshot(1), 2) refused(denied);
        step reserve("E1", gate(support(), replyTo("12.000", agents::IssueStatus.open), true), snapshot(1), 2) refused(denied);
        step reserve("E1", approval(), snapshot(2), 2) refused(stale);
        step reserve("E1", approval(), snapshot(1), 5) refused(stale);
        step reserve("E1", approval(), snapshot(1), 2);
        step restart();
        step reserve("E1", approval(), snapshot(1), 2) refused(duplicate);
        step reserve("E1", replacement(), snapshot(2), 7) refused(conflict);
        step reserve("E1", gate(support(), creation("OPS", IssueKind.task), true), snapshot(1), 3) refused(conflict);
        step reserve("E1", gate(support(), replyTo("10.100", agents::IssueStatus.open), true), snapshot(1), 3) refused(full);
        step inspect(approval().intent.id) expect { result.reservation.review == approval(); result.attempt == null; };
        expect { len(ids) == 1; len(used) == 0; }
    }

    scenario lostAfterIssue {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step record(receiptFor(43)) refused(unissued);
        step issue(approval().intent.id, snapshot(2), support(), 3) refused(denied);
        step issue(approval().intent.id, snapshot(1), policy([Right.issueDraft]), 3) refused(denied);
        step issue(approval().intent.id, snapshot(1), support(), 5) refused(denied);
        step issue(approval().intent.id, snapshot(1), support(), 3);
        step restart();
        step issue(approval().intent.id, snapshot(1), support(), 3) refused(issued);
        step reserve("E1", replacement(), snapshot(2), 7) refused(conflict);
        step totals() expect { result.unresolved == 1; result.issued == 1; result.confirmed == 0; };
        step inspect(approval().intent.id) expect { result.attempt.at == 3; result.receipt == null; };
        step record(createReceipt(Outcome.unknown));
        step record(receiptFor(43)) refused(conflict);
        step confirm(receiptFor(42), support(), 4) refused(mismatch);
        step confirm(receiptFor(43), policy([Right.ticketRead]), 4) refused(denied);
        step confirm(receiptFor(43), support(), 4);
        step restart();
        step record(createReceipt(Outcome.unknown));
        step confirm(receiptFor(43), support(), 4);
        step confirm(receiptFor(44), support(), 4) refused(conflict);
        step returned(receiptFor(44)) refused(conflict);
        step returned(receiptFor(43));
        step restart();
        step totals() expect { result.confirmed == 1; result.issued == 1; };
        step inspect(approval().intent.id) expect {
            result.receipt.outcome == Outcome.unknown;
            result.readback == receiptFor(43);
        };
        expect { verified == 1; len(used) == 1; len(state.reconciled) == 1; }
    }

    scenario oneIssueProvesOneEffect {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", issueFor("E1"), twoMentions(), 2);
        step reserve("E2", issueFor("E2"), twoMentions(), 2);
        step issue(issueFor("E1").intent.id, twoMentions(), support(), 3);
        step issue(issueFor("E2").intent.id, twoMentions(), support(), 3);
        step record(proven(issueFor("E1"), Proof.created(issue("OPS", 43))));
        step record(proven(issueFor("E2"), Proof.created(issue("OPS", 43)))) refused(conflict);
        step totals() expect { result.confirmed == 1; result.unresolved == 1; };
        step record(noAnswer(issueFor("E2")));
        step returned(proven(issueFor("E2"), Proof.created(issue("OPS", 43)))) refused(conflict);
        step confirm(proven(issueFor("E2"), Proof.created(issue("OPS", 43))), support(), 4) refused(conflict);
        step totals() expect { result.confirmed == 1; result.unresolved == 1; };
        step confirm(proven(issueFor("E2"), Proof.created(issue("OPS", 44))), support(), 4);
        step totals() expect { result.confirmed == 2; result.unresolved == 0; };
        expect { len(evidence) == 3; }
    }

    scenario onePostProvesOneEffect {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", replyFor("E1"), twoMentions(), 2);
        step reserve("E2", replyFor("E2"), twoMentions(), 2);
        step issue(replyFor("E1").intent.id, twoMentions(), support(), 3);
        step issue(replyFor("E2").intent.id, twoMentions(), support(), 3);
        step record(proven(replyFor("E1"), Proof.posted("10.300")));
        step record(proven(replyFor("E2"), Proof.posted("10.3"))) refused(conflict);
        step record(proven(replyFor("E2"), Proof.posted("10.301")));
        expect { verified == 2; outstanding == 0; }
    }

    scenario revokeBeforeIssue {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step invalidate(inbound::Change {at: 2, released: "E1", disabled: false});
        step restart();
        step issue(approval().intent.id, snapshot(1), support(), 3) refused(denied);
        step inspect(approval().intent.id) expect { result.withdrawn; result.attempt == null; };
        expect { len(used) == 0; verified == 0; }
    }

    scenario lateReceipt {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step issue(approval().intent.id, snapshot(1), support(), 3);
        step invalidate(inbound::Change {at: 3, released: null, disabled: true});
        step restart();
        step record(receiptFor(42)) refused(mismatch);
        step record(receiptFor(43));
        step record(receiptFor(43));
        step record(createReceipt(Outcome.failed)) refused(conflict);
        step issue(approval().intent.id, snapshot(1), support(), 4) refused(issued);
        expect { verified == 1; state.disabled; len(state.withdrawn) == 1; }
    }

    scenario timeoutThenRevoke {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step issue(approval().intent.id, snapshot(1), support(), 3);
        step record(createReceipt(Outcome.unknown));
        step invalidate(inbound::Change {at: 3, released: "E1", disabled: false});
        step restart();
        step confirm(receiptFor(43), support(), 4) refused(denied);
        step record(receiptFor(43)) refused(conflict);
        step returned(receiptFor(42)) refused(mismatch);
        step returned(createReceipt(Outcome.unknown)) refused(mismatch);
        step returned(receiptFor(43));
        step restart();
        step returned(receiptFor(43));
        step returned(receiptFor(44)) refused(conflict);
        step returned(createReceipt(Outcome.failed)) refused(conflict);
        step inspect(approval().intent.id) expect {
            result.withdrawn; result.receipt.outcome == Outcome.unknown;
            result.arrival == receiptFor(43); result.readback == null;
        };
        step issue(approval().intent.id, snapshot(2), support(), 7) refused(issued);
        step totals() expect { result.issued == 1; result.unresolved == 0; result.confirmed == 1; };
        expect { len(state.withdrawn) == 1; }
    }

    scenario delayedFailure {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step issue(approval().intent.id, snapshot(1), support(), 3);
        step returned(receiptFor(43)) refused(unresolved);
        step record(createReceipt(Outcome.unknown));
        step restart();
        step returned(createReceipt(Outcome.failed));
        step confirm(receiptFor(43), support(), 4) refused(unresolved);
        step returned(receiptFor(43)) refused(conflict);
        step totals() expect { result.failed == 1; result.unresolved == 0; };
        expect { failed == 1; verified == 0; }
    }

    scenario permanentFailure {
        given { params: {subscription: inbound::support()} }
        step reserve("E1", approval(), snapshot(1), 2);
        step issue(approval().intent.id, snapshot(1), support(), 3);
        step record(createReceipt(Outcome.failed));
        step restart();
        step confirm(receiptFor(43), support(), 4) refused(unresolved);
        step totals() expect { result.unresolved == 0; result.issued == 1; result.failed == 1; };
        expect { failed == 1; verified == 0; }
    }
}
