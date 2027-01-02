# Install

Runs on Debian 12 (bookworm) and 13 (trixie), on amd64, arm64 (Raspberry Pi 3 or later with a 64-bit OS) and armhf (Raspberry Pi 2 or later with a 32-bit OS).

Before you start, you need an MQTT broker and a Shairport Sync that publishes the status and statistics topics; [deployment.md](deployment.md) covers both. Installing this first is fine: the service keeps retrying the broker.

## 1. Add the apt repository

```sh
sudo curl -fsSLo /etc/apt/keyrings/honkeandpastrami.pgp https://honkeandpastrami.github.io/debian-repo/honkeandpastrami.pgp
printf 'Types: deb\nURIs: https://honkeandpastrami.github.io/debian-repo\nSuites: stable\nComponents: main\nSigned-By: /etc/apt/keyrings/honkeandpastrami.pgp\n' \
  | sudo tee /etc/apt/sources.list.d/honkeandpastrami.sources
sudo apt update
```

## 2. Install

```sh
sudo apt install shairport-sync-mqtt-client
```

The service is enabled and started. It runs as an unprivileged dynamic user and keeps its event log in `/var/lib/shairport-sync-mqtt-client/`.

## 3. Configure

The defaults expect the broker on the same machine and Shairport Sync's default topic. If yours differ, edit `/etc/shairport-sync-mqtt-client/config.toml`; usually `broker.host` and `player.topic` ([configuration.md](configuration.md)). Then:

```sh
sudo systemctl restart shairport-sync-mqtt-client
```

A bad config stops the service, and the log names the key.

The page listens on `127.0.0.1:8497`, so only the machine itself can open it. To reach it from your phone, set `web.listen = "0.0.0.0:8497"`, or put nginx in front ([deployment.md](deployment.md#nginx)). The page has no login either way.

## 4. Broker account

Skip this if your broker accepts anonymous clients.

Set `broker.username` in the config. Store the password in a file only root can read; systemd passes it to the service each time it starts.

```sh
sudo sh -c 'umask 077; cat > /etc/shairport-sync-mqtt-client/mqtt-password'
```

Type the password, press Enter, then Ctrl-D. Then run `sudo systemctl edit shairport-sync-mqtt-client`, add:

```ini
[Service]
LoadCredential=mqtt-password:/etc/shairport-sync-mqtt-client/mqtt-password
```

and restart the service.

## Check it

```sh
shairport-sync-mqtt-client status
journalctl -u shairport-sync-mqtt-client -f
```

For more detail in the log, add `Environment=RUST_LOG=debug` under `[Service]` with `systemctl edit`.

## Upgrade and remove

`apt upgrade` restarts the service on the new version and keeps your config. `apt remove` stops and removes it; `apt purge` also deletes the config.
