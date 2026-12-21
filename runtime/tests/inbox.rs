use agents_runtime::{
    Error,
    inbox::{Decision, Envelope, Inbox, Mention, Origin, Role, Subscription},
    reads::Outcome,
    storage::Store,
};
use std::path::PathBuf;
use std::sync::{Arc, Barrier, Mutex};

fn root(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("inbox-{name}"));
    if path.exists() {
        std::fs::remove_dir_all(&path).unwrap();
    }
    path
}

fn policy() -> Subscription {
    Subscription {
        tenant: 8,
        app: "A1".into(),
        installation: "I1".into(),
        workspace: "T1".into(),
        channel: "C1".into(),
        member: "U1".into(),
        revision: 7,
        capacity: 4,
        lease: 5,
        attempts: 2,
    }
}

fn delivery(connection: u64, envelope: &str) -> Envelope {
    Envelope {
        tenant: 8,
        app: "A1".into(),
        installation: "I1".into(),
        revision: 7,
        connection,
        envelope: envelope.into(),
        message: Mention {
            event: "E1".into(),
            workspace: "T1".into(),
            channel: "C1".into(),
            sender: "U1".into(),
            origin: Origin::Member,
            timestamp: "10.200".into(),
            thread: None,
            issue: 42,
        },
    }
}

fn refused<T>(result: agents_runtime::Result<T>, expected: &str) {
    assert!(matches!(result,Err(Error::Refused(reason)) if reason==expected));
}

#[test]
fn redelivery_race_recovery_and_fencing() {
    let path = root("claim");
    let mut inbox = Inbox::open(&path, &policy()).unwrap();
    let first = inbox.receive(delivery(1, "private-envelope-1")).unwrap();
    assert_eq!(first.decision, Decision::Queued);
    assert_eq!(first.connection, 1);
    assert_eq!(first.envelope, "private-envelope-1");
    assert_eq!(inbox.progress().unwrap().queued, 1);
    assert!(Inbox::open(&path, &policy()).is_err());
    drop(inbox);
    // Lose the first acknowledgement. A replacement socket must get its own envelope back.
    let mut inbox = Inbox::open(&path, &policy()).unwrap();
    let repeat = inbox.receive(delivery(2, "private-envelope-2")).unwrap();
    assert_eq!(repeat.decision, Decision::Queued);
    assert_eq!(repeat.connection, 2);
    assert_eq!(repeat.envelope, "private-envelope-2");
    refused(inbox.claim("E1", "10.2", "one", 7, 1), "wrong-thread");
    let queue = Arc::new(Mutex::new(inbox));
    let go = Arc::new(Barrier::new(2));
    let clients = ["one", "two"].map(|name| {
        let queue = Arc::clone(&queue);
        let go = Arc::clone(&go);
        std::thread::spawn(move || {
            go.wait();
            (
                name,
                queue.lock().unwrap().claim("E1", "10.200", name, 7, 1),
            )
        })
    });
    let mut results = clients.map(|client| client.join().unwrap());
    results.sort_by_key(|(_, out)| out.is_err());
    let [(winner, work), (loser, denied)] = results;
    refused(denied, "already-claimed");
    let work = work.unwrap();
    assert_eq!(
        (work.issue, &work.role, work.generation, work.expires),
        (42, &Role::Support, 1, 6)
    );
    assert!(!work.run.is_empty());
    drop(queue);
    let mut inbox = Inbox::open(&path, &policy()).unwrap();
    assert_eq!(work, inbox.work("E1", winner, 7, 2).unwrap());
    refused(inbox.work("E1", loser, 7, 2), "stale");
    refused(inbox.claim("E1", "10.200", loser, 7, 5), "already-claimed");
    refused(
        inbox.finish("E1", winner, 1, 7, 6, Outcome::Open),
        "expired",
    );
    let next = inbox.claim("E1", "10.200", loser, 7, 6).unwrap();
    assert_eq!(next.run, work.run);
    assert_eq!(next.generation, 2);
    refused(inbox.finish("E1", winner, 1, 7, 7, Outcome::Open), "stale");
    assert!(matches!(
        inbox.finish("E1", loser, 2, 7, 7, Outcome::Pending),
        Err(Error::Invalid)
    ));
    inbox.finish("E1", loser, 2, 7, 7, Outcome::Open).unwrap();
    drop(inbox);
    let mut inbox = Inbox::open(&path, &policy()).unwrap();
    assert_eq!(
        inbox
            .receive(delivery(3, "private-envelope-3"))
            .unwrap()
            .decision,
        Decision::Queued
    );
    refused(inbox.claim("E1", "10.200", winner, 7, 8), "unavailable");
    let progress = inbox.progress().unwrap();
    assert_eq!(
        (
            progress.completed,
            progress.claimed,
            progress.queued,
            progress.expired
        ),
        (1, 0, 0, 1)
    );
    drop(inbox);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.ids().unwrap(), ["inbox"]);
    let record = store.load("inbox").unwrap().unwrap();
    assert!(!record.text.contains("private-envelope"));
    assert_eq!(record.version, 5);
}

