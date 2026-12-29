use agents::{V2_Json, V2_Of, V2_RecField};
use agents_runtime::{
    Error,
    inbox::{Decision, Envelope, Inbox, Mention, Origin, Role, Subscription},
    reads::Outcome,
    storage::Store,
};
use sha2::{Digest, Sha256};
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

/// The same record with the names that its types had before they came from the package.
fn former(raw: &str) -> String {
    [
        ("agentic-sdk::IssueStatus", "agents::IssueStatus"),
        ("agentic-sdk::Checkpoint", "inbound::Checkpoint"),
        ("agentic-sdk::InboundEntry", "inbound::Entry"),
        ("agentic-sdk::Exhaustion", "inbound::Exhaustion"),
        ("agentic-sdk::InboundLease", "inbound::Lease"),
        ("agentic-sdk::Mention", "inbound::Mention"),
        ("agentic-sdk::InboundOrigin", "inbound::Origin"),
        ("agentic-sdk::InboundReceipt", "inbound::Receipt"),
        ("agentic-sdk::Snapshot", "inbound::Snapshot"),
        ("agentic-sdk::Subscription", "inbound::Subscription"),
    ]
    .iter()
    .fold(raw.to_owned(), |text, (new, old)| text.replace(new, old))
}

#[test]
fn release_exhausted_thread_after_restart() {
    let path = root("exhausted");
    let route = Subscription {
        capacity: 3,
        ..policy()
    };
    let mut inbox = Inbox::open(&path, &route).unwrap();
    let mut second = delivery(1, "second");
    second.message.event = "E2".into();
    second.message.timestamp = "11.001".into();
    second.message.thread = Some("10.200".into());
    let mut third = delivery(1, "third");
    third.message.event = "E3".into();
    third.message.timestamp = "12.001".into();
    inbox.receive(delivery(1, "first")).unwrap();
    inbox.receive(second).unwrap();
    inbox.receive(third).unwrap();
    inbox.claim("E1", "10.200", "one", 7, 1).unwrap();
    refused(inbox.exhaust("E1", "one", 1, 7, 6), "retryable");
    inbox.claim("E1", "10.200", "two", 7, 6).unwrap();
    refused(inbox.exhaust("E1", "two", 2, 7, 10), "active-lease");
    inbox.claim("E3", "12.001", "three", 7, 11).unwrap();
    refused(
        inbox.finish("E1", "two", 2, 7, 11, Outcome::Open),
        "expired",
    );
    refused(inbox.claim("E1", "10.200", "one", 7, 11), "exhausted");
    refused(inbox.claim("E2", "10.200", "one", 7, 11), "earlier-work");
    drop(inbox);

    // Reconstruct the prior release's stored history. The digest below was captured
    // after this same sequence on cfaecb2 and binds every byte of the old record.
    let mut records = Store::open(&path).unwrap();
    let record = records.load("inbox").unwrap().unwrap();
    assert_eq!(record.version, 7);
    let raw = record.text.splitn(3, '\n').nth(2).unwrap();
    let checkpoint = V2_Of(&raw.as_bytes().to_vec().into(), 0);
    let history = V2_RecField(&checkpoint, &b"history".as_slice().into());
    let old = format!(
        "d4f87bc98c66ed744c2a40a2c02e17909df135b131350d3927295d0fa6648394\n\
         cbb489c4c7928ca3cca9c0a3803ac81463101477faaf313805bc9eeccc712792\n{}",
        former(std::str::from_utf8(&V2_Json(&history)).unwrap())
    );
    records.save("inbox", record.version, &old).unwrap();
    drop(records);
    let mut inbox = Inbox::open(&path, &route).unwrap();
    let pending = inbox.progress().unwrap();
    assert_eq!(
        (
            pending.claimed,
            pending.queued,
            pending.awaiting,
            pending.expired
        ),
        (1, 1, 1, 2)
    );
    refused(inbox.exhaust("E1", "two", 2, 8, 11), "disabled");
    refused(inbox.exhaust("E1", "two", 1, 7, 11), "stale");
    refused(inbox.exhaust("E1", "one", 2, 7, 11), "stale");
    refused(inbox.exhaust("E1", "two", 2, 7, 10), "stale");
    assert_eq!(inbox.progress().unwrap(), pending);
    let leases = inbox.pending(7, 11).unwrap();
    assert_eq!(leases.len(), 1);
    let lease = &leases[0];
    assert_eq!(lease.event, "E1");
    assert_eq!(lease.expires, 11);
    inbox
        .exhaust(&lease.event, &lease.worker, lease.generation, 7, 11)
        .unwrap();
    drop(inbox);

    let mut inbox = Inbox::open(&path, &route).unwrap();
    assert!(inbox.pending(7, 11).unwrap().is_empty());
    refused(inbox.exhaust("E1", "two", 2, 7, 11), "stale");
    refused(inbox.claim("E1", "10.200", "one", 7, 11), "unavailable");
    refused(inbox.work("E1", "two", 7, 11), "stale");
    refused(inbox.finish("E1", "two", 2, 7, 11, Outcome::Open), "stale");
    assert_eq!(
        inbox.receive(delivery(2, "repeat")).unwrap().decision,
        Decision::Queued
    );
    let next = inbox.claim("E2", "10.200", "one", 7, 11).unwrap();
    assert_ne!(next.run, inbox.work("E3", "three", 7, 11).unwrap().run);
    let done = inbox.progress().unwrap();
    assert_eq!((done.claimed, done.queued, done.awaiting), (2, 0, 0));
    assert_eq!((done.exhausted, done.completed, done.expired), (1, 0, 2));
    drop(inbox);
    assert_eq!(
        Store::open(&path)
            .unwrap()
            .load("inbox")
            .unwrap()
            .unwrap()
            .version,
        10
    );
}

