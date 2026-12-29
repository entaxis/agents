systems 2

package live;

/// The parts of a path that name a file or folder, with empty and `.` parts
/// dropped and `..` folding away the part before it, so `./src//a.rs` and
/// `src/a.rs` compare equal and `src/../docs` is `docs`. A `..` that climbs
/// out of the project stays.
fn batchPathParts(path: String) -> List<String> {
    let init: List<String> = [];
    fold(split(path, "/"), init, |kept, part|
        if part == "" || part == "." { kept }
        else if part == ".." {
            if len(kept) > 0 && kept[len(kept) - 1] != ".." { slice(kept, 0, len(kept) - 1) }
            else { append(kept, "..") }
        }
        else { append(kept, part) })
}

/// Whether a path climbs out of the project. Such a path names the parent
/// folder of the whole project, so it contains every path of the project.
fn batchPathOutside(parts: List<String>) -> Bool {
    len(parts) > 0 && parts[0] == ".."
}

/// Whether two relative paths overlap: the same path, or one inside the other.
/// An empty path or `.` is the whole project, and so overlaps every path; the
/// same holds for a path that climbs out of the project.
fn pathOverlaps(a: String, b: String) -> Bool {
    let x: List<String> = batchPathParts(a);
    let y: List<String> = batchPathParts(b);
    let shared: Int = min(len(x), len(y));
    batchPathOutside(x) || batchPathOutside(y) || all(range(shared), |i| x[i] == y[i])
}

/// The sum of the cents of the workers.
fn batchSumInt(xs: List<Int>) -> Int { fold(xs, 0, |acc, x| acc + x) }

