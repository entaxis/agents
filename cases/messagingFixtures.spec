systems 2

package messaging;

use agentic-sdk;
use team;

fn announce(id: agentic-sdk::MessageId, patch: String) -> agentic-sdk::Note {
    agentic-sdk::Note {id: id, target: team::subject(patch).target, destination: agentic-sdk::MessageDestination.channel("patches"),
        content: agentic-sdk::MessageContent.patch, expires: 10}
}

fn answer(id: agentic-sdk::MessageId, question: agentic-sdk::MessageId, expires: agentic-sdk::TeamTick) -> agentic-sdk::Note {
    agentic-sdk::Note {id: id, target: team::subject("p7").target, destination: agentic-sdk::MessageDestination.direct("writer"),
        content: agentic-sdk::MessageContent.answer(agentic-sdk::MessageResponse {question: question, verdict: agentic-sdk::TeamVerdict.accept}), expires: expires}
}

fn ask(id: agentic-sdk::MessageId) -> agentic-sdk::Note {
    agentic-sdk::Note {id: id, target: team::subject("p7").target, destination: agentic-sdk::MessageDestination.direct("review"),
        content: agentic-sdk::MessageContent.ask(agentic-sdk::Job.review), expires: 5}
}

fn office(capacity: Int) -> agentic-sdk::Network {
    agentic-sdk::Network {
        plan: team::example(agentic-sdk::Strategy.swarm, 10),
        routes: [
            agentic-sdk::MessageRoute {sender: "writer", recipient: "review"},
            agentic-sdk::MessageRoute {sender: "review", recipient: "writer"},
            agentic-sdk::MessageRoute {sender: "one", recipient: "review"},
        ],
        channels: [agentic-sdk::MessageChannel {name: "patches", publishers: ["writer"], members: ["one", "two", "review"]}],
        capacity: capacity, limit: 6,
    }
}