#[test]
fn a_deadline_past_the_clock_is_refused_and_the_prior_record_still_opens() {
    let path = root("deadline");
    let route = Subscription {
        lease: i64::MAX,
        ..policy()
    };
    let mut inbox = Inbox::open(&path, &route).unwrap();
    inbox.receive(delivery(1, "first")).unwrap();
    let before = inbox.progress().unwrap();
    refused(inbox.claim("E1", "10.200", "one", 7, 1), "invalid-claim");
    assert_eq!(inbox.progress().unwrap(), before);
    drop(inbox);

    // Two earlier releases wrote the same checkpoint under their own model digests: the one
    // before this limit, and the last one with its own names for the types.
    let mut records = Store::open(&path).unwrap();
    let record = records.load("inbox").unwrap().unwrap();
    drop(records);
    let raw = former(record.text.splitn(3, '\n').nth(2).unwrap());
    let relabel = |model: &str| {
        let body = format!("{model}\n{raw}");
        format!("{:x}\n{body}", Sha256::digest(body.as_bytes()))
    };
    let mut version = record.version;
    for model in [
        "4edb34247d5b214445a0c6e240250722f718b25c9479c22521416656e310e826",
        "9be8b81874240f58e85b4af13c10f5d0091bc4f485f290a00e23cf7efc05c6f8",
    ] {
        let mut records = Store::open(&path).unwrap();
        version = records.save("inbox", version, &relabel(model)).unwrap();
        drop(records);
        let inbox = Inbox::open(&path, &route).unwrap();
        assert_eq!(inbox.progress().unwrap(), before);
    }
    let mut inbox = Inbox::open(&path, &route).unwrap();
    let work = inbox.claim("E1", "10.200", "one", 7, 0).unwrap();
    assert_eq!(work.expires, i64::MAX);
    drop(inbox);

    let mut records = Store::open(&path).unwrap();
    let unknown = relabel(&"0".repeat(64));
    records.save("inbox", version + 1, &unknown).unwrap();
    drop(records);
    assert!(matches!(
        Inbox::open(&path, &route),
        Err(Error::Incompatible)
    ));
}

#[test]
fn completed_admissions_survive_capacity_pressure() {
    let route = Subscription {
        capacity: 1,
        ..policy()
    };
    let path = root("capacity");
    let mut inbox = Inbox::open(&path, &route).unwrap();
    inbox.receive(delivery(1, "first")).unwrap();
    inbox.claim("E1", "10.200", "one", 7, 1).unwrap();
    inbox.finish("E1", "one", 1, 7, 2, Outcome::Open).unwrap();
    let mut next = delivery(1, "second");
    next.message.event = "E2".into();
    refused(inbox.receive(next), "full");
    drop(inbox);
    let mut inbox = Inbox::open(&path, &route).unwrap();
    assert_eq!(
        inbox.receive(delivery(2, "repeat")).unwrap().decision,
        Decision::Queued
    );
    refused(inbox.claim("E1", "10.200", "one", 7, 3), "unavailable");
    assert_eq!(inbox.progress().unwrap().completed, 1);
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
