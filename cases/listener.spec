systems 2

use inbound;

/// Normalized observations only. An envelope is local to the authenticated connection.
system MentionCase {
    part inbox: inbound::MentionInbox {};

    event Installed { subscription: inbound::Subscription; }
    event Delivered { tenant: inbound::Tenant; app: String; installation: String; revision: inbound::Revision; message: inbound::Mention; }

    deliver {
        Installed: [inbox.install];
        Delivered: [inbox.receive];
    }

    operation install() {
        emit Installed {subscription: inbound::support()};
        update {};
    }

    operation receive(sender: String, origin: inbound::Origin) {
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
