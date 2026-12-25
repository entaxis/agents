//! Durable live-session transcript: one JSON file per chat, written
//! atomically so a restart never sees a half-written record. A file beside it
//! takes the steps of the turn that runs.
use super::screen::Message;
use agents_runtime::native::{Result, protocol::Round, repl::Deed};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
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
    /// The turn that runs, or in which the last client ended, as the locked
    /// file has it.
    pub turn: Option<Unended>,
}

/// A turn as far as it came.
#[derive(Default)]
pub struct Unended {
    pub prompt: String,
    /// The rows of the page after the prompt.
    pub rows: Vec<Message>,
    pub deeds: Vec<Deed>,
    pub cost: Cost,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Cost {
    pub paid: i64,
    /// What an open call can still cost.
    pub held: Option<i64>,
    pub replies: i64,
}

/// One line of the locked file.
#[derive(Serialize, Deserialize)]
enum Line {
    /// The turn begins. It belongs to the save with this time.
    Prompt { saved: i64, text: String },
    /// What changed: each list goes on from a place with these entries.
    Step {
        rows: (usize, Vec<Message>),
        deeds: (usize, Vec<Deed>),
        cost: Cost,
    },
}

/// The end of a list that is new. `known` has it afterwards.
fn news<T: Clone + PartialEq>(known: &mut Vec<T>, now: &[T]) -> (usize, Vec<T>) {
    let same = known.iter().zip(now).take_while(|(a, b)| a == b).count();
    known.truncate(same);
    known.extend_from_slice(&now[same..]);
    (same, now[same..].to_vec())
}

impl Record {
    /// A new chat. It has no file until it has content.
    pub fn new() -> Self {
        Self {
            id: new_id(),
            lock: None,
            turn: None,
        }
    }

    /// Save the whole chat. With a prompt its turn begins, and `step` adds to
    /// it until the next save. A chat without content leaves no file, so that
    /// only real chats open again.
    pub fn save(&mut self, session: &Session, prompt: Option<&str>) -> Result<()> {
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
            let lock = lock_at(&dir, &self.id)?;
            self.lock = Some(lock.ok_or("another window has this chat open")?);
        }
        self.turn = None;
        save_at(&dir, session)?;
        if let Some(file) = &self.lock {
            file.set_len(0).map_err(said)?;
        }
        if let Some(prompt) = prompt {
            self.add(&Line::Prompt {
                saved: session.timestamp,
                text: prompt.into(),
            })?;
            self.turn = Some(Unended {
                prompt: prompt.into(),
                ..Unended::default()
            });
        }
        Ok(())
    }

    /// Add what the turn did since the last call. The file of the chat stays
    /// as it is, so a step of a long chat costs no more than one of a short.
    pub fn step(&mut self, rows: &[Message], deeds: &[Deed], cost: Cost) -> Result<()> {
        let Some(mut turn) = self.turn.take() else {
            return Ok(());
        };
        self.add(&Line::Step {
            rows: news(&mut turn.rows, rows),
            deeds: news(&mut turn.deeds, deeds),
            cost,
        })?;
        self.turn = Some(turn);
        Ok(())
    }

    fn add(&mut self, line: &Line) -> Result<()> {
        let mut bytes = serde_json::to_vec(line).map_err(|_| "invalid-session")?;
        bytes.push(b'\n');
        let file = self.lock.as_mut().ok_or("session-lock")?;
        file.write_all(&bytes).map_err(said)
    }
}

/// What the system says about a failure, for the person.
fn said(error: io::Error) -> String {
    error.to_string()
}

