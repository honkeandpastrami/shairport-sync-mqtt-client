# shairport-sync-mqtt-client

Follows a [Shairport Sync](https://github.com/mikebrady/shairport-sync) AirPlay receiver over MQTT. It serves a live web page with playback health and transport controls, republishes the player's state for home automation, and has a small CLI.

It reads the status and statistics topics specified in [docs/MQTT-RECEIVER.md](docs/MQTT-RECEIVER.md).

## Install

Debian 12 or 13, amd64 or armhf, from the [honkeandpastrami apt repository](https://github.com/honkeandpastrami/debian-repo#use-it):

```sh
sudo apt install shairport-sync-mqtt-client
```

The service starts at once with the defaults in `/etc/shairport-sync-mqtt-client/config.toml`. See [docs/install.md](docs/install.md).

## Develop

Needs stable Rust, [just](https://github.com/casey/just), [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and shellcheck.

```sh
just check    # fmt, clippy, licenses, shellcheck, tests

# Run against an MQTT broker on localhost:1883; the page is at http://127.0.0.1:8088/airplay
printf '[events]\npath = "events.jsonl"\n' > dev.toml
cargo run -- serve --config dev.toml
```

## Docs

- [Install](docs/install.md): apt repository, service, broker password
- [Configuration](docs/configuration.md): every key and its default
- [Usage](docs/usage.md): web page, CLI, MQTT and HTTP interfaces
- [Deployment](docs/deployment.md): Shairport Sync, Mosquitto, nginx and Homebridge setup
- [Development](docs/development.md): layout, packaging, CI and releases
- [AGENTS.md](AGENTS.md): rules for AI assistants working on this repo
