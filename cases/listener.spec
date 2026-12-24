systems 2

/// Normalized observations only. An envelope is local to the authenticated connection.
system MentionCase {
    part inbox: agentic-sdk::MentionInbox {};

    event Installed { subscription: agentic-sdk::Subscription; }
    event Delivered { tenant: agentic-sdk::InboundTenant; app: String; installation: String; revision: agentic-sdk::InboundRevision; message: agentic-sdk::Mention; }

    deliver {
        Installed: [inbox.install];
        Delivered: [inbox.receive];
    }

    operation install() {
        emit Installed {subscription: inbound::support()};
        update {};
    }

    operation receive(sender: String, origin: agentic-sdk::InboundOrigin) {
        emit Delivered {
            tenant: 8, app: "A1", installation: "I1", revision: 7,
            message: inbound::mention("E1", sender, origin, "10.200", null),
        };
        update {};
    }
}

instance listener {
    system: MentionCase;
}
