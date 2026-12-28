systems 2

package live;

/// The path without trailing slashes, so `src/` and `src` compare equal.
fn batchPathTrimmed(path: String) -> String {
    let parts: List<String> = split(path, "/");
    let last: Int = fold(range(len(parts)), -1, |found, i|
        if parts[i] != "" { i } else { found });
    join_with(slice(parts, 0, last + 1), "/")
}

/// Whether two relative paths overlap: the same path, or one inside the other.
fn pathOverlaps(a: String, b: String) -> Bool {
    let x: String = batchPathTrimmed(a);
    let y: String = batchPathTrimmed(b);
    x == y || startswith(x, y + "/") || startswith(y, x + "/")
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

    /// Whether a changed path of a worker stays inside the paths it owns.
    /// No owned paths means the worker is unrestricted. Fails closed otherwise.
    query batchPathAllowed(changed: String, owned: List<String>) -> Bool {
        len(owned) == 0
            || any(owned, |p|
                batchPathTrimmed(changed) == batchPathTrimmed(p)
                    || startswith(batchPathTrimmed(changed), batchPathTrimmed(p) + "/"))
    }

    /// Whether a worker name is safe as one file name in status_dir and
    /// trace_dir: non-empty ASCII letters, digits, '-' or '_'. Fails closed.
    query batchWorkerNameSafe(name: String) -> Bool {
        let alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
        let allowed: List<String> = map(range(len(alphabet)), |i| slice(alphabet, i, i + 1));
        len(name) > 0 && all(range(len(name)), |i| contains(allowed, slice(name, i, i + 1)))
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
        step batchBudgetAllowed([100, 200], 300) expect { result; };
        step batchBudgetAllowed([100, 200], 299) expect { !result; };
        step batchBudgetAllowed([0, 100], 200) expect { !result; };
        step batchBudgetAllowed([100], 0) expect { !result; };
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
}
