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
        Failure {reason: "gateway-not-running", words: "the gateway cannot be reached, so nothing was sent"},
        Failure {reason: "private-directory-required", words: "the gateway cannot be reached, so nothing was sent"},
        Failure {reason: "bad-gateway-directory", words: "the gateway cannot be reached, so nothing was sent"},
        Failure {reason: "stale-quote", words: "the gateway changed its prices again and again"},
        Failure {reason: "sandbox-failed", words: "the tools of the agent cannot run on this computer. Check that bubblewrap is installed and can start a sandbox"},
    ]
}

/// The seconds before each new try of a call that cost nothing.
fn pauses() -> List<Int> { [2, 5, 15, 45] }

/// What the tool of one call did. `gave`: it ran, also when it refused the call
/// or was stopped at a limit. `broke`: it gave no result, in the look before a
/// question or in the call itself. `idle`: the call needed no tool.
enum ToolUse { gave, broke, idle }

/// So many replies in a row whose tools break end a turn. Each has cost a call
/// of the model.
fn mostBroken() -> Int { 3 }

/// No provider of the route worked. The name of the first one follows.
fn busy() -> String { "provider-busy-" }
fn offline() -> String { "provider-offline-" }

/// Nobody listens at the socket. A gateway that starts again makes its folder too.
fn away() -> List<String> { ["gateway-not-running", "private-directory-required", "bad-gateway-directory"] }

fn rest(text: String, start: String) -> String { slice(text, len(start), len(text)) }

fn sized(quote: Quote) -> String {
    str(quote.context) + " tokens with a reply of " + str(quote.output)
}

fn restarted(change: String) -> String {
    "the gateway started again, and " + change + ". Send the prompt again to go on with that"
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
        if len(known) > 0 { known[0].words }
        else if startswith(reason, busy()) { "the provider " + rest(reason, busy()) + " has no room now" }
        else if startswith(reason, offline()) { "the provider " + rest(reason, offline()) + " cannot be reached" }
        else { reason }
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
        step failure("provider-busy-local") expect { result == "the provider local has no room now"; };
        step failure("provider-offline-local") expect { result == "the provider local cannot be reached"; };
    }

    /// How many seconds a call waits before it goes out again after this
    /// refusal. Null ends the turn. `tries` counts the refusals of this call.
    /// Whatever can have a charge has no place here.
    query pause(reason: String, tries: Int) -> Int? {
        require tries > 0 else invalid-count;
        if reason == "stale-quote" { if tries <= 2 * len(pauses()) { 0 } else { null } }
        else if tries > len(pauses()) { null }
        else if contains(away(), reason) || startswith(reason, busy()) || startswith(reason, offline()) { pauses()[tries - 1] }
        else { null }
    }

    scenario a-new-quote-needs-no-pause {
        step pause("stale-quote", 8) expect { result == 0; };
        step pause("stale-quote", 9) expect { result == null; };
        step pause("charge-unknown", 1) expect { result == null; };
        step pause("stale-quote", 0) refused(invalid-count);
    }

    /// A status such as 500 can come after the provider has worked.
    scenario only-a-free-refusal-is-tried-again {
        step pause("provider-busy-local", 1) expect { result == 2; };
        step pause("provider-offline-local", 2) expect { result == 5; };
        step pause("gateway-not-running", 4) expect { result == 45; };
        step pause("private-directory-required", 1) expect { result == 2; };
        step pause("provider-busy-local", 5) expect { result == null; };
        step pause("provider-http-500", 1) expect { result == null; };
        step pause("provider-http-400", 1) expect { result == null; };
        step pause("interrupted-stream", 1) expect { result == null; };
    }

    /// How many replies in a row had only tools that broke, with the one that made
    /// these calls. A group of reads is one reply. Too many end the turn, so that
    /// nobody pays a model that can do nothing.
    query broken(before: Int, calls: List<ToolUse>) -> Int {
        require before >= 0, len(calls) > 0 else invalid-count;
        let now = if contains(calls, ToolUse.gave) { 0 } else if contains(calls, ToolUse.broke) { before + 1 } else { before };
        require now < mostBroken() else sandbox-failed;
        now
    }

    scenario tools-that-only-break-end-the-turn {
        step broken(0, [ToolUse.broke]) expect { result == 1; };
        step broken(1, [ToolUse.broke, ToolUse.broke]) expect { result == 2; };
        step broken(2, [ToolUse.idle]) expect { result == 2; };
        step broken(2, [ToolUse.broke, ToolUse.gave]) expect { result == 0; };
        step broken(2, [ToolUse.broke]) refused(sandbox-failed);
        step broken(0, []) refused(invalid-count);
        step failure("sandbox-failed") expect { result == "the tools of the agent cannot run on this computer. Check that bubblewrap is installed and can start a sandbox"; };
    }

    /// A gateway that started again takes only its own quotes. Null lets the
    /// call go out with the new one, because it costs no more than the turn
    /// began with. Otherwise a person decides.
    query renewed(agreed: Quote, offered: Quote) -> String? {
        require validQuote(agreed), validQuote(offered), offered.alias == agreed.alias else bad-quote;
        if offered.context != agreed.context || offered.output != agreed.output {
            restarted("this model now takes " + sized(offered) + " instead of " + sized(agreed))
        } else if offered.ceiling > agreed.ceiling {
            restarted("a call of this model now costs up to " + dollars(offered.ceiling) + " instead of " + dollars(agreed.ceiling))
        } else { null }
    }

    scenario a-new-quote-costs-no-more {
        step renewed(Quote {alias: "code", context: 4096, output: 1024, ceiling: 5000, revision: 1}, Quote {alias: "code", context: 4096, output: 1024, ceiling: 5000, revision: 2}) expect { result == null; };
        step renewed(Quote {alias: "code", context: 4096, output: 1024, ceiling: 5000, revision: 1}, Quote {alias: "code", context: 4096, output: 1024, ceiling: 4000, revision: 2}) expect { result == null; };
        step renewed(Quote {alias: "code", context: 4096, output: 1024, ceiling: 5000, revision: 1}, Quote {alias: "code", context: 4096, output: 1024, ceiling: 6000, revision: 2})
            expect { result == "the gateway started again, and a call of this model now costs up to USD 0.006000 instead of USD 0.005000. Send the prompt again to go on with that"; };
        step renewed(Quote {alias: "code", context: 4096, output: 1024, ceiling: 5000, revision: 1}, Quote {alias: "code", context: 2048, output: 1024, ceiling: 4000, revision: 2})
            expect { result == "the gateway started again, and this model now takes 2048 tokens with a reply of 1024 instead of 4096 tokens with a reply of 1024. Send the prompt again to go on with that"; };
        step renewed(Quote {alias: "code", context: 4096, output: 1024, ceiling: 5000, revision: 1}, Quote {alias: "other", context: 4096, output: 1024, ceiling: 5000, revision: 2}) refused(bad-quote);
    }
}
