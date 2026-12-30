//! The confinement and MCP policy tables and allowlist checks, as the check
//! copy and MCP client read them. The rules are in `runtime/native/policy.spec`.
use super::{Result, live::*, protocol::client};
use serde::de::DeserializeOwned;

fn query<T: DeserializeOwned>(op: &str, values: &[(&str, Val)]) -> Result<T> {
    let mut answer = client(op, values)?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// Whether a check may see this environment variable. Fails closed.
pub fn check_env_allowed(name: &str) -> bool {
    query("checkEnvAllowed", &[("name", text(name))]).unwrap_or(false)
}

/// Folders that a check copy leaves out. Fails safe.
pub fn check_skip_path(relative: &str) -> bool {
    query("checkSkipPath", &[("relative", text(relative))]).unwrap_or(false)
}

/// Folders of the person that a check never sees.
pub fn masked_home_dirs() -> Result<Vec<String>> {
    query("maskedHomeDirs", &[])
}

/// Secret files of the person that a check sees as an empty device.
pub fn masked_home_files() -> Result<Vec<String>> {
    query("maskedHomeFiles", &[])
}

/// Whether a file or folder name holds credentials. The name is already
/// lowercase. Fails closed: a name is denied when the answer is missing.
pub fn path_name_denied(lower: &str) -> bool {
    query("pathNameDenied", &[("lower", text(lower))]).unwrap_or(true)
}

/// Build the namespaced name of an MCP tool: `mcp__<server>__<tool>`.
/// The rules are the query `mcpToolName`.
pub fn mcp_tool_name(server: &str, tool: &str) -> String {
    query::<String>(
        "mcpToolName",
        &[("server", text(server)), ("tool", text(tool))],
    )
    .unwrap_or_else(|_| format!("mcp__{server}__{tool}"))
}

/// The server segment of a well-formed MCP tool name, else null.
/// The rules are the query `mcpToolServer`.
pub fn mcp_tool_server(name: &str) -> Option<String> {
    query::<Option<String>>("mcpToolServer", &[("name", text(name))])
        .ok()
        .flatten()
}

/// The tool segment of a well-formed MCP tool name, else null.
/// The rules are the query `mcpToolMember`.
pub fn mcp_tool_member(name: &str) -> Option<String> {
    query::<Option<String>>("mcpToolMember", &[("name", text(name))])
        .ok()
        .flatten()
}

/// Whether an MCP tool is in its server's allowlist. Fails closed.
pub fn mcp_tool_allowed(allowed: &[String], name: &str) -> bool {
    query(
        "mcpToolAllowed",
        &[("allowed", strings(allowed)), ("name", text(name))],
    )
    .unwrap_or(false)
}

/// The spending line of a chat: what it cost, its exchanges and its meter.
pub fn usage_line(spent: &str, budget: &str, exchanges: usize, meter: &str) -> Result<String> {
    query(
        "usageLine",
        &[
            ("spent", text(spent)),
            ("budget", text(budget)),
            ("exchanges", V2_Int(exchanges as i64)),
            ("meter", text(meter)),
        ],
    )
}

/// Run a check inside `slot --here` unless we are already inside one.
pub fn check_argv(words: &[String], in_slot: bool, slot: Option<&str>) -> Result<Vec<String>> {
    let slot = slot.map_or_else(none, text);
    query(
        "checkArgv",
        &[
            ("words", strings(words)),
            ("inSlot", ValBool(in_slot)),
            ("slot", slot),
        ],
    )
}

/// The `timeout` argv that bounds a check: the hard kill grace, the limit in
/// seconds, and the inner command. Rules are the query `checkTimeoutArgv`.
pub fn check_timeout_argv(timeout_secs: i64, inner: &[String]) -> Result<Vec<String>> {
    query(
        "checkTimeoutArgv",
        &[
            ("timeoutSecs", V2_Int(timeout_secs)),
            ("inner", strings(inner)),
        ],
    )
}

/// The task file names a project may use, in the order they are tried.
pub fn check_taskfile_names() -> Vec<String> {
    query("checkTaskfileNames", &[]).unwrap_or_else(|_| {
        [
            "Taskfile.yml",
            "Taskfile.yaml",
            "taskfile.yml",
            "taskfile.yaml",
        ]
        .map(str::to_owned)
        .to_vec()
    })
}

/// The command of a check by the name of its task: `spec check` for
/// `validate`, `task <task>` otherwise.
pub fn check_default_command(task: &str) -> Vec<String> {
    query("checkDefaultCommand", &[("task", text(task))]).unwrap_or_else(|_| {
        if task == "validate" {
            vec!["spec".into(), "check".into()]
        } else {
            vec!["task".into(), task.into()]
        }
    })
}

/// What to tell the model when a reply was cut off at the output limit.
pub fn output_limit_guidance(limit: i64, has_tools: bool) -> Result<String> {
    query(
        "outputLimitGuidance",
        &[("limit", V2_Int(limit)), ("hasTools", ValBool(has_tools))],
    )
}

/// A path below the home folder starts with `~`.
pub fn shorten_home_path(path: &str, home: &str) -> Result<String> {
    query(
        "shortenHomePath",
        &[("path", text(path)), ("home", text(home))],
    )
}

/// What the check tool of a workspace says it does.
pub fn check_description(can_write: bool, reviewer: bool) -> Result<String> {
    query(
        "checkDescription",
        &[
            ("canWrite", ValBool(can_write)),
            ("reviewer", ValBool(reviewer)),
        ],
    )
}

/// The reason a settings change is refused, or `None` for the fallback.
pub fn settings_refusal(reason: &str, has_routes: bool) -> Result<Option<String>> {
    query(
        "settingsRefusal",
        &[("reason", text(reason)), ("hasRoutes", ValBool(has_routes))],
    )
}

/// The word for a line break that an edit adds or removes.
pub fn line_break_note(
    before_ends_newline: bool,
    after_ends_newline: bool,
) -> Result<Option<String>> {
    query(
        "lineBreakNote",
        &[
            ("beforeEndsNewline", ValBool(before_ends_newline)),
            ("afterEndsNewline", ValBool(after_ends_newline)),
        ],
    )
}

/// The word for a file that is empty or ends without a line break.
pub fn write_file_note(empty: bool, ends_newline: bool) -> Result<Option<String>> {
    query(
        "writeFileNote",
        &[
            ("empty", ValBool(empty)),
            ("endsNewline", ValBool(ends_newline)),
        ],
    )
}

/// The footer of an approval question. The paths are already debug-quoted.
pub fn proposal_label(
    kind: &str,
    quoted_path: &str,
    quoted_to: Option<&str>,
    is_folder: bool,
) -> Result<Option<String>> {
    let quoted_to = quoted_to.map_or_else(none, text);
    query(
        "proposalLabel",
        &[
            ("kind", text(kind)),
            ("quotedPath", text(quoted_path)),
            ("quotedTo", quoted_to),
            ("isFolder", ValBool(is_folder)),
        ],
    )
}

/// A new-folder note line. The folder is already debug-quoted.
pub fn proposal_folder_line(quoted_folder: &str) -> Result<String> {
    query(
        "proposalFolderLine",
        &[("quotedFolder", text(quoted_folder))],
    )
}

/// Which kind of proposal line this is: `del`, `add` or `other`.
pub fn proposal_line_kind(line: &str) -> Result<String> {
    query("proposalLineKind", &[("line", text(line))])
}

/// The raw quoted path of a footer line, matching `parse_footer`.
pub fn proposal_footer_raw_path(line: &str) -> Result<Option<String>> {
    query("proposalFooterRawPath", &[("line", text(line))])
}

/// The default flags that `entaxis-window` and `entaxis-chat` add to `args`.
pub fn default_cli_args(binary: &str, args: &[String]) -> Result<Vec<String>> {
    query(
        "defaultCliArgs",
        &[("binary", text(binary)), ("words", strings(args))],
    )
}

/// Where the client looks for the gateway routes file, in order.
pub fn routes_config_candidates(
    env_path: Option<&str>,
    xdg_config: Option<&str>,
    xdg_data: Option<&str>,
    home: Option<&str>,
) -> Result<Vec<String>> {
    let opt = |value: Option<&str>| value.map_or_else(none, text);
    query(
        "routesConfigCandidates",
        &[
            ("envPath", opt(env_path)),
            ("xdgConfig", opt(xdg_config)),
            ("xdgData", opt(xdg_data)),
            ("home", opt(home)),
        ],
    )
}

/// Where the client looks for the MCP config file, in order. The rules are
/// the query `mcpConfigPath`.
pub fn mcp_config_path(
    env_path: Option<&str>,
    xdg_config: Option<&str>,
    home: Option<&str>,
) -> Result<Option<String>> {
    let opt = |value: Option<&str>| value.map_or_else(none, text);
    query(
        "mcpConfigPath",
        &[
            ("envPath", opt(env_path)),
            ("xdgConfig", opt(xdg_config)),
            ("home", opt(home)),
        ],
    )
}

/// What a person reads when they list the MCP servers and their allowed
/// tools. The rules are the query `mcpStatusSummary`.
pub fn mcp_status_summary(
    names: &[String],
    counts: &[usize],
    path: Option<&str>,
) -> Result<String> {
    let numbers: Val = V2_ListOf(&counts.iter().map(|count| V2_Int(*count as i64)).collect());
    query(
        "mcpStatusSummary",
        &[
            ("names", strings(names)),
            ("counts", numbers),
            ("path", path.map_or_else(none, text)),
        ],
    )
}

/// A token count at a glance. The rules are the query `compactCount`.
pub fn compact_count(tokens: i64) -> Result<String> {
    query("compactCount", &[("tokens", V2_Int(tokens))])
}

/// The context meter of a chat, with its limit when the route has one.
pub fn context_meter(tokens: i64, limit: Option<i64>) -> Result<String> {
    query(
        "contextMeter",
        &[
            ("tokens", V2_Int(tokens)),
            ("limit", limit.map_or_else(none, V2_Int)),
        ],
    )
}

/// A cost at a glance: whole cents, and two digits below one cent.
pub fn short_price(micros: i64) -> Result<String> {
    query("shortPrice", &[("micros", V2_Int(micros))])
}

/// The fixed words for an error code, or `None` to fall back to the refusal
/// and failure tables. The rules are the query `problemMessage`.
pub fn problem_message(error: &str) -> Result<Option<String>> {
    query("problemMessage", &[("error", text(error))])
}

/// Whether a web link may open in the system browser: http(s) without
/// credentials, a domain that is not localhost, or a public IP. Fails
/// closed: a link is refused when the answer is missing.
pub fn web_url_allowed(
    scheme: &str,
    has_userinfo: bool,
    domain: Option<&str>,
    ip_public: bool,
) -> bool {
    query(
        "webUrlAllowed",
        &[
            ("scheme", text(scheme)),
            ("hasUserinfo", ValBool(has_userinfo)),
            ("domain", domain.map_or_else(none, text)),
            ("ipPublic", ValBool(ip_public)),
        ],
    )
    .unwrap_or(false)
}

/// Whether the user denied the tool action. Fails closed.
pub fn tool_denied(ok: bool, output: &str) -> bool {
    query(
        "toolDenied",
        &[("ok", ValBool(ok)), ("output", text(output))],
    )
    .unwrap_or(false)
}

/// Whether the tool refused the action. Fails closed.
pub fn tool_refused(ok: bool, output: &str) -> bool {
    query(
        "toolRefused",
        &[("ok", ValBool(ok)), ("output", text(output))],
    )
    .unwrap_or(false)
}

/// The command of a check that the session hands to the user.
pub fn handed_check_command(ok: bool, output: &str) -> Result<Option<String>> {
    query(
        "handedCheckCommand",
        &[("ok", ValBool(ok)), ("output", text(output))],
    )
}

/// A duration at a glance: `<1ms`, whole milliseconds, one decimal, then
/// minutes and seconds.
pub fn format_duration(millis: i64, non_zero: bool) -> Result<String> {
    query(
        "formatDuration",
        &[("millis", V2_Int(millis)), ("nonZero", ValBool(non_zero))],
    )
}

/// The command, help text and key of a slash-command menu row. The rules are
/// the query `commandRow`.
pub fn command_row(command: &str) -> Result<[String; 3]> {
    let row: Vec<String> = query("commandRow", &[("command", text(command))])?;
    let [name, help, key]: [String; 3] = row
        .try_into()
        .map_err(|_| "invalid-command-row".to_string())?;
    Ok([name, help, key])
}

/// Whether an `@` mention partial stays inside the workspace. Fails closed.
pub fn mention_safe(partial: &str) -> bool {
    query("mentionSafe", &[("partial", text(partial))]).unwrap_or(false)
}

/// The tab-completion suffix of a set of matching mention names.
pub fn mention_suffix(stem: &str, matches: &[String]) -> Result<Option<String>> {
    query(
        "mentionSuffix",
        &[("stem", text(stem)), ("matches", strings(matches))],
    )
}

/// The syntax-highlighting family of a lowercase language tag.
pub fn language_family(lower: &str) -> Result<String> {
    query("languageFamily", &[("lower", text(lower))])
}

/// Whether an identifier word is a keyword of its syntax-highlighting family.
pub fn language_keyword(family: &str, word: &str) -> bool {
    query(
        "languageKeyword",
        &[("family", text(family)), ("word", text(word))],
    )
    .unwrap_or(false)
}

/// How a language tag is highlighted: `diff`, `plain` prose, or `code`.
pub fn language_mode(language: &str) -> String {
    query("languageMode", &[("language", text(language))]).unwrap_or_else(|_| "code".to_owned())
}

/// Whether `rest` starts a line comment of its syntax-highlighting family.
pub fn language_line_comment(family: &str, rest: &str) -> bool {
    query(
        "languageLineComment",
        &[("family", text(family)), ("rest", text(rest))],
    )
    .unwrap_or(false)
}

/// The delimiter that can stay open across lines, by its kind.
pub fn language_block_open(family: &str, rest: &str) -> Option<String> {
    query(
        "languageBlockOpen",
        &[("family", text(family)), ("rest", text(rest))],
    )
    .ok()
    .flatten()
}

/// How a row of a unified diff is colored: `add`, `del`, `hunk`, or `body`.
pub fn diff_line_kind(row: &str) -> String {
    query("diffLineKind", &[("row", text(row))]).unwrap_or_else(|_| "body".to_owned())
}

/// Subpaths of a workspace that a check reads read-only: the spec tool and
/// the catalog it uses.
pub fn check_ro_bind_subpaths() -> Result<Vec<String>> {
    query("checkRoBindSubpaths", &[])
}

/// The `spec check` argv of a workspace: the pinned spec tool with the
/// pinned catalog when present, otherwise bare `spec check`.
pub fn check_validate_argv(spec_bin: &str, catalog_dir: &str) -> Result<Vec<String>> {
    query(
        "checkValidateArgv",
        &[
            ("specBin", text(spec_bin)),
            ("catalogDir", text(catalog_dir)),
        ],
    )
}

/// The `bwrap` argv that confines a check, from the probe results.
pub fn check_bwrap_argv(
    workspace: &str,
    copy: &str,
    masked_dirs: &[String],
    masked_files: &[String],
    ro_binds: &[String],
    inner: &[String],
) -> Result<Vec<String>> {
    query(
        "checkBwrapArgv",
        &[
            ("workspace", text(workspace)),
            ("copy", text(copy)),
            ("maskedDirs", strings(masked_dirs)),
            ("maskedFiles", strings(masked_files)),
            ("roBinds", strings(ro_binds)),
            ("inner", strings(inner)),
        ],
    )
}

/// The `bwrap` argv that confines an opt-in shell command in a workspace,
/// writable or read-only as asked. The rules are the query `shellBwrapArgv`.
pub fn shell_bwrap_argv(
    workspace: &str,
    writable: bool,
    masked_dirs: &[String],
    masked_files: &[String],
    command: &str,
) -> Result<Vec<String>> {
    query(
        "shellBwrapArgv",
        &[
            ("workspace", text(workspace)),
            ("writable", ValBool(writable)),
            ("maskedDirs", strings(masked_dirs)),
            ("maskedFiles", strings(masked_files)),
            ("command", text(command)),
        ],
    )
}

/// The row of a sub-agent in its chat.
pub fn subagent_row_text(
    title: &str,
    phase: &str,
    calls: i64,
    cost: &str,
    doing: Option<&str>,
) -> Result<String> {
    query(
        "subagentRowText",
        &[
            ("title", text(title)),
            ("phase", text(phase)),
            ("calls", V2_Int(calls)),
            ("cost", text(cost)),
            ("doing", doing.map_or_else(none, text)),
        ],
    )
}

/// The line below a sub-agent's row: its problem and what it changed.
pub fn subagent_row_reason(note: Option<&str>, changed: Option<&str>) -> Result<Option<String>> {
    query(
        "subagentRowReason",
        &[
            ("note", note.map_or_else(none, text)),
            ("changed", changed.map_or_else(none, text)),
        ],
    )
}

/// The suffix of an approval question asked by a sub-agent.
pub fn approval_asker_note(number: i64, title: &str) -> Result<String> {
    query(
        "approvalAskerNote",
        &[("number", V2_Int(number)), ("title", text(title))],
    )
}

/// The title word of a markdown callout. The rules are the query
/// `markdownNoticeLabel`.
pub fn markdown_notice_label(kind: &str) -> String {
    query("markdownNoticeLabel", &[("kind", text(kind))]).unwrap_or_else(|_| "Note".to_owned())
}

/// The ink name of a markdown callout. The rules are the query
/// `markdownNoticeInk`.
pub fn markdown_notice_ink(kind: &str) -> String {
    query("markdownNoticeInk", &[("kind", text(kind))]).unwrap_or_else(|_| "muted".to_owned())
}

/// Whether a streaming markdown tail has not settled yet. The rules are the
/// query `markdownTailUnsettled`.
pub fn markdown_tail_unsettled(trimmed_tail: &str) -> bool {
    query(
        "markdownTailUnsettled",
        &[("trimmedTail", text(trimmed_tail))],
    )
    .unwrap_or(false)
}

/// Whether a URL is allowed for surf browsing. Fails closed.
pub fn surf_url_allowed(url: &str) -> bool {
    query("surfUrlAllowed", &[("url", text(url))]).unwrap_or(false)
}

/// Whether a surf-agent action name is permitted. Fails closed.
pub fn surf_action_allowed(action: &str) -> bool {
    query("surfActionAllowed", &[("action", text(action))]).unwrap_or(false)
}
