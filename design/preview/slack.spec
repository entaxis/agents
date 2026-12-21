systems 2

package preview;

use agents;

enum Source { member, app, bot, external }
enum SocketPhase { offline, open, draining, disabled }

struct Subscription {
    app: String;
    workspace: String;
    channel: String;
}

struct Mention {
    route: Subscription;
    eventId: String;
    origin: Source;
    user: String;
    timestamp: String;
    thread: String?;
    text: String;
}

struct Delivery {
    socket: Int;
    envelope: String;
}

struct Thread {
    route: Subscription;
    root: String;
}

fn conversation(event: Mention) -> Thread {
    Thread {route: event.route, root: default(event.thread, event.timestamp)}
}

/// One durable event key, one delivery at a time. The trusted connector owns these observations.
/// No URL, token or raw frame crosses into this model.
system SocketInbox {
    params {
        route: Subscription = Subscription {app: "A1", workspace: "T1", channel: "C1"};
        member: String = "U1";
    }

    state {
        phase: SocketPhase = SocketPhase.offline;
        generation: Int = 0;
        pending: Delivery? = null;
        candidate: Mention? = null;
        stored: Mention? = null;
        acks: Int = 0;
        ignored: Int = 0;
    }

    let online = state.phase == SocketPhase.open || state.phase == SocketPhase.draining;
    invariant state.pending == null || online && state.pending.socket == state.generation;
    invariant state.candidate == null || state.pending != null;
    invariant state.stored == null || state.stored.route == params.route && state.stored.origin == Source.member
        && state.stored.user == params.member;

    operation hello() {
        require state.phase == SocketPhase.offline else unavailable;
        update { phase: SocketPhase.open, generation: state.generation + 1 };
    }

    operation receive(delivery: Delivery, event: Mention) {
        require online, delivery.socket == state.generation else stale-socket;
        require state.pending == null else busy;
        require trim(delivery.envelope) != "" else invalid-envelope;
        let admitted = event.route == params.route && event.user == params.member && event.origin == Source.member
            && trim(event.eventId) != "" && trim(event.timestamp) != "" && trim(event.text) != ""
            && (event.thread == null || trim(event.thread) != "");
        require !admitted || state.stored == null || event.eventId == state.stored.eventId else different-event;
        require !admitted || state.stored == null || event == state.stored else conflict;
        update {
            pending: delivery,
            candidate: if admitted { event } else { null },
            ignored: state.ignored + if admitted { 0 } else { 1 },
        };
    }

    // Only the writer of the durable inbox reports a committed insert.
    operation persisted(delivery: Delivery) {
        require state.pending == delivery, state.candidate != null else no-candidate;
        require state.stored == null else already-stored;
        update { stored: state.candidate };
    }

    operation acknowledge(delivery: Delivery) {
        require state.pending == delivery else wrong-delivery;
        require state.candidate == null || state.candidate == state.stored else not-stored;
        update { pending: null, candidate: null, acks: state.acks + 1 };
    }

    operation drain() {
        require state.phase == SocketPhase.open else unavailable;
        update { phase: SocketPhase.draining };
    }

    operation disconnect() {
        require online else unavailable;
        update { phase: SocketPhase.offline, pending: null, candidate: null };
    }

    operation disable() {
        update { phase: SocketPhase.disabled, pending: null, candidate: null };
    }

    #[cases([
        {name: "bot", origin: Source.bot, user: "U1", workspace: "T1"},
        {name: "app", origin: Source.app, user: "U1", workspace: "T1"},
        {name: "external", origin: Source.external, user: "U1", workspace: "T1"},
        {name: "different-workspace", origin: Source.member, user: "U1", workspace: "T2"},
        {name: "different-person", origin: Source.member, user: "U2", workspace: "T1"},
    ])]
    scenario ignored-senders {
        step hello();
        step receive(Delivery {socket: 1, envelope: "d1"}, Mention {
            route: Subscription {app: "A1", workspace: case.workspace, channel: "C1"},
            eventId: "e1", origin: case.origin, user: case.user, timestamp: "7.001", text: "Check issue 42.",
        });
        step persisted(Delivery {socket: 1, envelope: "d1"}) refused(no-candidate);
        step acknowledge(Delivery {socket: 1, envelope: "d1"});
        step disable();
        step hello() refused(unavailable);
        expect { state.stored == null; state.acks == 1; state.ignored == 1; }
    }

    scenario lost-ack {
        step hello();
        step receive(Delivery {socket: 1, envelope: "d1"}, Mention {
            route: params.route, eventId: "e1", origin: Source.member, user: "U1",
            timestamp: "7.001", text: "Check issue 42.",
        });
        step persisted(Delivery {socket: 1, envelope: "d1"});
        step disconnect();
        step hello();
        step receive(Delivery {socket: 2, envelope: "d2"}, state.stored);
        step persisted(Delivery {socket: 2, envelope: "d2"}) refused(already-stored);
        step acknowledge(Delivery {socket: 2, envelope: "d2"});
        expect { state.stored.eventId == "e1"; state.acks == 1; }
    }

    scenario disconnect-before-commit {
        step hello();
        step receive(Delivery {socket: 1, envelope: "d1"}, Mention {
            route: params.route, eventId: "e1", origin: Source.member, user: "U1",
            timestamp: "7.001", text: "Check issue 42.",
        });
        step disconnect();
        step persisted(Delivery {socket: 1, envelope: "d1"}) refused(no-candidate);
        step hello();
        step receive(Delivery {socket: 2, envelope: "d2"}, Mention {
            route: params.route, eventId: "e1", origin: Source.member, user: "U1",
            timestamp: "7.001", text: "Check issue 42.",
        });
        step persisted(Delivery {socket: 2, envelope: "d2"});
        step acknowledge(Delivery {socket: 2, envelope: "d2"});
        expect {
            state.stored.eventId == "e1";
            conversation(state.stored).root == "7.001";
            state.acks == 1;
        }
    }
}

