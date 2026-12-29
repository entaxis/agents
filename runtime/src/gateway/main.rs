//! One owner-only ingress. Provider configuration and keys never cross
//! its Unix socket. Every admission is selected by systems/agentic-dev.
mod config;
mod relay;
mod stream;
#[cfg(test)]
mod tests;
mod wire;

use agents_runtime::native::{
    REPLY, Result, SILENCE, default_socket, listen, peer, protocol::*, read_frame, write_frame,
};
use clap::Parser;
use config::{Config, Route, Upstream, Wire};
use std::{
    collections::BTreeMap,
    io::Write,
    os::{
        fd::{AsRawFd, RawFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    process::ExitCode,
    sync::{Condvar, Mutex},
    time::Duration,
};
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(about = "Serve configured model aliases on one private Unix socket")]
struct Options {
    /// Trusted routing file. Contains credential references only.
    #[arg(long)]
    config: PathBuf,
    /// Defaults to AGENTS_GATEWAY or the user's runtime directory.
    #[arg(long)]
    socket: Option<PathBuf>,
    /// Check routes and URLs without acquiring a credential or listening.
    #[arg(long)]
    check: bool,
}

/// As many model calls run for clients that are there. One more waits for its
/// place.
const CALLS: usize = 8;
/// As many calls run in all, with those whose client left. Each of them keeps a
/// connection until its bill comes, and the others need some too.
const RUNNING: usize = 32;
/// As many connections are open at the same time. The calls that wait and the
/// connections that send nothing leave room for the short questions.
const CONNECTIONS: usize = 64;
/// How soon a call that waits for its place sees that its client left.
const TICK: Duration = Duration::from_millis(200);

struct Gateway {
    config: Config,
    http: ureq::Agent,
    /// One window per process. Unreported attempts keep their reservation.
    tokens: Mutex<BTreeMap<String, i64>>,
    /// The clients of the model calls that run now.
    calls: Mutex<BTreeMap<RawFd, UnixStream>>,
    ended: Condvar,
}

/// Whether the client hung up or cancelled. It sends nothing after its command,
/// and a cancel closes its side of the connection.
fn left(client: &UnixStream) -> bool {
    use rustix::{
        io::Errno,
        net::{RecvFlags, recv},
    };
    let flags = RecvFlags::PEEK | RecvFlags::DONTWAIT;
    let more = recv(client, &mut [0u8], flags);
    !matches!(more, Ok((1.., _)) | Err(Errno::AGAIN | Errno::INTR))
}

/// The place of one model call, under the name of its client in `calls`.
struct Place<'a>(&'a Gateway, RawFd);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        if let Ok(mut calls) = self.0.calls.lock() {
            calls.remove(&self.1);
        }
        self.0.ended.notify_one();
    }
}

// Categorize documented rejections, never copy provider messages to clients.
fn rejection(status: u16, body: &[u8]) -> String {
    #[derive(serde::Deserialize)]
    struct Refusal {
        error: Detail,
    }
    #[derive(serde::Deserialize)]
    struct Detail {
        message: String,
    }
    let Ok(value) = serde_json::from_slice::<Refusal>(body) else {
        return format!("provider-http-{status}");
    };
    let message = value.error.message.to_lowercase();
    for (needle, code) in [
        // The names of hosts and settings follow, so this one stands first.
        ("no allowed providers", "no-host"),
        ("routing requirements", "no-host"),
        ("guardrail", "guardrail"),
        ("data policy", "data-policy"),
        ("privacy", "privacy"),
        ("retention", "retention"),
        ("pricing", "price"),
        ("price", "price"),
        ("parameter", "parameters"),
        ("tool", "tools"),
        ("region", "region"),
        ("max_tokens", "max-tokens"),
        ("provider routing", "provider-filter"),
        ("no endpoints", "no-endpoints"),
        ("model", "model"),
        ("credit", "credits"),
        ("auth", "auth"),
    ] {
        if message.contains(needle) {
            return format!("provider-http-{status}-{code}");
        }
    }
    format!("provider-http-{status}")
}

