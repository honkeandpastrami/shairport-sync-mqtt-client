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
mod tests {
    use super::*;
    use clap::CommandFactory;
    use std::path::Path;

    #[test]
    fn cli_is_well_formed() {
        <Cli as CommandFactory>::command().debug_assert();
    }

    #[test]
    fn serve_is_the_default() {
        let cmd = Cli::try_parse_from(["x"]).unwrap().into_command();
        assert!(
            matches!(cmd, Command::Serve(a) if a.config.as_path() == Path::new(config::DEFAULT_PATH))
        );
    }

    #[test]
    fn serve_takes_a_config_path() {
        let cmd = Cli::try_parse_from(["x", "serve", "--config", "/tmp/c.toml"])
            .unwrap()
            .into_command();
        assert!(matches!(cmd, Command::Serve(a) if a.config.as_path() == Path::new("/tmp/c.toml")));
    }

    #[test]
    fn client_commands_take_a_url() {
        let cmd = Cli::try_parse_from(["x", "next", "--url", "http://h/p"])
            .unwrap()
            .into_command();
        assert!(matches!(cmd, Command::Next(a) if a.url == "http://h/p"));
    }
}
