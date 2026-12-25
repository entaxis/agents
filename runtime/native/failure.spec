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

/// What a person can check when the provider refuses a request. The gateway
/// makes the code from the message of the provider, which can hold private text
/// and goes nowhere.
struct Refusal {
    codes: List<String>;
    words: String;
}

fn refusals() -> List<Refusal> {
    [
        Refusal {codes: ["no-host", "provider-filter"], words: "no host may take it. Check that the host of the route asks no more than the price cap, keeps no data and takes every parameter"},
        Refusal {codes: ["no-endpoints"], words: "no host offers the model for it. Check the name of the model and the host of the route"},
        Refusal {codes: ["model"], words: "it knows no such model, or no host may take it. Check the name of the model and the price cap"},
        Refusal {codes: ["price"], words: "the host asks more than the price cap. Check the prices of the host and the cap of the route"},
        Refusal {codes: ["data-policy", "privacy", "retention"], words: "no host meets the no-data condition. Check that the host of the route keeps no data, and the privacy settings of the account"},
        Refusal {codes: ["parameters", "tools"], words: "the host does not take every parameter. Check the effort and the output of the route, and that its model can call tools"},
        Refusal {codes: ["region"], words: "the model is not offered in this region. Check the host of the route"},
        Refusal {codes: ["max-tokens"], words: "the reply may not be this long. Check the output of the route"},
        Refusal {codes: ["credits"], words: "the credits do not cover it. Check the credits of the account and the limit of its key"},
        Refusal {codes: ["auth"], words: "the key is not accepted. Check the key of the route in the gateway settings"},
        Refusal {codes: ["guardrail"], words: "a guardrail of the account forbids it. Check the guardrails of the account"},
    ]
}

/// Two statuses say it without a message.
fn refusalCode(reason: String) -> String {
    if startswith(reason, "provider-http-401") { "auth" }
    else if startswith(reason, "provider-http-402") { "credits" }
    else { reason }
}

extend system ModelClient {
    /// Why a turn ended, for a person and for the agent that gave a part of its
    /// work away. A reason without words of its own stays as it is.
    query failure(reason: String) -> String {
        let known = filter(failures(), |f| f.reason == reason);
        if len(known) == 0 { reason } else { known[0].words }
    }

    /// The same for a person, when the provider answered with an error. Null
    /// for all else. The model reads the bare reason, because it can change none
    /// of this.
    query refusal(reason: String, route: String?) -> String? {
        let place = if route == null { "the route" } else { "the route " + route };
        let code = refusalCode(reason);
        let known = filter(refusals(), |r| len(filter(r.codes, |c| code == c || endswith(code, "-" + c))) > 0);
        if !startswith(reason, "provider-http-") { null }
        else if len(known) == 0 { "The provider answered on " + place + " with an error (" + reason + ")" }
        else { "The provider refused the request on " + place + ": " + known[0].words + " (" + reason + ")" }
    }

    scenario a-refusal-names-what-to-check {
        step refusal("provider-http-404-no-host", "code")
            expect { result == "The provider refused the request on the route code: no host may take it. Check that the host of the route asks no more than the price cap, keeps no data and takes every parameter (provider-http-404-no-host)"; };
        step refusal("provider-http-402-max-tokens", null)
            expect { result == "The provider refused the request on the route: the credits do not cover it. Check the credits of the account and the limit of its key (provider-http-402-max-tokens)"; };
        step refusal("provider-http-500", "code")
            expect { result == "The provider answered on the route code with an error (provider-http-500)"; };
        step refusal("silent-stream", "code") expect { result == null; };
        step failure("provider-http-404-no-host") expect { result == "provider-http-404-no-host"; };
    }

    scenario a-lost-reply-has-words {
        step failure("silent-stream") expect { result == "the provider sent nothing for too long, so the gateway gave the reply up"; };
        step failure("invalid-call") expect { result == "invalid-call"; };
    }
}
