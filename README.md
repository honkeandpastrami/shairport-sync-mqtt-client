# shairport-sync-mqtt-client

Follows a [Shairport Sync](https://github.com/mikebrady/shairport-sync) AirPlay receiver over MQTT. It serves a live web page with playback health and transport controls, republishes the player's state for home automation, and has a small CLI.

It reads the status and statistics topics specified in [docs/MQTT-RECEIVER.md](docs/MQTT-RECEIVER.md), or the smaller set in [docs/MQTT-SUMMARY.md](docs/MQTT-SUMMARY.md).

## Install

Debian 12 or 13, amd64 or armhf: add the apt repository, then `sudo apt install shairport-sync-mqtt-client`. See [docs/install.md](docs/install.md).

## Develop

Needs stable Rust, [just](https://github.com/casey/just), [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), shellcheck, and Mosquitto with its clients (`apt install mosquitto mosquitto-clients`).

```sh
just check                  # fmt, clippy, licenses, shellcheck, tests

printf '[events]\npath = "events.jsonl"\n' > dev.toml
cargo run -- serve --config dev.toml    # page: http://127.0.0.1:8497/airplay/
dev/sample-player.sh                    # in another terminal: fake a playing receiver
```

## Docs

- [Install](docs/install.md): apt repository, service, broker account
- [Configuration](docs/configuration.md): every key and its default
- [Usage](docs/usage.md): web page, CLI, MQTT and HTTP interfaces
- [Deployment](docs/deployment.md): Shairport Sync, Mosquitto and nginx setup
- [Development](docs/development.md): layout, packaging, CI and releases
- [AGENTS.md](AGENTS.md): rules for AI assistants working on this repo
