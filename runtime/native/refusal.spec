systems 2

package live;

use agentic-sdk;

/// The calls of a reply that runs nothing, and the rule that they break. One
/// wrong call refuses the whole reply, so the model has to read which.

/// `unknown`: no tool has its name. `broken`: its arguments are no JSON object.
/// `unfit`: its tool has other parameters.
enum Reading { fits, unknown, broken, unfit }

/// One call as the model wrote it. `call` is null when nobody can read it, and
/// for `finish`, which is no tool of the workspace.
struct Written {
    name: String;
    reading: Reading;
    call: agentic-sdk::WorkspaceCall?;
}

/// A name of the model stands in a note to it only when it looks like one.
fn writtenName(name: String) -> String {
    if matches_regex(name, "^[a-zA-Z0-9_.:-]{1,64}$") { "the name " + name } else { "the name in this call" }
}

fn unread(one: Written) -> String {
    match one.reading {
        Reading.fits => "",
        Reading.unknown => "no tool has " + writtenName(one.name),
        Reading.broken => "the arguments of " + one.name + " are no complete JSON object",
        Reading.unfit => "the arguments of " + one.name + " have a parameter that is missing, unknown, given twice or of a wrong type",
    }
}

/// What is wrong with a call in a group.
fn groupedFault(one: Written) -> String {
    let call = one.call;
    if one.reading != Reading.fits { unread(one) }
    else if call == null || !contains(agentic-sdk::read_tools(), agentic-sdk::workspace_action_tool(call.action)) {
        one.name + " must be the only call in a reply, because a group takes reads only"
    }
    else if !agentic-sdk::valid_workspace_call(call) { one.name + " in the group: " + faultText(fault(call.action)) }
    else { "" }
}

fn crowd(calls: List<Written>, parallel: Bool) -> String {
    let count = len(calls);
    let ids = map(filter(calls, |c| c.call != null), |c| c.call.id);
    if !parallel && count > 1 { "a reply takes one call here, and this one has " + str(count) }
    else if count > 8 { "a group takes 8 reads at most, and this one has " + str(count) + " calls" }
    else if len(set(ids)) < len(ids) { "two calls of the group have the same ID" }
    else { "" }
}

extend system ModelIngress {
    /// All rules that the calls of a reply break, each once. Null lets them
    /// pass. One call alone meets the rules for its arguments later.
    query misfit(calls: List<Written>, parallel: Bool) -> String? {
        require len(calls) > 0 else empty-reply;
        let each: List<String> = map(calls, |c| if parallel && len(calls) > 1 { groupedFault(c) } else { unread(c) });
        let all: List<String> = filter(append(each, crowd(calls, parallel)), |t| t != "");
        let rules: List<String> = fold(all, [], |told, t| if contains(told, t) { told } else { append(told, t) });
        if len(rules) == 0 { null } else { join_with(slice(rules, 0, 4), ". Also, ") }
    }

    scenario each-broken-rule-has-its-words {
        step misfit([listCall("a", "src")], true) expect { result == null; };
        step misfit([listCall("a", "src"), listCall("b", "docs")], true) expect { result == null; };
        step misfit([listCall("a", "src"), listCall("b", "docs")], false)
            expect { result == "a reply takes one call here, and this one has 2"; };
        step misfit(map(range(9), |i| listCall("c" + str(i), "src")), true)
            expect { result == "a group takes 8 reads at most, and this one has 9 calls"; };
        step misfit([listCall("a", "src"), listCall("a", "docs")], true)
            expect { result == "two calls of the group have the same ID"; };
        step misfit([listCall("a", "src"), listCall("b", "/etc")], true)
            expect { startswith(result, "list_files in the group: the path must be relative"); };
        step misfit([listCall("a", "src"), Written {name: "finish", reading: Reading.fits, call: null}], true)
            expect { result == "finish must be the only call in a reply, because a group takes reads only"; };
        step misfit([Written {name: "Bash", reading: Reading.unknown, call: null}], true)
            expect { result == "no tool has the name Bash"; };
        step misfit([Written {name: "a b", reading: Reading.unknown, call: null}], true)
            expect { result == "no tool has the name in this call"; };
        step misfit([Written {name: "search", reading: Reading.broken, call: null}], false)
            expect { result == "the arguments of search are no complete JSON object"; };
        step misfit([], true) refused(empty-reply);
    }

    /// The model can mend all of them at once.
    scenario every-rule-once {
        step misfit([listCall("a", "src"), Written {name: "read_file", reading: Reading.unfit, call: null}, Written {name: "read_file", reading: Reading.unfit, call: null},
            Written {name: "Bash", reading: Reading.unknown, call: null}], true)
            expect { result == "the arguments of read_file have a parameter that is missing, unknown, given twice or of a wrong type. Also, no tool has the name Bash"; };
    }
}

fn listCall(id: String, path: String) -> Written {
    Written {
        name: "list_files", reading: Reading.fits,
        call: agentic-sdk::WorkspaceCall {id: id, action: agentic-sdk::WorkspaceAction.list_files(agentic-sdk::ListFiles {path: path})},
    }
}
