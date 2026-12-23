systems 2

package live;

use agents;
use native;

/// One generated world per user prompt or headless task. The host supplies
/// its private parameters before the first operation, never from a reply.
instance codingSession {
    system: native::NativeSession;
}

struct Round {
    prompt: String;
    answer: String;
}

/// A quote is denominated in millionths of a US dollar. The model service
/// alone sees the configured upstream, wire, prices and credential handle.
struct Quote {
    alias: String;
    context: Int;
    output: Int;
    ceiling: Int;
    revision: Int;
}

struct Profile {
    needs: native::Requirements;
    offer: native::Offer;
}

enum Kind { text, number, flag }

/// The runner supplies the declaration of a terminal tool. It is absent
/// from interactive chat. The work contract judges its typed result.
struct Field {
    name: String;
    kind: Kind;
    required: Bool;
}

struct Request {
    version: Int;
    quote: Quote;
    previous: List<Round>;
    fields: List<Field>;
    instructions: String;
    prompt: String;
    tools: agents::ToolGrants;
    history: List<List<agents::WorkspaceObservation>>;
}

fn validQuote(q: Quote) -> Bool {
    matches_regex(q.alias, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
        && q.output > 0 && q.output < q.context && q.context <= 4194304
        && q.ceiling >= 0 && q.revision > 0
}

fn observations(entry: agents::Exchange) -> List<agents::WorkspaceObservation> {
    let call = agents::workspaceCall(entry.call);
    match entry.reply {
        agents::ToolReply.workspace(report) => if call != null && agents::workspaceTool(call.action) == report.tool {
            [agents::WorkspaceObservation {call: call, result: report.result}]
        } else { [] },
        agents::ToolReply.reads(items) => if entry.call == agents::Call.reads(map(items, |item| item.call)) { items } else { [] },
        _ => [],
    }
}

fn admissible(body: Request) -> Bool {
    let ids = map(flatten(body.history), |e| e.call.id);
    let allowed = native::workspaceTools(native::WorkspaceAccess.write, native::Role.coder);
    (body.version == 1 || body.version == 2 && len(body.fields) == 0) && validQuote(body.quote)
        && len(body.fields) <= 64 && len(set(map(body.fields, |f| f.name))) == len(body.fields)
        && all(body.fields, |f| trim(f.name) != "")
        && trim(body.prompt) != "" && len(body.previous) <= 32
        && all(body.previous, |r| trim(r.prompt) != "" && trim(r.answer) != "")
        && len(set(body.tools)) == len(body.tools) && all(body.tools, |t| contains(allowed, t))
        && len(body.history) < 128 && len(set(ids)) == len(ids)
        && all(body.history, |items| if len(items) == 1 { agents::validWorkspaceCall(items[0].call) }
            else { body.version == 2 && agents::readBatch(map(items, |e| e.call)) })
}

/// Resolve the local role and budget independently of the provider. A
/// single SDK route pins the gateway quote, not an individual provider.
system ModelClient {
    query profile(quote: Quote, role: native::Role, budget: Int, expires: Int) -> Profile {
        require validQuote(quote), budget >= 0, expires > 0 else bad-quote;
        require contains([native::Role.coder, native::Role.reviewer], role) else bad-role;
        let actor = native::Actor {tenant: 1, role: role};
        Profile {
            needs: native::Requirements {
                actor: actor, revision: quote.revision, alias: quote.alias, region: native::Region.unrestricted,
                classification: native::Classification.standard, context: quote.context, maxOutput: quote.output,
                structured: false, routes: [native::Route.primary], budget: budget, expires: expires,
            },
            offer: native::Offer {
                actor: actor, revision: quote.revision, alias: quote.alias, route: native::Route.primary,
                region: native::Region.unrestricted, restricted: false, tools: true, structured: false, pinned: true,
                context: quote.context, output: quote.output, ceiling: native::Ceiling.guaranteed(quote.ceiling),
                expires: expires,
            },
        }
    }

    /// Keep ownership, attempt numbers and policy outside the dialogue.
    query project(request: agents::ModelRequest, quote: Quote, previous: List<Round>, fields: List<Field>) -> Request {
        require request.model == quote.alias, validQuote(quote) else bad-quote;
        let history: List<List<agents::WorkspaceObservation>> = map(request.history, |e| observations(e));
        require all(history, |items| len(items) > 0) else wrong-history;
        let reads = any(request.tools, |t| contains(agents::readTools(), t)) || any(history, |items| len(items) > 1);
        let body = Request {
            version: if len(fields) == 0 && reads { 2 } else { 1 },
            quote: quote, previous: previous, fields: fields, instructions: request.instructions, prompt: request.prompt,
            tools: request.tools, history: history,
        };
        require admissible(body) else bad-request;
        body
    }
}

/// One local, owner-authenticated ingress. Admission uses a freshly
/// resolved quote. A restarted gateway cannot inherit a pending call.
system ModelIngress {
    /// Keep a suffix of complete earlier conversations. The wire measures
    /// the request with short read excerpts, including both JSON encodings.
    /// If even that preview is too large, devote all space to this turn.
    query priorStart(budget: Int, preview: Int, pairs: List<Int>) -> Int {
        require budget >= 0, preview >= 0, len(pairs) <= 32 else invalid-size;
        require all(pairs, |n| n > 0), sum(pairs) <= preview else invalid-size;
        let fits = filter(range(len(pairs)), |i| preview - sum(slice(pairs, 0, i)) <= budget);
        if len(fits) > 0 { fits[0] } else { len(pairs) }
    }

    scenario prior-window {
        step priorStart(100, 100, [12, 14]) expect { result == 0; };
        step priorStart(100, 110, [12, 14]) expect { result == 1; };
        step priorStart(100, 130, [12, 14]) expect { result == 2; };
        step priorStart(100, 130, []) expect { result == 0; };
        step priorStart(100, 10, [11]) refused(invalid-size);
    }

    query reads(calls: List<agents::WorkspaceCall>) -> Bool {
        agents::readBatch(calls)
    }

    query admit(body: Request, current: Quote) -> Bool {
        require admissible(body) else bad-request;
        require body.quote == current else stale-quote;
        true
    }

    query finish(fields: List<Field>, history: List<List<agents::WorkspaceObservation>>, id: String) -> Bool {
        require len(fields) > 0 else tool-denied;
        require matches_regex(id, "^[a-zA-Z0-9][a-zA-Z0-9_.:-]{0,127}$") else invalid-id;
        require !any(flatten(history), |e| e.call.id == id) else reused-id;
        true
    }

    query price(promptTokens: Int, output: Int, promptRate: Int, completionRate: Int) -> Int {
        require promptTokens >= 0, promptTokens <= 4194304, output >= 0, output <= 4194304 else invalid-usage;
        require promptRate >= 0, promptRate <= 1000000000, completionRate >= 0, completionRate <= 1000000000 else invalid-price;
        let scaled = promptTokens * promptRate + output * completionRate;
        floor((scaled + 999999) / 1000000)
    }

    scenario metering {
        step price(100, 8, 400000, 1600000) expect { result == 53; };
        step price(0, 0, 400000, 1600000) expect { result == 0; };
        step price(-1, 0, 0, 0) refused(invalid-usage);
        step price(1, 0, -1, 0) refused(invalid-price);
    }
}
