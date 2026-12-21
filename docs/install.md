# Install

The package runs on Debian 12 (bookworm) and 13 (trixie), on amd64 and armhf (Raspberry Pi 2, or a Pi 3/4 running a 32-bit OS). The binary is static, so it has no dependencies.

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

Edit `/etc/shairport-sync-mqtt-client/config.toml` (see [configuration.md](configuration.md)), then:

```sh
sudo systemctl restart shairport-sync-mqtt-client
```

An invalid config stops the service at startup, and the log names the file and the key.

## 4. Broker password (optional)

Put the password in a file only root can read, then hand it to the service as a systemd credential:

```sh
sudo install -m 600 /dev/stdin /etc/shairport-sync-mqtt-client/mqtt-password <<< 'the-password'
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
