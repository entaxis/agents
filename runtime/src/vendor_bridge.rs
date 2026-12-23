//! Inside the worker network namespace. A CLI can reach one per-turn
//! listener. Only its supervisor can connect to the private model gateway.
use std::{
    env, io,
    net::{Shutdown, TcpListener, TcpStream},
    os::unix::net::UnixStream,
    path::Path,
    process::{Command, ExitCode},
    thread,
};

fn copy(mut upstream: UnixStream, mut client: TcpStream) -> io::Result<()> {
    let (mut reader, mut writer) = (client.try_clone()?, upstream.try_clone()?);
    thread::spawn(move || {
        let _ = io::copy(&mut reader, &mut writer);
        let _ = writer.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut upstream, &mut client);
    client.shutdown(Shutdown::Both)
}

fn run() -> io::Result<bool> {
    let mut args = env::args().skip(1);
    let mut argument = || args.next().ok_or(io::ErrorKind::InvalidInput);
    let socket = argument()?;
    let port: u16 = argument()?
        .parse()
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    let executable = argument()?;
    let alias = argument()?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))?;
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(client) = incoming else { break };
            if let Ok(stream) = UnixStream::connect(&socket) {
                let _ = copy(stream, client);
            }
        }
    });
    let mut child = Command::new(&executable);
    child.env_remove("SLOT_GATE");
    let args: Vec<_> = args.collect();
    if args.first().map(String::as_str) == Some("-p") {
        // --bare needs a nonempty SDK marker. It grants no authority, and
        // the HTTP boundary discards every header before contacting the gateway.
        child
            .env("ANTHROPIC_BASE_URL", format!("http://127.0.0.1:{port}"))
            .env("ANTHROPIC_API_KEY", "local-unprivileged")
            .env("CLAUDE_CODE_SUBAGENT_MODEL", alias)
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("CLAUDE_CONFIG_DIR", Path::new("/tmp/claude"));
    } else {
        child.env("CODEX_HOME", "/tmp/codex");
        std::fs::create_dir("/tmp/codex")?;
    }
    Ok(child.args(args).status()?.success())
}

fn main() -> ExitCode {
    if matches!(run(), Ok(true)) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
