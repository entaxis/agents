systems 2

use a2a;

/// The caller and reviewer are separate generated systems. Authentication is a transport fact.
system ReviewPeers {
    params { verdict: a2a::Verdict = a2a::Verdict.changes; }
    part caller: a2a::Client {};
    part provider: a2a::Server {};

    #[atomic(true)]
    link requests: caller.server -> provider.messages {
        deliver caller.Sent => provider.receive { source: a2a::principal("caller") };
    };

    #[atomic(true)]
    link replies: provider.client -> caller.responses {
        deliver provider.Replied => caller.observe { source: a2a::principal("reviewer") };
    };

    event Published { grant: a2a::Grant; card: a2a::Card; issued: a2a::Handle; }
    event Connected { grant: a2a::Grant; card: a2a::Card; }
    event Advanced { value: a2a::Task; }
    event Lost {}

    deliver {
        Published: [provider.publish];
        Connected: [caller.select];
        Advanced: [provider.progress];
        Lost: [provider.disconnect, caller.disconnect];
    }

    operation open() {
        let card = a2a::card(a2a::Version.v1, true);
        emit Published {grant: a2a::grant(a2a::Origin.local, 0), card: card, issued: a2a::key("t1", "c1")};
        emit Connected {grant: a2a::grant(a2a::Origin.remote, 0), card: card};
        update {};
    }

    operation ask() {
        emit Advanced {value: a2a::running(a2a::bindingFor("m1", 7), a2a::key("t1", "c1"), a2a::Phase.inputRequired)};
        update {};
    }

    operation lost() {
        emit Lost;
        update {};
    }

    operation complete() {
        emit Advanced {value: a2a::completed("reviewer", 7, params.verdict)};
        update {};
    }

    query starts() -> Int {
        parts.provider.starts
    }

    /// A2A 1.0 §§3.1.1, 3.1.3, 3.1.6. A lost subscription needs readback of the original review.
    scenario recoverReview {
        step open() bind { handle: a2a::key("t1", "c1"), binding: a2a::bindingFor("m1", 7) };
        step caller.submit(messageId: "m1", prompt: a2a::Prompt.review);
        step caller.subscribe();
        step ask();
        step caller.result() expect {
            result == a2a::Update.task(a2a::running(bound.binding, bound.handle, a2a::Phase.inputRequired));
        };
        step caller.clarify(messageId: "m2", value: a2a::Clarification.checkBaseline);
        step lost();
        step complete();
        step caller.result() expect {
            result == a2a::Update.task(a2a::running(bound.binding, bound.handle, a2a::Phase.working));
        };
        step caller.reconcile();
        step caller.result() expect { result == a2a::Update.task(a2a::completed("reviewer", 7, a2a::Verdict.changes)); };
        expect {
            parts.provider.starts == 1 && parts.caller.task == parts.provider.task;
            map(filter(events, |e| e.event == "Assigned"), |e| e.data.correlation) == [bound.binding];
            map(filter(events, |e| e.event == "Clarified"), |e| e.data.value) == [a2a::Clarification.checkBaseline];
            all(filter(events, |e| e.event == "Sent"), |e| set(keys(e.data)) == set(["delegation", "epoch", "command"]));
            all(filter(events, |e| e.event == "Replied"), |e| set(keys(e.data)) == set(["epoch", "change"]));
            map(filter(events, |e| e.event == "Sent"), |e| e.data.command) == [
                a2a::review("m1"), a2a::Command.subscribe(bound.handle),
                a2a::Command.sendMessage(a2a::followUp("m2", bound.handle, a2a::subject(7), a2a::Clarification.checkBaseline)),
                a2a::Command.getTask(bound.handle),
            ];
        }
    }

    /// A2A 1.0 §3.1.5 Cancel Task. A late completion cannot replace a delivered cancellation.
    scenario stopReview {
        given { params: {verdict: a2a::Verdict.accept} }
        step open();
        step caller.submit(messageId: "m1", prompt: a2a::Prompt.review);
        step caller.subscribe();
        step caller.cancel();
        step complete() refused(missing);
        step caller.result() expect {
            result == a2a::Update.task(a2a::running(a2a::bindingFor("m1", 7), a2a::key("t1", "c1"), a2a::Phase.canceled));
        };
        expect {
            parts.provider.starts == 1 && !parts.caller.streaming;
            map(filter(events, |e| e.event == "Stopped"), |e| e.data.handle) == [a2a::key("t1", "c1")];
        }
    }

    /// A2A 1.0 §§3.1.1, 4.1.4. A question receives a direct reply without starting a task.
    scenario directReply {
        step open();
        step caller.submit(messageId: "m1", prompt: a2a::Prompt.question);
        step caller.result() expect {
            result == a2a::Update.message(a2a::Direct {
                messageId: "t1", contextId: "c1", skill: a2a::Skill.codeReview,
                correlation: a2a::Correlation {
                    delegation: "review-1", caller: a2a::principal("caller"), initial: "m1", target: a2a::subject(7),
                },
            });
        };
        expect { parts.provider.starts == 0; !any(events, |e| e.event == "Assigned"); }
    }
}

instance review {
    system: ReviewPeers;
}

instance stopReview {
    system: ReviewPeers;
    params: {verdict: a2a::Verdict.accept};
}

instance answerQuestion {
    system: ReviewPeers;
}
