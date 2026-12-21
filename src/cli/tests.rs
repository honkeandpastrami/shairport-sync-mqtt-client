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
