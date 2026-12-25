systems 2

package live;

/// The words for one reason. The reason itself is a name that the programs
/// compare, such as `silent-stream`.
struct Failure {
    reason: String;
    words: String;
}

/// A call of the model that brought no answer.
fn failures() -> List<Failure> {
    [
        Failure {reason: "interrupted-stream", words: "the connection to the provider broke before the reply was complete"},
        Failure {reason: "silent-stream", words: "the provider sent nothing for too long, so the gateway gave the reply up"},
        Failure {reason: "long-stream", words: "the reply took too long in all, so the gateway gave it up"},
        Failure {reason: "oversized-stream", words: "the reply was larger than the gateway takes"},
        Failure {reason: "incomplete-stream", words: "the reply ended in the middle"},
        Failure {reason: "missing-usage", words: "the reply came without its bill"},
        Failure {reason: "provider-transport", words: "the connection to the provider failed, and nobody knows whether the call arrived"},
        Failure {reason: "charge-unknown", words: "the gateway went away before the reply was complete"},
    ]
}

extend system ModelClient {
    /// Why a turn ended, for a person and for the agent that gave a part of its
    /// work away. A reason without words of its own stays as it is.
    query failure(reason: String) -> String {
        let known = filter(failures(), |f| f.reason == reason);
        if len(known) == 0 { reason } else { known[0].words }
    }

    scenario a-lost-reply-has-words {
        step failure("silent-stream") expect { result == "the provider sent nothing for too long, so the gateway gave the reply up"; };
        step failure("invalid-call") expect { result == "invalid-call"; };
    }
}
