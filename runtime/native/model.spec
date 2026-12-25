systems 2

package live;

use agentic-sdk;

/// One generated world per user prompt or headless task. The host supplies
/// its private parameters before the first operation, never from a reply.
instance codingSession {
    system: agentic-sdk::NativeSession;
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
    needs: agentic-sdk::Requirements;
    offer: agentic-sdk::Offer;
}

enum Kind { text, number, flag }

struct Objection {
    fault: Fault;
    why: String;
}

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
    tools: agentic-sdk::ToolGrants;
    history: List<List<agentic-sdk::WorkspaceObservation>>;
}

fn validQuote(q: Quote) -> Bool {
    matches_regex(q.alias, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$")
        && q.output > 0 && q.output < q.context && q.context <= 4194304
        && q.ceiling >= 0 && q.revision > 0
}

/// The model reads that the end is near while a quarter of its calls is left,
/// at most 8. A model that only sees its tools gone calls one anyway.
fn ending(left: Int, limit: Int, task: Bool) -> String {
    if left == 1 && task { "This is the last model call for this task. The result of any other tool can no longer be used, so only finish ends the task. Call finish now, and report what is done and what is not." }
    else if left == 1 { "This is the last model call for this prompt, and it offers no tool. Answer now, as text: what you found, what you changed and what is left to do." }
    else if left > min(8, floor(limit / 4)) { "" }
    else { str(left) + " model calls are left, this one included. " + (if task { "Only finish counts in the last one." } else { "The last one offers no tool." }) }
}

/// A note to the model follows the prompt. The wire moves it behind the tool
/// results, where a model reads it last.
fn noteMark() -> String { "\n\n[Note: " }

fn noted(prompt: String, texts: List<String>) -> String {
    let said = filter(texts, |t| t != "");
    if len(said) == 0 { prompt } else { prompt + noteMark() + fold(said, "", |all, t| if all == "" { t } else { all + " " + t }) + "]" }
}

/// An earlier answer takes at most a quarter of the context, so that the
/// newest one fits beside the next request. Its start holds what matters.
fn earlier(round: Round, quote: Quote) -> Round {
    let room: Int = floor((quote.context - quote.output) / 4);
    if len(round.answer) <= room { round }
    else { Round {prompt: round.prompt, answer: slice(round.answer, 0, room) + " [shortened to fit context]"} }
}

fn observations(entry: agentic-sdk::SessionExchange) -> List<agentic-sdk::WorkspaceObservation> {
    let call = agentic-sdk::workspace_call(entry.call);
    match entry.reply {
        agentic-sdk::ToolReply.workspace(report) => if call != null && agentic-sdk::workspace_action_tool(call.action) == report.tool {
            [agentic-sdk::WorkspaceObservation {call: call, result: report.result}]
        } else { [] },
        agentic-sdk::ToolReply.reads(items) => if entry.call == agentic-sdk::Call.reads(map(items, |item| item.call)) { items } else { [] },
        _ => [],
    }
}

fn admissible(body: Request) -> Bool {
    let ids = map(flatten(body.history), |e| e.call.id);
    let allowed = append(agentic-sdk::workspace_tool_grants(agentic-sdk::WorkspaceAccess.ask, agentic-sdk::ActorRole.coder), agentic-sdk::Tool.delegate);
    (body.version == 1 || body.version == 2 && len(body.fields) == 0) && validQuote(body.quote)
        && len(body.fields) <= 64 && len(set(map(body.fields, |f| f.name))) == len(body.fields)
        && all(body.fields, |f| trim(f.name) != "")
        && trim(body.prompt) != "" && len(body.previous) <= 32
        && all(body.previous, |r| trim(r.prompt) != "" && trim(r.answer) != "")
        && len(set(body.tools)) == len(body.tools) && all(body.tools, |t| contains(allowed, t))
        && len(body.history) < 128 && len(set(ids)) == len(ids)
        && all(body.history, |items| if len(items) == 1 { agentic-sdk::valid_workspace_call(items[0].call) }
            else { body.version == 2 && agentic-sdk::valid_read_batch(map(items, |e| e.call)) })
}

/// Resolve the local role and budget independently of the provider. A
/// single SDK route pins the gateway quote, not an individual provider.
system ModelClient {
    query profile(quote: Quote, role: agentic-sdk::ActorRole, budget: Int, expires: Int) -> Profile {
        require validQuote(quote), budget >= 0, expires > 0 else bad-quote;
        require contains([agentic-sdk::ActorRole.coder, agentic-sdk::ActorRole.reviewer], role) else bad-role;
        let actor = agentic-sdk::Actor {tenant: 1, role: role};
        Profile {
            needs: agentic-sdk::Requirements {
                actor: actor, revision: quote.revision, alias: quote.alias, region: agentic-sdk::ServiceRegion.unrestricted,
                classification: agentic-sdk::Classification.standard, context: quote.context, maxOutput: quote.output,
                structured: false, routes: [agentic-sdk::RouteTier.primary], budget: budget, expires: expires,
            },
            offer: agentic-sdk::Offer {
                actor: actor, revision: quote.revision, alias: quote.alias, route: agentic-sdk::RouteTier.primary,
                region: agentic-sdk::ServiceRegion.unrestricted, restricted: false, tools: true, structured: false, pinned: true,
                context: quote.context, output: quote.output, ceiling: agentic-sdk::Ceiling.guaranteed(quote.ceiling),
                expires: expires,
            },
        }
    }

    /// Keep ownership, attempt numbers and policy outside the dialogue. The
    /// refusal says why the last reply was refused, and `call` is the number
    /// of this model call out of `limit`.
    query project(request: agentic-sdk::ModelRequest, quote: Quote, previous: List<Round>, fields: List<Field>, call: Int, limit: Int, refusal: String) -> Request {
        require request.model == quote.alias, validQuote(quote) else bad-quote;
        let history: List<List<agentic-sdk::WorkspaceObservation>> = map(request.history, |e| observations(e));
        require all(history, |items| len(items) > 0) else wrong-history;
        let reads = any(request.tools, |t| contains(agentic-sdk::read_tools(), t)) || any(history, |items| len(items) > 1);
        let task = len(fields) > 0;
        let left: Int = limit - call + 1;
        // A chat without a project never had a tool to lose.
        let end = if left < 1 || !task && len(history) == 0 { "" } else { ending(left, limit, task) };
        let body = Request {
            version: if len(fields) == 0 && reads { 2 } else { 1 },
            quote: quote, previous: map(previous, |r| earlier(r, quote)), fields: fields,
            instructions: request.instructions, prompt: noted(request.prompt, [refusal, end]),
            tools: request.tools, history: history,
        };
        require admissible(body) else bad-request;
        body
    }

    /// Why the arguments of a refused call are wrong: the name for a record and
    /// the words for the model.
    query objection(action: agentic-sdk::WorkspaceAction) -> Objection {
        let found = fault(action);
        Objection {fault: found, why: faultText(found)}
    }

    scenario wrong-paths {
        step objection(agentic-sdk::WorkspaceAction.list_files(agentic-sdk::ListFiles {path: " "})) expect { result.fault == Fault.empty_path; };
        step objection(agentic-sdk::WorkspaceAction.write_file(agentic-sdk::WriteFile {path: "/etc/../a", content: ""})) expect { result.fault == Fault.absolute_path; };
        step objection(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "a/../../b", offset: 0, limit: 1})) expect { result.fault == Fault.parent_folder; };
        step objection(agentic-sdk::WorkspaceAction.delete_file(agentic-sdk::DeleteFile {path: "a/.git/config"})) expect { result.fault == Fault.protected_folder; };
        step objection(agentic-sdk::WorkspaceAction.outline(agentic-sdk::FileOutline {path: "../a"})) expect { result.fault == Fault.parent_folder; };
        step objection(agentic-sdk::WorkspaceAction.search(agentic-sdk::FileSearch {path: "src/", query: "a"})) expect { result.fault == Fault.extra_slash; };
        step objection(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "a//b", before: "", after: ""}))
            expect { result == Objection {fault: Fault.extra_slash, why: "the path has a slash at its end or two in a row"}; };
    }

    scenario wrong-arguments {
        step objection(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "a", offset: -1, limit: 1})) expect { result.fault == Fault.line_range; };
        step objection(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "a", offset: 0, limit: 0})) expect { result.fault == Fault.line_range; };
        step objection(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "a", offset: 0, limit: 1001})) expect { result.fault == Fault.line_range; };
        step objection(agentic-sdk::WorkspaceAction.search(agentic-sdk::FileSearch {path: "a", query: " "})) expect { result.fault == Fault.empty_query; };
        step objection(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "a", before: "", after: ""})) expect { result.fault == Fault.empty_text; };
        step objection(agentic-sdk::WorkspaceAction.edit_file(agentic-sdk::EditFile {path: "a", before: "b", after: "b"}))
            expect { result == Objection {fault: Fault.same_text, why: "the old and the new text are the same"}; };
        step objection(agentic-sdk::WorkspaceAction.read_file(agentic-sdk::ReadFile {path: "a", offset: 0, limit: 1000})) expect { result.fault == Fault.other; };
        step objection(agentic-sdk::WorkspaceAction.run_check(agentic-sdk::RunCheck {task: agentic-sdk::CheckTask.test})) expect { result.fault == Fault.other; };
    }

    scenario wrong-places {
        step objection(agentic-sdk::WorkspaceAction.create_folder(agentic-sdk::CreateFolder {path: "."})) expect { result.fault == Fault.project_folder; };
        step objection(agentic-sdk::WorkspaceAction.delete_file(agentic-sdk::DeleteFile {path: "./."})) expect { result.fault == Fault.project_folder; };
        step objection(agentic-sdk::WorkspaceAction.delete_folder(agentic-sdk::DeleteFolder {path: "."}))
            expect { result == Objection {fault: Fault.project_folder, why: "the path names the project folder itself"}; };
        step objection(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "../a", to: "/b"})) expect { result.fault == Fault.parent_folder; };
        step objection(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "a", to: "/b"})) expect { result.fault == Fault.absolute_path; };
        step objection(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "a", to: "."})) expect { result.fault == Fault.project_folder; };
        step objection(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "a", to: "./a/b"}))
            expect { result == Objection {fault: Fault.same_place, why: "nothing can move to its own path or into itself"}; };
        step objection(agentic-sdk::WorkspaceAction.move_file(agentic-sdk::MoveFile {path: "a", to: "b"})) expect { result.fault == Fault.other; };
    }

    scenario wrong-tasks {
        step objection(agentic-sdk::WorkspaceAction.delegate(agentic-sdk::Delegate {tasks: []}))
            expect { result == Objection {fault: Fault.tasks, why: "a call takes 1 to 6 tasks, each with a full instruction and a title of its own with at most 80 characters"}; };
    }
}

