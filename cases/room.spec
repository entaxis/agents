systems 2

use messaging;
use team;
use agents;

system ReviewRoom {
    part writer: messaging::Participant {};
    part reviewer: messaging::Participant {};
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
