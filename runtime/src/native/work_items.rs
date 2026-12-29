//! Work-store items and the parallel batch manifest they become. Pure data and
//! policy over the runtime's own batch rules; nothing here talks to a model.
use super::batch::{BatchManifest, BatchWorker, default_context_kib, validate_manifest};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_WORK_BUDGET_CENTS: u64 = 100;
const DEFAULT_WORK_MAX_TURNS: u64 = 8;

/// One tracked work item, as a line of the work store JSONL.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkItem {
    pub id: String,
    pub kind: String,
    pub repo: String,
    pub title: String,
    pub status: String,
    #[serde(default)]
    pub closing_test: Option<String>,
    #[serde(default)]
    pub gap_id: Option<String>,
    #[serde(default)]
    pub paths: Vec<String>,
}

/// Where one work item runs and what it may spend, keyed by item id.
#[derive(Debug, Clone, Deserialize)]
pub struct WorkWorkerOverride {
    pub workspace: String,
    pub paths: Vec<String>,
    #[serde(default)]
    pub budget_cents: Option<u64>,
    #[serde(default)]
    pub max_turns: Option<u64>,
    #[serde(default)]
    pub verify_check: Option<String>,
    #[serde(default)]
    pub context_kib: Option<u64>,
}

/// What a run of work items asks the batch runner for.
#[derive(Debug, Clone, Deserialize)]
pub struct WorkBatchSpec {
    #[serde(default)]
    pub store: Option<String>,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(default)]
    pub limit: usize,
    #[serde(default)]
    pub max_concurrency: Option<usize>,
    #[serde(default)]
    pub max_budget_cents: u64,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub status_dir: Option<String>,
    #[serde(default)]
    pub trace_dir: Option<String>,
    #[serde(default)]
    pub notify_peer: Option<String>,
    #[serde(default)]
    pub summary_json: Option<String>,
    #[serde(default)]
    pub deliver: bool,
    #[serde(default)]
    pub workers: BTreeMap<String, WorkWorkerOverride>,
}

/// The work store a person gets when nothing else is named.
pub fn default_work_store() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join(".local/share/entaxis/work/items.jsonl")
}

/// Open items of one repo, narrowed to `ids` and `limit` when they are set.
/// Blank lines are not items; any other bad line refuses the whole load.
pub fn load_open_work_items(
    store: &Path,
    repo: &str,
    ids: &[String],
    limit: usize,
) -> Result<Vec<WorkItem>, String> {
    let body = std::fs::read_to_string(store)
        .map_err(|err| format!("work-store-unreadable:{}:{err}", store.display()))?;
    let mut items = Vec::new();
    for (index, line) in body.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let item: WorkItem = serde_json::from_str(line)
            .map_err(|err| format!("work-store-invalid-line:{}:{err}", index + 1))?;
        if !super::batch::work_item_eligible(&item.status, &item.repo, repo) {
            continue;
        }
        if !ids.is_empty() && !ids.iter().any(|id| id == &item.id) {
            continue;
        }
        items.push(item);
        if limit > 0 && items.len() >= limit {
            break;
        }
    }
    Ok(items)
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join("entaxis-work").join(name)
}

/// A worker name is a safe file name: non-empty ASCII letters, digits, '-' or '_'.
fn worker_name(id: &str) -> String {
    let name: String = id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if name.is_empty() { "item".into() } else { name }
}

fn work_prompt(item: &WorkItem) -> String {
    let mut prompt = format!("Complete work item {}: {}\n", item.id, item.title);
    if let Some(test) = item.closing_test.as_deref().map(str::trim)
        && !test.is_empty()
    {
        prompt.push_str(&format!("Closing test: {test}\n"));
    }
    prompt.push_str("Change only the paths this worker owns.\n");
    prompt
}