#[test]
fn private_scope_rejects_foreign_and_revoked_work() {
    let path = root("scope");
    let mut inbox = Inbox::open(&path, &policy()).unwrap();
    let mut other = delivery(1, "e");
    other.message.workspace = "T2".into();
    refused(inbox.receive(other), "foreign-message");
    let mut tenant = delivery(1, "e");
    tenant.tenant = 9;
    refused(inbox.receive(tenant), "foreign-installation");
    let mut bot = delivery(1, "ignore");
    bot.message.origin = Origin::Bot;
    bot.message.event = "E2".into();
    assert_eq!(inbox.receive(bot).unwrap().decision, Decision::Ignored);
    inbox.receive(delivery(1, "e")).unwrap();
    let mut conflict = delivery(2, "repeat");
    conflict.message.origin = Origin::App;
    refused(inbox.receive(conflict), "conflicting");
    inbox.claim("E1", "10.200", "one", 7, 1).unwrap();
    inbox.revoke(7).unwrap();
    drop(inbox);
    let mut other = policy();
    other.tenant = 9;
    assert!(matches!(
        Inbox::open(&path, &other),
        Err(Error::Incompatible)
    ));
    let mut inbox = Inbox::open(&path, &policy()).unwrap();
    assert!(inbox.progress().unwrap().revoked);
    refused(inbox.receive(delivery(3, "stale")), "disabled");
    refused(inbox.work("E1", "one", 7, 2), "disabled");
    refused(
        inbox.finish("E1", "one", 1, 7, 2, Outcome::Open),
        "disabled",
    );
    assert_eq!(inbox.progress().unwrap().completed, 0);
}

#[test]
fn no_ack_during_a_torn_commit() {
    let dir = root("torn");
    let mut inbox = Inbox::open(&dir, &policy()).unwrap();
    // Interrupt the atomic replacement after the Host journal is durable.
    let blocker = dir.join("runs/.696e626f78.rec.tmp");
    std::fs::create_dir(&blocker).unwrap();
    assert!(matches!(
        inbox.receive(delivery(1, "unknown")),
        Err(Error::Store(agents_runtime::storage::Error::Unknown))
    ));
    assert!(matches!(
        inbox.receive(delivery(2, "retry")),
        Err(Error::Unavailable)
    ));
    assert!(matches!(inbox.progress(), Err(Error::Unavailable)));
    drop(inbox);
    std::fs::remove_dir(blocker).unwrap();
    let mut next = Inbox::open(&dir, &policy()).unwrap();
    assert_eq!(next.receive(delivery(3, "next")).unwrap().envelope, "next");
    assert_eq!(next.progress().unwrap().queued, 1);
    drop(next);
    let mut records = Store::open(&dir).unwrap();
    assert_eq!(records.load("inbox").unwrap().unwrap().version, 2);
}

#[test]
fn writer_exit_leaves_one_task_without_a_delivery_handle() {
    if std::env::var_os("MENTION_EXIT_AFTER_COMMIT").is_some() {
        let mut inbox = Inbox::open(&root("death"), &policy()).unwrap();
        let _lost = inbox.receive(delivery(5, "private-envelope-5")).unwrap();
        std::process::exit(42);
    }
    let dir = root("death");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "writer_exit_leaves_one_task_without_a_delivery_handle",
        ])
        .env_clear()
        .env("MENTION_EXIT_AFTER_COMMIT", "1")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(42));
    let mut inbox = Inbox::open(&dir, &policy()).unwrap();
    assert_eq!(inbox.progress().unwrap().queued, 1);
    let ack = inbox.receive(delivery(6, "e6")).unwrap();
    assert_eq!((ack.connection, ack.envelope.as_str()), (6, "e6"));
    let task = inbox.claim("E1", "10.200", "owner", 7, 1).unwrap();
    assert_eq!(task.run.len(), 64);
    assert!(task.run.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(inbox.progress().unwrap().claimed, 1);
    drop(inbox);
    let mut records = Store::open(&dir).unwrap();
    let record = records.load("inbox").unwrap().unwrap();
    assert!(!record.text.contains("private-envelope"));
    assert_eq!(record.version, 3);
}

#[test]
fn reject_tampered_snapshot_before_returning_work() {
    let dir = root("corruption");
    let mut inbox = Inbox::open(&dir, &policy()).unwrap();
    inbox.receive(delivery(1, "first")).unwrap();
    drop(inbox);
    let mut store = Store::open(&dir).unwrap();
    let record = store.load("inbox").unwrap().unwrap();
    let damaged = record.text.replace("10.200", "10.300");
    assert_ne!(damaged, record.text);
    store.save("inbox", record.version, &damaged).unwrap();
    drop(store);
    assert!(matches!(
        Inbox::open(&dir, &policy()),
        Err(Error::Incompatible)
    ));
}
