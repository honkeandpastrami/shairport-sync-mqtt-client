mod cli;
mod config;
mod engine;
mod event_store;
mod model;
mod mqtt;
mod serve;
mod snapshot;

use std::process::ExitCode;

use clap::Parser;

use cli::{Cli, Command};

fn main() -> ExitCode {
    let command = Cli::parse().into_command();
    let result = match command {
        Command::Serve(args) => {
            init_logging();
            serve::run(&args)
        }
        Command::Status(_)
        | Command::Play(_)
        | Command::Pause(_)
        | Command::Next(_)
        | Command::Prev(_)
        | Command::Stop(_) => Err(anyhow::anyhow!(
            "this command needs the service's HTTP API, which is not implemented yet"
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Logs go to stdout. Under systemd, journald adds timestamps, so they are
/// omitted when `JOURNAL_STREAM` says stdout is the journal.
fn init_logging() {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if std::env::var_os("JOURNAL_STREAM").is_some() {
        builder.without_time().with_ansi(false).init();
    } else {
        builder.init();
    }
}