/// Parallel batch policy: upfront disjoint-path and shared-budget rules.
extend system ModelClient {
    /// Whether no two distinct workers own overlapping paths.
    query batchPathsDisjoint(workerPaths: List<List<String>>) -> Bool {
        let n = len(workerPaths);
        all(range(n), |i|
            all(range(i + 1, n), |j|
                !any(workerPaths[i], |p| any(workerPaths[j], |q| pathOverlaps(p, q)))))
    }

    /// Whether every worker has a positive budget and their sum fits the cap.
    query batchBudgetAllowed(workerCents: List<Int>, maxCents: Int) -> Bool {
        maxCents > 0 && all(workerCents, |c| c > 0) && batchSumInt(workerCents) <= maxCents
    }

    /// Whether a batch concurrency limit is positive. Fails closed.
    query batchConcurrencyAllowed(maxConcurrency: Int) -> Bool { maxConcurrency > 0 }

    /// Whether a context cap in KiB is at least 16. Fails closed.
    query batchContextAllowed(contextKib: Int) -> Bool { contextKib >= 16 }

    /// The default context cap in KiB when a worker does not set one.
    query batchDefaultContextKib() -> Int { 128 }

    /// Whether a changed path of a worker stays inside the paths it owns.
    /// No owned paths means the worker is unrestricted. Fails closed otherwise.
    query batchPathAllowed(changed: String, owned: List<String>) -> Bool {
        let c: List<String> = batchPathParts(changed);
        if batchPathOutside(c) {
            false
        } else {
            len(owned) == 0
                || any(owned, |p| {
                    let o: List<String> = batchPathParts(p);
                    !batchPathOutside(o) && len(o) <= len(c)
                        && all(range(len(o)), |i| c[i] == o[i])
                })
        }
    }

    /// Whether a worker name is safe as one file name in status_dir and
    /// trace_dir: non-empty ASCII letters, digits, '-' or '_'. Fails closed.
    /// This same check also governs optional notify_peer names in the manifest.
    query batchWorkerNameSafe(name: String) -> Bool {
        let alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
        let allowed: List<String> = map(range(len(alphabet)), |i| slice(alphabet, i, i + 1));
        len(name) > 0 && all(range(len(name)), |i| contains(allowed, slice(name, i, i + 1)))
    }

    /// Whether a post-worker verification task is allowed. Fails closed.
    query batchVerifyTaskAllowed(task: String) -> Bool {
        let tasks: List<String> = ["", "validate", "test", "build", "lint", "check"];
        contains(tasks, task)
    }

    /// Whether the changes requirement of a worker is met.
    query batchChangesSatisfied(requireChanges: Bool, changedCount: Int) -> Bool {
        !requireChanges || changedCount > 0
    }

    /// Whether a work item may be picked from a repo for a target repo.
    query workItemEligible(status: String, repo: String, targetRepo: String) -> Bool {
        status == "open" && (targetRepo == "" || repo == targetRepo)
    }

    /// Whether a finished work item may be delivered with its changes.
    query workDeliverAllowed(outcome: String, changedFiles: Int, requireChanges: Bool) -> Bool {
        outcome == "done" && (!requireChanges || changedFiles > 0)
    }

    /// One line that summarizes a work item's receipt.
    query workReceiptSummary(itemId: String, outcome: String, changedFiles: Int, spentCents: Int, verifyStatus: String) -> String {
        "[agents-batch] id=" + itemId + " outcome=" + outcome + " changes=" + str(changedFiles) + " spent=" + str(spentCents) + "c verify=" + verifyStatus
    }

    query workTelemetryReceipt(itemId: String, receiptId: String, outcome: String, changedFiles: Int, tokens: Int, durationMs: Int, spentCents: Int, verifyStatus: String) -> String {
        "[agents-batch] id=" + itemId + " receipt=" + receiptId + " outcome=" + outcome + " changes=" + str(changedFiles) + " tokens=" + str(tokens) + " duration_ms=" + str(durationMs) + " spent=" + str(spentCents) + "c verify=" + verifyStatus
    }

    scenario batch-work-lifecycle-policy {
        step workItemEligible("open", "repo-a", "repo-a") expect { result; };
        step workItemEligible("done", "repo-a", "repo-a") expect { !result; };
        step workItemEligible("open", "repo-a", "") expect { result; };
        step workItemEligible("open", "repo-a", "repo-b") expect { !result; };
        step workDeliverAllowed("done", 2, true) expect { result; };
        step workDeliverAllowed("done", 0, true) expect { !result; };
        step workDeliverAllowed("done", 0, false) expect { result; };
        step workDeliverAllowed("failed", 2, false) expect { !result; };
        step workReceiptSummary("item-1", "done", 3, 250, "passed") expect { result == "[agents-batch] id=item-1 outcome=done changes=3 spent=250c verify=passed"; };
        step workTelemetryReceipt("item-1", "rcpt-1", "done", 3, 1200, 450, 250, "passed") expect { result == "[agents-batch] id=item-1 receipt=rcpt-1 outcome=done changes=3 tokens=1200 duration_ms=450 spent=250c verify=passed"; };
    }

    scenario batch-policy-enforces-disjoint-paths-and-budget {
        step batchPathsDisjoint([["src/a.rs"], ["docs"]]) expect { result; };
        step batchPathsDisjoint([["src/a.rs", "docs"], ["src/a/rs"]]) expect { result; };
        step batchPathsDisjoint([["src/a.rs"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/a.rs"], ["src"]]) expect { !result; };
        step batchPathsDisjoint([["src/"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/"], ["src"]]) expect { !result; };
        step batchPathsDisjoint([["docs/"], ["src/a.rs"]]) expect { result; };
        step batchPathsDisjoint([["."], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([[""], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["./src"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/./a.rs"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src//a.rs"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/x/../a.rs"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/../a.rs"], ["a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/../docs"], ["docs"]]) expect { !result; };
        step batchPathsDisjoint([[".."], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["../a"], ["../b"]]) expect { !result; };
        step batchPathsDisjoint([["src"], ["src2/a.rs"]]) expect { result; };
        step batchBudgetAllowed([100, 200], 300) expect { result; };
        step batchBudgetAllowed([100, 200], 299) expect { !result; };
        step batchBudgetAllowed([0, 100], 200) expect { !result; };
        step batchBudgetAllowed([100], 0) expect { !result; };
    }

    scenario batch-concurrency-must-be-positive {
        step batchConcurrencyAllowed(1) expect { result; };
        step batchConcurrencyAllowed(4) expect { result; };
        step batchConcurrencyAllowed(0) expect { !result; };
        step batchConcurrencyAllowed(-1) expect { !result; };
    }

    scenario batch-context-cap-must-be-at-least-16-kib {
        step batchContextAllowed(16) expect { result; };
        step batchContextAllowed(64) expect { result; };
        step batchContextAllowed(15) expect { !result; };
        step batchContextAllowed(0) expect { !result; };
    }

    scenario batch-default-context-kib-is-allowed {
        step batchDefaultContextKib() expect { result == 128; };
        step batchContextAllowed(128) expect { result; };
    }

    scenario batch-worker-names-must-be-safe-file-names {
        step batchWorkerNameSafe("alpha") expect { result; };
        step batchWorkerNameSafe("alpha-2_ok") expect { result; };
        step batchWorkerNameSafe("") expect { !result; };
        step batchWorkerNameSafe("../escape") expect { !result; };
        step batchWorkerNameSafe("a/b") expect { !result; };
        step batchWorkerNameSafe("a b") expect { !result; };
        step batchWorkerNameSafe("a\\b") expect { !result; };
        step batchWorkerNameSafe("a\tb") expect { !result; };
    }

    scenario batch-path-allowed-checks-worker-ownership {
        step batchPathAllowed("src/a.rs", ["src/a.rs"]) expect { result; };
        step batchPathAllowed("src/a.rs", ["src"]) expect { result; };
        step batchPathAllowed("src/a.rs", ["src/"]) expect { result; };
        step batchPathAllowed("src/a.rs", ["src/ab.rs"]) expect { !result; };
        step batchPathAllowed("src/a.rs", ["docs"]) expect { !result; };
        step batchPathAllowed("src/a.rs", []) expect { result; };
    }

    scenario batch-verify-rules-allow-only-known-tasks-and-track-changes {
        step batchVerifyTaskAllowed("") expect { result; };
        step batchVerifyTaskAllowed("validate") expect { result; };
        step batchVerifyTaskAllowed("test") expect { result; };
        step batchVerifyTaskAllowed("build") expect { result; };
        step batchVerifyTaskAllowed("lint") expect { result; };
        step batchVerifyTaskAllowed("check") expect { result; };
        step batchVerifyTaskAllowed("rm -rf /") expect { !result; };
        step batchVerifyTaskAllowed("unknown") expect { !result; };
        step batchChangesSatisfied(false, 0) expect { result; };
        step batchChangesSatisfied(false, 2) expect { result; };
        step batchChangesSatisfied(true, 0) expect { !result; };
        step batchChangesSatisfied(true, 2) expect { result; };
    }
}
