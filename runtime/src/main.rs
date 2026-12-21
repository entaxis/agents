use agents_runtime::{Command, Request, Result, send, serve};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Run a recorded coding session on a private local host")]
struct Cli {
    /// Owner-only run directory shared by the host and its clients.
    #[arg(long)]
    store: PathBuf,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Recover the store and accept local clients until interrupted.
    Serve,
    /// Start the recorded retry example. Use a new run ID for a new session.
    Start {
        run: String,
        #[arg(long, default_value = "start")]
        request: String,
        #[arg(long)]
        paused: bool,
        prompt: String,
    },
    /// Read the current patch, measurements and check receipts.
    Inspect { run: String },
    /// Read the ordered events committed since a cursor.
    Watch {
        run: String,
        #[arg(long, default_value_t = 0)]
        after: i64,
    },
    /// Continue a paused run, optionally for a single checkpoint.
    Resume {
        run: String,
        #[arg(long)]
        request: String,
        #[arg(long)]
        expected: i64,
        #[arg(long)]
        single: bool,
    },
    /// Stop continuous progress since a cursor unless another operator action intervened.
    Interrupt {
        run: String,
        #[arg(long)]
        request: String,
        #[arg(long)]
        since: i64,
    },
    /// Cancel an active run at the revision you inspected.
    Cancel {
        run: String,
        #[arg(long)]
        request: String,
        #[arg(long)]
        expected: i64,
    },
}

fn execute(cli: Cli) -> Result<()> {
    let (run, command) = match cli.action {
        Action::Serve => return serve(&cli.store),
        Action::Start {
            run,
            request,
            paused,
            prompt,
        } => (
            run,
            Command::Start {
                request,
                expected: 0,
                prompt,
                paused,
            },
        ),
        Action::Inspect { run } => (run, Command::Inspect {}),
        Action::Watch { run, after } => (run, Command::Watch { after }),
        Action::Resume {
            run,
            request,
            expected,
            single,
        } => (
            run,
            Command::Resume {
                request,
                expected,
                single,
            },
        ),
        Action::Interrupt {
            run,
            request,
            since,
        } => (run, Command::Interrupt { request, since }),
        Action::Cancel {
            run,
            request,
            expected,
        } => (run, Command::Cancel { request, expected }),
    };
    println!("{}", send(&cli.store, &Request { run, command })?);
    Ok(())
}

fn main() -> ExitCode {
    match execute(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
