//! Gateway operations available only to the trusted terminal and supervisor.
use super::{Result, connect, failure::Patient, protocol::*, read_frame, write_frame};
use std::{path::Path, sync::atomic::AtomicBool};

fn lookup(socket: &Path, command: &Command) -> Result<Response> {
    let mut connection = connect(socket)?;
    // A local catalog lookup runs on the input thread. Do not wait for
    // the much longer inference timeout on a stalled or older gateway.
    connection
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .map_err(|_| "gateway-timeout")?;
    write_frame(&mut connection, command)?;
    read_frame(&mut connection)
}

/// What the running gateway tells about one route. A part is absent when the
/// gateway does not serve the route or does not know the question.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub quote: Option<Quote>,
    pub tools: Option<Vec<String>>,
    pub detail: Option<RouteDetail>,
}

pub fn report(socket: &Path, alias: &str) -> Result<Report> {
    let alias = alias.to_owned();
    let mut report = Report::default();
    for command in [
        Command::Quote {
            alias: alias.clone(),
        },
        Command::Tools {},
        Command::Detail { alias },
    ] {
        match lookup(socket, &command)? {
            Response::Quote(quote) => report.quote = Some(quote),
            Response::Tools(mut names) => {
                names.retain(|name| ![THINKING, THOUGHTS, REASONS, CUT].contains(&name.as_str()));
                report.tools = Some(names);
            }
            Response::Detail(detail) => report.detail = Some(detail),
            Response::Refused(_) => {}
            _ => return Err("invalid-catalog".into()),
        }
    }
    Ok(report)
}

pub fn routes(socket: &Path) -> Result<Vec<RouteInfo>> {
    match lookup(socket, &Command::Routes {})? {
        Response::Routes(items) => Ok(items),
        Response::Refused(reason) => Err(reason),
        _ => Err("invalid-catalog".into()),
    }
}

#[derive(Debug)]
pub struct RelayReply {
    pub body: Vec<u8>,
    pub content_type: String,
    pub bill: Bill,
    pub refusal: Option<String>,
}

/// A rejected request has no provider charge. An interrupted or uncertain
/// response must retain the entire reservation at the supervisor.
pub fn relay(
    socket: &Path,
    alias: &str,
    path: &str,
    body: &[u8],
    budget: i64,
    cancel: &AtomicBool,
    mut preview: impl FnMut(String) -> Result<()>,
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
    let mut call = Patient::new(connect(socket)?, cancel)?;
    write_frame(&mut call.connection, &Command::Relay(request))?;
    let response = loop {
        match read_frame::<Response>(&mut call)? {
            Response::Delta(text) => preview(text)?,
            other => break other,
        }
    };
    match response {
        Response::Relayed {
            bill,
            body,
            streaming,
        } if (0..=budget).contains(&bill.units) => Ok(RelayReply {
            body: body.into_bytes(),
            content_type: if streaming {
                "text/event-stream"
            } else {
                "application/json"
            }
            .into(),
            bill,
            refusal: None,
        }),
        Response::Refused(reason) => Ok(RelayReply {
            body: Vec::new(),
            content_type: String::new(),
            bill: Bill::default(),
            refusal: Some(reason),
        }),
        Response::Uncertain(reason) => Err(reason),
        _ => Err("charge-unknown".into()),
    }
}
