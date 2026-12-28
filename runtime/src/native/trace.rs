//! The KPIs of exported traces and the summary of workspace changes, as the
//! report of `export.rs` shows them. The rules are in `runtime/native/trace.spec`.
use super::{Result, live::*, protocol::client};
use serde::{Deserialize, Serialize};

/// One exported trace, as the rule `summarizeTraces` reads it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TraceRow {
    pub model: String,
    pub exchanges: i64,
    pub tool_calls: i64,
    pub refusals: i64,
    pub changes: i64,
    pub spent_micros: i64,
}

/// The KPIs of all runs of one model.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelTotals {
    pub model: String,
    pub runs: i64,
    pub tool_calls: i64,
    pub refusals: i64,
    pub changes: i64,
    pub spent_micros: i64,
}

/// The KPIs over all traces, with the totals of each model. `refusal_tenths`
/// is the share of refused tool calls in tenths of a percent.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TraceSummary {
    pub runs: i64,
    pub exchanges: i64,
    pub tool_calls: i64,
    pub refusals: i64,
    pub refusal_tenths: i64,
    pub changes: i64,
    pub spent_micros: i64,
    pub average_micros: i64,
    pub models: Vec<ModelTotals>,
}

/// The rows as the records of the rule.
fn trace_rows(rows: &[TraceRow]) -> Val {
    let each = rows.iter().map(|row| {
        record(
            "live::TraceRow",
            &[
                ("model", text(&row.model)),
                ("exchanges", V2_Int(row.exchanges)),
                ("toolCalls", V2_Int(row.tool_calls)),
                ("refusals", V2_Int(row.refusals)),
                ("changes", V2_Int(row.changes)),
                ("spentMicros", V2_Int(row.spent_micros)),
            ],
        )
    });
    V2_ListOf(&each.collect())
}

