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

extend system ModelClient {
    /// The only variables a check may see: a short list by name, and the
    /// locale and Nix settings. Everything else, above all keys and tokens,
    /// stays with the app.
    query checkEnvAllowed(name: String) -> Bool {
        contains([
            "PATH", "HOME", "USER", "LOGNAME", "LANG", "TERM", "TZ", "TMPDIR",
            "XDG_CACHE_HOME", "XDG_DATA_HOME", "CARGO_HOME", "RUSTUP_HOME",
            "GOPATH", "GOMODCACHE", "GOCACHE", "SLOT_JOB",
        ], name) || startswith(name, "LC_") || startswith(name, "NIX_")
    }

    /// Folders that a check builds or fetches for itself and never copies.
    query checkSkipPath(relative: String) -> Bool {
        let parts = split(relative, "/");
        let name = if len(parts) == 0 { "" } else { parts[len(parts) - 1] };
        name == ".git" || name == "node_modules" || relative == "runtime/target"
            || relative == "target/debug" || relative == "target/release"
            || relative == "target/spec-tool" || relative == "target/catalog"
    }

    /// Folders of the person that a check never sees, also behind
    /// `--ro-bind / /`.
    query maskedHomeDirs() -> List<String> {
        [
            ".ssh", ".gnupg", ".aws", ".config/entaxis",
            ".local/share/entaxis/agents", ".config/gh", ".kube", ".docker",
        ]
    }

    /// Secret files of the person that a check sees as an empty device.
    query maskedHomeFiles() -> List<String> {
        [".netrc", ".git-credentials", ".cargo/credentials", ".cargo/credentials.toml"]
    }

    /// Whether a file or folder name holds credentials and stays hidden from
    /// the workspace tools. The name is already lowercase.
    query pathNameDenied(lower: String) -> Bool {
        contains([
            ".git", ".ssh", ".gnupg", ".netrc", ".npmrc", ".pypirc",
            "credentials", "secret", "secrets", "id_rsa", "id_ed25519",
            ".aws", ".kube", ".docker", ".git-credentials", ".htpasswd",
            "id_ecdsa", "id_dsa", "id_rsa.pub", "id_ed25519.pub",
            "kubeconfig", "terraform.tfvars",
        ], lower)
            || startswith(lower, ".env")
            || endswith(lower, ".pem")
            || endswith(lower, ".key")
            || endswith(lower, ".p12")
            || endswith(lower, ".pfx")
            || endswith(lower, ".jks")
            || endswith(lower, ".kdbx")
            || endswith(lower, ".keystore")
            || endswith(lower, ".tfstate")
            || endswith(lower, ".tfstate.backup")
            || endswith(lower, ".tfvars")
            || (startswith(lower, "service-account") && endswith(lower, ".json"))
    }

    /// Fail closed: an empty allowlist refuses every tool, and so does an
    /// empty tool name.
    query mcpToolAllowed(allowed: List<String>, name: String) -> Bool {
        len(name) > 0 && contains(allowed, name)
    }

    /// The spending line of a chat: what it cost, its exchanges and its meter.
    query usageLine(spent: String, budget: String, exchanges: Int, meter: String) -> String {
        spent + " spent of " + budget + " · " + str(exchanges)
            + (if exchanges == 1 { " exchange · " } else { " exchanges · " })
            + meter
    }

    /// Run a check inside `slot --here` unless we are already inside one.
    query checkArgv(words: List<String>, inSlot: Bool, slot: String?) -> List<String> {
        if !inSlot && slot != null && len(slot) > 0 {
            [slot, "--here", "--"] + words
        } else {
            words
        }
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
        } else {
            null
        }
    }

    /// The default flags added to `entaxis-window` and `entaxis-chat` args,
    /// matching `effective_args()`. `words` is `argv[1..]`.
    query defaultCliArgs(binary: String, words: List<String>) -> List<String> {
        if binary != "entaxis-window" && binary != "entaxis-chat" {
            words
        } else if any(
            ["-h", "--help", "-V", "--version", "--store", "--chat",
                "--trace-report", "--mcp-list", "--mcp-call"],
            |flag| hasCliFlag(words, flag),
        ) {
            words
        } else {
            let window = binary == "entaxis-window";
            let native: List<String> =
                if hasCliFlag(words, "--native") { [] } else { ["--native"] };
            let gpu: List<String> =
                if window
                    && !hasCliFlag(words, "--gpu")
                    && !hasCliFlag(words, "--print")
                    && !hasCliFlag(words, "--write")
                    && !hasCliFlag(words, "--prompt")
                    && !hasCliFlag(words, "-p")
                {
                    ["--gpu"]
                } else {
                    []
                };
            let workspace: List<String> =
                if hasCliFlag(words, "--workspace") { [] } else { ["--workspace", "."] };
            native + gpu + workspace + words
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

    /// Where the client looks for the MCP config file, in order,
    /// matching `default_config_path()`.
    query mcpConfigPath(envPath: String?, xdgConfig: String?, home: String?) -> String? {
        if envPath != null && len(envPath) > 0 {
            envPath
        } else if xdgConfig != null && len(xdgConfig) > 0 {
            xdgConfig + "/entaxis/agents/mcp.json"
        } else if home != null && len(home) > 0 {
            home + "/.config/entaxis/agents/mcp.json"
        } else {
            null
        }
    }

    /// What a person reads when they list the MCP servers and their allowed
    /// tools.
    query mcpStatusSummary(names: List<String>, counts: List<Int>, path: String?) -> String {
        if len(names) == 0 {
            if path != null && len(path) > 0 {
                "No MCP servers configured (" + path + ")."
            } else {
                "No MCP servers configured."
            }
        } else {
            "MCP servers (" + str(len(names)) + "):\n"
                + join_with(map(range(len(names)), |i|
                    "  - " + names[i] + ": " + str(counts[i])
                        + (if counts[i] == 1 { " allowed tool" } else { " allowed tools" })
                ), "\n")
        }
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

    /// Whether a web link is safe to open: only http(s) with no credentials,
    /// and a domain that is not localhost or a public IP. The domain is
    /// already lowercase without trailing dots.
    query webUrlAllowed(scheme: String, hasUserinfo: Bool, domain: String?, ipPublic: Bool) -> Bool {
        (scheme == "https" || scheme == "http") && !hasUserinfo
            && (if domain != null {
                len(domain) > 0 && domain != "localhost" && !endswith(domain, ".localhost")
            } else {
                ipPublic
            })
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

    /// The syntax-highlighting family of a lowercase language tag.
    query languageFamily(lower: String) -> String {
        if contains(["rust", "rs"], lower) {
            "rust"
        } else if contains(["spec"], lower) {
            "spec"
        } else if contains(["go", "golang"], lower) {
            "go"
        } else if contains(["js", "javascript", "jsx", "ts", "typescript", "tsx", "vue"], lower) {
            "script"
        } else if contains(["py", "python", "rb", "ruby"], lower) {
            "python"
        } else if contains(
            ["sh", "bash", "zsh", "fish", "shell", "console", "dockerfile"],
            lower,
        ) {
            "shell"
        } else if contains(["sql", "lua"], lower) {
            "sql"
        } else if contains(["json", "jsonc", "json5"], lower) {
            "data"
        } else if contains(["yaml", "yml", "toml", "ini", "hcl", "terraform"], lower) {
            "config"
        } else if contains(["html", "xml", "svg"], lower) {
            "markup"
        } else {
            "other"
        }
    }

    /// Whether an identifier word is a keyword of its syntax family. SQL
    /// words match without regard to case, as the highlighter lowers them.
    query languageKeyword(family: String, word: String) -> Bool {
        let common: List<String> = [
            "break", "const", "continue", "else", "enum", "for", "if", "import",
            "in", "return", "struct", "type", "while",
        ];
        if family == "rust" {
            contains(common, word) || contains([
                "as", "async", "await", "crate", "dyn", "fn", "impl", "let",
                "loop", "match", "mod", "move", "mut", "pub", "ref", "self",
                "Self", "static", "super", "trait", "unsafe", "use", "where",
            ], word)
        } else if family == "spec" {
            contains(common, word) || contains([
                "else", "expect", "extend", "fn", "invariant", "let", "operation",
                "package", "query", "refused", "require", "scenario", "state",
                "step", "system", "systems", "update", "use",
            ], word)
        } else if family == "go" {
            contains(common, word) || contains([
                "case", "chan", "default", "defer", "func", "go", "interface",
                "map", "package", "range", "select", "switch", "var",
            ], word)
        } else if family == "python" {
            contains(common, word) || contains([
                "and", "as", "async", "await", "class", "def", "del", "elif",
                "end", "except", "finally", "from", "is", "lambda", "not", "or",
                "pass", "raise", "self", "try", "with", "yield",
            ], word)
        } else if family == "shell" {
            contains([
                "case", "do", "done", "elif", "else", "esac", "export", "fi",
                "for", "function", "if", "in", "local", "return", "then",
                "until", "while",
            ], word)
        } else if family == "sql" {
            contains([
                "and", "as", "asc", "by", "create", "delete", "desc", "distinct",
                "end", "from", "function", "group", "having", "if", "in", "index",
                "inner", "insert", "into", "is", "join", "left", "limit", "local",
                "not", "on", "or", "order", "return", "select", "set", "table",
                "then", "update", "values", "where", "with",
            ], lower(word))
        } else if family == "data" || family == "config" || family == "markup" {
            false
        } else {
            contains(common, word) || contains([
                "as", "async", "await", "case", "catch", "class", "def",
                "default", "export", "extends", "finally", "fn", "from", "func",
                "function", "impl", "interface", "let", "match", "mut", "new",
                "package", "private", "pub", "public", "static", "switch", "this",
                "throw", "try", "typeof", "use", "var", "void",
            ], word)
        }
    }

    /// How a language tag is highlighted: unified diff rows, plain prose, or code.
    query languageMode(language: String) -> String {
        if language == "diff" || language == "patch" {
            "diff"
        } else if contains(
            ["", "text", "txt", "plain", "plaintext", "output", "log", "md", "markdown"],
            language,
        ) {
            "plain"
        } else {
            "code"
        }
    }

    /// The start of a comment that runs to the end of a line.
    query languageLineComment(family: String, rest: String) -> Bool {
        if family == "python" || family == "shell" || family == "config" {
            startswith(rest, "#")
        } else if family == "sql" {
            startswith(rest, "--")
        } else if family == "markup" {
            false
        } else if family == "other" {
            startswith(rest, "//") || startswith(rest, "# ")
        } else {
            startswith(rest, "//")
        }
    }

    /// A delimiter that can stay open across lines, by its kind.
    query languageBlockOpen(family: String, rest: String) -> String? {
        if family == "python" {
            if startswith(rest, "\"\"\"") {
                "triple_double"
            } else if startswith(rest, "'''") {
                "triple_single"
            } else {
                null
            }
        } else if family == "markup" {
            if startswith(rest, "<!--") { "html_comment" } else { null }
        } else if family == "script" {
            if startswith(rest, "/*") {
                "block_comment"
            } else if startswith(rest, "`") {
                "backtick"
            } else {
                null
            }
        } else if family == "shell" || family == "config" || family == "data" {
            null
        } else {
            if startswith(rest, "/*") { "block_comment" } else { null }
        }
    }

    /// How a row of a unified diff is colored.
    query diffLineKind(row: String) -> String {
        if startswith(row, "+") {
            "add"
        } else if startswith(row, "-") {
            "del"
        } else if startswith(row, "@") {
            "hunk"
        } else {
            "body"
        }
    }

    /// Subpaths of a workspace that a check reads read-only: the spec tool
    /// and the catalog it uses.
    query checkRoBindSubpaths() -> List<String> {
        ["target/spec-tool", "target/catalog"]
    }

    /// The `bwrap` argv that confines a check: the host read-only, an empty
    /// `/tmp`, the person's secrets masked, the copy bound writable over the
    /// workspace, the tools bound read-only, then the inner command.
    query checkBwrapArgv(
        workspace: String,
        copy: String,
        maskedDirs: List<String>,
        maskedFiles: List<String>,
        roBinds: List<String>,
        inner: List<String>,
    ) -> List<String> {
        let base: List<String> = [
            "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
            "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
            "--unshare-net", "--unshare-pid", "--cap-drop", "ALL",
        ];
        let dirs: List<String> = fold(maskedDirs, base, |acc, dir|
            acc + ["--tmpfs", dir]);
        let files: List<String> = fold(maskedFiles, dirs, |acc, file|
            acc + ["--ro-bind", "/dev/null", file]);
        let bound: List<String> = files + ["--bind", copy, workspace];
        let tools: List<String> = fold(roBinds, bound, |acc, tool|
            acc + ["--ro-bind", tool, tool]);
        tools + ["--chdir", workspace, "--"] + inner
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

    scenario only-named-environment-variables-reach-a-check {
        step checkEnvAllowed("PATH") expect { result; };
        step checkEnvAllowed("HOME") expect { result; };
        step checkEnvAllowed("SLOT_JOB") expect { result; };
        step checkEnvAllowed("LC_ALL") expect { result; };
        step checkEnvAllowed("NIX_PATH") expect { result; };
        step checkEnvAllowed("OPENROUTER_API_KEY") expect { !result; };
        step checkEnvAllowed("AWS_SECRET_ACCESS_KEY") expect { !result; };
        step checkEnvAllowed("GITHUB_TOKEN") expect { !result; };
        step checkEnvAllowed("DB_PASSWORD") expect { !result; };
        step checkEnvAllowed("PATH_EXTRA") expect { !result; };
    }

    scenario heavy-folders-and-targets-are-skipped {
        step checkSkipPath(".git") expect { result; };
        step checkSkipPath("node_modules") expect { result; };
        step checkSkipPath("runtime/target") expect { result; };
        step checkSkipPath("target/debug") expect { result; };
        step checkSkipPath("target/release") expect { result; };
        step checkSkipPath("target/spec-tool") expect { result; };
        step checkSkipPath("target/catalog") expect { result; };
        step checkSkipPath("src") expect { !result; };
        step checkSkipPath("target") expect { !result; };
        step checkSkipPath("src/a.txt") expect { !result; };
    }

    scenario home-secrets-are-masked {
        step maskedHomeDirs() expect {
            result == [
                ".ssh", ".gnupg", ".aws", ".config/entaxis",
                ".local/share/entaxis/agents", ".config/gh", ".kube", ".docker",
            ];
        };
        step maskedHomeFiles() expect {
            result == [".netrc", ".git-credentials", ".cargo/credentials", ".cargo/credentials.toml"];
        };
    }

    scenario credential-path-names-are-denied {
        step pathNameDenied(".git") expect { result; };
        step pathNameDenied(".env.local") expect { result; };
        step pathNameDenied("server.pem") expect { result; };
        step pathNameDenied("service-account-prod.json") expect { result; };
        step pathNameDenied("id_ed25519") expect { result; };
        step pathNameDenied("README.md") expect { !result; };
        step pathNameDenied("src") expect { !result; };
        step pathNameDenied("Cargo.toml") expect { !result; };
        step pathNameDenied("env.rs") expect { !result; };
    }

    scenario mcp-tools-are-allowed-only-when-listed {
        step mcpToolAllowed([], "ping") expect { !result; };
        step mcpToolAllowed(["ping", "env"], "ping") expect { result; };
        step mcpToolAllowed(["ping", "env"], "env") expect { result; };
        step mcpToolAllowed(["ping", "env"], "hidden") expect { !result; };
        step mcpToolAllowed(["ping"], "") expect { !result; };
    }

    scenario usage-line-names-exchanges-and-meter {
        step usageLine("USD 0.01", "USD 0.25", 1, "~12 / 64k ctx")
            expect { result == "USD 0.01 spent of USD 0.25 · 1 exchange · ~12 / 64k ctx"; };
        step usageLine("USD 0.04", "USD 0.25", 3, "~2k ctx")
            expect { result == "USD 0.04 spent of USD 0.25 · 3 exchanges · ~2k ctx"; };
    }

    scenario check-argv-wraps-with-slot-only-outside-a-slot-job {
        step checkArgv(["task", "build"], false, "/usr/local/bin/slot")
            expect { result == ["/usr/local/bin/slot", "--here", "--", "task", "build"]; };
        step checkArgv(["task", "build"], true, "/usr/local/bin/slot")
            expect { result == ["task", "build"]; };
        step checkArgv(["task", "build"], false, null)
            expect { result == ["task", "build"]; };
        step checkArgv(["task", "build"], false, "")
            expect { result == ["task", "build"]; };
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

    scenario line-break-notes-name-the-end-of-the-file {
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

    scenario proposal-labels-name-the-action-and-its-paths {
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
        step defaultCliArgs("entaxis-window", ["--native"])
            expect { result == ["--gpu", "--workspace", ".", "--native"]; };
        step defaultCliArgs("entaxis-window", ["--print", "hi"])
            expect { result == ["--native", "--workspace", ".", "--print", "hi"]; };
        step defaultCliArgs("entaxis-window", ["--help"])
            expect { result == ["--help"]; };
        step defaultCliArgs("entaxis-chat", ["--trace-report=a.json"])
            expect { result == ["--trace-report=a.json"]; };
        step defaultCliArgs("entaxis-window", ["--mcp-list"])
            expect { result == ["--mcp-list"]; };
        step defaultCliArgs("entaxis-chat", ["-V"]) expect { result == ["-V"]; };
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

    scenario mcp-config-path-prefers-env-then-xdg-then-home {
        step mcpConfigPath("/custom.json", "/cfg", "/home/a") expect {
            result == "/custom.json";
        };
        step mcpConfigPath("", "/cfg", "/home/a") expect {
            result == "/cfg/entaxis/agents/mcp.json";
        };
        step mcpConfigPath(null, "", "/home/a") expect {
            result == "/home/a/.config/entaxis/agents/mcp.json";
        };
        step mcpConfigPath(null, null, null) expect { result == null; };
        step mcpConfigPath(null, null, "") expect { result == null; };
    }

    scenario mcp-status-summary-lists-servers-and-tool-counts {
        step mcpStatusSummary([], [], null) expect { result == "No MCP servers configured."; };
        step mcpStatusSummary([], [], "/tmp/mcp.json") expect {
            result == "No MCP servers configured (/tmp/mcp.json).";
        };
        step mcpStatusSummary([], [], "") expect { result == "No MCP servers configured."; };
        step mcpStatusSummary(["alpha", "beta"], [2, 1], "/tmp/mcp.json") expect {
            result == "MCP servers (2):\n  - alpha: 2 allowed tools\n  - beta: 1 allowed tool";
        };
        step mcpStatusSummary(["only"], [1], null) expect {
            result == "MCP servers (1):\n  - only: 1 allowed tool";
        };
        step mcpStatusSummary(["zero"], [0], null) expect {
            result == "MCP servers (1):\n  - zero: 0 allowed tools";
        };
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

    scenario each-command-row-shows-its-help-and-key {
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
        step commandRow("/reset") expect { result == ["/reset", "Clear this chat", ""]; };
        step commandRow("/help") expect { result == ["/help", "View shortcuts", ""]; };
        step commandRow("/quit") expect { result == ["/quit", "Exit", ""]; };
        step commandRow("/unknown") expect { result == ["/unknown", "", ""]; };
    }

    scenario web-links-open-only-when-http-and-public {
        step webUrlAllowed("https", false, "example.com", false) expect { result; };
        step webUrlAllowed("http", false, "sub.example.com", false) expect { result; };
        step webUrlAllowed("file", false, "example.com", false) expect { !result; };
        step webUrlAllowed("https", true, "example.com", false) expect { !result; };
        step webUrlAllowed("http", false, "localhost", false) expect { !result; };
        step webUrlAllowed("http", false, "sub.localhost", false) expect { !result; };
        step webUrlAllowed("http", false, "", false) expect { !result; };
        step webUrlAllowed("https", false, null, true) expect { result; };
        step webUrlAllowed("https", false, null, false) expect { !result; };
        step webUrlAllowed("https", false, "example.com", true) expect { result; };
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

    scenario language-families-follow-the-highlighter {
        step languageFamily("rust") expect { result == "rust"; };
        step languageFamily("rs") expect { result == "rust"; };
        step languageFamily("spec") expect { result == "spec"; };
        step languageFamily("golang") expect { result == "go"; };
        step languageFamily("tsx") expect { result == "script"; };
        step languageFamily("ruby") expect { result == "python"; };
        step languageFamily("dockerfile") expect { result == "shell"; };
        step languageFamily("lua") expect { result == "sql"; };
        step languageFamily("json5") expect { result == "data"; };
        step languageFamily("terraform") expect { result == "config"; };
        step languageFamily("svg") expect { result == "markup"; };
        step languageFamily("text") expect { result == "other"; };
        step languageFamily("") expect { result == "other"; };
    }

    scenario language-keywords-follow-their-family {
        step languageKeyword("rust", "fn") expect { result; };
        step languageKeyword("rust", "Self") expect { result; };
        step languageKeyword("rust", "self") expect { result; };
        step languageKeyword("rust", "select") expect { !result; };
        step languageKeyword("spec", "scenario") expect { result; };
        step languageKeyword("spec", "while") expect { result; };
        step languageKeyword("spec", "fn") expect { result; };
        step languageKeyword("spec", "expect") expect { result; };
        step languageKeyword("spec", "chan") expect { !result; };
        step languageKeyword("go", "defer") expect { result; };
        step languageKeyword("go", "select") expect { result; };
        step languageKeyword("go", "fn") expect { !result; };
        step languageKeyword("python", "lambda") expect { result; };
        step languageKeyword("python", "struct") expect { result; };
        step languageKeyword("python", "defer") expect { !result; };
        step languageKeyword("shell", "esac") expect { result; };
        step languageKeyword("shell", "if") expect { result; };
        step languageKeyword("shell", "break") expect { !result; };
        step languageKeyword("sql", "select") expect { result; };
        step languageKeyword("sql", "SELECT") expect { result; };
        step languageKeyword("sql", "while") expect { !result; };
        step languageKeyword("data", "true") expect { !result; };
        step languageKeyword("config", "select") expect { !result; };
        step languageKeyword("markup", "if") expect { !result; };
        step languageKeyword("script", "typeof") expect { result; };
        step languageKeyword("other", "return") expect { result; };
        step languageKeyword("other", "esac") expect { !result; };
    }

    scenario highlight-mode-comments-and-diff-lines-follow-rules {
        step languageMode("diff") expect { result == "diff"; };
        step languageMode("patch") expect { result == "diff"; };
        step languageMode("") expect { result == "plain"; };
        step languageMode("markdown") expect { result == "plain"; };
        step languageMode("log") expect { result == "plain"; };
        step languageMode("rust") expect { result == "code"; };
        step languageLineComment("python", "# x") expect { result; };
        step languageLineComment("sql", "-- x") expect { result; };
        step languageLineComment("sql", "# x") expect { !result; };
        step languageLineComment("markup", "// x") expect { !result; };
        step languageLineComment("other", "# x") expect { result; };
        step languageLineComment("other", "// x") expect { result; };
        step languageLineComment("rust", "# x") expect { !result; };
        step languageBlockOpen("python", "\"\"\"x") expect { result == "triple_double"; };
        step languageBlockOpen("python", "'''x") expect { result == "triple_single"; };
        step languageBlockOpen("python", "x") expect { result == null; };
        step languageBlockOpen("markup", "<!--x") expect { result == "html_comment"; };
        step languageBlockOpen("script", "/*x") expect { result == "block_comment"; };
        step languageBlockOpen("script", "`x") expect { result == "backtick"; };
        step languageBlockOpen("data", "/*x") expect { result == null; };
        step languageBlockOpen("rust", "/*x") expect { result == "block_comment"; };
        step diffLineKind("+x") expect { result == "add"; };
        step diffLineKind("-x") expect { result == "del"; };
        step diffLineKind("@@ -1 +1 @@") expect { result == "hunk"; };
        step diffLineKind(" x") expect { result == "body"; };
    }

    scenario check-bwrap-argv-builds-confined-command {
        step checkRoBindSubpaths() expect {
            result == ["target/spec-tool", "target/catalog"];
        };
        step checkBwrapArgv(
            "/w", "/tmp/copy", ["/home/a/.ssh"], ["/home/a/.netrc"],
            ["/w/target/spec-tool"], ["task", "check"],
        ) expect {
            result == [
                "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
                "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
                "--unshare-net", "--unshare-pid", "--cap-drop", "ALL",
                "--tmpfs", "/home/a/.ssh",
                "--ro-bind", "/dev/null", "/home/a/.netrc",
                "--bind", "/tmp/copy", "/w",
                "--ro-bind", "/w/target/spec-tool", "/w/target/spec-tool",
                "--chdir", "/w", "--", "task", "check",
            ];
        };
        step checkBwrapArgv("/w", "/c", [], [], [], ["true"]) expect {
            result == [
                "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
                "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
                "--unshare-net", "--unshare-pid", "--cap-drop", "ALL",
                "--bind", "/c", "/w", "--chdir", "/w", "--", "true",
            ];
        };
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
}
