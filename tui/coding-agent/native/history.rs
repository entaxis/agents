//! Durable live-session transcript: one JSON file per chat, written
//! atomically so a restart never sees a half-written record.
use super::screen::Message;
use agents_runtime::native::{Result, protocol::Round};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions, TryLockError},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// One persisted conversation. `messages` keeps the rendered transcript and
/// `rounds` keeps the model context; `spent` is the cumulative charge.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: String,
    pub agent: String,
    pub model: String,
    pub workspace: Option<String>,
    pub spent: i64,
    pub rounds: Vec<Round>,
    pub messages: Vec<Message>,
    pub timestamp: i64,
}

/// The place of one chat on the disk. The client that has the chat open locks
/// a file beside it, so no other client opens the chat or writes over it. The
/// system frees the lock when the client ends, also when it is killed.
pub struct Record {
    pub id: String,
    lock: Option<File>,
}

impl Record {
    /// A new chat. It has no file until it has content.
    pub fn new() -> Self {
        Self {
            id: new_id(),
            lock: None,
        }
    }

    /// A chat without content leaves no file, so that only real chats open again.
    pub fn save(&mut self, session: &Session) -> Result<()> {
        let empty = session.rounds.is_empty() && session.messages.is_empty();
        if empty && self.lock.is_none() {
            return Ok(());
        }
        let dir = sessions_dir()?;
        if empty {
            let _ = remove_at(&dir, &self.id);
            self.lock = None;
            return Ok(());
        }
        if self.lock.is_none() {
            self.lock = Some(lock_at(&dir, &self.id)?.ok_or("held-session")?);
        }
        save_at(&dir, session)
    }
}

/// A fresh session identifier, independent of the gateway and stable across
/// saves so a resumed chat keeps updating the same file.
fn new_id() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::getrandom(&mut bytes).is_ok() {
        format!("s{:016x}", u64::from_be_bytes(bytes))
    } else {
        format!("t{}", now_millis())
    }
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
thread_local! {
    /// The state folder of the test on this thread.
    pub static STATE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// A test never reads or writes the saved chats of a person.
#[cfg(test)]
fn state_base() -> Option<PathBuf> {
    STATE.with_borrow(Clone::clone)
}

#[cfg(not(test))]
fn state_base() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME") {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"))
}

/// The private directory holding session files, created `0o700` on demand.
pub fn sessions_dir() -> Result<PathBuf> {
    let base = state_base().ok_or("no-state-home")?;
    let dir = base.join("entaxis/agents/sessions");
    ensure_dir(&dir)?;
    Ok(dir)
}

/// Create `dir` (and parents) and make it owner-only. Already-created
/// directories are tightened too, so a widened umask cannot leak transcripts.
pub fn ensure_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(|_| "no-session-dir")?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|_| "no-session-permissions")?;
    Ok(())
}

fn session_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn temp_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!(".{id}.tmp"))
}

fn lock_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.open"))
}

/// Lock a chat. None when another client has it open. A save replaces the file
/// of the chat, so the lock is on a file of its own.
fn lock_at(dir: &Path, id: &str) -> Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(lock_path(dir, id))
        .map_err(|_| "session-lock")?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(_)) => Err("session-lock".into()),
    }
}

/// Atomic write: a same-directory temp file is synced and given `0o600`
/// before `rename` swaps it over the destination in one step.
pub fn save_at(dir: &Path, session: &Session) -> Result<()> {
    ensure_dir(dir)?;
    let bytes = serde_json::to_vec_pretty(session).map_err(|_| "invalid-session")?;
    let temp = temp_path(dir, &session.id);
    let written = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)
            .map_err(|_| "session-write")?;
        file.write_all(&bytes).map_err(|_| "session-write")?;
        file.sync_all().map_err(|_| "session-fsync")?;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|_| "session-permissions")
    })();
    if let Err(reason) = written {
        let _ = fs::remove_file(&temp);
        return Err(reason.into());
    }
    fs::rename(&temp, session_path(dir, &session.id)).map_err(|_| {
        let _ = fs::remove_file(&temp);
        "session-rename".into()
    })
}

fn load_at(dir: &Path, id: &str) -> Result<Session> {
    let bytes = fs::read(session_path(dir, id)).map_err(|_| "missing-session")?;
    serde_json::from_slice(&bytes).map_err(|_| "corrupt-session".into())
}

fn remove_at(dir: &Path, id: &str) -> Result<()> {
    fs::remove_file(session_path(dir, id)).map_err(|_| "missing-session")?;
    let _ = fs::remove_file(lock_path(dir, id));
    Ok(())
}

/// Every parseable session under `dir`, newest first. Unreadable or
/// corrupted files are skipped rather than aborting a restore.
pub fn list_at(dir: &Path) -> Vec<Session> {
    let mut sessions = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return sessions;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension() != Some(OsStr::new("json")) {
            continue;
        }
        if let Ok(bytes) = fs::read(&path)
            && let Ok(session) = serde_json::from_slice(&bytes)
        {
            sessions.push(session);
        }
    }
    sessions.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
    sessions
}

/// The saved chats that a client opens at its start.
#[derive(Default)]
pub struct Reopened {
    /// The newest first.
    pub chats: Vec<(Record, Session)>,
    /// How many of them stay with another client.
    pub held: usize,
}

impl Reopened {
    /// What a person has to know about the others.
    pub fn told(&self) -> String {
        match self.held {
            0 => String::new(),
            1 => "A saved chat is open in another window and stays there".into(),
            n => format!("{n} saved chats are open in another window and stay there"),
        }
    }
}

