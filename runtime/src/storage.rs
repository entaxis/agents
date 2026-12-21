//! Exclusive, versioned storage for opaque run records.

use std::fmt;
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use entaxis_host::{FileMode, RecordScope, RecordStore, bindings::Owner};
use entaxis_host_local::{FileRecords, FileRefusal, FileStore};
use sha2::{Digest, Sha256};

const RUNS: &str = "runs";
const PAGE: usize = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Busy,
    Invalid,
    Conflict,
    Unavailable,
    Unknown,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Busy => "run store is locked",
            Self::Invalid => "invalid run store or record",
            Self::Conflict => "run version changed",
            Self::Unavailable => "run store unavailable",
            Self::Unknown => "run commit could not be confirmed",
        })
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Unavailable
    }
}

impl From<FileRefusal> for Error {
    fn from(reason: FileRefusal) -> Self {
        match reason {
            FileRefusal::Foreign(_) | FileRefusal::BadCollection(_) => Self::Invalid,
            FileRefusal::NotWritable(_) => Self::Unavailable,
        }
    }
}

pub struct Record {
    pub text: String,
    pub version: i64,
}

pub struct Store {
    root: PathBuf,
    records: Option<FileRecords>,
}

pub(crate) fn private_directory(root: &Path, create: bool) -> Result<PathBuf, Error> {
    let mut path = PathBuf::new();
    for part in std::path::absolute(root)?.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.is_dir() => return Err(Error::Invalid),
            Ok(_) => {}
            Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                fs::DirBuilder::new().mode(0o700).create(&path)?;
                fs::File::open(path.parent().ok_or(Error::Invalid)?)?.sync_all()?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    let meta = fs::symlink_metadata(&path)?;
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o7777 != 0o700 {
        return Err(Error::Invalid);
    }
    Ok(path.canonicalize()?)
}

fn private_root(root: &Path) -> Result<PathBuf, Error> {
    let path = private_directory(root, true)?;
    for entry in fs::read_dir(&path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() && entry.file_name() == RUNS {
            for record in fs::read_dir(entry.path())? {
                if !record?.file_type()?.is_file() {
                    return Err(Error::Invalid);
                }
            }
        } else if !kind.is_dir() && !kind.is_file() {
            return Err(Error::Invalid);
        }
    }
    Ok(path)
}

impl Store {
    /// Take the writer lock and recover any interrupted commit before reading.
    pub fn open(root: &Path) -> Result<Self, Error> {
        let root = private_root(root)?;
        let dir = root.to_str().ok_or(Error::Invalid)?;
        let id = format!("{:x}", Sha256::digest(dir.as_bytes()))[..16].to_owned();
        let store = FileStore::open(&root)?;
        if !store.try_lock()? {
            return Err(Error::Busy);
        }
        store.claim_owner(&Owner {
            id,
            dir: dir.into(),
            deploy: "agents".into(),
        })?;
        store.recover()?;
        let records = store.records(RecordScope {
            collections: vec![RUNS.into()],
            mode: FileMode::ReadWrite,
        })?;
        Ok(Self {
            root,
            records: Some(records),
        })
    }

    fn records(&mut self) -> Result<&mut FileRecords, Error> {
        self.records.as_mut().ok_or(Error::Unknown)
    }

    pub fn load(&mut self, run: &str) -> Result<Option<Record>, Error> {
        let got = self
            .records()?
            .rec_get(RUNS, run)
            .map_err(|_| Error::Invalid)?;
        if !got.failure.is_empty() {
            return Err(Error::Unavailable);
        }
        Ok(got.found.then_some(Record {
            text: got.record,
            version: got.version,
        }))
    }

    /// Compare and replace one record. Use version zero for the first write.
    pub fn save(&mut self, run: &str, expected: i64, text: &str) -> Result<i64, Error> {
        let records = self.records()?;
        if !(0..i64::MAX).contains(&expected) {
            return Err(Error::Invalid);
        }
        records
            .rec_stage(RUNS, run, text, expected, false, 0)
            .map_err(|_| Error::Invalid)?;
        let result = records.rec_commit().map_err(|_| Error::Unavailable)?;
        if result.unknown {
            return self.confirm(run, expected + 1, text);
        }
        if !result.conflict.is_empty() {
            return Err(Error::Conflict);
        }
        if !result.failure.is_empty() || result.writes != 1 {
            return Err(Error::Unavailable);
        }
        Ok(expected + 1)
    }

    // A torn journal prevents reads until restart. Leave this handle unusable
    // unless recovery proves the exact version and bytes. Never repeat a write.
    fn confirm(&mut self, run: &str, version: i64, text: &str) -> Result<i64, Error> {
        self.records = None;
        let mut reopened = Self::open(&self.root).map_err(|_| Error::Unknown)?;
        let record = reopened.load(run).map_err(|_| Error::Unknown)?;
        if !record.is_some_and(|got| got.version == version && got.text == text) {
            return Err(Error::Unknown);
        }
        *self = reopened;
        Ok(version)
    }

    pub fn ids(&mut self) -> Result<Vec<String>, Error> {
        let records = self.records()?;
        let mut ids = Vec::new();
        loop {
            let after = ids.last().map_or("", String::as_str);
            let page = records
                .rec_list(RUNS, after, PAGE as i64)
                .map_err(|_| Error::Unavailable)?;
            if !page.failure.is_empty() {
                return Err(Error::Unavailable);
            }
            let last = page.ids.len() < PAGE;
            ids.extend(page.ids);
            if last {
                return Ok(ids);
            }
        }
    }
}
