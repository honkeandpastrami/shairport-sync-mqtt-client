# Configuration

One TOML file, `/etc/shairport-sync-mqtt-client/config.toml` by default (`serve --config PATH` to change it). Every key is optional. An unknown key or a bad value stops the service at startup with a message naming the key. Restart the service after editing.

Three MQTT settings are easy to mix up:

- `[broker]`: how this service connects to the MQTT broker (Mosquitto, say). Shairport Sync must use the same broker.
- `player.topic`: the topic Shairport Sync publishes under. This service reads it.
- `republish.topic`: the topic this service publishes its own state under, for home automation.

## `[broker]`

The MQTT broker this service connects to, not Shairport Sync itself.

| Key | Default | Meaning |
|---|---|---|
| `host` | `"localhost"` | Broker host name or address. |
| `port` | `1883` | Broker port. Plain MQTT only; there is no TLS. |
| `username` | unset | Broker account for this service. Required if a password is given. |
| `password_file` | unset | File holding that account's password, read at startup. The systemd credential `mqtt-password` takes precedence ([install.md](install.md#4-broker-account)). |
| `client_id` | `"shairport-sync-mqtt-client"` | This service's MQTT client ID: the name the broker keeps its session under. Not a topic. Keep it fixed and unique on the broker: the session is persistent, so the broker queues messages for this ID while the service is down. |

## `[player]`

The Shairport Sync player this service follows.

| Key | Default | Meaning |
|---|---|---|
| `name` | `"Shairport Sync"` | Name shown on the page and in the CLI. |
| `topic` | `"shairport"` | Must equal Shairport Sync's `mqtt.topic`. The service reads `<topic>/#` and sends transport commands to `<topic>/remote`. |

Stall detection ("playing, but no statistics for 3 intervals") uses the `stats_interval` that Shairport Sync publishes in its `instance` topic, so there is nothing to set here. A Shairport Sync build that doesn't publish it gets no stall detection; the log says so.

## `[republish]`

| Key | Default | Meaning |
|---|---|---|
| `topic` | `"shairport-sync-mqtt-client"` | Prefix for the topics this service publishes: `<topic>/state`, `<topic>/health`, `<topic>/playing` ([usage.md](usage.md#mqtt)). Must not be inside `player.topic`. |

## `[web]`

| Key | Default | Meaning |
|---|---|---|
| `listen` | `"127.0.0.1:8497"` | Address the HTTP server binds to. The app has no authentication; keep it on localhost behind a reverse proxy. Port 8497 is unassigned in the [IANA registry](https://www.iana.org/assignments/service-names-port-numbers/service-names-port-numbers.xhtml?search=8497) and clear of common self-hosted defaults such as 8080, 8088, 8096 and 8123. |
| `base_path` | `"/airplay"` | URL prefix for every route. Empty, or starts with `/` and has no trailing `/`. |

## `[history]`

| Key | Default | Meaning |
|---|---|---|
| `window_secs` | `600` | Length of the sync-error plot, in seconds. |

## `[events]`

| Key | Default | Meaning |
|---|---|---|
| `path` | `"/var/lib/shairport-sync-mqtt-client/events.jsonl"` | Event log, one JSON object per line. |
| `keep` | `500` | Events kept on disk. The file is trimmed at startup and when it reaches twice this. |
| `show` | `8` | Events shown on the page. 1 to `keep`. |

## `[health]`

Thresholds for the "degraded" verdict while playing. Calibrate them from your receiver's normal figures on the page.

| Key | Default | Meaning |
|---|---|---|
| `min_dac_queue_ms_warn` | `20.0` | Warn when the output buffer's minimum falls below this many milliseconds. |
| `sync_error_ms_warn` | `5.0` | Warn when the average sync error exceeds this many milliseconds, either direction. |

## Upgrading from 0.1

0.1 had an `[mqtt]` section and `player.stats_interval`. A 0.1 file stops the service with a message saying what to move:

| 0.1 | Now |
|---|---|
| `mqtt.host`, `port`, `username`, `password_file`, `client_id` | `broker.*`, same names |
| `mqtt.topic` | `player.topic` |
| `mqtt.monitor_topic` | `republish.topic` |
| `player.stats_interval` | removed; read from Shairport Sync |
| `web.listen` default `127.0.0.1:8088` | `127.0.0.1:8497` |

If you never edited the config, the upgrade replaces it. If you did, dpkg asks whether to keep yours; keep it and edit it as above, or take the new one and re-apply your changes. A file that sets `web.listen` keeps its port; otherwise point your reverse proxy at 8497. The CLI's default `--url` moved to 8497 too.
