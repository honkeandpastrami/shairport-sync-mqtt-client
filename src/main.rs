mod cli;
mod client;
mod config;
mod engine;
mod event_store;
mod model;
mod mqtt;
mod republish;
mod serve;
mod snapshot;
mod web;

use std::process::ExitCode;

/// This build's version. Releases set `SHAIRPORT_SYNC_MQTT_CLIENT_VERSION` from
/// the release tag (packaging/version); other builds report Cargo.toml's 0.0.0.
pub const VERSION: &str = match option_env!("SHAIRPORT_SYNC_MQTT_CLIENT_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

use clap::Parser;

use cli::{Cli, Command};

fn main() -> ExitCode {
    let command = Cli::parse().into_command();
    let result = match command {
        Command::Serve(args) => {
            init_logging();
            serve::run(&args)
        }
        Command::Status(a) => client::status(&a.url),
        Command::Play(a) => client::command(&a.url, "play"),
        Command::Pause(a) => client::command(&a.url, "pause"),
        Command::Next(a) => client::command(&a.url, "next"),
        Command::Prev(a) => client::command(&a.url, "prev"),
        Command::Stop(a) => client::command(&a.url, "stop"),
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
