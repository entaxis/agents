//! Local, single-writer binding of the recorded Agents model.
#[path = "daemon/directory.rs"]
mod directory;
mod engine;
mod host;
pub mod inbox;
mod names;
#[cfg(feature = "native")]
pub mod native;
mod protocol;
pub mod reads;
mod socket;
pub mod storage;

pub use directory::{Action, Backend, RunPage, RunState, RunSummary, Stage, list, status};
pub use host::Host;
pub use protocol::{Command, Request};
pub use socket::{send, serve};

#[derive(Debug)]
pub enum Error {
    Store(storage::Error),
    Model,
    Refused(String),
    Invalid,
    Incompatible,
    /// An earlier version cancelled this run and dropped its open call.
    DroppedCall,
    Missing,
    Conflict,
    Unavailable,
}

impl From<storage::Error> for Error {
    fn from(error: storage::Error) -> Self {
        Self::Store(error)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Store(e) => return e.fmt(f),
            Self::Model => "invalid model transition",
            Self::Refused(reason) => reason,
            Self::Invalid => "invalid request",
            Self::Incompatible => "incompatible or damaged run",
            Self::DroppedCall => {
                "an earlier version cancelled this run and lost its open call; the record is kept"
            }
            Self::Missing => "unknown run",
            Self::Conflict => "request ID conflict",
            Self::Unavailable => "local host unavailable",
        })
    }
}
impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Unavailable
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn object<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T> {
    // Serde also accepts positional arrays for structs. These APIs require an object.
    if body.len() > 4096 || body.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Error::Invalid);
    }
    // An error can quote an offending value. No body or parser detail crosses this boundary.
    serde_json::from_slice(body).map_err(|_| Error::Invalid)
}
