systems 2

use messaging;
use team;
use agents;

system ReviewRoom {
    part writer: messaging::Participant { run: "r", member: "writer" };
    part reviewer: messaging::Participant { run: "r", member: "review" };
    part mailbox: messaging::Mailbox {};

    #[atomic(true)]
    link author: writer.remote -> mailbox.messages {
        deliver writer.Sent => mailbox.post { run: "r", sender: "writer" };
        deliver writer.Requested => mailbox.take { run: "r", member: "writer" };
        deliver writer.Accepted => mailbox.acknowledge { run: "r", member: "writer" };
    };

    #[atomic(true)]
    link review: reviewer.remote -> mailbox.messages {
        deliver reviewer.Sent => mailbox.post { run: "r", sender: "review" };
        deliver reviewer.Requested => mailbox.take { run: "r", member: "review" };
        deliver reviewer.Accepted => mailbox.acknowledge { run: "r", member: "review" };
    };

    #[atomic(true), affects([reviewer])]
    link receipts: mailbox.clients -> writer.incoming {
        deliver mailbox.Received => writer.receive, reviewer.receive;
        route mailbox.Received = target == "writer" && event.member == "writer" || target == "reviewer" && event.member == "review";
        deliver mailbox.Cleared => writer.clear, reviewer.clear;
        route mailbox.Cleared = target == "writer" && event.member == "writer" || target == "reviewer" && event.member == "review";
        deliver mailbox.Advanced => writer.advance, reviewer.advance;
        deliver mailbox.Revoked => writer.revoke, reviewer.revoke;
    };

    event Installed { target: agents::CheckInvocation; network: messaging::Network; }
    event Question { note: messaging::Note; }
    event Answer { note: messaging::Note; }

    deliver {
        Installed: [mailbox.configure];
        Question: [writer.post];
        Answer: [reviewer.post];
    }

    operation start() {
        emit Installed {target: team::subject("p7"), network: messaging::office(2)};
        update {};
    }

    operation ask() {
        emit Question {note: messaging::ask("q")};
        update {};
    }

    operation reply() {
        emit Answer {note: messaging::answer("a", "q", 4)};
        update {};
    }

    operation announce() {
        emit Question {note: messaging::announce("new", "p7")};
        update {};
    }

    scenario routedReview {
        step start();
        step ask() * 2;
        step reviewer.next();
        step writer.read() refused(empty);
        step reviewer.read() expect {
            result.run == "r"; result.cursor == 1;
            result.message == messaging::Message {sender: "writer", note: messaging::ask("q")};
        };
        step reviewer.acknowledge(cursor: 1);
        step reviewer.read() refused(empty);
        step reply() * 2;
        step writer.next();
        step writer.read() expect {
            result.run == "r"; result.cursor == 1;
            result.message == messaging::Message {sender: "review", note: messaging::answer("a", "q", 4)};
        };
        step writer.acknowledge(cursor: 1);
        step announce();
        step reviewer.next();
        step reviewer.read() expect {
            result.run == "r"; result.cursor == 2;
            result.message == messaging::Message {sender: "writer", note: messaging::announce("new", "p7")};
        };
        step mailbox.counts() expect {
            result == messaging::Counts {posted: 3, pending: 2, delivered: 1, acknowledged: 2, expired: 0, withdrawn: 0};
        };
        step mailbox.advance(at: 10);
        step mailbox.counts() expect {
            result == messaging::Counts {posted: 3, pending: 0, delivered: 0, acknowledged: 2, expired: 3, withdrawn: 0};
        };
        step reviewer.read() refused(empty);
        step mailbox.revoke();
        step reviewer.read() refused(denied);
        step writer.next() refused(denied);
        expect { parts.mailbox.revoked; parts.writer.revoked; parts.reviewer.revoked; }
    }
}

instance room {
    system: ReviewRoom;
}
