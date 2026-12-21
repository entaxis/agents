use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use agents_runtime::storage::{Error, Store};

fn root(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("agents-{name}"));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    path
}

#[test]
fn exclusive_writer_preserves_versions_across_restarts() {
    let root = root("restart");
    let mut store = Store::open(&root).unwrap();
    assert_eq!(
        fs::metadata(&root).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(matches!(Store::open(&root), Err(Error::Busy)));
    assert!(store.load("a").unwrap().is_none());
    assert_eq!(store.save("a", 0, "one"), Ok(1));
    assert_eq!(store.save("a", 0, "overwrite"), Err(Error::Conflict));
    assert_eq!(store.save("a", 1, "two\n☀"), Ok(2));
    drop(store);

    let mut store = Store::open(&root.join(".")).unwrap();
    assert_eq!(store.save("a", 1, "stale"), Err(Error::Conflict));
    let record = store.load("a").unwrap().unwrap();
    assert_eq!(record.version, 2);
    assert_eq!(record.text, "two\n☀");
}

#[test]
fn ids_span_sorted_pages_and_survive_reopen() {
    let root = root("pages");
    let mut store = Store::open(&root).unwrap();
    assert!(store.ids().unwrap().is_empty());
    let ids: Vec<_> = (0..101).map(|i| format!("id-{i:03}")).collect();
    for id in ids.iter().rev() {
        store.save(id, 0, id).unwrap();
    }
    drop(store);
    assert_eq!(Store::open(&root).unwrap().ids().unwrap(), ids);
}

#[test]
fn rejects_invalid_versions_and_host_ids_without_leaking_input() {
    let mut store = Store::open(&root("bad-input")).unwrap();
    for id in ["", &"é".repeat(51)] {
        assert!(matches!(store.load(id), Err(Error::Invalid)));
        assert_eq!(store.save(id, 0, "private"), Err(Error::Invalid));
    }
    for version in [-1, i64::MAX] {
        assert_eq!(store.save("a", version, "private"), Err(Error::Invalid));
    }
    assert!(store.ids().unwrap().is_empty());
    assert_eq!(store.save("a", 0, "ok"), Ok(1));
    let error = store.save("a", 0, "private").unwrap_err();
    assert_eq!(error.to_string(), "run version changed");
}

#[test]
fn a_moved_store_has_a_different_owner() {
    let original = root("original");
    let moved = root("moved");
    Store::open(&original).unwrap().save("a", 0, "one").unwrap();
    fs::rename(&original, &moved).unwrap();
    assert!(matches!(Store::open(&moved), Err(Error::Invalid)));
}

#[test]
fn refuses_shared_roots_and_symlinks_before_writing() {
    let parent = root("unsafe");
    fs::create_dir_all(&parent).unwrap();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(matches!(Store::open(&parent), Err(Error::Invalid)));
    assert!(fs::read_dir(&parent).unwrap().next().is_none());
    let target = parent.join("real");
    let link = parent.join("alias");
    fs::create_dir(&target).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&target, &link).unwrap();
    assert!(matches!(Store::open(&link), Err(Error::Invalid)));
    assert!(matches!(
        Store::open(&link.join("child")),
        Err(Error::Invalid)
    ));
    assert!(fs::read_dir(&target).unwrap().next().is_none());
    symlink(parent.join("outside"), target.join(".lock")).unwrap();
    assert!(matches!(Store::open(&target), Err(Error::Invalid)));
    assert!(!parent.join("outside").exists());
}

#[test]
fn refuses_a_link_inside_an_existing_collection() {
    let root = root("linked-record");
    Store::open(&root).unwrap().save("a", 0, "one").unwrap();
    symlink(root.join("outside"), root.join("runs/.61.rec.tmp")).unwrap();
    assert!(matches!(Store::open(&root), Err(Error::Invalid)));
    assert!(!root.join("outside").exists());
}

#[test]
fn corrupt_records_fail_reads_lists_and_writes() {
    let root = root("corrupt");
    let mut store = Store::open(&root).unwrap();
    store.save("a", 0, "one").unwrap();
    fs::write(root.join("runs/61.rec"), "broken").unwrap();
    assert!(matches!(store.load("a"), Err(Error::Unavailable)));
    assert_eq!(store.ids(), Err(Error::Unavailable));
    assert_eq!(store.save("a", 0, "two"), Err(Error::Unavailable));
}

#[test]
fn a_torn_commit_stops_the_handle_and_recovers_exactly_once() {
    let root = root("recovery");
    let mut store = Store::open(&root).unwrap();
    assert_eq!(store.save("a", 0, "one"), Ok(1));
    // Block the record replacement after Host has persisted the journal.
    let blocked = root.join("runs/.61.rec.tmp");
    fs::create_dir(&blocked).unwrap();
    assert_eq!(store.save("a", 1, "two"), Err(Error::Unknown));
    assert!(matches!(store.load("a"), Err(Error::Unknown)));
    assert_eq!(store.ids(), Err(Error::Unknown));
    assert_eq!(store.save("b", 0, "three"), Err(Error::Unknown));
    fs::remove_dir(blocked).unwrap();
    let mut reopened = Store::open(&root).unwrap();
    let record = reopened.load("a").unwrap().unwrap();
    assert_eq!(record.version, 2);
    assert_eq!(record.text, "two");
    assert_eq!(reopened.save("a", 1, "two"), Err(Error::Conflict));
    assert_eq!(reopened.ids().unwrap(), ["a"]);
}
