//! Decode a complete public read body before entering the generated value interface.
//! Call IDs, grant revisions and destinations come from the host, never from this body.
use serde::Deserialize;

use crate::{Error, Result, object};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Read {
    Issue(i64),
    Order(i64),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Open,
    Closed,
    Pending,
    Shipped,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueArgs {
    issue: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderArgs {
    order: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    status: String,
}

impl Read {
    /// A complete function name and arguments after frame assembly, before resource authorization.
    pub fn decode(name: &str, body: &[u8]) -> Result<Self> {
        match name {
            "issue_status" => Ok(Self::Issue(object::<IssueArgs>(body)?.issue)),
            "lookup" => Ok(Self::Order(object::<OrderArgs>(body)?.order)),
            _ => Err(Error::Invalid),
        }
    }

    /// The pending call selects the result type. Only a public enum survives.
    pub fn project(&self, body: &[u8]) -> Result<Outcome> {
        // A JSON enum reader can also admit an externally tagged object for a unit variant.
        // Match a string explicitly, using only the vocabulary of this pending operation.
        match (self, object::<Reply>(body)?.status.as_str()) {
            (Self::Issue(_), "open") => Ok(Outcome::Open),
            (Self::Issue(_), "closed") => Ok(Outcome::Closed),
            (Self::Order(_), "pending") => Ok(Outcome::Pending),
            (Self::Order(_), "shipped") => Ok(Outcome::Shipped),
            _ => Err(Error::Invalid),
        }
    }
}
