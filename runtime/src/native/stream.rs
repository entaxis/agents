//! Gateway operations available only to the trusted terminal and supervisor.
use super::{Result, connect, protocol::*, read_frame, write_frame};
use std::path::Path;

pub fn routes(socket: &Path) -> Result<Vec<RouteInfo>> {
    let mut connection = connect(socket)?;
    write_frame(&mut connection, &Command::Routes {})?;
    match read_frame::<Response>(&mut connection)? {
        Response::Routes(items) => Ok(items),
        Response::Refused(reason) => Err(reason),
        _ => Err("invalid-catalog".into()),
    }
}

#[derive(Debug)]
pub struct RelayReply {
    pub body: Vec<u8>,
    pub content_type: String,
    pub units: i64,
    pub status: u16,
}

/// A rejected request has no provider charge. An interrupted or uncertain
/// response must retain the entire reservation at the supervisor.
pub fn relay(
    socket: &Path,
    alias: &str,
    path: &str,
    body: &[u8],
    budget: i64,
) -> Result<RelayReply> {
    if body.len() > 1024 * 1024 || !matches!(path, "/v1/responses" | "/v1/messages") {
        return Err("invalid-relay".into());
    }
    let request = RelayRequest {
        alias: alias.to_owned(),
        path: path.to_owned(),
        body: serde_json::from_slice(body).map_err(|_| "invalid-json")?,
        budget,
    };
    let mut connection = connect(socket)?;
    write_frame(&mut connection, &Command::Relay(request))?;
    match read_frame::<Response>(&mut connection)? {
        Response::Relayed { bill, body, streaming } if (0..=budget).contains(&bill.units) => Ok(RelayReply {
            body: body.into_bytes(),
            content_type: if streaming { "text/event-stream" } else { "application/json" }.into(),
            units: bill.units,
            status: 200,
        }),
        Response::Refused(reason) => Ok(RelayReply {
            body: serde_json::json!({"type":"error","error":{"type":"invalid_request_error","message":reason}}).to_string().into_bytes(),
            content_type: "application/json".into(),
            units: 0,
            status: 400,
        }),
        Response::Uncertain(reason) => Err(reason),
        _ => Err("charge-unknown".into()),
    }
}
