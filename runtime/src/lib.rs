//! Local, single-writer binding of the recorded Agents model.
mod engine;
mod host;
pub mod inbox;
mod protocol;
pub mod reads;
mod socket;
pub mod storage;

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