/// One local, owner-authenticated ingress. Admission uses a freshly
/// resolved quote. A restarted gateway cannot inherit a pending call.
system ModelIngress {
    query reads(calls: List<agentic-sdk::WorkspaceCall>) -> Bool {
        agentic-sdk::valid_read_batch(calls)
    }

    query admit(body: Request, current: Quote) -> Bool {
        require admissible(body) else bad-request;
        require body.quote == current else stale-quote;
        true
    }

    query finish(fields: List<Field>, history: List<List<agentic-sdk::WorkspaceObservation>>, id: String) -> Bool {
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

    /// Which refused replies the model may replace, all out of one count. A
    /// task ends at a call of a tool that it does not have, and at a used ID.
    query replaceable(reason: String, task: Bool) -> Bool {
        contains(["invalid-provider-result", "output-limit", "invalid-batch", "invalid-call"], reason)
            || !task && contains(["reused-id", "tool-denied"], reason)
    }

    scenario a-task-ends-at-a-call-that-is-denied {
        step replaceable("invalid-provider-result", true) expect { result; };
        step replaceable("output-limit", true) expect { result; };
        step replaceable("invalid-batch", true) expect { result; };
        step replaceable("invalid-call", true) expect { result; };
        step replaceable("tool-denied", true) expect { !result; };
        step replaceable("reused-id", true) expect { !result; };
        step replaceable("tool-denied", false) expect { result; };
        step replaceable("bad-answer", false) expect { !result; };
    }

    /// The reason of a reply that nobody can read. The bill tells whether it
    /// used all the output that the request allows, and so was cut off.
    query unreadable(output: Int, limit: Int) -> String {
        if output >= limit { "output-limit" } else { "invalid-provider-result" }
    }

    scenario a-reply-that-was-cut-off {
        step unreadable(8192, 8192) expect { result == "output-limit"; };
        step unreadable(8191, 8192) expect { result == "invalid-provider-result"; };
    }

    /// Whether the text of a reply that was cut off is the answer of its prompt.
    /// It is paid, and a person can ask for the rest. A task has to end with its
    /// call, so it asks again.
    query answers(text: String, task: Bool) -> Bool { !task && trim(text) != "" }

    scenario a-text-that-was-cut-off-is-an-answer {
        step answers("The first half", false) expect { result; };
        step answers(" \n", false) expect { !result; };
        step answers("The first half", true) expect { !result; };
    }

    /// The prompt and its note, or the prompt alone.
    query spoken(prompt: String) -> List<String> {
        let parts = split(prompt, noteMark());
        let last = len(parts) - 1;
        if last < 1 { [prompt] }
        else { [fold(slice(parts, 1, last), parts[0], |all, t| all + noteMark() + t), trim(noteMark()) + " " + parts[last]] }
    }

    scenario note-stands-alone {
        step spoken("Look") expect { result == ["Look"]; };
        step spoken(noted("Look", ["", ""])) expect { result == ["Look"]; };
        step spoken(noted("Look", ["No.", "Now."])) expect { result == ["Look", "[Note: No. Now.]"]; };
        step spoken(noted("Look\n\n[Note: mine]", ["No."])) expect { result == ["Look\n\n[Note: mine]", "[Note: No.]"]; };
    }
}
