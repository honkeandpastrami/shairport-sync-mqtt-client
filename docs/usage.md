# Usage

## Web page

`http://127.0.0.1:8497/airplay/` by default (`web.listen` + `web.base_path`), reachable only from the same machine unless proxied ([deployment.md](deployment.md#nginx)). It shows the player's state, what is playing, playback health, a plot of the last 10 minutes of sync error, and recent events. Sync error, sync window and the fault counts are from the latest statistics message. The other figures are averaged over about the last 30 s, and the buffer figures show the lowest and highest level of that time, so a dip appears at once and then fades. It updates live. The server pushes changes, so there is nothing to refresh. Prev, play/pause, next and stop are disabled while the player is down, stopped or unknown.

On iPhone or iPad, Share → Add to Home Screen installs it as an app.

## CLI

```sh
shairport-sync-mqtt-client status        # one-screen summary
shairport-sync-mqtt-client play          # also: pause, next, prev, stop
shairport-sync-mqtt-client --help
```

These talk to the running service over HTTP. Point them elsewhere with `--url http://host:8497/airplay` or `SHAIRPORT_SYNC_MQTT_CLIENT_URL`. The exit code is non-zero when the service can't be reached or the command is refused (player not available).

`shairport-sync-mqtt-client serve` runs the service itself; systemd does that for you.

## MQTT

Retained, QoS 1, under `republish.topic`:

| Topic | Values |
|---|---|
| `<republish.topic>/state` | `unknown`, `down`, `stopped`, `stalled`, `playing`, `idle` |
| `<republish.topic>/health` | `clean`, `degraded`, `faulty`, `none` |
| `<republish.topic>/playing` | `1` while `state` is `playing`, else `0` |

Each is published on change and again after every reconnect. `state` becomes `unknown` when the service stops, or through the broker's last will if it dies.

| State | Meaning |
|---|---|
| `playing` | Audio is playing and statistics arrive. |
| `stalled` | Shairport Sync says it is playing, but statistics stopped. |
| `idle` | Online, nothing playing. |
| `stopped` | Shairport Sync shut down cleanly. |
| `down` | Shairport Sync lost its broker connection or crashed. |
| `unknown` | This service isn't connected to the broker. |

Transport commands go straight to Shairport Sync's `<player.topic>/remote`; this service adds no command topic.

## HTTP API

Every path is under `web.base_path`.

| Request | Response |
|---|---|
| `GET /api/snapshot` | The full state as JSON. |
| `POST /cmd/{action}` | `action` is `play`, `pause`, `playpause`, `next`, `prev` or `stop`. 204 when sent; 409 when the player is down, stopped or unknown; 503 when the MQTT client is gone. |
| `GET /healthz` | 200 when the service runs and is connected to the broker, else 503. |
| `GET /sse` | Server-sent events that keep the page current. |
| `GET /cover` | The current cover art; 404 when there is none. |