fn work_worker(spec: &WorkBatchSpec, item: &WorkItem) -> Result<BatchWorker, String> {
    let over = spec
        .workers
        .get(&item.id)
        .ok_or_else(|| format!("work-worker-override-missing:{}", item.id))?;
    let workspace = over.workspace.trim();
    if workspace.is_empty() || over.paths.is_empty() {
        return Err(format!("work-worker-scope-missing:{}", item.id));
    }
    let budget = over.budget_cents.unwrap_or(DEFAULT_WORK_BUDGET_CENTS);
    let budget_cents =
        i64::try_from(budget).map_err(|_| format!("work-worker-budget-invalid:{}", item.id))?;
    let turns = over.max_turns.unwrap_or(DEFAULT_WORK_MAX_TURNS);
    let max_turns =
        usize::try_from(turns).map_err(|_| format!("work-worker-turns-invalid:{}", item.id))?;
    let context_kib = match over.context_kib {
        Some(kib) => Some(
            usize::try_from(kib).map_err(|_| format!("work-worker-context-invalid:{}", item.id))?,
        ),
        None => Some(default_context_kib()),
    };
    Ok(BatchWorker {
        name: worker_name(&item.id),
        workspace: PathBuf::from(workspace),
        prompt: work_prompt(item),
        paths: over.paths.clone(),
        budget_cents,
        max_turns,
        timeout_secs: spec.timeout_secs,
        write: true,
        route: None,
        context_kib,
        require_changes: true,
        verify_check: over.verify_check.clone(),
    })
}

/// One worker per selected item, refused before any worker starts unless every
/// item has a scoped workspace and the batch passes the batch policy.
pub fn build_batch_manifest(
    spec: &WorkBatchSpec,
    items: &[WorkItem],
) -> Result<BatchManifest, String> {
    if items.is_empty() {
        return Err("work-batch-items-empty".into());
    }
    let max_budget_cents = i64::try_from(spec.max_budget_cents)
        .map_err(|_| "work-batch-budget-invalid".to_string())?;
    let mut workers: Vec<BatchWorker> = Vec::with_capacity(items.len());
    for item in items {
        let worker = work_worker(spec, item)?;
        if workers.iter().any(|seen| seen.name == worker.name) {
            return Err(format!("work-worker-name-duplicate:{}", worker.name));
        }
        workers.push(worker);
    }
    let manifest = BatchManifest {
        max_budget_cents,
        status_dir: spec
            .status_dir
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| scratch("status")),
        trace_dir: spec
            .trace_dir
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| scratch("trace")),
        workers,
        max_concurrency: spec.max_concurrency,
        notify_peer: spec.notify_peer.clone(),
        summary_json: spec.summary_json.as_deref().map(PathBuf::from),
        retry_failed: false,
        default_route: None,
        default_write: None,
    };
    validate_manifest(&manifest)?;
    Ok(manifest)
}

/// Structured per-item telemetry receipt for `entaxis-work` and Governor observability.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct WorkReceiptTelemetry {
    pub item_id: String,
    pub receipt_id: String,
    pub outcome: String,
    pub changed_files: usize,
    pub tokens: u64,
    pub duration_ms: u64,
    pub spent_cents: u64,
    pub verify_status: String,
}

/// Deterministic short receipt identifier (`rcpt-<12 hex>`) from the item's telemetry.
pub fn make_receipt_id(
    item_id: &str,
    outcome: &str,
    changed_files: usize,
    tokens: u64,
    duration_ms: u64,
) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(item_id.as_bytes());
    hasher.update(b":");
    hasher.update(outcome.as_bytes());
    hasher.update(b":");
    hasher.update(changed_files.to_string().as_bytes());
    hasher.update(b":");
    hasher.update(tokens.to_string().as_bytes());
    hasher.update(b":");
    hasher.update(duration_ms.to_string().as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    format!("rcpt-{hex}")
}

/// Format a structured telemetry receipt line via the Spec `workTelemetryReceipt` rule.
pub fn format_work_telemetry_receipt(telemetry: &WorkReceiptTelemetry) -> String {
    super::batch::work_telemetry_receipt(
        &telemetry.item_id,
        &telemetry.receipt_id,
        &telemetry.outcome,
        telemetry.changed_files,
        telemetry.tokens,
        telemetry.duration_ms,
        telemetry.spent_cents as i64,
        &telemetry.verify_status,
    )
}

/// Write a mode-0600 JSON receipt file for one work item under `dir`.
pub fn write_receipt_json(dir: &Path, telemetry: &WorkReceiptTelemetry) -> Result<PathBuf, String> {
    let path = dir.join(format!("{}.receipt.json", telemetry.item_id));
    let mut bytes = serde_json::to_vec_pretty(telemetry)
        .map_err(|err| format!("work-receipt-serialize:{err}"))?;
    bytes.push(b'\n');
    super::os::write_private_atomic(&path, &bytes)
        .map_err(|err| format!("work-receipt-write:{err}"))?;
    Ok(path)
}

