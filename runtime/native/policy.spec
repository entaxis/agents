systems 2

package live;

/// Whether the args name a flag, either bare or with `=value`.
fn hasCliFlag(args: List<String>, flag: String) -> Bool {
    any(args, |arg|
        arg == flag
            || (startswith(arg, flag) && slice(arg, len(flag), len(flag) + 1) == "="))
}

/// A token count at a glance: whole thousands, and one tenth above them.
fn compactTokenCount(tokens: Int) -> String {
    let n: Int = if tokens < 0 { 0 } else { tokens };
    if n < 1000 {
        str(n)
    } else {
        let whole: Int = floor(n / 1000);
        let tenth: Int = floor((n - whole * 1000) / 100);
        if tenth == 0 {
            str(whole) + "k"
        } else {
            str(whole) + "." + str(tenth) + "k"
        }
    }
}

/// The longest shared start of two names, character by character.
fn commonPrefixPair(a: String, b: String) -> String {
    let limit: Int = min(len(a), len(b));
    let shared: Int = fold(range(limit), 0, |n, i|
        if i == n && slice(a, i, i + 1) == slice(b, i, i + 1) { n + 1 } else { n });
    slice(a, 0, shared)
}

/// How many backslashes stand directly before `end` in `s`.
fn countBackslashesBefore(s: String, end: Int) -> Int {
    fold(range(end), 0, |run, k|
        if run == k && slice(s, end - 1 - k, end - k) == "\\" { run + 1 } else { run })
}

/// The index of the first unescaped `"` in `s`, or -1 when there is none.
fn closingQuoteIndex(s: String) -> Int {
    fold(range(len(s)), -1, |found, i|
        if found < 0 && slice(s, i, i + 1) == "\""
            && countBackslashesBefore(s, i) == 2 * floor(countBackslashesBefore(s, i) / 2) {
            i
        } else {
            found
        })
}

