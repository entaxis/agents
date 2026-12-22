//! Foreground daemon for a service manager or a terminal.
use agents_runtime::serve;
use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Recover local runs and serve same-user clients until interrupted")]
struct Options {
    /// Owner-only run directory shared by the daemon and its clients.
    #[arg(long)]
    store: PathBuf,
}

fn main() -> ExitCode {
    match serve(&Options::parse().store) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
