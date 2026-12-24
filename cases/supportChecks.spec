systems 2

extend system EscalationCase {
    scenario reconcileOnce {
        step receive();
        step bind();
        step escalation.read_ticket(ticket: 7) expect { result.number == 7; };
        step propose();
        step report() expect {
            result.distinct; result.issue == agentic-sdk::TicketStage.proposed; result.reply == result.issue;
            result.creates == 0; result.posts == 0; result.created == null; result.sent == null;
        };
        step review(true);
        step outbox.totals() expect {
            result.reserved == 2; result.issued == 0; result.unresolved == 0; result.confirmed == 0; result.withdrawn == 0;
        };
        step loseReceipts() refused(unissued);
        step outbox.restart();
        step issue();
        step outbox.restart();
        step issue() refused(issued);
        step outbox.totals() expect { result.issued == 2; result.unresolved == 2; result.confirmed == 0; };
        step loseReceipts();
        step outbox.totals() expect { result.issued == 2; result.unresolved == 2; result.confirmed == 0; };
        step propose();
        step report() expect {
            result.distinct; result.issue == agentic-sdk::TicketStage.uncertain; result.reply == result.issue;
            result.creates == 1; result.posts == 1; result.created == null; result.sent == null;
        };
        step escalation.created_issue() refused(unresolved);
        step conversation.posted() refused(unresolved);
        step reconcile();
        step reconcile();
        step escalation.created_issue() expect { result == desk::issue("OPS", 43); };
        step conversation.posted() expect { result == "10.300"; };
        step report() expect {
            result.distinct; result.issue == agentic-sdk::TicketStage.confirmed; result.reply == result.issue;
            result.creates == 1; result.posts == 1; result.created == 43; result.sent == "10.300";
        };
        step outbox.totals() expect {
            result.reserved == 2; result.issued == 2; result.unresolved == 0; result.confirmed == 2; result.withdrawn == 0;
        };
    }

    scenario declineBoth {
        step receive();
        step bind();
        step propose();
        step review(false);
        step report() expect {
            result.distinct; result.issue == agentic-sdk::TicketStage.declined; result.reply == result.issue;
            result.creates == 0; result.posts == 0; result.created == null; result.sent == null;
        };
        step issue() refused(missing);
        step outbox.totals() expect {
            result.reserved == 0; result.issued == 0; result.unresolved == 0; result.confirmed == 0; result.withdrawn == 0;
        };
    }

    scenario revokedReads {
        step receive();
        step bind();
        step conversation.read_issue(issue: desk::issue("OPS", 42)) expect {
            result.reference == desk::issue("OPS", 42); result.status == agentic-sdk::IssueStatus.open;
        };
        step inbox.revoke(revision: 7);
        step escalation.read_ticket(ticket: 7) refused(denied);
        step conversation.read_issue(issue: desk::issue("OPS", 42)) refused(denied);
        step propose() refused(denied);
        step withdrawal() expect { result; };
    }

    scenario finishedReads {
        step receive();
        step bind();
        step conversation.read_issue(issue: desk::issue("OPS", 42)) expect {
            result.reference == desk::issue("OPS", 42); result.status == agentic-sdk::IssueStatus.open;
        };
        step inbox.finish(event: "E1", worker: "triage", generation: 1, revision: 7, at: 2, status: agentic-sdk::IssueStatus.open);
        step escalation.read_ticket(ticket: 7) refused(denied);
        step conversation.read_issue(issue: desk::issue("OPS", 42)) refused(denied);
        step propose() refused(denied);
        step withdrawal() expect { result; };
    }

    scenario reassignedReads {
        step receive();
        step bind();
        step conversation.read_issue(issue: desk::issue("OPS", 42)) expect {
            result.reference == desk::issue("OPS", 42); result.status == agentic-sdk::IssueStatus.open;
        };
        step inbox.claim(event: "E1", root: "10.100", revision: 7, worker: "other", at: 6);
        step escalation.read_ticket(ticket: 7) refused(denied);
        step conversation.read_issue(issue: desk::issue("OPS", 42)) refused(denied);
        step propose() refused(denied);
        step withdrawal() expect { result; };
    }

    scenario oldReceiptsAfterTransfer {
        step receive();
        step bind();
        step propose();
        step review(true);
        step issue();
        step loseReceipts();
        step inbox.claim(event: "E1", root: "10.100", revision: 7, worker: "other", at: 6);
        step outbox.restart();
        step outbox.totals() expect {
            result.reserved == 2; result.issued == 2; result.unresolved == 2; result.confirmed == 0; result.withdrawn == 2;
        };
        step reassign();
        step approveAgain() refused(conflict);
        step reconcile() refused(denied);
        step lateReturns();
        step outbox.restart();
        step lateReturns();
        step outbox.totals() expect {
            result.reserved == 2; result.issued == 2; result.unresolved == 0; result.confirmed == 2; result.withdrawn == 2;
        };
        step escalation.created_issue() refused(denied);
        step conversation.posted() refused(denied);
        step reassignment() expect { result; };
    }
}
