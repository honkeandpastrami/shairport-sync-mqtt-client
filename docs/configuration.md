# Configuration

One TOML file, `/etc/shairport-sync-mqtt-client/config.toml` by default (`serve --config PATH` to change it). Every key is optional. An unknown key or a bad value stops the service at startup with a message naming the key. Restart the service after editing.

## `[mqtt]`

| Key | Default | Meaning |
|---|---|---|
| `host` | `"localhost"` | Broker host. |
| `port` | `1883` | Broker port. Plain MQTT only; there is no TLS. |
| `client_id` | `"shairport-sync-mqtt-client"` | Keep it fixed: the session is persistent, so the broker queues messages for this id while the service is down. |
| `username` | unset | Broker username. Required if a password is given. |
| `password_file` | unset | File holding the broker password, read at startup. The systemd credential `mqtt-password` takes precedence ([install.md](install.md#4-broker-password-optional)). |
| `topic` | `"shairport"` | Shairport Sync's `mqtt.topic`. The service subscribes to `<topic>/#`. |
| `monitor_topic` | `"shairport-sync-mqtt-client"` | Prefix for the topics this service publishes ([usage.md](usage.md#mqtt)). Must not be inside `topic`. |

## `[player]`

| Key | Default | Meaning |
|---|---|---|
| `name` | `"Shairport Sync"` | Name shown on the page and in the CLI. |
| `stats_interval` | `2.0` | Must equal Shairport Sync's `mqtt.stats_interval`, in seconds: 0.5 to 60, or `0` if statistics are off. While playing, no statistics for 3 intervals means stalled. `0` disables stall detection. |

## `[web]`

| Key | Default | Meaning |
|---|---|---|
| `listen` | `"127.0.0.1:8088"` | Address the HTTP server binds to. The app has no authentication; keep it on localhost behind a reverse proxy. |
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