/// Open the newest chats of one workspace (or without one when `None`).
pub fn reopen(workspace: Option<&str>, most: usize) -> Reopened {
    let mut found = Reopened::default();
    let Ok(dir) = sessions_dir() else {
        return found;
    };
    let ours = list_at(&dir)
        .into_iter()
        .filter(|session| session.workspace.as_deref() == workspace);
    for Session { id, .. } in ours.take(most) {
        match lock_at(&dir, &id) {
            // The client before could write until now, so read it again.
            Ok(Some(file)) => {
                if let Ok(session) = load_at(&dir, &id) {
                    let lock = Some(file);
                    found.chats.push((Record { id, lock }, session));
                }
            }
            _ => found.held += 1,
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str) -> Session {
        Session {
            id: id.into(),
            agent: "native".into(),
            model: "code".into(),
            workspace: Some("/work/agents".into()),
            spent: 42,
            rounds: vec![Round {
                prompt: "Read retry.spec".into(),
                answer: "Done".into(),
            }],
            messages: vec![
                Message::User("Read retry.spec".into()),
                Message::Agent("Done".into()),
            ],
            timestamp: 1000,
        }
    }

    #[test]
    fn save_and_load_round_trip_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let session = sample("round-trip");
        save_at(dir.path(), &session).unwrap();
        let loaded = load_at(dir.path(), "round-trip").unwrap();
        assert_eq!(loaded.id, session.id);
        assert_eq!(loaded.agent, "native");
        assert_eq!(loaded.model, "code");
        assert_eq!(loaded.workspace.as_deref(), Some("/work/agents"));
        assert_eq!(loaded.spent, 42);
        assert_eq!(loaded.rounds, session.rounds);
        assert_eq!(loaded.messages, session.messages);
        assert_eq!(loaded.timestamp, 1000);
        // No temp file is left behind.
        assert!(!temp_path(dir.path(), "round-trip").exists());
    }

    #[test]
    fn files_and_directory_are_private() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("sessions");
        ensure_dir(&root).unwrap();
        save_at(&root, &sample("private")).unwrap();
        assert_eq!(
            fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(session_path(&root, "private"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn a_later_save_replaces_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = sample("same");
        save_at(dir.path(), &session).unwrap();
        session.spent = 99;
        save_at(dir.path(), &session).unwrap();
        assert_eq!(load_at(dir.path(), "same").unwrap().spent, 99);
        assert_eq!(list_at(dir.path()).len(), 1);
    }

    #[test]
    fn corrupted_files_are_skipped_on_listing_and_refused_on_load() {
        let dir = tempfile::tempdir().unwrap();
        ensure_dir(dir.path()).unwrap();
        save_at(dir.path(), &sample("good")).unwrap();
        fs::write(session_path(dir.path(), "bad"), b"{not json").unwrap();
        let listed = list_at(dir.path());
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "good");
        assert!(load_at(dir.path(), "bad").is_err());
    }

    #[test]
    fn listing_sorts_newest_first_and_filters_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let mut older = sample("older");
        older.timestamp = 10;
        older.workspace = Some("/work/a".into());
        let mut newer = sample("newer");
        newer.timestamp = 20;
        newer.workspace = None;
        save_at(dir.path(), &older).unwrap();
        save_at(dir.path(), &newer).unwrap();
        assert_eq!(
            list_at(dir.path())
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            ["newer", "older"]
        );
        assert!(
            list_at(dir.path())
                .into_iter()
                .all(|s| s.workspace.as_deref() != Some("/work/a") || s.id == "older")
        );
    }

    #[test]
    fn the_newest_chats_open_and_no_other_client_opens_them() {
        let folder = tempfile::tempdir().unwrap();
        STATE.set(Some(folder.path().into()));
        for (at, id) in ["old", "new", "newest"].into_iter().enumerate() {
            let mut session = sample(id);
            session.timestamp = at as i64;
            save_at(&sessions_dir().unwrap(), &session).unwrap();
        }
        let opened = |most| {
            let found = reopen(Some("/work/agents"), most);
            let ids: Vec<_> = found.chats.iter().map(|(r, _)| r.id.clone()).collect();
            (ids.join(" "), found.held, found)
        };
        let (ids, held, first) = opened(2);
        assert_eq!((ids.as_str(), held), ("newest new", 0));
        let (ids, held, _) = opened(3);
        assert_eq!((ids.as_str(), held), ("old", 2));
        drop(first);
        let (ids, held, _) = opened(3);
        assert_eq!((ids.as_str(), held), ("newest new old", 0));
        assert_eq!(reopen(None, 3).chats.len(), 0);
    }

    #[test]
    fn unknown_fields_are_rejected_as_corrupt() {
        let dir = tempfile::tempdir().unwrap();
        ensure_dir(dir.path()).unwrap();
        fs::write(
            session_path(dir.path(), "extra"),
            br#"{"id":"extra","agent":"native","model":"code","workspace":null,"spent":0,"rounds":[],"messages":[],"timestamp":0,"mystery":true}"#,
        )
        .unwrap();
        assert!(load_at(dir.path(), "extra").is_err());
        assert!(list_at(dir.path()).is_empty());
    }

    #[test]
    fn removing_a_session_clears_persisted_state() {
        let dir = tempfile::tempdir().unwrap();
        save_at(dir.path(), &sample("gone")).unwrap();
        remove_at(dir.path(), "gone").unwrap();
        assert!(load_at(dir.path(), "gone").is_err());
        assert!(list_at(dir.path()).is_empty());
    }
}
