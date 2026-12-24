systems 2

package preview;

use agentic-sdk;

enum Source { member, app, bot, external }
enum SocketPhase { offline, open, draining, disabled }

struct Subscription {
    app: String;
    workspace: String;
    channel: String;
}

fn validId(value: String) -> Bool {
    trim(value) != "" && trim(value) == value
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

/// Host-only read by event ID on an already authenticated installation.
#[operations([committed])]
#[signatures({
    committed: {kind: query, input: {eventId: String}, returns: Mention, refuses: [disabled, not-stored]},
})]
contract MentionSource {}

/// One durable event key, one delivery at a time. The trusted connector owns these observations.
/// No URL, token or raw frame crosses into this model.
system SocketInbox {
    port source: offers MentionSource;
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
        require validId(params.member), validId(params.route.app), validId(params.route.workspace),
            validId(params.route.channel) else invalid-subscription;
        update { phase: SocketPhase.open, generation: state.generation + 1 };
    }

    operation receive(delivery: Delivery, event: Mention) {
        require online, delivery.socket == state.generation else stale-socket;
        require state.pending == null else busy;
        require validId(delivery.envelope) else invalid-envelope;
        let replay = state.stored != null && event.eventId == state.stored.eventId
            && event.route.app == state.stored.route.app && event.route.workspace == state.stored.route.workspace;
        require !replay || event == state.stored else conflict;
        let admitted = event.route == params.route && event.user == params.member && event.origin == Source.member
            && validId(event.eventId) && validId(event.timestamp) && trim(event.text) != ""
            && (event.thread == null || validId(event.thread));
        require !admitted || state.stored == null || event.eventId == state.stored.eventId else different-event;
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

    query committed(eventId: String) -> Mention {
        require state.phase != SocketPhase.disabled else disabled;
        require state.stored != null, eventId == state.stored.eventId else not-stored;
        state.stored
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
        {name: "member", params: {member: ""}},
        {name: "app", params: {route: {app: " ", workspace: "T1", channel: "C1"}}},
        {name: "workspace", params: {route: {app: "A1", workspace: "", channel: "C1"}}},
        {name: "channel", params: {route: {app: "A1", workspace: "T1", channel: " C1 "}}},
    ])]
    scenario invalid-subscription {
        step hello() refused(invalid-subscription);
        expect { state.phase == SocketPhase.offline; state.generation == 0; }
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

    #[cases([
        {name: "sender", user: "U2", text: "Check issue 42.", channel: "C1"},
        {name: "empty", user: "U1", text: "", channel: "C1"},
        {name: "channel", user: "U1", text: "Check issue 42.", channel: "C2"},
    ])]
    scenario conflicting-delivery {
        step hello();
        step receive(Delivery {socket: 1, envelope: "d1"}, Mention {
            route: params.route, eventId: "e1", origin: Source.member, user: "U1",
            timestamp: "7.001", text: "Check issue 42.",
        });
        step persisted(Delivery {socket: 1, envelope: "d1"});
        step acknowledge(Delivery {socket: 1, envelope: "d1"});
        step receive(Delivery {socket: 1, envelope: "d2"}, Mention {
            route: Subscription {app: "A1", workspace: "T1", channel: case.channel},
            eventId: "e1", origin: Source.member, user: case.user, timestamp: "7.001", text: case.text,
        }) refused(conflict);
        step acknowledge(Delivery {socket: 1, envelope: "d2"}) refused(wrong-delivery);
        expect { state.stored.user == "U1"; state.acks == 1; state.ignored == 0; state.pending == null; }
    }

    scenario lost-ack {
        step hello();
        step receive(Delivery {socket: 1, envelope: "d1"}, Mention {
            route: params.route, eventId: "e1", origin: Source.member, user: "U1",
            timestamp: "7.001", text: "Check issue 42.",
        });
        step committed("e1") refused(not-stored);
        step persisted(Delivery {socket: 1, envelope: "d1"});
        step disconnect();
        step committed("e2") refused(not-stored);
        step committed("e1") expect { result.user == "U1"; result == state.stored; };
        step hello();
        step receive(Delivery {socket: 2, envelope: "d2"}, state.stored);
        step persisted(Delivery {socket: 2, envelope: "d2"}) refused(already-stored);
        step acknowledge(Delivery {socket: 2, envelope: "d2"});
        step disable();
        step committed("e1") refused(disabled);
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
    text: agentic-sdk::ModelAnswer;
}

enum Post { none, reserved, delivered, uncertain, refused }
enum PostOutcome { applied, unknown, denied }

