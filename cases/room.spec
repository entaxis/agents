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
}

instance room {
    system: ReviewRoom;
}
