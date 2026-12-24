systems 2

package inbound;

use agentic-sdk;

fn mention(event: agentic-sdk::EventId, sender: String, origin: agentic-sdk::InboundOrigin, timestamp: agentic-sdk::Timestamp, root: agentic-sdk::Timestamp?) -> agentic-sdk::Mention {
    agentic-sdk::Mention {
        event: event, workspace: "T1", channel: "C1", sender: sender,
        origin: origin, timestamp: timestamp, thread: root, issue: 42,
    }
}

fn support() -> agentic-sdk::Subscription {
    agentic-sdk::Subscription {
        tenant: 8, app: "A1", installation: "I1", workspace: "T1", channel: "C1", member: "U1",
        revision: 7, capacity: 3, lease: 5, attempts: 2,
    }
}
