//! Command-line interface.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::config;

pub const DEFAULT_URL: &str = "http://127.0.0.1:8497/airplay";

#[derive(Debug, Parser)]
#[command(version = crate::VERSION, about = "Monitor and control Shairport Sync over MQTT")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

impl Cli {
    /// The subcommand to run; `serve` with defaults when none is given.
    pub fn into_command(self) -> Command {
        self.command.unwrap_or(Command::Serve(ServeArgs::default()))
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the service (the default)
    Serve(ServeArgs),
    /// Print a summary of the player's state
    Status(ClientArgs),
    /// Resume playback
    Play(ClientArgs),
    /// Pause playback
    Pause(ClientArgs),
    /// Skip to the next track
    Next(ClientArgs),
    /// Go back to the previous track
    Prev(ClientArgs),
    /// Stop playback
    Stop(ClientArgs),
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Configuration file
    #[arg(long, value_name = "PATH", default_value = config::DEFAULT_PATH)]
    pub config: PathBuf,
}

impl Default for ServeArgs {
    fn default() -> Self {
        Self {
            config: config::DEFAULT_PATH.into(),
        }
    }
}

#[derive(Debug, Args)]
pub struct ClientArgs {
    /// Base URL of the running service
    #[arg(long, env = "SHAIRPORT_SYNC_MQTT_CLIENT_URL", default_value = DEFAULT_URL)]
    pub url: String,
}

#[cfg(test)]
mod tests;