/// The one line a finished work item's peers read.
pub fn format_work_receipt(
    item_id: &str,
    outcome: &str,
    changed_files: usize,
    spent_cents: u64,
    verify_status: &str,
) -> String {
    super::batch::work_receipt_summary(
        item_id,
        outcome,
        changed_files,
        spent_cents as i64,
        verify_status,
    )
}

/// Hand the item's summary back to the work store through `entaxis-work`.
pub fn deliver_work_item(store: &Path, item_id: &str, summary: &str) -> Result<(), String> {
    let output = Command::new("entaxis-work")
        .arg("--store")
        .arg(store)
        .arg("deliver")
        .arg("--summary")
        .arg(summary)
        .arg(item_id)
        .output()
        .map_err(|err| format!("work-deliver-spawn-failed:{err}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!(
        "work-deliver-failed:{}:{}",
        output.status.code().unwrap_or(-1),
        stderr.trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, repo: &str, status: &str, paths: &[&str]) -> WorkItem {
        WorkItem {
            id: id.into(),
            kind: "gap".into(),
            repo: repo.into(),
            title: format!("Fix {id}"),
            status: status.into(),
            closing_test: Some("cargo test".into()),
            gap_id: None,
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    fn spec_with(overrides: &[(&str, &str, &[&str])]) -> WorkBatchSpec {
        let mut workers = BTreeMap::new();
        for (id, workspace, paths) in overrides {
            workers.insert(
                (*id).into(),
                WorkWorkerOverride {
                    workspace: (*workspace).into(),
                    paths: paths.iter().map(|p| (*p).to_owned()).collect(),
                    budget_cents: Some(100),
                    max_turns: Some(8),
                    verify_check: None,
                    context_kib: None,
                },
            );
        }
        WorkBatchSpec {
            store: None,
            repo: "entaxis".into(),
            ids: vec![],
            limit: 0,
            max_concurrency: None,
            max_budget_cents: 1000,
            timeout_secs: None,
            status_dir: None,
            trace_dir: None,
            notify_peer: None,
            summary_json: None,
            deliver: false,
            workers,
        }
    }

    fn store_file(tag: &str, body: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "entaxis-work-test-{}-{tag}.jsonl",
            std::process::id()
        ));
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn loads_repo_open_items() {
        let open = serde_json::to_string(&item("a", "entaxis", "open", &["src/a.rs"])).unwrap();
        let other = serde_json::to_string(&item("b", "other", "open", &["src/b.rs"])).unwrap();
        let closed = serde_json::to_string(&item("c", "entaxis", "done", &["src/c.rs"])).unwrap();
        let body = format!("{open}\n\n   \n{other}\n{closed}\n");
        let path = store_file("open", &body);

        let all = load_open_work_items(&path, "entaxis", &[], 0).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "a");
        assert_eq!(all[0].closing_test.as_deref(), Some("cargo test"));

        let any_repo = load_open_work_items(&path, "", &[], 0).unwrap();
        assert_eq!(any_repo.len(), 2);

        let only_b = load_open_work_items(&path, "entaxis", &["b".to_string()], 0).unwrap();
        assert!(only_b.is_empty());
        let picked = load_open_work_items(&path, "", &["c".to_string()], 0).unwrap();
        assert!(picked.is_empty());

        let limited = load_open_work_items(&path, "", &[], 1).unwrap();
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].id, "a");

        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn refuses_a_bad_store_line() {
        let path = store_file("bad", "not json\n");
        assert!(
            load_open_work_items(&path, "entaxis", &[], 0)
                .unwrap_err()
                .starts_with("work-store-invalid-line:1:")
        );
        std::fs::remove_file(&path).unwrap();
        assert!(
            load_open_work_items(&path, "entaxis", &[], 0)
                .unwrap_err()
                .starts_with("work-store-unreadable:")
        );
    }

    #[test]
    fn builds_manifest_with_disjoint_paths() {
        let items = vec![
            item("a", "entaxis", "open", &["src/a.rs"]),
            item("b", "entaxis", "open", &["src/b.rs"]),
        ];
        let spec = spec_with(&[
            ("a", "/tmp/a", &["src/a.rs"]),
            ("b", "/tmp/b", &["src/b.rs"]),
        ]);
        let manifest = build_batch_manifest(&spec, &items).unwrap();
        assert_eq!(manifest.workers.len(), 2);
        assert_eq!(manifest.max_budget_cents, 1000);
        assert_eq!(manifest.workers[0].name, "a");
        assert_eq!(manifest.workers[0].workspace, PathBuf::from("/tmp/a"));
        assert!(manifest.workers[0].prompt.contains("Fix a"));
        assert!(
            manifest.workers[0]
                .prompt
                .contains("Closing test: cargo test")
        );
        assert!(manifest.workers[0].write);
        assert!(manifest.workers[0].require_changes);
        assert_eq!(manifest.workers[0].context_kib, Some(default_context_kib()));
        assert_eq!(manifest.workers[0].budget_cents, 100);
        assert_eq!(manifest.workers[0].max_turns, 8);
    }

    #[test]
    fn rejects_overlapping_paths_across_two_items() {
        let items = vec![
            item("a", "entaxis", "open", &["src"]),
            item("b", "entaxis", "open", &["src/a.rs"]),
        ];
        let spec = spec_with(&[("a", "/tmp/a", &["src"]), ("b", "/tmp/b", &["src/a.rs"])]);
        assert_eq!(
            build_batch_manifest(&spec, &items).unwrap_err(),
            "batch-paths-overlap"
        );

        let over = spec_with(&[
            ("a", "/tmp/a", &["src/a.rs"]),
            ("b", "/tmp/b", &["src/b.rs"]),
        ]);
        let mut tight = over;
        tight.max_budget_cents = 150;
        let items = vec![
            item("a", "entaxis", "open", &["src/a.rs"]),
            item("b", "entaxis", "open", &["src/b.rs"]),
        ];
        assert_eq!(
            build_batch_manifest(&tight, &items).unwrap_err(),
            "batch-budget-exceeded"
        );
    }

    #[test]
    fn refuses_unscoped_work_items() {
        let items = vec![item("a", "entaxis", "open", &["src/a.rs"])];
        assert_eq!(
            build_batch_manifest(&spec_with(&[]), &items).unwrap_err(),
            "work-worker-override-missing:a"
        );
        assert_eq!(
            build_batch_manifest(&spec_with(&[("a", "/tmp/a", &[])]), &items).unwrap_err(),
            "work-worker-scope-missing:a"
        );
        assert_eq!(
            build_batch_manifest(&spec_with(&[("a", "/tmp/a", &["src/a.rs"])]), &[]).unwrap_err(),
            "work-batch-items-empty"
        );
    }

    #[test]
    fn formats_the_receipt_line() {
        assert_eq!(
            format_work_receipt("a", "done", 2, 30, "test"),
            "[agents-batch] id=a outcome=done changes=2 spent=30c verify=test"
        );
    }

    #[test]
    fn builds_and_writes_telemetry_receipt() {
        let dir = tempfile::tempdir().unwrap();
        let receipt_id = make_receipt_id("agents-a2a", "done", 2, 4500, 1250);
        assert!(receipt_id.starts_with("rcpt-"));
        assert_eq!(receipt_id.len(), 17);
        let telemetry = WorkReceiptTelemetry {
            item_id: "agents-a2a".into(),
            receipt_id: receipt_id.clone(),
            outcome: "done".into(),
            changed_files: 2,
            tokens: 4500,
            duration_ms: 1250,
            spent_cents: 4,
            verify_status: "passed".into(),
        };
        let line = format_work_telemetry_receipt(&telemetry);
        assert_eq!(
            line,
            format!(
                "[agents-batch] id=agents-a2a receipt={receipt_id} outcome=done changes=2 tokens=4500 duration_ms=1250 spent=4c verify=passed"
            )
        );
        let path = write_receipt_json(dir.path(), &telemetry).unwrap();
        let round_trip: WorkReceiptTelemetry =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(round_trip, telemetry);
    }

    #[test]
    fn default_store_sits_under_the_home_directory() {
        assert!(default_work_store().ends_with(".local/share/entaxis/work/items.jsonl"));
    }
}
