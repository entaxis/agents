systems 2

package live;

/// One exported trace, as the report reads it: the model that ran, and the
/// KPIs of that run. `spentMicros` is the money it spent, in millionths.
struct TraceRow {
    model: String;
    exchanges: Int;
    toolCalls: Int;
    refusals: Int;
    changes: Int;
    spentMicros: Int;
}

/// The KPIs of all runs of one model.
struct ModelTotals {
    model: String;
    runs: Int;
    toolCalls: Int;
    refusals: Int;
    changes: Int;
    spentMicros: Int;
}

/// The KPIs over all traces, with the totals of each model. `refusalTenths`
/// is the share of refused tool calls in tenths of a percent, rounded to the
/// nearest one, and `averageMicros` is the spend of one run.
struct TraceSummary {
    runs: Int;
    exchanges: Int;
    toolCalls: Int;
    refusals: Int;
    refusalTenths: Int;
    changes: Int;
    spentMicros: Int;
    averageMicros: Int;
    models: List<ModelTotals>;
}

/// The sum of the numbers.
fn sumInt(items: List<Int>) -> Int { sum(items) }

/// The names without repeats, in ascending order.
fn uniqueSorted(items: List<String>) -> List<String> {
    fold(sorted(items), [], |acc, item| if contains(acc, item) { acc } else { append(acc, item) })
}

/// The KPIs of the rows of one model among all the rows.
fn modelTotals(rows: List<TraceRow>, name: String) -> ModelTotals {
    let own = filter(rows, |row| row.model == name);
    ModelTotals {
        model: name,
        runs: len(own),
        toolCalls: sumInt(map(own, |row| row.toolCalls)),
        refusals: sumInt(map(own, |row| row.refusals)),
        changes: sumInt(map(own, |row| row.changes)),
        spentMicros: sumInt(map(own, |row| row.spentMicros)),
    }
}

/// The tools that change a file or folder.
fn changeTools() -> List<String> {
    ["edit_file", "write_file", "delete_file", "move_file", "create_folder", "delete_folder"]
}

/// The label of one tool row when it shows a successful workspace change,
/// else the empty text.
fn changeLabel(row: String) -> String {
    let parts = split(row, "  ");
    if len(parts) < 2 { "" }
    else {
        let name = parts[0];
        let rest = join_with(slice(parts, 1, len(parts)), "  ");
        if !contains(changeTools(), name) || !contains(rest, "  ✓") { "" }
        else { name + " " + trim(split(rest, "  ✓")[0]) }
    }
}

/// The number with leading zeros up to `digits` digits.
fn tracePadded(value: Int, digits: Int) -> String {
    let text = str(value);
    join_with(map(range(digits - len(text)), |i| "0"), "") + text
}

