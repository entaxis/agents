//! Parallel batch policy: upfront disjoint-path and shared-budget rules as the
//! manifest loader reads them. The rules are in `runtime/native/batch.spec`.
use super::{Result, live::*, protocol::client};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn query<T: serde::de::DeserializeOwned>(op: &str, values: &[(&str, Val)]) -> Result<T> {
    let mut answer = client(op, values)?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

/// Whether no two workers of the batch own overlapping paths. Fails closed.
pub fn paths_disjoint(worker_paths: &[Vec<String>]) -> bool {
    let rows = V2_ListOf(&worker_paths.iter().map(|paths| strings(paths)).collect());
    query("batchPathsDisjoint", &[("workerPaths", rows)]).unwrap_or(false)
}

/// Whether every worker has a positive budget and their sum fits the cap.
/// Fails closed.
pub fn budget_allowed(worker_cents: &[i64], max_cents: i64) -> bool {
    let cents = V2_ListOf(&worker_cents.iter().map(|c| V2_Int(*c)).collect());
    query(
        "batchBudgetAllowed",
        &[("workerCents", cents), ("maxCents", V2_Int(max_cents))],
    )
    .unwrap_or(false)
}

/// Whether a batch concurrency limit is positive. Fails closed.
pub fn concurrency_allowed(max_concurrency: usize) -> bool {
    query(
        "batchConcurrencyAllowed",
        &[("maxConcurrency", V2_Int(max_concurrency as i64))],
    )
    .unwrap_or(false)
}

/// Whether a context cap in KiB is at least 16. Fails closed.
pub fn context_allowed(context_kib: usize) -> bool {
    query(
        "batchContextAllowed",
        &[("contextKib", V2_Int(context_kib as i64))],
    )
    .unwrap_or(false)
}

/// The default context cap in KiB when a worker does not set one.
pub fn default_context_kib() -> usize {
    query::<i64>("batchDefaultContextKib", &[])
        .map(|n| n as usize)
        .unwrap_or(128)
}

/// Whether a worker name is safe as one file name in `status_dir` and
/// `trace_dir`: non-empty ASCII letters, digits, '-' or '_'. Fails closed.
pub fn worker_name_safe(name: &str) -> bool {
    query("batchWorkerNameSafe", &[("name", text(name))]).unwrap_or(false)
}

/// Whether a changed path stays inside the paths a worker owns. Fails closed.
pub fn path_allowed(changed: &str, owned: &[String]) -> bool {
    let rows = V2_ListOf(&owned.iter().map(|p| text(p)).collect());
    query(
        "batchPathAllowed",
        &[("changed", text(changed)), ("owned", rows)],
    )
    .unwrap_or(false)
}

/// Whether a post-worker verification task is allowed. Fails closed.
pub fn verify_task_allowed(task: &str) -> bool {
    query("batchVerifyTaskAllowed", &[("task", text(task))]).unwrap_or(false)
}

/// Whether the changes requirement of a worker is met. Fails closed.
pub fn changes_satisfied(require_changes: bool, changed_count: usize) -> bool {
    query(
        "batchChangesSatisfied",
        &[
            ("requireChanges", ValBool(require_changes)),
            ("changedCount", V2_Int(changed_count as i64)),
        ],
    )
    .unwrap_or(false)
}

/// Whether a work item may be picked from a repo for a target repo. Fails closed.
pub fn work_item_eligible(status: &str, repo: &str, target_repo: &str) -> bool {
    query(
        "workItemEligible",
        &[
            ("status", text(status)),
            ("repo", text(repo)),
            ("targetRepo", text(target_repo)),
        ],
    )
    .unwrap_or(false)
}

/// Whether a finished work item may be delivered with its changes. Fails closed.
pub fn work_deliver_allowed(outcome: &str, changed_files: usize, require_changes: bool) -> bool {
    query(
        "workDeliverAllowed",
        &[
            ("outcome", text(outcome)),
            ("changedFiles", V2_Int(changed_files as i64)),
            ("requireChanges", ValBool(require_changes)),
        ],
    )
    .unwrap_or(false)
}

/// One line that summarizes a work item's receipt.
pub fn work_receipt_summary(
    item_id: &str,
    outcome: &str,
    changed_files: usize,
    spent_cents: i64,
    verify_status: &str,
) -> String {
    let fallback = || {
        format!(
            "[agents-batch] id={item_id} outcome={outcome} changes={changed_files} spent={spent_cents}c verify={verify_status}"
        )
    };
    query::<String>(
        "workReceiptSummary",
        &[
            ("itemId", text(item_id)),
            ("outcome", text(outcome)),
            ("changedFiles", V2_Int(changed_files as i64)),
            ("spentCents", V2_Int(spent_cents)),
            ("verifyStatus", text(verify_status)),
        ],
    )
    .unwrap_or_else(|_| fallback())
}

/// One line that summarizes a work item's telemetry receipt.
#[allow(clippy::too_many_arguments)]
pub fn work_telemetry_receipt(
    item_id: &str,
    receipt_id: &str,
    outcome: &str,
    changed_files: usize,
    tokens: u64,
    duration_ms: u64,
    spent_cents: i64,
    verify_status: &str,
) -> String {
    let fallback = || {
        format!(
            "[agents-batch] id={item_id} receipt={receipt_id} outcome={outcome} changes={changed_files} tokens={tokens} duration_ms={duration_ms} spent={spent_cents}c verify={verify_status}"
        )
    };
    query::<String>(
        "workTelemetryReceipt",
        &[
            ("itemId", text(item_id)),
            ("receiptId", text(receipt_id)),
            ("outcome", text(outcome)),
            ("changedFiles", V2_Int(changed_files as i64)),
            ("tokens", V2_Int(tokens as i64)),
            ("durationMs", V2_Int(duration_ms as i64)),
            ("spentCents", V2_Int(spent_cents)),
            ("verifyStatus", text(verify_status)),
        ],
    )
    .unwrap_or_else(|_| fallback())
}

/// Every changed path that the owned paths of the worker do not allow.
pub fn audit_changed_paths(changed: &[String], owned: &[String]) -> Vec<String> {
    changed
        .iter()
        .filter(|path| !path_allowed(path, owned))
        .cloned()
        .collect()
}

/// One parallel batch of workers, as its manifest file describes it.
#[derive(Debug, Clone, Deserialize)]
pub struct BatchManifest {
    pub max_budget_cents: i64,
    pub status_dir: PathBuf,
    pub trace_dir: PathBuf,
    pub workers: Vec<BatchWorker>,
    #[serde(default)]
    pub max_concurrency: Option<usize>,
    #[serde(default)]
    pub notify_peer: Option<String>,
    /// Optional path for a JSON wave summary receipt written when the batch ends.
    #[serde(default)]
    pub summary_json: Option<PathBuf>,
    /// Retry a failed or timed-out worker once when true.
    #[serde(default)]
    pub retry_failed: bool,
    /// Optional gateway route alias applied to workers that set no route.
    #[serde(default)]
    pub default_route: Option<String>,
    /// When true, every worker of the batch may change files.
    #[serde(default)]
    pub default_write: Option<bool>,
}

/// One worker of the batch: where it runs, what it asks and what it may touch.
#[derive(Debug, Clone, Deserialize)]
pub struct BatchWorker {
    pub name: String,
    pub workspace: PathBuf,
    pub prompt: String,
    pub paths: Vec<String>,
    pub budget_cents: i64,
    pub max_turns: usize,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub write: bool,
    /// Optional gateway route alias for this worker only.
    #[serde(default)]
    pub route: Option<String>,
    /// Optional context cap in KiB for this worker only.
    #[serde(default)]
    pub context_kib: Option<usize>,
    /// Whether this worker must change at least one path.
    #[serde(default)]
    pub require_changes: bool,
    /// Optional post-worker verification task to run.
    #[serde(default)]
    pub verify_check: Option<String>,
}

impl BatchManifest {
    /// Apply manifest-level `default_route` and `default_write` to workers that
    /// did not set their own.
    pub fn apply_defaults(&mut self) {
        if let Some(ref route) = self.default_route {
            let trimmed = route.trim();
            if !trimmed.is_empty() {
                for worker in &mut self.workers {
                    if worker.route.is_none() {
                        worker.route = Some(trimmed.to_string());
                    }
                }
            }
        }
        if self.default_write == Some(true) {
            for worker in &mut self.workers {
                worker.write = true;
            }
        }
    }
}

impl BatchWorker {
    /// The context cap in KiB this worker runs with.
    pub fn effective_context_kib(&self) -> usize {
        self.context_kib.unwrap_or_else(default_context_kib)
    }
}

/// Refuse a batch before any worker starts when its names, paths or shared
/// budget break the policy.
pub fn validate_manifest(manifest: &BatchManifest) -> Result<()> {
    if manifest.workers.is_empty() {
        return Err("batch-workers-empty".into());
    }
    if let Some(limit) = manifest.max_concurrency
        && !concurrency_allowed(limit)
    {
        return Err("batch-concurrency-invalid".into());
    }
    if let Some(ref peer) = manifest.notify_peer
        && !worker_name_safe(peer.trim())
    {
        return Err("batch-notify-invalid".into());
    }
    for (i, worker) in manifest.workers.iter().enumerate() {
        if worker.name.trim().is_empty() {
            return Err("batch-worker-name-empty".into());
        }
        if manifest.workers[..i].iter().any(|w| w.name == worker.name) {
            return Err("batch-worker-name-duplicate".into());
        }
        if !worker_name_safe(&worker.name) {
            return Err("batch-worker-name-unsafe".into());
        }
        if worker.timeout_secs == Some(0) {
            return Err("batch-timeout-invalid".into());
        }
        if let Some(kib) = worker.context_kib
            && !context_allowed(kib)
        {
            return Err("batch-context-invalid".into());
        }
        if let Some(ref task) = worker.verify_check
            && !verify_task_allowed(task.trim())
        {
            return Err("batch-verify-invalid".into());
        }
    }
    let worker_paths: Vec<Vec<String>> = manifest.workers.iter().map(|w| w.paths.clone()).collect();
    if !paths_disjoint(&worker_paths) {
        return Err("batch-paths-overlap".into());
    }
    let worker_cents: Vec<i64> = manifest.workers.iter().map(|w| w.budget_cents).collect();
    if !budget_allowed(&worker_cents, manifest.max_budget_cents) {
        return Err("batch-budget-exceeded".into());
    }
    Ok(())
}

/// The wave-level receipt written for `summary_json`.
#[derive(Debug, Clone, Serialize)]
pub struct BatchSummaryReceipt {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub elapsed_secs: u64,
    pub workers: Vec<BatchWorkerReceipt>,
}

/// One worker's entry in `BatchSummaryReceipt`.
#[derive(Debug, Clone, Serialize)]
pub struct BatchWorkerReceipt {
    pub name: String,
    pub ok: bool,
    pub changed_files: usize,
    pub tokens: u64,
    pub duration_ms: u64,
    pub spent_cents: u64,
    pub verify_status: String,
}

/// Write `receipt` as pretty JSON to `path`, atomically with mode `0600`.
pub fn write_summary_json(
    path: &Path,
    receipt: &BatchSummaryReceipt,
) -> std::result::Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(receipt)
        .map_err(|err| format!("summary-json-serialize:{err}"))?;
    bytes.push(b'\n');
    crate::native::os::write_private_atomic(path, &bytes)
        .map_err(|err| format!("summary-json-write:{err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker(name: &str, paths: &[&str], budget_cents: i64) -> BatchWorker {
        BatchWorker {
            name: name.into(),
            workspace: PathBuf::from(format!("/tmp/{name}")),
            prompt: "do the task".into(),
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
            budget_cents,
            max_turns: 8,
            timeout_secs: None,
            write: false,
            route: None,
            context_kib: None,
            require_changes: false,
            verify_check: None,
        }
    }

    #[test]
    fn verify_task_allowed_accepts_only_known_tasks() {
        assert!(verify_task_allowed(""));
        assert!(verify_task_allowed("validate"));
        assert!(verify_task_allowed("test"));
        assert!(verify_task_allowed("build"));
        assert!(verify_task_allowed("lint"));
        assert!(verify_task_allowed("check"));
        assert!(!verify_task_allowed("rm -rf /"));
        assert!(!verify_task_allowed("unknown"));
    }

    #[test]
    fn changes_satisfied_respects_requirement_and_count() {
        assert!(changes_satisfied(false, 0));
        assert!(changes_satisfied(false, 2));
        assert!(!changes_satisfied(true, 0));
        assert!(changes_satisfied(true, 2));
    }

    #[test]
    fn validate_manifest_rejects_invalid_verify_check() {
        let mut bad = worker("alpha", &["src/a.rs"], 100);
        bad.verify_check = Some("rm -rf /".into());
        let batch = manifest(vec![bad], 100);
        assert_eq!(
            validate_manifest(&batch).unwrap_err(),
            "batch-verify-invalid"
        );

        let mut ok = worker("beta", &["src/b.rs"], 100);
        ok.verify_check = Some(" test ".into());
        let good = manifest(vec![ok], 100);
        assert_eq!(validate_manifest(&good), Ok(()));
    }

    #[test]
    fn validate_manifest_rejects_too_small_context_kib() {
        let mut too_small = worker("alpha", &["src/a.rs"], 100);
        too_small.context_kib = Some(8);
        let bad = manifest(vec![too_small], 100);
        assert_eq!(
            validate_manifest(&bad).unwrap_err(),
            "batch-context-invalid"
        );

        let mut ok = worker("beta", &["src/b.rs"], 100);
        ok.context_kib = Some(48);
        let good = manifest(vec![ok], 100);
        assert_eq!(validate_manifest(&good), Ok(()));
    }

    fn manifest(workers: Vec<BatchWorker>, max_budget_cents: i64) -> BatchManifest {
        BatchManifest {
            max_budget_cents,
            status_dir: PathBuf::from("/tmp/status"),
            trace_dir: PathBuf::from("/tmp/traces"),
            workers,
            max_concurrency: None,
            notify_peer: None,
            summary_json: None,
            retry_failed: false,
            default_route: None,
            default_write: None,
        }
    }

    #[test]
    fn batch_manifest_applies_defaults() {
        let mut a = worker("alpha", &["src/a.rs"], 100);
        a.route = Some("custom".into());
        let b = worker("beta", &["src/b.rs"], 100);
        let mut m = manifest(vec![a, b], 200);
        m.default_route = Some("deepseek".into());
        m.default_write = Some(true);
        m.apply_defaults();
        assert_eq!(m.workers[0].route.as_deref(), Some("custom"));
        assert_eq!(m.workers[1].route.as_deref(), Some("deepseek"));
        assert!(m.workers[0].write && m.workers[1].write);
    }

    #[test]
    fn batch_manifest_retry_failed_defaults_false() {
        let json = serde_json::json!({
            "max_budget_cents": 100,
            "status_dir": "/tmp/status",
            "trace_dir": "/tmp/traces",
            "workers": []
        });
        let batch: BatchManifest = serde_json::from_value(json).unwrap();
        assert!(!batch.retry_failed);
    }

    #[test]
    fn validate_manifest_accepts_disjoint_workers_within_budget() {
        let batch = manifest(
            vec![
                worker("alpha", &["src/a.rs", "docs"], 100),
                worker("beta", &["src/b.rs"], 200),
            ],
            300,
        );
        assert_eq!(validate_manifest(&batch), Ok(()));
    }

    #[test]
    fn validate_manifest_rejects_overlap_and_over_budget() {
        let overlap = manifest(
            vec![
                worker("alpha", &["src"], 100),
                worker("beta", &["src/a.rs"], 100),
            ],
            200,
        );
        assert_eq!(
            validate_manifest(&overlap).unwrap_err(),
            "batch-paths-overlap"
        );

        let over = manifest(
            vec![
                worker("alpha", &["src/a.rs"], 100),
                worker("beta", &["src/b.rs"], 200),
            ],
            299,
        );
        assert_eq!(
            validate_manifest(&over).unwrap_err(),
            "batch-budget-exceeded"
        );

        let empty = manifest(vec![], 100);
        assert_eq!(
            validate_manifest(&empty).unwrap_err(),
            "batch-workers-empty"
        );

        let mut timed_out = worker("gamma", &["src/c.rs"], 50);
        timed_out.timeout_secs = Some(0);
        let bad_timeout = manifest(vec![timed_out], 50);
        assert_eq!(
            validate_manifest(&bad_timeout).unwrap_err(),
            "batch-timeout-invalid"
        );
    }

    #[test]
    fn validate_manifest_rejects_zero_timeout() {
        let mut timed = worker("alpha", &["src/a.rs"], 100);
        timed.timeout_secs = Some(0);
        let batch = manifest(vec![timed], 100);
        assert_eq!(
            validate_manifest(&batch).unwrap_err(),
            "batch-timeout-invalid"
        );
    }

    #[test]
    fn validate_manifest_rejects_zero_concurrency() {
        let mut batch = manifest(vec![worker("alpha", &["src/a.rs"], 100)], 100);
        batch.max_concurrency = Some(0);
        assert_eq!(
            validate_manifest(&batch).unwrap_err(),
            "batch-concurrency-invalid"
        );

        let mut unset = manifest(vec![worker("alpha", &["src/a.rs"], 100)], 100);
        unset.max_concurrency = None;
        assert_eq!(validate_manifest(&unset), Ok(()));

        let mut limited = manifest(vec![worker("alpha", &["src/a.rs"], 100)], 100);
        limited.max_concurrency = Some(2);
        assert_eq!(validate_manifest(&limited), Ok(()));
    }

    #[test]
    fn validate_manifest_rejects_unsafe_notify_peer() {
        let mut bad = manifest(vec![worker("alpha", &["src/a.rs"], 100)], 100);
        bad.notify_peer = Some("../escape".into());
        assert_eq!(validate_manifest(&bad).unwrap_err(), "batch-notify-invalid");

        let mut good = manifest(vec![worker("beta", &["src/b.rs"], 100)], 100);
        good.notify_peer = Some("governor".into());
        assert_eq!(validate_manifest(&good), Ok(()));
    }

    #[test]
    fn manifest_rejects_bad_worker_names() {
        let blank = manifest(vec![worker("  ", &["src/a.rs"], 100)], 100);
        assert_eq!(
            validate_manifest(&blank).unwrap_err(),
            "batch-worker-name-empty"
        );

        let duplicate = manifest(
            vec![
                worker("alpha", &["src/a.rs"], 100),
                worker("alpha", &["src/b.rs"], 100),
            ],
            200,
        );
        assert_eq!(
            validate_manifest(&duplicate).unwrap_err(),
            "batch-worker-name-duplicate"
        );

        let escape = manifest(vec![worker("../escape", &["src/a.rs"], 100)], 100);
        assert_eq!(
            validate_manifest(&escape).unwrap_err(),
            "batch-worker-name-unsafe"
        );

        let slash = manifest(vec![worker("a/b", &["src/a.rs"], 100)], 100);
        assert_eq!(
            validate_manifest(&slash).unwrap_err(),
            "batch-worker-name-unsafe"
        );
    }

    #[test]
    fn validate_manifest_rejects_trailing_slash_path_overlap() {
        let overlap = manifest(
            vec![
                worker("alpha", &["src/"], 100),
                worker("beta", &["src/a.rs"], 100),
            ],
            200,
        );
        assert_eq!(
            validate_manifest(&overlap).unwrap_err(),
            "batch-paths-overlap"
        );

        let same = manifest(
            vec![
                worker("alpha", &["src/"], 100),
                worker("beta", &["src"], 100),
            ],
            200,
        );
        assert_eq!(validate_manifest(&same).unwrap_err(), "batch-paths-overlap");
    }

    #[test]
    fn batch_worker_route_is_optional_in_json() {
        let without = serde_json::json!({
            "name": "alpha",
            "workspace": "/tmp/alpha",
            "prompt": "do alpha",
            "paths": ["src/a.rs"],
            "budget_cents": 100,
            "max_turns": 8
        });
        let parsed: BatchWorker = serde_json::from_value(without).unwrap();
        assert_eq!(parsed.route, None);

        let with = serde_json::json!({
            "name": "beta",
            "workspace": "/tmp/beta",
            "prompt": "do beta",
            "paths": [],
            "budget_cents": 100,
            "max_turns": 4,
            "route": "code"
        });
        let parsed: BatchWorker = serde_json::from_value(with).unwrap();
        assert_eq!(parsed.route.as_deref(), Some("code"));
    }

    #[test]
    fn audit_reports_unscoped_paths() {
        let owned: Vec<String> = vec!["src/a.rs".into(), "docs/".into()];
        let changed: Vec<String> = vec![
            "src/a.rs".into(),
            "docs/guide.md".into(),
            "src/ab.rs".into(),
            "notes.txt".into(),
        ];
        assert_eq!(
            audit_changed_paths(&changed, &owned),
            vec!["src/ab.rs".to_owned(), "notes.txt".to_owned()]
        );
        let in_scope: Vec<String> = vec!["src/a.rs".into(), "docs/guide.md".into()];
        assert!(audit_changed_paths(&in_scope, &owned).is_empty());
    }

    #[test]
    fn default_and_effective_context_kib() {
        assert_eq!(default_context_kib(), 128);

        let mut unset = worker("alpha", &["src/a.rs"], 100);
        unset.context_kib = None;
        assert_eq!(unset.effective_context_kib(), 128);

        let mut set = worker("beta", &["src/b.rs"], 100);
        set.context_kib = Some(48);
        assert_eq!(set.effective_context_kib(), 48);
    }

    #[test]
    fn summary_json_writes_private_receipt() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wave/summary.json");
        let receipt = BatchSummaryReceipt {
            total: 1,
            passed: 1,
            failed: 0,
            elapsed_secs: 3,
            workers: vec![BatchWorkerReceipt {
                name: "alpha".into(),
                ok: true,
                changed_files: 2,
                tokens: 120,
                duration_ms: 1500,
                spent_cents: 7,
                verify_status: "passed".into(),
            }],
        };
        write_summary_json(&path, &receipt).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let parsed: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(parsed["total"], 1);
        assert_eq!(parsed["workers"][0]["name"], "alpha");
        assert_eq!(parsed["workers"][0]["verify_status"], "passed");
    }
}
