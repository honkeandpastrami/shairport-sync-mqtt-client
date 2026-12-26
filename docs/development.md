# Development

## Layout

```
src/
  main.rs, cli.rs      entry point and argument parsing
  config.rs            TOML config, defaults and validation
  mqtt.rs              broker connection, subscription, last will
  engine/              the player model: parsing, state, statistics, health, events
  snapshot.rs          what the page, CLI and republisher read from the engine
  republish.rs         retained state/health/playing topics
  web/                 axum routes, SSE, embedded assets; web/view/ renders HTML with maud
  client.rs            CLI commands that call the HTTP API
  event_store.rs       event log on disk
assets/                CSS, icons (embedded in the binary)
dev/                   sample-player.sh: fakes a Shairport Sync receiver
packaging/             config, systemd unit, version and packaging scripts, their tests
docs/MQTT-RECEIVER.md  the contract with Shairport Sync, counters build
docs/MQTT-SUMMARY.md   the same for the summary build, and how the two are told apart
```

One process, one engine task: MQTT messages and a 1 s tick go into a channel, the engine is the only owner of state, and everything else reads its snapshot. The engine takes the time as an argument and never reads a clock, which is what makes it testable.

Each module's unit tests are in a `tests.rs` beside it (`foo.rs` → `foo/tests.rs`), not inline, so code scanning can skip them.

## Run it with sample data

With Mosquitto on localhost:

```sh
printf '[events]\npath = "events.jsonl"\n' > dev.toml
cargo run -- serve --config dev.toml       # http://127.0.0.1:8497/airplay/
dev/sample-player.sh                       # playing; Ctrl-C to stop it (stopped)
dev/sample-player.sh stall                 # playing, then stalled after 10 s
dev/sample-player.sh summary               # playing, as the summary build
mosquitto_pub -r -t shairport/status -m lost   # down
```

## Commands

```sh
just check              # everything CI's check job runs
just deb armhf          # build target/debian/shairport-sync-mqtt-client_<version>_armhf.deb
just deb-smoke armhf trixie   # build it, install it on Debian 13 in a container, run it
```

`just deb` needs `rustup target add x86_64-unknown-linux-musl armv7-unknown-linux-musleabihf`, [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild) with zig, and [cargo-deb](https://github.com/kornelski/cargo-deb). The smoke test needs docker (or `CONTAINER=podman`) and, for armhf on an x86 machine, qemu-user registered with binfmt_misc.

## Versions

Nothing in the repo holds the version; `Cargo.toml` says `0.0.0`. `packaging/version` derives it from the latest `vX.Y.Z` tag, and the build bakes it into the binary through `SHAIRPORT_SYNC_MQTT_CLIENT_VERSION`.

## CI

`ci.yml` runs on pull requests, in the merge queue and on `main`:

- `check`: `just check`.
- `deb`: builds the amd64 and armhf packages, then installs and runs each on Debian 12 and 13.
- `gate`: passes only if both passed. It's the one required check.

Actions are pinned by commit hash. Dependabot proposes updates for actions and crates weekly.

## Releases

Every merge to `main` is a release (`release.yml`). The merged pull requests' labels pick the bump: `release:major`, `release:minor` (or no label) or `release:patch`. Dependabot's are always a patch. The workflow tags the commit, builds and smoke-tests both packages, creates the GitHub Release with the `.deb` files, and tells [debian-repo](https://github.com/honkeandpastrami/debian-repo) to republish. A failed run pushes nothing and can be re-run.

## Issues

Each issue gets one type (`bug`, `enhancement`, `documentation`) and one priority (`priority:high`, `priority:medium`, `priority:low`).
