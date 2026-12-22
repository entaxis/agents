//! One owner-only ingress. Provider configuration and keys never cross
//! its Unix socket. Every admission is selected by systems/agentic-dev.
mod config;
#[cfg(test)]
mod tests;
mod wire;

use agents_runtime::native::{
    Result, default_socket, listen, peer, protocol::*, read_frame, write_frame,
};
use clap::Parser;
use config::{Config, Route, Upstream, Wire};
use std::{
    collections::BTreeMap, io::Write, os::unix::net::UnixStream, path::PathBuf, process::ExitCode,
    sync::Mutex, time::Duration,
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

struct Gateway {
    config: Config,
    http: ureq::Agent,
    /// One window per process. Unreported attempts keep their reservation.
    tokens: Mutex<BTreeMap<String, i64>>,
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
    Unavailable,
    Done(Response),
}
impl Gateway {
    fn new(config: Config) -> Self {
        let http = ureq::Agent::config_builder()
            .max_redirects(0)
            .proxy(None)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .build()
            .into();
        Self {
            config,
            http,
            tokens: Mutex::new(BTreeMap::new()),
        }
    }

    fn forward(&self, route: &Route, upstream: &Upstream, body: &[u8]) -> Attempt {
        let url = format!("{}/{}", upstream.base_url, upstream.wire.path());
        let mut req = self
            .http
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("accept-encoding", "identity");
        if upstream.wire == Wire::Messages {
            req = req.header("anthropic-version", "2023-06-01");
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
        let mut reply = match req.send(body) {
            Ok(reply) => reply,
            Err(ureq::Error::ConnectionFailed | ureq::Error::HostNotFound) => {
                return Attempt::Unavailable;
            }
            Err(_) => return Attempt::Done(Response::Uncertain("provider-transport".into())),
        };
        let status = reply.status().as_u16();
        match status {
            200 => {}
            429 => return Attempt::Unavailable,
            400..=499 => {
                let body = Zeroizing::new(
                    reply
                        .body_mut()
                        .with_config()
                        .limit(65536)
                        .read_to_vec()
                        .unwrap_or_default(),
                );
                return Attempt::Done(Response::Refused(rejection(status, &body)));
            }
            _ => return Attempt::Done(Response::Uncertain(format!("provider-http-{status}"))),
        }
        let Ok(bytes) = reply
            .body_mut()
            .with_config()
            .limit(2 * 1024 * 1024)
            .read_to_vec()
        else {
            return Attempt::Done(Response::Uncertain("invalid-provider-body".into()));
        };
        let bytes = Zeroizing::new(bytes);
        if upstream
            .secret
            .as_ref()
            .is_some_and(|s| bytes.windows(s.len()).any(|v| v == s.as_bytes()))
        {
            return Attempt::Done(Response::Uncertain("private-provider-reply".into()));
        }
        let response = wire::decode(route, upstream, &bytes);
        if let (Some(s), Response::Billed { content, .. }) = (&upstream.secret, &response) {
            let encoded = Zeroizing::new(serde_json::to_string(content).unwrap_or_default());
            if encoded.contains(s.as_str()) {
                return Attempt::Done(Response::Uncertain("private-provider-reply".into()));
            }
        }
        Attempt::Done(response)
    }

    fn infer(&self, request: Request) -> Result<Response> {
        let alias = &request.quote.alias;
        let quote = self.config.quote(alias)?;
        request.admit(&quote)?;
        let mut down = Vec::new();
        loop {
            let (route, upstream, body) = {
                let mut window = self.tokens.lock().map_err(|_| "accounting-unavailable")?;
                let used = window.entry(alias.clone()).or_default();
                let (route, upstream) = self.config.select(alias, &down, *used, quote.context)?;
                let body = wire::encode(route, upstream, &request)?;
                *used = used.checked_add(quote.context).ok_or("over-limit")?;
                (route, upstream, body)
            };
            let attempt = self.forward(route, upstream, &body);
            let actual = match &attempt {
                Attempt::Unavailable | Attempt::Done(Response::Refused(_)) => 0,
                Attempt::Done(Response::Billed { bill, .. }) => bill.input + bill.output,
                _ => quote.context,
            };
            let Ok(mut window) = self.tokens.lock() else {
                return Ok(Response::Uncertain("lost-accounting".into()));
            };
            *window.entry(alias.clone()).or_default() -= quote.context - actual;
            drop(window);
            match attempt {
                Attempt::Unavailable => down.push(upstream.name.clone()),
                Attempt::Done(response) => return Ok(response),
            }
        }
    }

    fn serve(&self, mut stream: UnixStream) -> Result<()> {
        peer(&stream)?;
        let reply = match read_frame::<Command>(&mut stream) {
            Ok(Command::Quote { alias }) => self.config.quote(&alias).map(Response::Quote),
            Ok(Command::Infer(request)) => self.infer(request),
            Err(_) => Err("invalid-request".into()),
        }
        .unwrap_or_else(Response::Refused);
        write_frame(&mut stream, &reply)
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
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Ok((stream, _)) = owner.listener.accept() {
                    let _ = gateway.serve(stream);
                }
            });
        }
    });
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
