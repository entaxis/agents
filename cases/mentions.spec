systems 2

package inbound;

use agents;

fn support() -> Subscription {
    Subscription {
        tenant: 8, app: "A1", installation: "I1", workspace: "T1", channel: "C1", member: "U1",
        revision: 7, capacity: 3, lease: 5, attempts: 2,
    }
}

fn mention(event: EventId, sender: String, origin: Origin, timestamp: Timestamp, root: Timestamp?) -> Mention {
    Mention {
        event: event, workspace: "T1", channel: "C1", sender: sender,
        origin: origin, timestamp: timestamp, thread: root, issue: 42,
    }
}

extend system MentionInbox {
    scenario redelivery {
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null)) refused(disabled);
        step install(support());
        step decision("E1") refused(not-committed);
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step decision("E1") expect { result == Decision.queued; };
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step receive(8, "A1", "I1", 7, mention("E1", "B1", Origin.bot, "10.200", null)) refused(conflicting);
        step expect { len(state.entries) == 1; progress.queued == 1; };
        step claim("E1", "10.2", 7, "one", 1) refused(wrong-thread);
        step claim("E1", "10.200", 7, "one", 1);
        step work("E1", "one", 7, 1) expect { result.generation == 1; result.expires == 6; result.issue == 42; };
        step work("E1", "two", 7, 1) refused(stale);
        step claim("E1", "10.200", 7, "two", 1) refused(already-claimed);
        step finish("E1", "one", 1, 7, 6, agents::IssueStatus.open) refused(expired);
        step work("E1", "one", 7, 6) refused(stale);
        step claim("E1", "10.200", 7, "two", 6);
        step work("E1", "two", 7, 6) expect { result.generation == 2; result.expires == 11; result.issue == 42; };
        step finish("E1", "one", 1, 7, 7, agents::IssueStatus.open) refused(stale);
        step finish("E1", "two", 1, 7, 7, agents::IssueStatus.open) refused(stale);
        step finish("E1", "two", 2, 7, 7, agents::IssueStatus.open);
        step finish("E1", "two", 2, 7, 7, agents::IssueStatus.open) refused(stale);
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step claim("E1", "10.200", 7, "one", 8) refused(unavailable);
        step counts();
        expect { len(tasks) == 1; progress.expired == 1; progress.queued == 0; progress.completed == 1; }
    }

    scenario deadlineBeyondClock {
        step install(support());
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step claim("E1", "10.200", 7, "one", lastInstant() - 4) refused(invalid-claim);
        step expect { state.clock == 0; progress.queued == 1; };
        step claim("E1", "10.200", 7, "one", lastInstant() - 5);
        step work("E1", "one", 7, lastInstant() - 1) expect { result.expires == lastInstant(); };
        expect { progress.claimed == 1; }
    }

    scenario ordering {
        step install(support());
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step receive(8, "A1", "I1", 7, mention("E2", "U1", Origin.member, "11.001", "10.200"));
        step receive(8, "A1", "I1", 7, mention("E3", "U1", Origin.member, "12.001", null));
        step receive(8, "A1", "I1", 7, mention("E4", "U1", Origin.member, "12.002", null)) refused(full);
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step claim("E2", "10.200", 7, "one", 1) refused(earlier-work);
        step claim("E1", "10.200", 7, "one", 1);
        step claim("E3", "12.001", 7, "two", 1);
        step finish("E1", "one", 1, 7, 2, agents::IssueStatus.closed);
        step claim("E2", "10.200", 7, "one", 2);
        step revoke(8) refused(disabled);
        step revoke(7);
        step pending(7, 11) as owner refused(disabled);
        step exhaust("E2", "one", 1, 7, 11) as owner refused(disabled);
        step work("E3", "two", 7, 2) refused(disabled);
        step finish("E2", "one", 1, 7, 3, agents::IssueStatus.open) refused(disabled);
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null)) refused(disabled);
        expect { progress.completed == 1; progress.revoked; progress.claimed == 0; }
    }

    scenario trust {
        step install(support());
        step receive(9, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null)) refused(foreign-installation);
        step receive(8, "A1", "I2", 7, mention("E1", "U1", Origin.member, "10.200", null)) refused(foreign-installation);
        step receive(8, "A1", "I1", 7, Mention {event: "E1", workspace: "T2", channel: "C1", sender: "U1", origin: Origin.member, timestamp: "10.200", thread: null, issue: 42}) refused(foreign-message);
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10", null)) refused(foreign-message);
        step receive(8, "A1", "I1", 7, mention("E1", "U2", Origin.member, "10.200", null));
        step decision("E1") expect { result == Decision.ignored; };
        step receive(8, "A1", "I1", 7, mention("E2", "U1", Origin.bot, "10.201", null));
        step receive(8, "A1", "I1", 7, mention("E3", "U1", Origin.external, "10.202", null));
        step claim("E2", "10.201", 7, "one", 1) refused(unavailable);
        step receive(8, "A1", "I1", 7, mention("E4", "U1", Origin.member, "10.203", null)) refused(full);
        step receive(8, "A1", "I1", 7, mention("E1", "U2", Origin.member, "10.200", null));
        step decision("E1") expect { result == Decision.ignored; };
        expect { progress.ignored == 3; len(tasks) == 0; }
    }

    scenario blockedThread {
        step install(support());
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step receive(8, "A1", "I1", 7, mention("E2", "U1", Origin.member, "11.001", "10.200"));
        step receive(8, "A1", "I1", 7, mention("E3", "U1", Origin.member, "12.001", null));
        step claim("E1", "10.200", 7, "one", 1);
        step claim("E1", "10.200", 7, "two", 6);
        step claim("E3", "12.001", 7, "three", 11);
        step finish("E1", "two", 2, 7, 11, agents::IssueStatus.open) refused(expired);
        step claim("E1", "10.200", 7, "one", 11) refused(exhausted);
        step claim("E2", "10.200", 7, "one", 11) refused(earlier-work);
        step counts();
        step expect { progress.claimed == 1; progress.queued == 1; progress.awaiting == 1; progress.expired == 2; };
        step pending(7, 11) as worker refused(not-granted);
        step pending(7, 10) as owner refused(stale);
        step pending(7, 11) as owner expect { len(result) == 1; result[0].event == "E1"; };
        step exhaust("E1", "two", 2, 7, 11) refused(not-granted);
        step exhaust("E1", "two", 2, 7, 11) as worker refused(not-granted);
        step exhaust("E1", "two", 2, 8, 11) as owner refused(disabled);
        step exhaust("E1", "one", 2, 7, 11) as owner refused(stale);
        step exhaust("E1", "two", 1, 7, 11) as owner refused(stale);
        step exhaust("E1", "two", 2, 7, 10) as owner refused(stale);
        step exhaust("E1", "two", 2, 7, 11) as owner;
        step exhaust("E1", "two", 2, 7, 11) as owner refused(stale);
        step pending(7, 11) as owner expect { len(result) == 0; };
        step claim("E1", "10.200", 7, "one", 11) refused(unavailable);
        step finish("E1", "two", 2, 7, 11, agents::IssueStatus.open) refused(stale);
        step work("E1", "two", 7, 11) refused(stale);
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step decision("E1") expect { result == Decision.queued; };
        step claim("E2", "10.200", 7, "one", 11);
        step work("E2", "one", 7, 11);
        step work("E3", "three", 7, 11);
        step counts();
        expect {
            progress.claimed == 2; progress.queued == 0; progress.awaiting == 0;
            progress.exhausted == 1; progress.expired == 2; progress.completed == 0;
            len(state.entries) == 3; len(state.results) == 0; saved(snapshot.entries, "E1") == null;
            state.exhausted[0].claim == Lease {event: "E1", worker: "two", generation: 2, expires: 11};
            state.exhausted[0].at == 11;
        }
    }

    scenario exhausted {
        step install(support());
        step receive(8, "A1", "I1", 7, mention("E1", "U1", Origin.member, "10.200", null));
        step claim("E1", "10.200", 7, "one", 1);
        step exhaust("E1", "one", 1, 7, 6) as owner refused(retryable);
        step claim("E1", "10.200", 7, "two", 6);
        step exhaust("E1", "two", 2, 7, 10) as owner refused(active-lease);
        step pending(7, 10) as owner expect { len(result) == 0; };
        step pending(7, 11) as owner expect { len(result) == 1; };
        step claim("E1", "10.200", 7, "one", 11) refused(exhausted);
        step work("E1", "two", 7, 11) refused(stale);
        step exhaust("E1", "two", 2, 7, 11) as owner;
        expect { progress.completed == 0; progress.exhausted == 1; len(tasks) == 1; progress.expired == 2; }
    }
}
