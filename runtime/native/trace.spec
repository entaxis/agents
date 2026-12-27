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

    scenario a-changes-summary-is-empty-or-lists-the-changes {
        step changesSummary([]) expect { result == "No workspace changes in this chat yet."; };
        step changesSummary(["edit_file a.rs", "delete_file b"]) expect {
            result == "Workspace changes (2):\n  - edit_file a.rs\n  - delete_file b";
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
}
