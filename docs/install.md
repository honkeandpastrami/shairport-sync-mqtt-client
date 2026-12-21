# Install

The package runs on Debian 12 (bookworm) and 13 (trixie), on amd64 and armhf (Raspberry Pi 2, or a Pi 3/4 running a 32-bit OS). The binary is static, so it has no dependencies.

You also need an MQTT broker and a Shairport Sync that publishes the status and statistics topics; [deployment.md](deployment.md) covers both. The service can be installed first: it keeps retrying the broker.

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

This installs:

| Path | What |
|---|---|
| `/usr/bin/shairport-sync-mqtt-client` | the service and the CLI |
| `/etc/shairport-sync-mqtt-client/config.toml` | configuration; your edits survive upgrades |
| `/usr/lib/systemd/system/shairport-sync-mqtt-client.service` | systemd unit, enabled and started on install |

The service runs as a dynamic user. Its event log is `/var/lib/shairport-sync-mqtt-client/events.jsonl`.

## 3. Configure

The defaults expect a broker on localhost and Shairport Sync's default topic. Edit `/etc/shairport-sync-mqtt-client/config.toml` if yours differ; usually `mqtt.host`, `mqtt.topic` and `player.stats_interval` ([configuration.md](configuration.md)). Then:

```sh
sudo systemctl restart shairport-sync-mqtt-client
```

An invalid config stops the service at startup, and the log names the file and the key.

The page listens on `127.0.0.1:8088` only. To open it from other devices, put nginx in front ([deployment.md](deployment.md#nginx)) or set `web.listen`; the app itself has no authentication.

## 4. Broker password (optional)

Skip this unless your broker requires accounts. It's a one-time setup: the password is saved in a root-only file, and systemd hands it to the service on every start, with no login or prompt.

Save the password (the first command waits for you to type it, then Ctrl-D, so it stays out of shell history), and register the file as a systemd credential:

```sh
sudo sh -c 'umask 077; cat > /etc/shairport-sync-mqtt-client/mqtt-password'
sudo systemctl edit shairport-sync-mqtt-client
```

Add these lines in the editor, save, then restart the service:

```ini
[Service]
LoadCredential=mqtt-password:/etc/shairport-sync-mqtt-client/mqtt-password
```

`mqtt.username` must be set in the config too. The credential wins over `mqtt.password_file`.

## Check it

```sh
systemctl status shairport-sync-mqtt-client
journalctl -u shairport-sync-mqtt-client -f
shairport-sync-mqtt-client status
```

Set `Environment=RUST_LOG=debug` in a `systemctl edit` drop-in for more detail.

## Upgrade and remove

`sudo apt upgrade` restarts the service with the new version. `sudo apt remove shairport-sync-mqtt-client` stops and removes it and keeps the config; `apt purge` deletes the config as well.
