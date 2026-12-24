systems 2

/// These replies come from the CLI decoder. A typed caller cannot send a fractional
/// order number, a string instead of an order number or an incomplete receipt.
enum DecodeOutcome { moved, answered, refused }

enum ReadField { issue, status }

type DiagnosticName = String;
type TargetName = String;
type PathName = String;

system BoundaryChecks {
    operation decoder(documents: List<List<ReadField>>, lookup: List<DecodeOutcome>, receipts: List<DecodeOutcome>, diagnostics: List<DiagnosticName>, issue: agentic-sdk::IssueNumber, status: agentic-sdk::IssueStatus) {
        require documents == [[ReadField.issue, ReadField.status]] else wrong-fields;
        require lookup == [
            DecodeOutcome.moved, DecodeOutcome.refused, DecodeOutcome.refused, DecodeOutcome.moved, DecodeOutcome.refused, DecodeOutcome.moved,
        ] else wrong-input;
        require receipts == [
            DecodeOutcome.moved, DecodeOutcome.moved, DecodeOutcome.answered, DecodeOutcome.refused, DecodeOutcome.refused,
            DecodeOutcome.moved, DecodeOutcome.moved, DecodeOutcome.answered, DecodeOutcome.answered,
        ] else wrong-receipt;
        require diagnostics == ["shape", "shape", "shape", "shape", "invalid-evidence"] else wrong-diagnostic;
        require issue == 42 && status == agentic-sdk::IssueStatus.open else wrong-projection;
        update {};
    }

    /// The compiler names the targets it reached. Shared paths are run once at each optimization level.
    operation coverage(targets: List<TargetName>, paths: List<PathName>) {
        require len(set(targets)) >= 50 && len(set(paths)) >= 28 else incomplete;
        require len(paths) == len(set(paths)) && all(paths, |name| matches_regex(name, "^[a-z0-9-]+$")) else invalid-name;
        require any(targets, |t| t == "reportLookup accepted") else missing-result;
        require any(targets, |t| t == "reportLookup refused wrong-turn") else missing-refusal;
        require any(targets, |t| t == "move phase waitingTool -> cancelled") else missing-cancel;
        update {};
    }

    /// Every refusal that a caller of a coding run can cause, and a sent call that outlives a cancel.
    operation runCoverage(targets: List<TargetName>, paths: List<PathName>) {
        require len(set(targets)) >= 55 && len(set(paths)) >= 62 else incomplete;
        require len(paths) == len(set(paths)) && all(paths, |name| matches_regex(name, "^[a-z0-9-]+$")) else invalid-name;
        require all([
            "start refused already-started", "start refused stale", "start refused invalid-request", "start refused unsupported-setup", "start refused unsupported-prompt",
            "resume refused denied", "resume refused invalid-request", "resume refused used-request", "resume refused stale", "resume refused not-paused", "resume refused needs-reconciliation",
            "cancel refused denied", "cancel refused invalid-request", "cancel refused used-request", "cancel refused stale", "cancel refused inactive",
            "interrupt refused denied", "interrupt refused invalid-request", "interrupt refused used-request", "interrupt refused stale", "interrupt refused not-running",
            "lost refused not-dispatched", "lost refused wrong-intent", "readBack refused no-outstanding", "readBack refused wrong-intent", "advance refused stopped",
        ], |target| contains(targets, target)) else missing-refusal;
        require contains(targets, "readBack accepted") else missing-result;
        update {};
    }

    scenario rejectIncomplete {
        step coverage(["reportLookup accepted"], ["first"]) refused(incomplete);
        step runCoverage(["readBack accepted"], ["first"]) refused(incomplete);
        step decoder([[ReadField.issue, ReadField.status], [ReadField.issue]], [], [], [], 42, agentic-sdk::IssueStatus.open) refused(wrong-fields);
        step decoder([[ReadField.issue, ReadField.status]], [DecodeOutcome.moved], [], [], 42, agentic-sdk::IssueStatus.open) refused(wrong-input);
    }
}

instance verification {
    system: BoundaryChecks;
}
