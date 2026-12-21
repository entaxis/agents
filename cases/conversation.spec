systems 2

package messaging;

use agents;
use team;

fn office(capacity: Int) -> Network {
    Network {
        plan: team::example(team::Strategy.swarm, 10),
        routes: [
            Route {sender: "writer", recipient: "review"},
            Route {sender: "review", recipient: "writer"},
            Route {sender: "one", recipient: "review"},
        ],
        channels: [Channel {name: "patches", publishers: ["writer"], members: ["one", "two", "review"]}],
        capacity: capacity, limit: 6,
    }
}

fn ask(id: MessageId) -> Note {
    Note {id: id, target: team::subject("p7").target, destination: Destination.direct("review"),
        content: Content.ask(team::Job.review), expires: 5}
}

fn answer(id: MessageId, question: MessageId, expires: team::Tick) -> Note {
    Note {id: id, target: team::subject("p7").target, destination: Destination.direct("writer"),
        content: Content.answer(Response {question: question, verdict: team::Verdict.accept}), expires: expires}
}

fn announce(id: MessageId, patch: String) -> Note {
    Note {id: id, target: team::subject(patch).target, destination: Destination.channel("patches"),
        content: Content.patch, expires: 10}
}

fn smallOffice(limit: Int) -> Network {
    let n = office(1);
    Network {plan: n.plan, routes: n.routes, channels: n.channels, capacity: n.capacity, limit: limit}
}

extend system Mailbox {
    scenario preserveReply {
        step configure(team::subject("p7"), smallOffice(2));
        step post("r", "writer", ask("q"));
        step take("r", "review");
        step acknowledge("r", "review", 1);
        step post("r", "writer", announce("p", "p7")) refused(limit);
        step post("r", "review", answer("a", "q", 4));
        expect { metrics.posted == 2; metrics.pending == 1; }
    }

    scenario noReplySpace {
        step configure(team::subject("p7"), smallOffice(1));
        step post("r", "writer", ask("q")) refused(limit);
        step post("r", "writer", announce("p", "p7"));
        expect { metrics.posted == 1; }
    }

    scenario expiredQuestion {
        step configure(team::subject("p7"), smallOffice(2));
        step post("r", "writer", ask("q"));
        step advance(5);
        step post("r", "writer", announce("p", "p7"));
        expect { metrics.posted == 2; metrics.expired == 1; }
    }

    scenario correlated {
        step configure(team::subject("p7"), office(2));
        step post("r", "writer", ask("q"));
        step post("r", "writer", ask("q"));
        step post("r", "writer", announce("q", "p7")) refused(conflict);
        step read("r", "review") refused(empty);
        step acknowledge("r", "review", 1) refused(stale);
        step post("r", "review", answer("a", "q", 4)) refused(denied);
        step take("r", "review");
        step take("r", "review");
        step read("foreign", "review") refused(denied);
        step acknowledge("r", "review", 1);
        step acknowledge("r", "review", 1);
        step post("r", "review", answer("a", "missing", 4)) refused(denied);
        step post("r", "review", answer("a", "q", 7)) refused(denied);
        step post("r", "review", answer("a", "q", 5));
        step post("r", "review", answer("a", "q", 5));
        step post("r", "review", answer("b", "q", 5)) refused(denied);
        step take("r", "writer");
        expect {
            metrics.posted == 2;
            metrics.delivered == 1;
            metrics.acknowledged == 1;
            state.entries[1].item.cursor == 1;
            state.entries[1].item.message.note == answer("a", "q", 5);
        }
    }

    scenario atomicFanout {
        step configure(team::subject("p7"), office(1));
        step post("r", "writer", ask("q"));
        step post("r", "one", announce("p", "p7")) refused(denied);
        step post("r", "writer", announce("p", "p8")) refused(invalid);
        step post("r", "writer", announce("p", "p7")) refused(full);
        step expect { metrics.pending == 1; len(state.history) == 1; };
        step take("r", "review");
        step advance(5);
        step post("r", "review", answer("a", "q", 6)) refused(denied);
        step acknowledge("r", "review", 1) refused(stale);
        step post("r", "writer", announce("p", "p7"));
        step post("r", "writer", announce("p", "p7"));
        step take("r", "review");
        step acknowledge("r", "review", 2);
        step take("r", "one");
        step take("r", "three") refused(empty);
        step expect {
            metrics.expired == 1;
            metrics.pending == 1;
            metrics.acknowledged == 1;
            metrics.delivered == 1;
        };
        step revoke();
        step read("r", "one") refused(denied);
        step post("r", "writer", ask("q")) refused(denied);
        expect { metrics.withdrawn == 2; metrics.posted == 2; metrics.pending == 0; }
    }

    scenario fifo {
        step configure(team::subject("p7"), office(2));
        step post("r", "writer", ask("q"));
        step post("r", "writer", ask("next"));
        step take("r", "review");
        step acknowledge("r", "review", 2) refused(stale);
        step post("r", "review", answer("a", "next", 4)) refused(denied);
        step acknowledge("r", "review", 1);
        step read("r", "review") refused(empty);
        step take("r", "review");
        step post("r", "review", answer("a", "next", 4));
        step advance(4);
        step take("r", "writer") refused(empty);
        expect { metrics.acknowledged == 1; metrics.expired == 1; metrics.delivered == 1; }
    }
}
