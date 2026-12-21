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