/// The turn in which the last client of a chat ended. Its last line can be cut.
fn unended(dir: &Path, session: &Session) -> Option<Unended> {
    let bytes = fs::read(lock_path(dir, &session.id)).ok()?;
    let mut lines = bytes
        .split(|&b| b == b'\n')
        .map_while(|line| serde_json::from_slice(line).ok());
    let Some(Line::Prompt { saved, text }) = lines.next() else {
        return None;
    };
    let mut turn = Unended {
        prompt: text,
        ..Unended::default()
    };
    for line in lines {
        if let Line::Step { rows, deeds, cost } = line {
            turn.rows.truncate(rows.0);
            turn.rows.extend(rows.1);
            turn.deeds.truncate(deeds.0);
            turn.deeds.extend(deeds.1);
            turn.cost = cost;
        }
    }
    // A client can end after a save and before it clears this file.
    (saved == session.timestamp).then_some(turn)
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

/// The time in milliseconds. A client gets each one only once, so the order of
/// its saves stays known.
pub fn now_millis() -> i64 {
    static LAST: Mutex<i64> = Mutex::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    *last = now.max(*last + 1);
    *last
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
    let base = state_base().ok_or("HOME is not set")?;
    let dir = base.join("entaxis/agents/sessions");
    ensure_dir(&dir)?;
    Ok(dir)
}

/// Create `dir` (and parents) and make it owner-only. Already-created
/// directories are tightened too, so a widened umask cannot leak transcripts.
pub fn ensure_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(said)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(said)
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
        .map_err(said)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(said(error)),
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
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        fs::rename(&temp, session_path(dir, &session.id))
    })();
    written.map_err(|error| {
        let _ = fs::remove_file(&temp);
        said(error)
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

/// Every parseable session under `dir`, newest first, and the names of the
/// unreadable or corrupted files. They do not abort a restore.
fn list_at(dir: &Path) -> Result<(Vec<Session>, Vec<String>)> {
    let mut sessions: Vec<Session> = Vec::new();
    let mut broken = Vec::new();
    let entries = fs::read_dir(dir).map_err(said)?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension() != Some(OsStr::new("json")) {
            continue;
        }
        if let Ok(bytes) = fs::read(&path)
            && let Ok(session) = serde_json::from_slice(&bytes)
        {
            sessions.push(session);
        } else {
            broken.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    sessions.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
    Ok((sessions, broken))
}

/// The saved chats that a client opens at its start.
#[derive(Default)]
pub struct Reopened {
    /// The newest first.
    pub chats: Vec<(Record, Session)>,
    /// How many of them stay with another client.
    pub held: usize,
    /// Why others, or all of them, do not open.
    pub shut: Option<String>,
    /// The names of the files that cannot be read, of any workspace.
    pub broken: Vec<String>,
}

impl Reopened {
    /// What a person has to know about the others.
    pub fn told(&self) -> String {
        let held = match self.held {
            0 => None,
            1 => Some("A saved chat is open in another window and stays there".into()),
            n => Some(format!(
                "{n} saved chats are open in another window and stay there"
            )),
        };
        let shut = self.shut.as_ref();
        let shut = shut.map(|why| format!("Saved chats do not open · {why}"));
        let broken = match &self.broken[..] {
            [] => None,
            [name] => Some(format!("The saved chat {name} cannot be read")),
            [name, ..] => Some(format!(
                "{} saved chats cannot be read, one is {name}",
                self.broken.len()
            )),
        };
        let told: Vec<String> = [held, shut, broken].into_iter().flatten().collect();
        told.join(" · ")
    }

    fn fill(&mut self, workspace: Option<&str>, most: usize) -> Result<()> {
        let dir = sessions_dir()?;
        let (sessions, broken) = list_at(&dir)?;
        self.broken = broken;
        let ours = sessions
            .into_iter()
            .filter(|session| session.workspace.as_deref() == workspace);
        let mut shut = Ok(());
        for Session { id, .. } in ours.take(most) {
            let lock = match lock_at(&dir, &id) {
                Ok(Some(lock)) => Some(lock),
                Ok(None) => {
                    self.held += 1;
                    continue;
                }
                Err(why) => {
                    shut = Err(why);
                    continue;
                }
            };
            // The client before could write until now, so read it again.
            let Ok(session) = load_at(&dir, &id) else {
                self.broken.push(format!("{id}.json"));
                continue;
            };
            let turn = unended(&dir, &session);
            self.chats.push((Record { id, lock, turn }, session));
        }
        shut
    }
}

/// Open the newest chats of one workspace (or without one when `None`).
pub fn reopen(workspace: Option<&str>, most: usize) -> Reopened {
    let mut found = Reopened::default();
    found.shut = found.fill(workspace, most).err();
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
        assert_eq!(list_at(dir.path()).unwrap().0.len(), 1);
    }

    #[test]
    fn corrupted_files_are_named_on_listing_and_refused_on_load() {
        let dir = tempfile::tempdir().unwrap();
        ensure_dir(dir.path()).unwrap();
        save_at(dir.path(), &sample("good")).unwrap();
        fs::write(session_path(dir.path(), "bad"), b"{not json").unwrap();
        let (listed, broken) = list_at(dir.path()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "good");
        assert_eq!(broken, ["bad.json"]);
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
                .unwrap()
                .0
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            ["newer", "older"]
        );
        assert!(
            list_at(dir.path())
                .unwrap()
                .0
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
        assert!(list_at(dir.path()).unwrap().0.is_empty());
    }

    #[test]
    fn removing_a_session_clears_persisted_state() {
        let dir = tempfile::tempdir().unwrap();
        save_at(dir.path(), &sample("gone")).unwrap();
        remove_at(dir.path(), "gone").unwrap();
        assert!(load_at(dir.path(), "gone").is_err());
        assert!(list_at(dir.path()).unwrap().0.is_empty());
    }
}
