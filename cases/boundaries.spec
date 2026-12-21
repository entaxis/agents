systems 2

use agents;

/// These replies come from the CLI decoder. A typed caller cannot send a fractional
/// order number, a string instead of an order number or an incomplete receipt.
enum DecodeOutcome { moved, answered, refused }

enum ReadField { issue, status }

type DiagnosticName = String;
type TargetName = String;
type PathName = String;

system BoundaryChecks {
    operation decoder(documents: List<List<ReadField>>, lookup: List<DecodeOutcome>, receipts: List<DecodeOutcome>, diagnostics: List<DiagnosticName>, issue: agents::IssueNumber, status: agents::IssueStatus) {
        require documents == [[ReadField.issue, ReadField.status]] else wrong-fields;
        require lookup == [
            DecodeOutcome.moved, DecodeOutcome.refused, DecodeOutcome.refused, DecodeOutcome.moved, DecodeOutcome.refused, DecodeOutcome.moved,
        ] else wrong-input;
        require receipts == [
            DecodeOutcome.moved, DecodeOutcome.moved, DecodeOutcome.answered, DecodeOutcome.refused, DecodeOutcome.refused,
            DecodeOutcome.moved, DecodeOutcome.moved, DecodeOutcome.answered, DecodeOutcome.answered,
        ] else wrong-receipt;
        require diagnostics == ["shape", "shape", "shape", "shape", "invalid-evidence"] else wrong-diagnostic;
        require issue == 42 && status == agents::IssueStatus.open else wrong-projection;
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

    scenario rejectIncomplete {
        step coverage(["reportLookup accepted"], ["first"]) refused(incomplete);
        step decoder([[ReadField.issue, ReadField.status], [ReadField.issue]], [], [], [], 42, agents::IssueStatus.open) refused(wrong-fields);
        step decoder([[ReadField.issue, ReadField.status]], [DecodeOutcome.moved], [], [], 42, agents::IssueStatus.open) refused(wrong-input);
    }
}

instance verification {
    system: BoundaryChecks;
}