enum Attempt {
    /// Nothing was billed, for this reason.
    Unavailable(&'static str),
    Done(Response),
}

/// The raw bytes of one reply. Each event of a stream repeats the ID and the
/// model, so a stream takes much more than its text.
const BODY: u64 = 2 * 1024 * 1024;
const STREAM: u64 = 64 * 1024 * 1024;

/// Whether this status says that no provider worked. OpenRouter answers 503
/// when none of the route takes the request. Of others it can hide a charge.
fn idle(status: u16, upstream: &Upstream) -> bool {
    status == 429 || status == 503 && upstream.openrouter()
}

/// The provider refused the request without a bill. It can have room later, but
/// a route that no host may take stays so.
fn refused(status: u16, upstream: &Upstream, body: &[u8]) -> Attempt {
    let reason = rejection(status, body);
    if idle(status, upstream) && !reason.ends_with("-no-host") {
        return Attempt::Unavailable("provider-busy");
    }
    Attempt::Done(Response::Refused(reason))
}

/// A reply in one piece is silent until all of it is there, so it has this many
/// times as long as the next piece of a stream.
const PIECE: u32 = 5;

/// Only a connect that was refused surely sent nothing. A name that is not found,
/// a time limit and every error of an open connection can hide a charge.
fn unsent(error: &ureq::Error) -> bool {
    match error {
        ureq::Error::ConnectionFailed => true,
        ureq::Error::Io(e) => e.kind() == std::io::ErrorKind::ConnectionRefused,
        _ => false,
    }
}

#[allow(clippy::large_enum_variant)]
enum Inquiry {
    Native(Request),
    Supervised(RelayRequest),
}

/// A provider can refuse thoughts, for example when an older result before them
/// has changed. It billed nothing, and the call can go on without them.
fn unwelcome(reason: &str) -> bool {
    ["provider-http-400", "provider-http-422"]
        .iter()
        .any(|status| reason.starts_with(status))
}

/// Take the thoughts for this upstream out of a request. False without any.
fn forget(request: &mut Inquiry, upstream: &Upstream) -> bool {
    let Inquiry::Native(Request {
        thoughts: Some(thoughts),
        ..
    }) = request
    else {
        return false;
    };
    let before = thoughts.len();
    thoughts.retain(|t| t.upstream != upstream.name);
    thoughts.len() < before
}

impl Gateway {
    fn new(config: Config) -> Self {
        // A working stream may take long. Only silence ends it early.
        let moment = Some(Duration::from_secs(10));
        let http = ureq::Agent::config_builder()
            .max_redirects(0)
            .proxy(None)
            .http_status_as_error(false)
            .timeout_global(Some(REPLY))
            .timeout_per_read(Some(SILENCE))
            .timeout_per_write(Some(SILENCE))
            .timeout_resolve(moment)
            .timeout_connect(moment)
            .build()
            .into();
        Self {
            config,
            http,
            tokens: Mutex::new(BTreeMap::new()),
            calls: Mutex::new(BTreeMap::new()),
            ended: Condvar::new(),
        }
    }

    /// Wait until another model call may run, or until its client leaves. A call
    /// whose client left runs on to its bill, but nobody has to wait for it.
    fn place(&self, client: &UnixStream) -> Result<Place<'_>> {
        let lost = "accounting-unavailable";
        let copy = client.try_clone().map_err(|_| lost)?;
        let name = copy.as_raw_fd();
        let mut calls = self.calls.lock().map_err(|_| lost)?;
        loop {
            if left(client) {
                return Err("cancelled".into());
            }
            let there = calls.values().filter(|client| !left(client)).count();
            if there < CALLS && calls.len() < RUNNING {
                calls.insert(name, copy);
                return Ok(Place(self, name));
            }
            (calls, _) = self.ended.wait_timeout(calls, TICK).map_err(|_| lost)?;
        }
    }

