//! Decode the two untrusted bodies used by the recorded gateway case.
use agents_runtime::{
    Error, Result,
    reads::{Outcome, Read},
};
use serde::Serialize;

#[derive(Serialize)]
struct Projected {
    issue: i64,
    status: Outcome,
}

fn main() -> Result<()> {
    let args = include_bytes!("../../cases/issue-arguments.json");
    let reply = include_bytes!("../../cases/issue-result.json");
    let request = Read::decode("issue_status", args)?;
    let Read::Issue(issue) = request else {
        return Err(Error::Invalid);
    };
    let projected = Projected {
        issue,
        status: request.project(reply)?,
    };
    serde_json::to_writer(std::io::stdout().lock(), &projected).map_err(|_| Error::Invalid)
}