struct ThreadReply {
    eventId: String;
    destination: Thread;
    text: agents::Answer;
}

enum Post { none, reserved, delivered, uncertain, refused }
enum PostOutcome { applied, unknown, denied }

/// The host routes the committed event to the scoped support agent. The connector owns the socket.
system SupportDesk {
    params { allowedIssue: agents::IssueNumber = 42; }
    part inbox: SocketInbox;
    part worker: agents::AgentSession { model: "support", tools: [agents::Tool.issueStatus], maxTurns: 2 };
    state { post: Post = Post.none; }
    event Started { run: agents::RunId; prompt: agents::Prompt; }
    event ReadIssue { run: agents::RunId; turn: agents::Turn; issue: agents::IssueNumber; }

    deliver {
        Started: [worker.start];
        ReadIssue: [worker.requestIssue];
    }

    invariant state.post == Post.none || parts.worker.phase == agents::Phase.completed;
    invariant parts.worker.phase == agents::Phase.idle || parts.inbox.stored != null;

    operation dispatch(run: agents::RunId) {
        require parts.inbox.stored != null else not-stored;
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require parts.worker.phase == agents::Phase.idle else already-dispatched;
        require trim(run) != "" else invalid-run;
        emit Started {run: run, prompt: parts.inbox.stored.text};
        update {};
    }

    operation lookup(run: agents::RunId, issue: agents::IssueNumber) {
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require parts.worker.run == run, parts.worker.phase == agents::Phase.waitingModel else not-waiting;
        require len(parts.worker.history) == 0 else turn-limit;
        require issue > 0, issue == params.allowedIssue else outside-grant;
        emit ReadIssue {run: run, turn: 1, issue: issue};
        update {};
    }

    // A trusted grant must cover this exact event, destination and approved text.
    operation approved(eventId: String, destination: Thread, text: agents::Answer) {
        require parts.worker.phase == agents::Phase.completed else unfinished;
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require state.post == Post.none else already-reserved;
        require eventId == parts.inbox.stored.eventId else wrong-event;
        require destination == conversation(parts.inbox.stored) else wrong-thread;
        require text == parts.worker.answer else changed-answer;
        update { post: Post.reserved };
    }

    query pendingReply() -> ThreadReply {
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require state.post == Post.reserved else no-intent;
        ThreadReply {
            eventId: parts.inbox.stored.eventId,
            destination: conversation(parts.inbox.stored),
            text: parts.worker.answer,
        }
    }

    operation posted(eventId: String, outcome: PostOutcome) {
        require state.post == Post.reserved else no-intent;
        require eventId == parts.inbox.stored.eventId else wrong-event;
        update {
            post: match outcome {
                PostOutcome.applied => Post.delivered,
                PostOutcome.unknown => Post.uncertain,
                PostOutcome.denied => Post.refused,
            },
        };
    }

    query progress() -> String {
        require parts.inbox.stored != null else not-stored;
        "Slack  /  " + parts.inbox.stored.eventId + "  /  thread " + conversation(parts.inbox.stored).root
            + "\n  Acknowledgments  " + str(parts.inbox.acks)
            + "\n  Run              " + default(parts.worker.run, "queued")
            + "\n  Reply            " + (if state.post == Post.delivered { "delivered" }
                else if state.post == Post.uncertain { "reconcile before retry" }
                else if state.post == Post.refused { "refused" }
                else if state.post == Post.reserved { "reserved" } else { "none" }) + "\n"
    }

    scenario revoked {
        step inbox.hello();
        step inbox.receive(delivery: Delivery {socket: 1, envelope: "d1"}, event: Mention {
            route: Subscription {app: "A1", workspace: "T1", channel: "C1"},
            eventId: "e1", origin: Source.member, user: "U1", timestamp: "7.001", text: "Check issue 42.",
        });
        step inbox.persisted(delivery: Delivery {socket: 1, envelope: "d1"});
        step inbox.acknowledge(delivery: Delivery {socket: 1, envelope: "d1"});
        step dispatch("r1");
        step worker.finish(run: "r1", turn: 1, text: "Received.");
        step pendingReply() refused(no-intent);
        step approved("e1", conversation(parts.inbox.stored), "Received.");
        step pendingReply() expect { result.destination.root == "7.001"; result.text == "Received."; };
        step inbox.disable();
        step pendingReply() refused(disabled);
        expect { state.post == Post.reserved; parts.inbox.phase == SocketPhase.disabled; }
    }

    #[cases([
        {name: "reply", outcome: PostOutcome.applied, expected: Post.delivered},
        {name: "lost-receipt", outcome: PostOutcome.unknown, expected: Post.uncertain},
    ])]
    scenario mention {
        step inbox.hello();
        step inbox.receive(delivery: Delivery {socket: 1, envelope: "d1"}, event: Mention {
            route: Subscription {app: "A1", workspace: "T1", channel: "C1"},
            eventId: "e1", origin: Source.member, user: "U1", timestamp: "7.004", thread: "7.001",
            text: "Is issue 42 open?",
        });
        step inbox.acknowledge(delivery: Delivery {socket: 1, envelope: "d1"}) refused(not-stored);
        step dispatch("r1") refused(not-stored);
        step inbox.persisted(delivery: Delivery {socket: 1, envelope: "d1"});
        step inbox.acknowledge(delivery: Delivery {socket: 1, envelope: "d1"});
        step progress();
        step dispatch("r1");
        step inbox.drain();
        step inbox.disconnect();
        step inbox.hello();
        step inbox.receive(delivery: Delivery {socket: 1, envelope: "d1"}, event: parts.inbox.stored) refused(stale-socket);
        step inbox.receive(delivery: Delivery {socket: 2, envelope: "d2"}, event: Mention {
            route: parts.inbox.stored.route, eventId: "e1", origin: Source.member, user: "U1",
            timestamp: "7.004", thread: "7.001", text: "Changed after commit.",
        }) refused(conflict);
        step inbox.receive(delivery: Delivery {socket: 2, envelope: "d2"}, event: parts.inbox.stored);
        step inbox.persisted(delivery: Delivery {socket: 2, envelope: "d2"}) refused(already-stored);
        step inbox.acknowledge(delivery: Delivery {socket: 1, envelope: "d1"}) refused(wrong-delivery);
        step inbox.acknowledge(delivery: Delivery {socket: 2, envelope: "d2"});
        step dispatch("r2") refused(already-dispatched);
        step progress();
        step lookup("r1", 43) refused(outside-grant);
        step lookup("r1", 42);
        step worker.reportIssue(run: "r1", turn: 1, status: agents::IssueStatus.open);
        step worker.finish(run: "r1", turn: 2, text: "Issue 42 is open.");
        step approved("e1", Thread {route: parts.inbox.stored.route, root: "7.004"}, "Issue 42 is open.") refused(wrong-thread);
        step approved("e1", conversation(parts.inbox.stored), "Another answer.") refused(changed-answer);
        step approved("e1", conversation(parts.inbox.stored), "Issue 42 is open.");
        step posted("other", case.outcome) refused(wrong-event);
        step posted("e1", case.outcome);
        step posted("e1", PostOutcome.applied) refused(no-intent);
        step approved("e1", conversation(parts.inbox.stored), "Issue 42 is open.") refused(already-reserved);
        step progress();
        expect {
            parts.inbox.acks == 2;
            parts.worker.run == "r1";
            len(parts.worker.history) == 1;
            state.post == case.expected;
        }
    }
}