    /// The price of a request, and the upstreams that cannot take it.
    fn admit(&self, request: &Inquiry) -> Result<(Quote, Vec<String>)> {
        match request {
            Inquiry::Native(n) => {
                let quote = self.config.quote(&n.quote.alias)?;
                n.admit(&quote)?;
                Ok((quote, Vec::new()))
            }
            Inquiry::Supervised(s) => {
                let quote = self.config.quote(&s.alias)?;
                Ok((quote, relay::incompatible(&self.config, &s.path)?))
            }
        }
    }

    /// Make a model call as soon as it has its place.
    fn call(&self, request: Inquiry, client: &mut UnixStream, pieces: bool) -> Result<Response> {
        self.admit(&request)?;
        let _place = self.place(client)?;
        self.exchange(request, pieces.then_some(client))
    }

    fn forward(
        &self,
        route: &Route,
        upstream: &Upstream,
        body: &[u8],
        request: &Inquiry,
        client: Option<&mut UnixStream>,
    ) -> Attempt {
        let supervised = matches!(request, Inquiry::Supervised(_));
        let parallel = matches!(request, Inquiry::Native(n) if n.parallel());
        // A worker asks for no stream upstream. It only takes a remark.
        let works = matches!(request, Inquiry::Native(n) if !n.fields.is_empty());
        let url = format!("{}/{}", upstream.base_url, upstream.wire.path());
        let mut req = self
            .http
            .post(&url)
            .header("content-type", "application/json")
            .header(
                "accept",
                if supervised || client.is_some() && !works {
                    "text/event-stream, application/json"
                } else {
                    "application/json"
                },
            )
            .header("accept-encoding", "identity");
        if upstream.wire == Wire::Messages {
            req = req.header("anthropic-version", "2023-06-01");
            if let Inquiry::Native(n) = request
                && !wire::own(route, upstream, n).is_empty()
            {
                req = req.header("anthropic-beta", wire::BINDING);
            }
        }
        if let Some(secret) = &upstream.secret {
            let bearer = upstream.wire != Wire::Messages || upstream.openrouter();
            let header = if bearer { "authorization" } else { "x-api-key" };
            let mut auth = Zeroizing::new(String::new());
            if bearer {
                auth.push_str("Bearer ");
            }
            auth.push_str(secret);
            let Ok(mut value) = ureq::http::HeaderValue::from_bytes(auth.as_bytes()) else {
                return Attempt::Done(Response::Refused("invalid-credential".into()));
            };
            value.set_sensitive(true);
            req = req.header(header, value);
        }
        let pieces =
            supervised || client.is_some() && !works && upstream.wire == Wire::ChatCompletions;
        if !pieces {
            let silence = self.http.config().timeout_per_read();
            let limit = silence.map(|limit| limit * PIECE);
            req = req.config().timeout_per_read(limit).build();
        }
        let mut reply = match req.send(body) {
            Ok(reply) => reply,
            Err(e) if unsent(&e) => return Attempt::Unavailable("provider-offline"),
            Err(e) => {
                let why = stream::late(&e).unwrap_or("provider-transport");
                return Attempt::Done(Response::Uncertain(why.into()));
            }
        };
        let status = reply.status().as_u16();
        match status {
            200 => {}
            _ if (400..=499).contains(&status) || idle(status, upstream) => {
                let body = Zeroizing::new(
                    reply
                        .body_mut()
                        .with_config()
                        .limit(65536)
                        .read_to_vec()
                        .unwrap_or_default(),
                );
                return refused(status, upstream, &body);
            }
            _ => return Attempt::Done(Response::Uncertain(format!("provider-http-{status}"))),
        }
        let sse = reply
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|s| {
                s.split(';')
                    .next()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case("text/event-stream"))
            });
        if supervised {
            let reader = reply.body_mut().with_config().limit(BODY).reader();
            let mut client = client;
            // Text is provisional. The CLI only receives the validated
            // event stream once usage is settled and can then invoke tools.
            let response = relay::decode(route, upstream, reader, sse, |delta| {
                if let Some(socket) = client.as_deref_mut() {
                    write_frame(socket, &Response::Delta(delta))?;
                }
                Ok(())
            });
            return Attempt::Done(response.unwrap_or_else(Response::Uncertain));
        }
        let extras = match request {
            Inquiry::Native(n) => n.extra_tools.as_slice(),
            Inquiry::Supervised(_) => &[],
        };
        if sse
            && upstream.wire == Wire::ChatCompletions
            && let Some(client) = client
        {
            let reader = reply.body_mut().with_config().limit(STREAM).reader();
            return Attempt::Done(stream::chat_with_extras(
                route,
                upstream,
                reader,
                parallel,
                extras,
                |delta| write_frame(client, &Response::Delta(delta)),
            ));
        }
        let bytes = match reply.body_mut().with_config().limit(BODY).read_to_vec() {
            Ok(bytes) => bytes,
            Err(e) => {
                let why = stream::late(&e).unwrap_or("invalid-provider-body");
                return Attempt::Done(Response::Uncertain(why.into()));
            }
        };
        let bytes = Zeroizing::new(bytes);
        if upstream.private_in(&String::from_utf8_lossy(&bytes)) {
            return Attempt::Done(Response::Uncertain("private-provider-reply".into()));
        }
        let (response, remark) =
            wire::decode_with_extras(route, upstream, &bytes, parallel, extras);
        if let Response::Billed {
            content, thoughts, ..
        } = &response
        {
            let encoded = Zeroizing::new(serde_json::to_string(content).unwrap_or_default());
            let mut said = thoughts.iter().map(|t| &t.said);
            if upstream.private_in(&encoded)
                || upstream.private_in(&remark)
                || said.any(|said| wire::leaks(upstream, said))
            {
                return Attempt::Done(Response::Uncertain("private-provider-reply".into()));
            }
        }
        // The page shows the remark. A lost client fails at the reply too.
        if let Some(client) = client.filter(|_| !remark.is_empty()) {
            let _ = write_frame(client, &Response::Delta(remark));
        }
        Attempt::Done(response)
    }

    fn exchange(
        &self,
        mut request: Inquiry,
        mut stream: Option<&mut UnixStream>,
    ) -> Result<Response> {
        let (quote, mut down) = self.admit(&request)?;
        let alias = &quote.alias;
        let mut first = None;
        loop {
            let (route, upstream) = {
                let mut window = self.tokens.lock().map_err(|_| "accounting-unavailable")?;
                let used = window.entry(alias.clone()).or_default();
                let (route, upstream) = self
                    .config
                    .select(alias, &down, *used, quote.context)
                    .map_err(|reason| first.take().unwrap_or(reason))?;
                *used = used.checked_add(quote.context).ok_or("over-limit")?;
                (route, upstream)
            };
            // Fitting large tool results must not block other conversations.
            // An encoding refusal uses no tokens and follows the release below.
            let body = match &request {
                Inquiry::Native(n) => wire::encode(route, upstream, n, stream.is_some()),
                Inquiry::Supervised(s) => relay::encode(route, upstream, s, &quote),
            };
            let attempt = match body {
                Ok(bytes) => self.forward(route, upstream, &bytes, &request, stream.as_deref_mut()),
                Err(reason) => Attempt::Done(Response::Refused(reason)),
            };
            let actual = match &attempt {
                Attempt::Unavailable(_) | Attempt::Done(Response::Refused(_)) => 0,
                Attempt::Done(Response::Billed { bill, .. } | Response::Relayed { bill, .. }) => {
                    bill.input + bill.output
                }
                _ => quote.context,
            };
            let Ok(mut window) = self.tokens.lock() else {
                return Ok(Response::Uncertain("lost-accounting".into()));
            };
            *window.entry(alias.clone()).or_default() -= quote.context - actual;
            drop(window);
            match attempt {
                Attempt::Unavailable(why) => {
                    first.get_or_insert_with(|| format!("{why}-{}", upstream.name));
                    down.push(upstream.name.clone());
                }
                Attempt::Done(Response::Refused(reason))
                    if unwelcome(&reason) && forget(&mut request, upstream) => {}
                Attempt::Done(mut response) => {
                    if let Response::Billed { content, .. } = &mut response {
                        let asked = |of: fn(&Request) -> bool| matches!(&request, Inquiry::Native(n) if of(n));
                        let known = match content {
                            Content::Unfit(_) => asked(|n| n.reasons),
                            Content::Cut(_) => asked(|n| n.cut),
                            _ => true,
                        };
                        if !known {
                            *content = Content::Invalid;
                        }
                    }
                    let asked = matches!(&request, Inquiry::Native(n) if n.thinking);
                    if let Response::Billed { bill, .. } | Response::Relayed { bill, .. } =
                        &mut response
                        && !asked
                    {
                        bill.thinking = None;
                    }
                    let asked = matches!(&request, Inquiry::Native(n) if n.thoughts.is_some());
                    if let Response::Billed { thoughts, .. } = &mut response
                        && !asked
                    {
                        *thoughts = None;
                    }
                    return Ok(response);
                }
            }
        }
    }

    fn detail(&self, alias: &str) -> Result<RouteDetail> {
        let window = self.tokens.lock().map_err(|_| "accounting-unavailable")?;
        let used = window.get(alias).copied().unwrap_or_default();
        self.config.detail(alias, used)
    }

    fn serve(&self, mut stream: UnixStream) -> Result<()> {
        peer(&stream)?;
        let reply = match read_frame::<Command>(&mut stream) {
            Ok(Command::Quote { alias }) => self.config.quote(&alias).map(Response::Quote),
            Ok(Command::Routes {}) => Ok(Response::Routes(relay::routes(&self.config))),
            Ok(Command::Tools {}) => {
                let tools = Tool::ALL.iter().map(|tool| tool.name());
                let names = [THINKING, THOUGHTS, REASONS, CUT];
                let names = tools.chain(names).map(str::to_owned);
                Ok(Response::Tools(names.collect()))
            }
            Ok(Command::Detail { alias }) => self.detail(&alias).map(Response::Detail),
            Ok(Command::Infer(request)) => self.call(Inquiry::Native(request), &mut stream, false),
            Ok(Command::Stream(request)) => self.call(Inquiry::Native(request), &mut stream, true),
            Ok(Command::Relay(request)) => {
                self.call(Inquiry::Supervised(request), &mut stream, true)
            }
            Err(_) => Err("invalid-request".into()),
        }
        .unwrap_or_else(Response::Refused);
        write_frame(&mut stream, &reply)
    }

    /// Serve all that connect, until the socket ends.
    fn attend(&self, listener: &UnixListener) {
        std::thread::scope(|scope| {
            for _ in 0..CONNECTIONS {
                scope.spawn(|| {
                    while let Ok((stream, _)) = listener.accept() {
                        let _ = self.serve(stream);
                    }
                });
            }
        });
    }
}

fn run(options: Options) -> Result<()> {
    let mut config = Config::load(&options.config)?;
    if options.check {
        println!(
            "{} routes, {} upstreams",
            config.routes.len(),
            config.upstreams.len()
        );
        return Ok(());
    }
    let path = match options.socket {
        Some(path) => path,
        None => default_socket()?,
    };
    let owner = listen(&path)?;
    config.unlock()?;
    let gateway = Gateway::new(config);
    println!("ready {}", path.display());
    std::io::stdout().flush().map_err(|_| "stdout")?;
    gateway.attend(&owner.listener);
    Err("gateway-stopped".into())
}

fn main() -> ExitCode {
    match run(Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}