/// What a person reads when they ask what this chat has changed.
pub fn changes_summary(changes: &[String]) -> Result<String> {
    let mut answer = client("changesSummary", &[("changes", strings(changes))])?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// The KPIs over the rows, with the totals of each model in sorted order.
pub fn summarize(rows: &[TraceRow]) -> Result<TraceSummary> {
    let answer = client("summarizeTraces", &[("rows", trace_rows(rows))])?;
    decode_record("live::TraceSummary", answer)
}

/// The successful workspace changes among the tool rows, in order and without
/// repeats.
pub fn workspace_changes(tool_rows: &[String]) -> Result<Vec<String>> {
    let mut answer = client("workspaceChanges", &[("toolRows", strings(tool_rows))])?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// How many of the notes say that a call was refused.
pub fn count_refusals(notes: &[String]) -> Result<usize> {
    let mut answer = client("countRefusals", &[("notes", strings(notes))])?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// Money in millionths of a dollar, as a person reads it.
pub fn format_usd(micros: i64) -> Result<String> {
    let mut answer = client("formatUsd", &[("micros", V2_Int(micros))])?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// One crisp line of a parallel worker's live status. The rules are the
/// query `statusRow`.
#[allow(clippy::too_many_arguments)]
pub fn status_row(
    worker: &str,
    phase: &str,
    turn: i64,
    max_turns: i64,
    tool_calls: i64,
    changes: i64,
    spend_micros: i64,
    active_tool: Option<&str>,
) -> Result<String> {
    let opt = active_tool.map_or_else(none, text);
    let mut answer = client(
        "statusRow",
        &[
            ("worker", text(worker)),
            ("phase", text(phase)),
            ("turn", V2_Int(turn)),
            ("maxTurns", V2_Int(max_turns)),
            ("toolCalls", V2_Int(tool_calls)),
            ("changes", V2_Int(changes)),
            ("spendMicros", V2_Int(spend_micros)),
            ("activeTool", opt),
        ],
    )?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// One crisp line of the context KPIs of a chat, with its efficiency ratios.
/// The rules are the query `traceContextLine`.
pub fn context_line(
    turns: usize,
    input_tokens: u64,
    output_tokens: u64,
    peak_input_tokens: u64,
    changes: usize,
) -> Result<String> {
    let mut answer = client(
        "traceContextLine",
        &[
            ("turns", V2_Int(turns as i64)),
            ("inputTokens", V2_Int(input_tokens as i64)),
            ("outputTokens", V2_Int(output_tokens as i64)),
            ("peakInputTokens", V2_Int(peak_input_tokens as i64)),
            ("changes", V2_Int(changes as i64)),
        ],
    )?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// Where the trace of one session is written, or `None` when neither
/// `XDG_STATE_HOME` nor `HOME` is set. The rules are the query
/// `traceFilePath`.
pub fn trace_file_path(
    sanitized_id: &str,
    xdg_state: Option<&str>,
    home: Option<&str>,
) -> Result<Option<String>> {
    let opt = |value: Option<&str>| value.map_or_else(none, text);
    let mut answer = client(
        "traceFilePath",
        &[
            ("sanitizedId", text(sanitized_id)),
            ("xdgState", opt(xdg_state)),
            ("home", opt(home)),
        ],
    )?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// The header line of the live batch-watch dashboard. The rules are the
/// query `watchHeader`.
pub fn watch_header(
    total: usize,
    running: usize,
    done: usize,
    failed: usize,
    spent_text: &str,
    elapsed_secs: u64,
) -> String {
    let fallback = || {
        format!(
            "Batch watch  {total} workers ({running} running, {done} done, {failed} failed)  spend {spent_text}  elapsed {elapsed_secs}s"
        )
    };
    let Ok(mut answer) = client(
        "watchHeader",
        &[
            ("total", V2_Int(total as i64)),
            ("running", V2_Int(running as i64)),
            ("done", V2_Int(done as i64)),
            ("failed", V2_Int(failed as i64)),
            ("spentText", text(spent_text)),
            ("elapsedSecs", V2_Int(elapsed_secs as i64)),
        ],
    ) else {
        return fallback();
    };
    let Some(returns) = answer.remove(b"returns".as_slice()) else {
        return fallback();
    };
    decode(&returns).unwrap_or_else(|_| fallback())
}

/// One compact summary line of total wave spend and the ETA. The rules are
/// the query `watchSummaryLine`.
pub fn watch_summary_line(
    done: usize,
    total: usize,
    elapsed_secs: u64,
    spent_text: &str,
) -> String {
    let fallback = || {
        let eta = if total == 0 || done == 0 {
            "--".to_string()
        } else if done >= total {
            "0s".to_string()
        } else {
            format!("{}s", elapsed_secs * (total - done) as u64 / done as u64)
        };
        format!(
            "Summary: {done}/{total} done · spend {spent_text} · elapsed {elapsed_secs}s · ETA {eta}"
        )
    };
    let Ok(mut answer) = client(
        "watchSummaryLine",
        &[
            ("done", V2_Int(done as i64)),
            ("total", V2_Int(total as i64)),
            ("elapsedSecs", V2_Int(elapsed_secs as i64)),
            ("spentText", text(spent_text)),
        ],
    ) else {
        return fallback();
    };
    let Some(returns) = answer.remove(b"returns".as_slice()) else {
        return fallback();
    };
    decode(&returns).unwrap_or_else(|_| fallback())
}

/// Whether every worker of a non-empty batch has finished. The rules are the
/// query `watchAllFinished`.
pub fn watch_all_finished(running: usize, total: usize) -> bool {
    let fallback = total > 0 && running == 0;
    let Ok(mut answer) = client(
        "watchAllFinished",
        &[
            ("running", V2_Int(running as i64)),
            ("total", V2_Int(total as i64)),
        ],
    ) else {
        return fallback;
    };
    let Some(returns) = answer.remove(b"returns".as_slice()) else {
        return fallback;
    };
    decode(&returns).unwrap_or(fallback)
}