/// The host routes the committed event to the scoped support agent. The connector owns the socket.
system SupportDesk {
    part inbox: SocketInbox;
    part jira: TicketDesk {
        grants: [DeskGrant.readIssue],
        existing: IssueRef {project: ProjectKey {key: "OPS"}, number: 42},
    };
    part worker: agentic-sdk::ConversationSession { model: "support", tools: [agentic-sdk::Tool.issueStatus], max_turns: 2 };
    state {
        boundRun: agentic-sdk::RunId? = null;
        requested: IssueRef? = null;
        result: agentic-sdk::IssueStatus? = null;
        post: Post = Post.none;
    }
    event Started { run: agentic-sdk::RunId; prompt: agentic-sdk::UserPrompt; }
    event ReadIssue { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; issue: agentic-sdk::IssueNumber; }
    event IssueRead { run: agentic-sdk::RunId; turn: agentic-sdk::Turn; status: agentic-sdk::IssueStatus; }

    deliver {
        Started: [worker.start];
        ReadIssue: [worker.requestIssue];
        IssueRead: [worker.reportIssue];
    }

    let bound = state.boundRun != null && state.boundRun == parts.worker.run;
    let verified = if state.requested == null { len(parts.worker.history) == 0 } else {
        state.result != null && len(parts.worker.history) == 1
            && parts.worker.history[0].call == agentic-sdk::Call.issueStatus(state.requested.number)
            && parts.worker.history[0].reply == agentic-sdk::ToolReply.issueStatus(state.result)
    };
    invariant state.post == Post.none || parts.worker.phase == agentic-sdk::AgentRunPhase.completed;
    invariant parts.worker.phase == agentic-sdk::AgentRunPhase.idle || parts.inbox.stored != null;
    invariant state.post == Post.none || bound && verified;

    operation dispatch(run: agentic-sdk::RunId) {
        require parts.inbox.stored != null else not-stored;
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require parts.worker.phase == agentic-sdk::AgentRunPhase.idle else already-dispatched;
        require trim(run) != "" else invalid-run;
        emit Started {run: run, prompt: parts.inbox.stored.text};
        update { boundRun: run };
    }

    operation lookup(run: agentic-sdk::RunId, issue: agentic-sdk::IssueNumber) {
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require bound, parts.worker.run == run, parts.worker.phase == agentic-sdk::AgentRunPhase.waitingModel else not-waiting;
        require len(parts.worker.history) == 0 else turn-limit;
        require parts.jira.let.canReadIssue, parts.jira.params.existing != null,
            parts.jira.params.existing.project == parts.jira.params.project,
            issue > 0, issue == parts.jira.params.existing.number else outside-grant;
        require parts.jira.observed == null else stale-observation;
        emit ReadIssue {run: run, turn: 1, issue: issue};
        update { requested: parts.jira.params.existing };
    }

    // Project the authorized connector result down to the enum the worker can see.
    operation observed(run: agentic-sdk::RunId) {
        require parts.inbox.phase != SocketPhase.disabled else disabled;
        require bound, parts.worker.run == run, parts.worker.phase == agentic-sdk::AgentRunPhase.waitingTool else not-waiting;
        require state.requested != null, parts.worker.pending == agentic-sdk::Call.issueStatus(state.requested.number) else wrong-issue;
        require parts.jira.observed != null, parts.jira.observed.issue == state.requested else unavailable;
        emit IssueRead {run: run, turn: 1, status: parts.jira.observed.status};
        update { result: parts.jira.observed.status };
    }

    // A trusted grant must cover this exact event, destination and approved text.
    operation approved(eventId: String, destination: Thread, text: agentic-sdk::ModelAnswer) {
        require parts.worker.phase == agentic-sdk::AgentRunPhase.completed else unfinished;
        require bound, verified else untrusted-answer;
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
            + (if state.result != null {
                "\n  Jira             " + state.requested.project.key + "-" + str(state.requested.number)
                    + (if state.result == agentic-sdk::IssueStatus.open { " open" } else { " closed" })
            } else { "" })
            + "\n  Reply            " + (if state.post == Post.delivered { "delivered" }
                else if state.post == Post.uncertain { "reconcile before retry" }
                else if state.post == Post.refused { "refused" }
                else if state.post == Post.reserved { "reserved" } else { "none" }) + "\n"
    }

    scenario untrusted-answer {
        step inbox.hello();
        step inbox.receive(delivery: Delivery {socket: 1, envelope: "d1"}, event: Mention {
            route: Subscription {app: "A1", workspace: "T1", channel: "C1"},
            eventId: "e1", origin: Source.member, user: "U1", timestamp: "7.001", text: "Check issue 42.",
        });
        step inbox.persisted(delivery: Delivery {socket: 1, envelope: "d1"});
        step inbox.acknowledge(delivery: Delivery {socket: 1, envelope: "d1"});
        step dispatch("r1");
        step worker.requestIssue(run: "r1", turn: 1, issue: 43);
        step observed("r1") refused(wrong-issue);
        step worker.reportIssue(run: "r1", turn: 1, status: agentic-sdk::IssueStatus.open);
        step worker.finish(run: "r1", turn: 2, text: "Issue 43 is open.");
        step approved("e1", conversation(parts.inbox.stored), "Issue 43 is open.") refused(untrusted-answer);
        step pendingReply() refused(no-intent);
        expect { state.post == Post.none; state.requested == null; }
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
        step observed("r1") refused(unavailable);
        step jira.issueRead(summary: IssueSummary {
            issue: IssueRef {project: ProjectKey {key: "OTHER"}, number: 42}, status: agentic-sdk::IssueStatus.open,
        }) refused(wrong-issue);
        step jira.issueRead(summary: IssueSummary {issue: state.requested, status: agentic-sdk::IssueStatus.open});
        step observed("r1");
        step observed("r1") refused(not-waiting);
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
            verified && state.result == agentic-sdk::IssueStatus.open;
            parts.jira.observed.issue == IssueRef {project: ProjectKey {key: "OPS"}, number: 42};
            parts.jira.intent == null;
            state.post == case.expected;
        }
    }
}