extend system ModelClient {
    /// Fail closed: an empty allowlist refuses every tool, and so does an
    /// empty tool name.
    /// The spending line of a chat: what it cost, its exchanges and its meter.
    query usageLine(spent: String, budget: String, exchanges: Int, meter: String) -> String {
        spent + " spent of " + budget + " · " + str(exchanges)
            + (if exchanges == 1 { " exchange · " } else { " exchanges · " })
            + meter
    }

    /// What to tell the model when a reply was cut off at the output limit.
    query outputLimitGuidance(limit: Int, hasTools: Bool) -> String {
        "the reply was cut off at the output limit of " + str(limit) + " tokens. "
            + (if hasTools {
                "If a file write was too large, split it into smaller write_file or edit_file calls of under about 150 lines each and continue in later calls, or keep your answer brief"
            } else {
                "Keep your answer brief"
            })
    }

    /// A path below the home folder starts with `~`.
    query shortenHomePath(path: String, home: String) -> String {
        if len(home) > 0 && path == home {
            "~"
        } else if len(home) > 0 && startswith(path, home + "/") {
            "~" + slice(path, len(home), len(path))
        } else {
            path
        }
    }

    /// What the check tool of a workspace says it does.
    query checkDescription(canWrite: Bool, reviewer: Bool) -> String {
        if !reviewer && canWrite {
            "Runs task check/test/build or spec check in the project folder (600 s limit)"
        } else {
            "Not offered (read-only)"
        }
    }

    /// The reason a settings change is refused, or null for the fallback.
    query settingsRefusal(reason: String, hasRoutes: Bool) -> String? {
        if reason == "below-spent" {
            "A chat has already spent or reserved more than that"
        } else if reason == "project-is-read-only" {
            "The running app is part of this project, so its agents only read it"
        } else if reason == "started-read-only" {
            "This app was started with --read-only"
        } else if reason == "no-route" {
            if !hasRoutes {
                "The gateway names no route"
            } else {
                "The gateway has no route for this agent"
            }
        } else if reason == "no-device" {
            "No device found"
        } else if reason == "raising-needs-a-person" {
            "Only a person can raise this"
        } else {
            null
        }
    }

    /// The word for a line break that an edit adds or removes.
    query lineBreakNote(beforeEndsNewline: Bool, afterEndsNewline: Bool) -> String? {
        if beforeEndsNewline && !afterEndsNewline {
            "removes the line break at the end"
        } else if !beforeEndsNewline && afterEndsNewline {
            "adds a line break at the end"
        } else {
            null
        }
    }

    /// The word for a file that is empty or ends without a line break.
    query writeFileNote(empty: Bool, endsNewline: Bool) -> String? {
        if empty {
            "an empty file"
        } else if !endsNewline {
            "no line break at the end of the file"
        } else {
            null
        }
    }

    /// The footer of an approval question. The paths are already debug-quoted.
    query proposalLabel(kind: String, quotedPath: String, quotedTo: String?, isFolder: Bool) -> String? {
        if kind == "edit_file" {
            "edit_file " + quotedPath + " · replace one match"
        } else if kind == "write_file" {
            "write_file " + quotedPath + " · create file"
        } else if kind == "create_folder" {
            "create_folder " + quotedPath + " · create folder"
        } else if kind == "delete_file" {
            "delete_file " + quotedPath + " · delete this file"
        } else if kind == "delete_folder" {
            "delete_folder " + quotedPath + " · delete the folder with everything in it"
        } else if kind == "move_file" {
            if quotedTo == null {
                null
            } else {
                "move_file " + quotedPath + " → " + quotedTo + " · move "
                    + (if isFolder { "the folder with everything in it" } else { "this file" })
            }
        } else if kind == "run_shell" {
            "run_shell " + quotedPath + " · confined bwrap shell (secrets masked)"
        } else {
            null
        }
    }

    /// A new-folder note line. The folder is already debug-quoted.
    query proposalFolderLine(quotedFolder: String) -> String {
        "new folder " + quotedFolder
    }

    /// Which kind of proposal line this is: a removed line, an added line or
    /// anything else.
    query proposalLineKind(line: String) -> String {
        if startswith(line, "- ") {
            "del"
        } else if startswith(line, "+ ") {
            "add"
        } else {
            "other"
        }
    }

    /// The raw quoted path of a footer line, matching `parse_footer`: the
    /// first quoted substring after ` "`, up to its closing quote (or the end
    /// of the line when the quote is not closed), wrapped in quotes and left
    /// for the caller to unquote. Escaped quotes do not close it.
    query proposalFooterRawPath(line: String) -> String? {
        let from: Int = fold(range(max(0, len(line) - 1)), -1, |found, i|
            if found < 0 && slice(line, i, i + 2) == " \"" { i } else { found });
        if from < 0 {
            null
        } else {
            let rest: String = slice(line, from + 2, len(line));
            let end: Int = closingQuoteIndex(rest);
            let stop: Int = if end < 0 { len(rest) } else { end };
            "\"" + slice(rest, 0, stop) + "\""
        }
    }

    /// The default flags added to `entaxis-window` and `entaxis-chat` args,
    /// matching `effective_args()`. `words` is `argv[1..]`.
    query defaultCliArgs(binary: String, words: List<String>) -> List<String> {
        if binary != "entaxis-window"
            && binary != "entaxis-chat"
            && binary != "entaxis"
            && binary != "entaxis-tui"
        {
            words
        } else if any(
            ["-h", "--help", "-V", "--version", "--store", "--chat",
                "--trace-report", "--status-report", "--mcp-list", "--mcp-call", "--batch",
                "--from-work", "--watch", "--bus-send", "--bus-listen", "--browse-url"],
            |flag| hasCliFlag(words, flag),
        ) {
            words
        } else {
            let force_tui = hasCliFlag(words, "--tui");
            let clean: List<String> = filter(words, |w| w != "--tui");
            let window = (binary == "entaxis-window" || binary == "entaxis") && !force_tui;
            let native: List<String> =
                if hasCliFlag(clean, "--native") { [] } else { ["--native"] };
            let gpu: List<String> =
                if window
                    && !hasCliFlag(clean, "--gpu")
                    && !hasCliFlag(clean, "--print")
                    && !hasCliFlag(clean, "--write")
                    && !hasCliFlag(clean, "--prompt")
                    && !hasCliFlag(clean, "-p")
                {
                    ["--gpu"]
                } else {
                    []
                };
            let positional: Bool = !hasCliFlag(clean, "--workspace")
                && len(clean) > 0
                && !startswith(clean[0], "-");
            let workspace: List<String> =
                if hasCliFlag(clean, "--workspace") {
                    []
                } else if positional {
                    ["--workspace", clean[0]]
                } else {
                    ["--workspace", "."]
                };
            let tail: List<String> =
                if positional { slice(clean, 1, len(clean)) } else { clean };
            native + gpu + workspace + tail
        }
    }

    /// Where the client looks for the gateway routes file, in order,
    /// matching `find_routes_config()`.
    query routesConfigCandidates(
        envPath: String?,
        xdgConfig: String?,
        xdgData: String?,
        home: String?,
    ) -> List<String> {
        let explicit: List<String> =
            if envPath != null && len(envPath) > 0 { [envPath] } else { [] };
        let config: List<String> =
            if xdgConfig != null && len(xdgConfig) > 0 {
                [xdgConfig + "/entaxis/agents/routes.json"]
            } else if home != null && len(home) > 0 {
                [home + "/.config/entaxis/agents/routes.json"]
            } else {
                []
            };
        let data: List<String> =
            if xdgData != null && len(xdgData) > 0 {
                [xdgData + "/entaxis/agents/openrouter.json"]
            } else if home != null && len(home) > 0 {
                [home + "/.local/share/entaxis/agents/openrouter.json"]
            } else {
                []
            };
        explicit + config + data
    }

    /// A token count for a meter: whole thousands, and one tenth above them.
    query compactCount(tokens: Int) -> String {
        compactTokenCount(tokens)
    }

    /// The context meter of a chat, with its limit when the route has one.
    query contextMeter(tokens: Int, limit: Int?) -> String {
        if limit == null {
            "~" + compactTokenCount(tokens) + " ctx"
        } else {
            "~" + compactTokenCount(tokens) + " / " + compactTokenCount(limit) + " ctx"
        }
    }

    /// A cost at a glance: whole cents, and two digits below one cent.
    query shortPrice(micros: Int) -> String {
        if micros <= 0 {
            "USD 0.00"
        } else {
            let step: Int = if micros <= 99 { 1 }
                else if micros <= 994 { 10 }
                else if micros <= 9949 { 100 }
                else { 10000 };
            let digits: Int = if micros <= 99 { 6 }
                else if micros <= 994 { 5 }
                else if micros <= 9949 { 4 }
                else { 2 };
            let parts: Int = floor((micros + floor(step / 2)) / step);
            let whole: Int = floor(1000000 / step);
            let dollars: Int = floor(parts / whole);
            let frac: Int = parts - dollars * whole;
            "USD " + str(dollars) + "." + tracePadded(frac, digits)
        }
    }

    /// The words for an error code from the runtime, or null when the code
    /// has no fixed words of its own.
    query problemMessage(error: String) -> String? {
        if error == "no-routes" { "No model routes · check gateway settings" }
        else if error == "private-directory-required"
            || error == "gateway-not-running"
            || error == "bad-gateway-directory" { "Gateway offline · /model to retry" }
        else if error == "gateway-read"
            || error == "gateway-write"
            || error == "gateway-timeout" { "Gateway unavailable · /model to retry" }
        else if error == "model-unknown"
            || error == "incompatible-model" { "Select a compatible route with /model" }
        else if error == "context-full" {
            "Context full · shorten the prompt, or /model opens a new chat on a larger route"
        }
        else if error == "vendor-needs-read-only" { "Reopen without --write for this agent" }
        else if error == "no-output" { "No tool output yet" }
        else if error == "no-subagent" { "No sub-agents in this chat yet" }
        else if error == "settings-not-saved" {
            "This holds until the app ends · could not save the settings"
        }
        else if error == "nothing-waits" { "No other chat needs you" }
        else if error == "output-limit" {
            "The model's replies were cut off at its output limit · ask for smaller steps"
        }
        else if error == "invalid-provider-result" {
            "Invalid model reply · request one change or task per step"
        }
        else { null }
    }

    /// The columns of a slash-command menu row: the command, what it does and
    /// its key. An unknown command keeps its name and leaves the rest empty.
    query commandRow(command: String) -> List<String> {
        let help: String = if command == "/agent" { "Choose an agent" }
            else if command == "/chats" { "Switch chats" }
            else if command == "/new" { "New chat" }
            else if command == "/activity" { "Show activity" }
            else if command == "/model" { "Choose a route" }
            else if command == "/theme" { "Choose a theme" }
            else if command == "/settings" { "Settings" }
            else if command == "/audio" { "Recording and devices" }
            else if command == "/usage" { "Spend and context" }
            else if command == "/compact" { "Summarize older turns" }
            else if command == "/changes" { "List workspace changes" }
            else if command == "/export" { "Export session trace" }
            else if command == "/mcp" { "List MCP servers" }
            else if command == "/sh" { "Run confined shell command" }
            else if command == "/context" { "Set or clear the context cap in KiB (e.g. /context 80 or /context off)" }
            else if command == "/reset" { "Clear this chat" }
            else if command == "/help" { "View shortcuts" }
            else if command == "/quit" { "Exit" }
            else { "" };
        let key: String = if command == "/chats" { "Ctrl+O" }
            else if command == "/new" { "Ctrl+N" }
            else if command == "/activity" { "Ctrl+T" }
            else if command == "/theme" { "F4" }
            else if command == "/settings" { "F5" }
            else { "" };
        [command, help, key]
    }

    /// The namespaced name of an MCP tool: `mcp__<server>__<tool>`.
    query mcpToolName(server: String, tool: String) -> String {
        "mcp__" + server + "__" + tool
    }

    /// The server segment of a well-formed MCP tool name, else null.
    query mcpToolServer(name: String) -> String? {
        if len(name) <= 5 || slice(name, 0, 5) != "mcp__" {
            null
        } else {
            let rest: String = slice(name, 5, len(name));
            let parts: List<String> = split(rest, "__");
            if len(parts) == 2 && len(parts[0]) > 0 && len(parts[1]) > 0 {
                parts[0]
            } else {
                null
            }
        }
    }

    /// The tool segment of a well-formed MCP tool name, else null.
    query mcpToolMember(name: String) -> String? {
        if len(name) <= 5 || slice(name, 0, 5) != "mcp__" {
            null
        } else {
            let rest: String = slice(name, 5, len(name));
            let parts: List<String> = split(rest, "__");
            if len(parts) == 2 && len(parts[0]) > 0 && len(parts[1]) > 0 {
                parts[1]
            } else {
                null
            }
        }
    }

    scenario mcp-tool-names-split-into-parts {
        step commandRow("/context") expect {
            result == ["/context", "Set or clear the context cap in KiB (e.g. /context 80 or /context off)", ""];
        };
        step mcpToolName("github", "create_issue") expect {
            result == "mcp__github__create_issue";
        };
        step mcpToolServer("mcp__github__create_issue") expect { result == "github"; };
        step mcpToolMember("mcp__github__create_issue") expect { result == "create_issue"; };
        step mcpToolName("fs", "read") expect { result == "mcp__fs__read"; };
        step mcpToolServer("mcp__fs__read") expect { result == "fs"; };
        step mcpToolMember("mcp__fs__read") expect { result == "read"; };
        step mcpToolServer("mcp__github") expect { result == null; };
        step mcpToolMember("mcp__github") expect { result == null; };
        step mcpToolServer("mcp____tool") expect { result == null; };
        step mcpToolMember("mcp__server__") expect { result == null; };
        step mcpToolServer("mcp__server__tool__extra") expect { result == null; };
        step mcpToolMember("mcp__server__tool__extra") expect { result == null; };
        step mcpToolServer("github__create_issue") expect { result == null; };
        step mcpToolMember("github__create_issue") expect { result == null; };
    }

    /// Whether the user denied the action, so nothing ran and nothing failed.
    query toolDenied(ok: Bool, output: String) -> Bool {
        !ok && output == "User denied this action. Do not retry it."
    }

    /// Whether the tool said no, so nothing ran and nothing failed.
    query toolRefused(ok: Bool, output: String) -> Bool {
        !ok && (startswith(output, "Not done: ") || output == "path-denied")
    }

    /// The command of a check that the session hands to the user.
    query handedCheckCommand(ok: Bool, output: String) -> String? {
        let prefix = "The app runs no checks. Run this yourself: ";
        if !ok && startswith(output, prefix) {
            slice(output, len(prefix), len(output))
        } else {
            null
        }
    }

    /// A duration at a glance: `<1ms` below a millisecond, whole milliseconds
    /// below a second, one decimal below a minute, then minutes and seconds.
    query formatDuration(millis: Int, nonZero: Bool) -> String {
        let secs: Int = floor(millis / 1000);
        if secs >= 60 {
            str(floor(secs / 60)) + "m " + tracePadded(secs - floor(secs / 60) * 60, 2) + "s"
        } else if nonZero && millis == 0 {
            "<1ms"
        } else if secs == 0 {
            str(millis) + "ms"
        } else {
            let tenths: Int = floor((millis + 50) / 100);
            let whole: Int = floor(tenths / 10);
            let frac: Int = tenths - whole * 10;
            str(whole) + "." + str(frac) + "s"
        }
    }

    /// Whether an `@` mention partial stays inside the workspace.
    query mentionSafe(partial: String) -> Bool {
        !startswith(partial, "/") && !contains(partial, "..")
    }

    /// The tab-completion suffix of a set of matching mention names.
    query mentionSuffix(stem: String, matches: List<String>) -> String? {
        if len(matches) == 0 {
            null
        } else {
            let lcp: String = fold(
                slice(matches, 1, len(matches)),
                matches[0],
                |acc, item| commonPrefixPair(acc, item),
            );
            if len(lcp) <= len(stem) { null } else { slice(lcp, len(stem), len(lcp)) }
        }
    }

    /// The row of a sub-agent in its chat. Two spaces part the title, the
    /// state, the calls, the cost and what it does now.
    query subagentRowText(title: String, phase: String, calls: Int, cost: String, doing: String?) -> String {
        let plural = if calls == 1 { "" } else { "s" };
        let base = title + "  " + phase + "  " + str(calls) + " call" + plural + "  " + cost;
        if doing != null { base + "  " + doing } else { base }
    }

    /// The line below a sub-agent's row: its problem and what it changed.
    /// The note and the comma-joined changed files are already sanitized.
    query subagentRowReason(note: String?, changed: String?) -> String? {
        if note != null && changed != null {
            note + " · changed " + changed
        } else if note != null {
            note
        } else if changed != null {
            "changed " + changed
        } else {
            null
        }
    }

    /// The suffix of an approval question asked by a sub-agent.
    query approvalAskerNote(number: Int, title: String) -> String {
        " · asked by sub-agent " + str(number) + ", " + title
    }

    scenario usage-line-names-exchanges-and-meter {
        step usageLine("USD 0.01", "USD 0.25", 1, "~12 / 64k ctx")
            expect { result == "USD 0.01 spent of USD 0.25 · 1 exchange · ~12 / 64k ctx"; };
        step usageLine("USD 0.04", "USD 0.25", 3, "~2k ctx")
            expect { result == "USD 0.04 spent of USD 0.25 · 3 exchanges · ~2k ctx"; };
    }

    scenario output-limit-guidance-asks-for-smaller-writes {
        step outputLimitGuidance(4096, true) expect {
            result == "the reply was cut off at the output limit of 4096 tokens. If a file write was too large, split it into smaller write_file or edit_file calls of under about 150 lines each and continue in later calls, or keep your answer brief";
        };
        step outputLimitGuidance(4096, false) expect {
            result == "the reply was cut off at the output limit of 4096 tokens. Keep your answer brief";
        };
    }

    scenario home-folders-are-shortened {
        step shortenHomePath("/home/ann/proj", "/home/ann") expect { result == "~/proj"; };
        step shortenHomePath("/home/ann", "/home/ann") expect { result == "~"; };
        step shortenHomePath("/home/ann2/proj", "/home/ann") expect { result == "/home/ann2/proj"; };
        step shortenHomePath("/tmp/x", "") expect { result == "/tmp/x"; };
        step shortenHomePath("/home/ann", "") expect { result == "/home/ann"; };
    }

    scenario check-description-depends-on-write-and-reviewer {
        step checkDescription(true, false) expect {
            result == "Runs task check/test/build or spec check in the project folder (600 s limit)";
        };
        step checkDescription(false, false) expect { result == "Not offered (read-only)"; };
        step checkDescription(true, true) expect { result == "Not offered (read-only)"; };
    }

    scenario settings-refusals-map-to-messages {
        step settingsRefusal("below-spent", false) expect {
            result == "A chat has already spent or reserved more than that";
        };
        step settingsRefusal("project-is-read-only", false) expect {
            result == "The running app is part of this project, so its agents only read it";
        };
        step settingsRefusal("started-read-only", false) expect {
            result == "This app was started with --read-only";
        };
        step settingsRefusal("no-route", false) expect { result == "The gateway names no route"; };
        step settingsRefusal("no-route", true) expect {
            result == "The gateway has no route for this agent";
        };
        step settingsRefusal("no-device", false) expect { result == "No device found"; };
        step settingsRefusal("raising-needs-a-person", false) expect {
            result == "Only a person can raise this";
        };
        step settingsRefusal("something-else", false) expect { result == null; };
    }

    scenario line-break-notes-describe-file-end {
        step lineBreakNote(true, false) expect { result == "removes the line break at the end"; };
        step lineBreakNote(false, true) expect { result == "adds a line break at the end"; };
        step lineBreakNote(true, true) expect { result == null; };
        step lineBreakNote(false, false) expect { result == null; };
        step writeFileNote(true, false) expect { result == "an empty file"; };
        step writeFileNote(false, false) expect {
            result == "no line break at the end of the file";
        };
        step writeFileNote(false, true) expect { result == null; };
    }

    scenario proposal-labels-show-action-and-paths {
        step proposalLabel("edit_file", "\"a.txt\"", null, false) expect {
            result == "edit_file \"a.txt\" · replace one match";
        };
        step proposalLabel("write_file", "\"a.txt\"", null, false) expect {
            result == "write_file \"a.txt\" · create file";
        };
        step proposalLabel("create_folder", "\"a/b\"", null, true) expect {
            result == "create_folder \"a/b\" · create folder";
        };
        step proposalLabel("delete_file", "\"docs\"", null, false) expect {
            result == "delete_file \"docs\" · delete this file";
        };
        step proposalLabel("delete_folder", "\"docs\"", null, true) expect {
            result == "delete_folder \"docs\" · delete the folder with everything in it";
        };
        step proposalLabel("move_file", "\"docs\"", "\"old/docs\"", true) expect {
            result == "move_file \"docs\" → \"old/docs\" · move the folder with everything in it";
        };
        step proposalLabel("move_file", "\"docs\"", "\"old/docs\"", false) expect {
            result == "move_file \"docs\" → \"old/docs\" · move this file";
        };
        step proposalLabel("move_file", "\"docs\"", null, false) expect { result == null; };
        step proposalLabel("other", "\"docs\"", null, false) expect { result == null; };
    }

    scenario default-cli-args-match-the-launcher-policy {
        step defaultCliArgs("entaxis-window", [])
            expect { result == ["--native", "--gpu", "--workspace", "."]; };
        step defaultCliArgs("entaxis-chat", [])
            expect { result == ["--native", "--workspace", "."]; };
        step defaultCliArgs("coding-agent", ["--x"]) expect { result == ["--x"]; };
        step defaultCliArgs("entaxis-window", ["--workspace", "/tmp/p"])
            expect { result == ["--native", "--gpu", "--workspace", "/tmp/p"]; };
        step defaultCliArgs("entaxis-window", ["--workspace=/tmp/p"])
            expect { result == ["--native", "--gpu", "--workspace=/tmp/p"]; };
        step defaultCliArgs("entaxis-chat", ["/tmp/p"])
            expect { result == ["--native", "--workspace", "/tmp/p"]; };
        step defaultCliArgs("entaxis-window", ["/tmp/p"])
            expect { result == ["--native", "--gpu", "--workspace", "/tmp/p"]; };
        step defaultCliArgs("entaxis-chat", ["/tmp/p", "--write"])
            expect { result == ["--native", "--workspace", "/tmp/p", "--write"]; };
        step defaultCliArgs("entaxis-window", ["--native"])
            expect { result == ["--gpu", "--workspace", ".", "--native"]; };
        step defaultCliArgs("entaxis-window", ["--print", "hi"])
            expect { result == ["--native", "--workspace", ".", "--print", "hi"]; };
        step defaultCliArgs("entaxis-window", ["--help"])
            expect { result == ["--help"]; };
        step defaultCliArgs("entaxis-chat", ["--trace-report=a.json"])
            expect { result == ["--trace-report=a.json"]; };
        step defaultCliArgs("entaxis-chat", ["--status-report", "w1.status.json"])
            expect { result == ["--status-report", "w1.status.json"]; };
        step defaultCliArgs("entaxis-window", ["--mcp-list"])
            expect { result == ["--mcp-list"]; };
        step defaultCliArgs("entaxis-window", ["--batch", "b.json"])
            expect { result == ["--batch", "b.json"]; };
        step defaultCliArgs("entaxis-chat", ["--from-work", "w.json"])
            expect { result == ["--from-work", "w.json"]; };
        step defaultCliArgs("entaxis-chat", ["-V"]) expect { result == ["-V"]; };
    }

    scenario browse-url-bypasses-defaults {
        step defaultCliArgs("entaxis", ["--browse-url", "https://example.org/"]) expect {
            result == ["--browse-url", "https://example.org/"];
        };
    }

    scenario routes-config-candidates-keep-the-search-order {
        step routesConfigCandidates("/custom.json", "/cfg", "/data", "/home/a") expect {
            result == [
                "/custom.json",
                "/cfg/entaxis/agents/routes.json",
                "/data/entaxis/agents/openrouter.json",
            ];
        };
        step routesConfigCandidates(null, null, null, "/home/a") expect {
            result == [
                "/home/a/.config/entaxis/agents/routes.json",
                "/home/a/.local/share/entaxis/agents/openrouter.json",
            ];
        };
        step routesConfigCandidates("", "/cfg", null, "/home/a") expect {
            result == [
                "/cfg/entaxis/agents/routes.json",
                "/home/a/.local/share/entaxis/agents/openrouter.json",
            ];
        };
        step routesConfigCandidates(null, null, null, null) expect { result == []; };
    }

    scenario token-counts-and-context-meters-stay-short {
        step compactCount(0) expect { result == "0"; };
        step compactCount(399) expect { result == "399"; };
        step compactCount(1000) expect { result == "1k"; };
        step compactCount(32768) expect { result == "32.7k"; };
        step contextMeter(1000, null) expect { result == "~1k ctx"; };
        step contextMeter(32768, 64000) expect { result == "~32.7k / 64k ctx"; };
    }

    scenario short-prices-round-to-a-glance {
        step shortPrice(0) expect { result == "USD 0.00"; };
        step shortPrice(11) expect { result == "USD 0.000011"; };
        step shortPrice(500) expect { result == "USD 0.00050"; };
        step shortPrice(2500) expect { result == "USD 0.0025"; };
        step shortPrice(250000) expect { result == "USD 0.25"; };
    }

    scenario error-codes-have-their-words {
        step problemMessage("no-routes") expect {
            result == "No model routes · check gateway settings";
        };
        step problemMessage("private-directory-required") expect {
            result == "Gateway offline · /model to retry";
        };
        step problemMessage("gateway-not-running") expect {
            result == "Gateway offline · /model to retry";
        };
        step problemMessage("bad-gateway-directory") expect {
            result == "Gateway offline · /model to retry";
        };
        step problemMessage("gateway-read") expect {
            result == "Gateway unavailable · /model to retry";
        };
        step problemMessage("gateway-write") expect {
            result == "Gateway unavailable · /model to retry";
        };
        step problemMessage("gateway-timeout") expect {
            result == "Gateway unavailable · /model to retry";
        };
        step problemMessage("model-unknown") expect {
            result == "Select a compatible route with /model";
        };
        step problemMessage("incompatible-model") expect {
            result == "Select a compatible route with /model";
        };
        step problemMessage("context-full") expect {
            result == "Context full · shorten the prompt, or /model opens a new chat on a larger route";
        };
        step problemMessage("vendor-needs-read-only") expect {
            result == "Reopen without --write for this agent";
        };
        step problemMessage("no-output") expect { result == "No tool output yet"; };
        step problemMessage("no-subagent") expect { result == "No sub-agents in this chat yet"; };
        step problemMessage("settings-not-saved") expect {
            result == "This holds until the app ends · could not save the settings";
        };
        step problemMessage("nothing-waits") expect { result == "No other chat needs you"; };
        step problemMessage("output-limit") expect {
            result == "The model's replies were cut off at its output limit · ask for smaller steps";
        };
        step problemMessage("invalid-provider-result") expect {
            result == "Invalid model reply · request one change or task per step";
        };
        step problemMessage("silent-stream") expect { result == null; };
    }

    scenario command-rows-show-help-and-key {
        step commandRow("/agent") expect { result == ["/agent", "Choose an agent", ""]; };
        step commandRow("/chats") expect { result == ["/chats", "Switch chats", "Ctrl+O"]; };
        step commandRow("/new") expect { result == ["/new", "New chat", "Ctrl+N"]; };
        step commandRow("/activity") expect { result == ["/activity", "Show activity", "Ctrl+T"]; };
        step commandRow("/model") expect { result == ["/model", "Choose a route", ""]; };
        step commandRow("/theme") expect { result == ["/theme", "Choose a theme", "F4"]; };
        step commandRow("/settings") expect { result == ["/settings", "Settings", "F5"]; };
        step commandRow("/audio") expect { result == ["/audio", "Recording and devices", ""]; };
        step commandRow("/usage") expect { result == ["/usage", "Spend and context", ""]; };
        step commandRow("/compact") expect { result == ["/compact", "Summarize older turns", ""]; };
        step commandRow("/changes") expect { result == ["/changes", "List workspace changes", ""]; };
        step commandRow("/export") expect { result == ["/export", "Export session trace", ""]; };
        step commandRow("/mcp") expect { result == ["/mcp", "List MCP servers", ""]; };
        step commandRow("/sh") expect { result == ["/sh", "Run confined shell command", ""]; };
        step commandRow("/reset") expect { result == ["/reset", "Clear this chat", ""]; };
        step commandRow("/help") expect { result == ["/help", "View shortcuts", ""]; };
        step commandRow("/quit") expect { result == ["/quit", "Exit", ""]; };
        step commandRow("/unknown") expect { result == ["/unknown", "", ""]; };
    }

    scenario denied-and-refused-tool-results {
        step toolDenied(false, "User denied this action. Do not retry it.") expect { result; };
        step toolDenied(true, "User denied this action. Do not retry it.") expect { !result; };
        step toolDenied(false, "failed") expect { !result; };
        step toolRefused(false, "Not done: read-only") expect { result; };
        step toolRefused(false, "path-denied") expect { result; };
        step toolRefused(true, "Not done: read-only") expect { !result; };
        step toolRefused(false, "failed") expect { !result; };
    }

    scenario handed-check-commands-strip-their-prefix {
        step handedCheckCommand(false, "The app runs no checks. Run this yourself: task build")
            expect { result == "task build"; };
        step handedCheckCommand(true, "The app runs no checks. Run this yourself: task build")
            expect { result == null; };
        step handedCheckCommand(false, "task build") expect { result == null; };
    }

    scenario durations-stay-short {
        step formatDuration(0, false) expect { result == "0ms"; };
        step formatDuration(0, true) expect { result == "<1ms"; };
        step formatDuration(1, true) expect { result == "1ms"; };
        step formatDuration(500, true) expect { result == "500ms"; };
        step formatDuration(1500, true) expect { result == "1.5s"; };
        step formatDuration(1250, true) expect { result == "1.3s"; };
        step formatDuration(59900, true) expect { result == "59.9s"; };
        step formatDuration(60000, true) expect { result == "1m 00s"; };
        step formatDuration(125000, true) expect { result == "2m 05s"; };
    }

    scenario mentions-complete-only-safe-shared-prefixes {
        step mentionSafe("src/a.rs") expect { result; };
        step mentionSafe("") expect { result; };
        step mentionSafe("/etc/passwd") expect { !result; };
        step mentionSafe("src/../secret") expect { !result; };
        step mentionSuffix("", []) expect { result == null; };
        step mentionSuffix("src/a", ["src/a.rs"]) expect { result == ".rs"; };
        step mentionSuffix("sr", ["src/"]) expect { result == "c/"; };
        step mentionSuffix("s", ["src/a.rs", "src/b.rs"]) expect { result == "rc/"; };
        step mentionSuffix("src/a", ["src/a.rs", "src/an.rs"]) expect { result == null; };
    }

    scenario subagent-rows-and-asker-notes-format-cleanly {
        step subagentRowText("Reviewer", "running", 1, "USD 0.01", "read src/a.rs") expect {
            result == "Reviewer  running  1 call  USD 0.01  read src/a.rs";
        };
        step subagentRowText("Reviewer", "done", 3, "USD 0.20", null) expect {
            result == "Reviewer  done  3 calls  USD 0.20";
        };
        step subagentRowReason(null, null) expect { result == null; };
        step subagentRowReason("no reply", null) expect { result == "no reply"; };
        step subagentRowReason(null, "a.rs, b.rs") expect {
            result == "changed a.rs, b.rs";
        };
        step subagentRowReason("no reply", "a.rs, b.rs") expect {
            result == "no reply · changed a.rs, b.rs";
        };
        step approvalAskerNote(2, "Reviewer") expect {
            result == " · asked by sub-agent 2, Reviewer";
        };
    }

    /// Whether a URL is allowed for surf browsing: http:// or https://,
    /// non-empty, <= 2048 chars, with no whitespace or control characters.
    query surfUrlAllowed(url: String) -> Bool {
        let n = len(url);
        (startswith(url, "http://") || startswith(url, "https://"))
            && n > 8
            && n <= 2048
            && !contains(url, " ")
            && !contains(url, "\t")
            && !contains(url, "\n")
            && !contains(url, "\r")
    }

    /// Whether a surf-agent action name is permitted. Fails closed.
    query surfActionAllowed(action: String) -> Bool {
        action == "fetch"
            || action == "open"
            || action == "go"
            || action == "look"
            || action == "follow"
            || action == "fill"
            || action == "pick"
            || action == "press"
            || action == "back"
            || action == "forward"
            || action == "log"
            || action == "close"
    }

    scenario proposal-format-and-footer-helpers {
        step proposalFolderLine("\"a b\"") expect { result == "new folder \"a b\""; };
        step proposalLineKind("- \"a\"") expect { result == "del"; };
        step proposalLineKind("+ \"b\"") expect { result == "add"; };
        step proposalLineKind("note") expect { result == "other"; };
        step proposalFooterRawPath("edit_file \"a.txt\" · replace one match") expect {
            result == "\"a.txt\"";
        };
        step proposalFooterRawPath("write_file \"a b/c.rs\" · create file") expect {
            result == "\"a b/c.rs\"";
        };
        step proposalFooterRawPath("write_file \"a.b\"") expect { result == "\"a.b\""; };
        step proposalFooterRawPath("write_file \"\"") expect { result == "\"\""; };
        step proposalFooterRawPath("write_file \"a\\\" b\"") expect { result == "\"a\\\" b\""; };
        step proposalFooterRawPath("no footer here") expect { result == null; };
    }

    scenario surf-browsing-policy {
        step surfUrlAllowed("https://entaxis.github.io/agents/") expect { result == true; };
        step surfUrlAllowed("http://127.0.0.1:7495/") expect { result == true; };
        step surfUrlAllowed("file:///etc/passwd") expect { result == false; };
        step surfUrlAllowed("https://example.org/a b") expect { result == false; };
        step surfActionAllowed("open") expect { result == true; };
        step surfActionAllowed("follow") expect { result == true; };
        step surfActionAllowed("eval") expect { result == false; };
    }

    scenario entaxis-entry-cli-defaults {
        step defaultCliArgs("entaxis", []) expect {
            result == ["--native", "--gpu", "--workspace", "."];
        };
        step defaultCliArgs("entaxis", ["--tui"]) expect {
            result == ["--native", "--workspace", "."];
        };
        step defaultCliArgs("entaxis-tui", ["/tmp/p"]) expect {
            result == ["--native", "--workspace", "/tmp/p"];
        };
    }
}
