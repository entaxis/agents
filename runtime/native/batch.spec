systems 2

package live;

/// Whether two relative paths overlap: the same path, or one inside the other.
fn pathOverlaps(a: String, b: String) -> Bool {
    a == b || startswith(a, b + "/") || startswith(b, a + "/")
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

    scenario batch-policy-enforces-disjoint-paths-and-budget {
        step batchPathsDisjoint([["src/a.rs"], ["docs"]]) expect { result; };
        step batchPathsDisjoint([["src/a.rs", "docs"], ["src/a/rs"]]) expect { result; };
        step batchPathsDisjoint([["src/a.rs"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src"], ["src/a.rs"]]) expect { !result; };
        step batchPathsDisjoint([["src/a.rs"], ["src"]]) expect { !result; };
        step batchBudgetAllowed([100, 200], 300) expect { result; };
        step batchBudgetAllowed([100, 200], 299) expect { !result; };
        step batchBudgetAllowed([0, 100], 200) expect { !result; };
        step batchBudgetAllowed([100], 0) expect { !result; };
    }
}