extend system ModelClient {
    /// What a person reads when they ask what this chat has changed.
    query changesSummary(changes: List<String>) -> String {
        if len(changes) == 0 { "No workspace changes in this chat yet." }
        else { "Workspace changes (" + str(len(changes)) + "):\n" + join_with(map(changes, |item| "  - " + item), "\n") }
    }

    /// The KPIs over all traces, with the totals of each model in sorted order.
    query summarizeTraces(rows: List<TraceRow>) -> TraceSummary {
        let runs = len(rows);
        let toolCalls = sumInt(map(rows, |row| row.toolCalls));
        let refusals = sumInt(map(rows, |row| row.refusals));
        let spentMicros = sumInt(map(rows, |row| row.spentMicros));
        TraceSummary {
            runs: runs,
            exchanges: sumInt(map(rows, |row| row.exchanges)),
            toolCalls: toolCalls,
            refusals: refusals,
            refusalTenths: if toolCalls == 0 { 0 } else { floor((refusals * 1000 + floor(toolCalls / 2)) / toolCalls) },
            changes: sumInt(map(rows, |row| row.changes)),
            spentMicros: spentMicros,
            averageMicros: if runs == 0 { 0 } else { floor(spentMicros / runs) },
            models: map(uniqueSorted(map(rows, |row| row.model)), |name| modelTotals(rows, name)),
        }
    }

    /// The successful workspace changes among the tool rows, in order and
    /// without repeats.
    query workspaceChanges(toolRows: List<String>) -> List<String> {
        let labels: List<String> = filter(map(toolRows, |row| changeLabel(row)), |label| label != "");
        fold(labels, [], |acc, label| if contains(acc, label) { acc } else { append(acc, label) })
    }

    /// How many of the notes say that a call was refused.
    query countRefusals(notes: List<String>) -> Int {
        len(filter(notes, |note| startswith(note, "Refused:")))
    }

    /// Money in millionths of a dollar, as a person reads it.
    query formatUsd(micros: Int) -> String {
        let whole: Int = floor(micros / 1000000);
        let frac = micros - whole * 1000000;
        "USD " + str(whole) + "." + tracePadded(frac, 6)
    }

    /// One crisp line of a parallel worker's live status.
    query statusRow(worker: String, phase: String, turn: Int, maxTurns: Int, toolCalls: Int, changes: Int, spendMicros: Int, activeTool: String?) -> String {
        let whole: Int = floor(spendMicros / 1000000);
        let frac = spendMicros - whole * 1000000;
        let usd = "USD " + str(whole) + "." + tracePadded(frac, 6);
        let tool: String = if activeTool != null { "  [" + activeTool + "]" } else { "" };
        worker + "  " + phase + "  turn " + str(turn) + "/" + str(maxTurns) + "  " + str(toolCalls) + " tools  " + str(changes) + " changes  " + usd + tool
    }

    /// The header line of the live batch-watch dashboard, with the counts of
    /// the workers and the elapsed time.
    query watchHeader(total: Int, running: Int, done: Int, failed: Int, spentText: String, elapsedSecs: Int) -> String {
        "Batch watch  " + str(total) + " workers (" + str(running) + " running, " + str(done) + " done, " + str(failed) + " failed)  spend " + spentText + "  elapsed " + str(elapsedSecs) + "s"
    }

    /// One compact summary line of total wave spend and the ETA.
    query watchSummaryLine(done: Int, total: Int, elapsedSecs: Int, spentText: String) -> String {
        let etaText: String = if total == 0 || done <= 0 { "--" } else if done >= total { "0s" } else { str(floor((elapsedSecs * (total - done)) / done)) + "s" };
        "Summary: " + str(done) + "/" + str(total) + " done · spend " + spentText + " · elapsed " + str(elapsedSecs) + "s · ETA " + etaText
    }

    /// Whether every worker of a non-empty batch has finished.
    query watchAllFinished(running: Int, total: Int) -> Bool { total > 0 && running == 0 }

    /// One crisp line of the context KPIs of a chat, with the efficiency
    /// ratios `avg in/turn` and `in/change` when their divisor is positive.
    query traceContextLine(turns: Int, inputTokens: Int, outputTokens: Int, peakInputTokens: Int, changes: Int) -> String {
        let base = "Context: " + str(turns) + " turns · " + str(inputTokens) + " in / " + str(outputTokens) + " out · peak " + str(peakInputTokens) + " in";
        let withAvg: String = if turns > 0 { base + " · avg " + str(floor(inputTokens / turns)) + " in/turn" } else { base };
        if changes > 0 { withAvg + " · " + str(floor(inputTokens / changes)) + " in/change" } else { withAvg }
    }

    /// Where the trace of one session is written:
    /// `${XDG_STATE_HOME:-~/.local/state}/entaxis/agents/traces/<id>.json`.
    query traceFilePath(sanitizedId: String, xdgState: String?, home: String?) -> String? {
        let id: String = if len(sanitizedId) == 0 { "session" } else { sanitizedId };
        if xdgState != null && len(xdgState) > 0 {
            xdgState + "/entaxis/agents/traces/" + id + ".json"
        } else if home != null && len(home) > 0 {
            home + "/.local/state/entaxis/agents/traces/" + id + ".json"
        } else {
            null
        }
    }

    scenario a-changes-summary-is-empty-or-lists-the-changes {
        step changesSummary([]) expect { result == "No workspace changes in this chat yet."; };
        step changesSummary(["edit_file a.rs", "delete_file b"]) expect {
            result == "Workspace changes (2):\n  - edit_file a.rs\n  - delete_file b";
        };
    }

    scenario workspace-changes-shown-without-repeats {
        step workspaceChanges([
            "edit_file  src/lib.rs  ✓  2ms",
            "edit_file  src/lib.rs  ✓  3ms",
            "edit_file  src/broken.rs  failed  boom",
            "read_file  src/lib.rs  ✓  1ms",
            "delete_file  old.txt  ✓",
            "write_file  new.txt  ✓  created",
        ]) expect {
            result == ["edit_file src/lib.rs", "delete_file old.txt", "write_file new.txt"];
        };
        step workspaceChanges(["read_file  a.rs  ✓"]) expect { result == []; };
    }

    scenario refusals-count-by-their-note-prefix {
        step countRefusals(["Refused: no", "note", "Refused: also"]) expect { result == 2; };
        step countRefusals([]) expect { result == 0; };
    }

    scenario usd-shows-whole-and-six-digits {
        step formatUsd(109) expect { result == "USD 0.000109"; };
        step formatUsd(6000000) expect { result == "USD 6.000000"; };
        step formatUsd(1500000) expect { result == "USD 1.500000"; };
    }

    scenario status-row-formats-running-and-finished-workers {
        step statusRow("w1", "running", 2, 16, 3, 1, 1500000, "edit_file") expect {
            result == "w1  running  turn 2/16  3 tools  1 changes  USD 1.500000  [edit_file]";
        };
        step statusRow("w2", "done", 4, 8, 5, 2, 6000000, null) expect {
            result == "w2  done  turn 4/8  5 tools  2 changes  USD 6.000000";
        };
    }

    scenario a-trace-summary-adds-up-its-models-in-order {
        step summarizeTraces([]) expect {
            result == TraceSummary {
                runs: 0, exchanges: 0, toolCalls: 0, refusals: 0, refusalTenths: 0, changes: 0,
                spentMicros: 0, averageMicros: 0, models: [],
            };
        };
        step summarizeTraces([
            TraceRow {model: "b", exchanges: 0, toolCalls: 0, refusals: 0, changes: 0, spentMicros: 3000000},
            TraceRow {model: "a", exchanges: 2, toolCalls: 3, refusals: 1, changes: 1, spentMicros: 1000000},
            TraceRow {model: "b", exchanges: 1, toolCalls: 1, refusals: 0, changes: 0, spentMicros: 2000000},
        ]) expect {
            result.runs == 3; result.exchanges == 3; result.toolCalls == 4; result.refusals == 1;
            result.refusalTenths == 250; result.changes == 1; result.spentMicros == 6000000;
            result.averageMicros == 2000000;
            result.models == [
                ModelTotals {model: "a", runs: 1, toolCalls: 3, refusals: 1, changes: 1, spentMicros: 1000000},
                ModelTotals {model: "b", runs: 2, toolCalls: 1, refusals: 0, changes: 0, spentMicros: 5000000},
            ];
        };
    }

    scenario trace-context-line-formats-efficiency-ratios {
        step traceContextLine(4, 24000, 1200, 9500, 2) expect {
            result == "Context: 4 turns · 24000 in / 1200 out · peak 9500 in · avg 6000 in/turn · 12000 in/change";
        };
        step traceContextLine(4, 24000, 1200, 9500, 0) expect {
            result == "Context: 4 turns · 24000 in / 1200 out · peak 9500 in · avg 6000 in/turn";
        };
        step traceContextLine(0, 0, 0, 0, 0) expect {
            result == "Context: 0 turns · 0 in / 0 out · peak 0 in";
        };
    }

    scenario trace-file-path-uses-xdg-or-home-and-names-empty-ids {
        step traceFilePath("chat1", "/state", "/home/a") expect {
            result == "/state/entaxis/agents/traces/chat1.json";
        };
        step traceFilePath("chat1", "", "/home/a") expect {
            result == "/home/a/.local/state/entaxis/agents/traces/chat1.json";
        };
        step traceFilePath("", "/state", "/home/a") expect {
            result == "/state/entaxis/agents/traces/session.json";
        };
        step traceFilePath("chat1", null, null) expect { result == null; };
        step traceFilePath("chat1", null, "") expect { result == null; };
    }

    scenario watch-header-and-all-finished-describe-a-batch {
        step watchHeader(2, 1, 1, 0, "USD 3.000000", 42) expect {
            result == "Batch watch  2 workers (1 running, 1 done, 0 failed)  spend USD 3.000000  elapsed 42s";
        };
        step watchHeader(0, 0, 0, 0, "USD 0.000000", 0) expect {
            result == "Batch watch  0 workers (0 running, 0 done, 0 failed)  spend USD 0.000000  elapsed 0s";
        };
        step watchAllFinished(0, 2) expect { result == true; };
        step watchAllFinished(1, 2) expect { result == false; };
        step watchAllFinished(0, 0) expect { result == false; };
        step watchSummaryLine(0, 0, 0, "USD 0.000000") expect {
            result == "Summary: 0/0 done · spend USD 0.000000 · elapsed 0s · ETA --";
        };
        step watchSummaryLine(0, 3, 42, "USD 1.000000") expect {
            result == "Summary: 0/3 done · spend USD 1.000000 · elapsed 42s · ETA --";
        };
        step watchSummaryLine(1, 3, 42, "USD 2.000000") expect {
            result == "Summary: 1/3 done · spend USD 2.000000 · elapsed 42s · ETA 84s";
        };
        step watchSummaryLine(3, 3, 42, "USD 3.000000") expect {
            result == "Summary: 3/3 done · spend USD 3.000000 · elapsed 42s · ETA 0s";
        };
    }
}
