# Usage

## Web page

`http://127.0.0.1:8497/airplay/` by default (`web.listen` + `web.base_path`), reachable only from the same machine unless proxied ([deployment.md](deployment.md#nginx)). It shows the player's state, what is playing, playback health, a plot of the last 10 minutes of DAC queue and sync error, and recent events. The status at the top names the problem when playback has one. It updates live. The server pushes changes, so there is nothing to refresh. Statistics and events start folded. When statistics stop, the last ones stay dimmed until they are older than the plot, then the plot and the values are blank until new ones arrive. Prev, play/pause, next and stop are disabled while the player is down or unknown.

### Plot

Left axis: the lowest DAC queue in each window. Right axis: sync error. A red tick marks a window with dropouts. A gap is time when nothing played, or no statistics arrived.

### Figures

"Latest" is the last statistics window, 2 s with the [recommended settings](deployment.md#shairport-sync). "Average" is a moving average over roughly the last 30 s. "Lowest" shows a new low at once, then drifts back to the current level over roughly 30 s, so a brief dip stays visible. "Low/high" does the same in both directions.

A value that isn't known is blank.

| Figure | Over | What it tells you |
|---|---|---|
| Input bitrate | Low/high | Compressed audio received. Needs `publish_raw`. Not reported for uncompressed audio. |
| Min buffer | Lowest | Audio received and waiting to be played. |
| Sync error | Latest | How far playback is from its target time. Shairport Sync corrects beyond ±2 ms by default (`drift_tolerance_in_seconds`). Marked above `health.sync_error_ms_warn`. |
| Corrections | Average | Frames inserted plus deleted to stay in sync, in ppm. |
| Min DAC queue | Lowest | Audio waiting in the output device. 0 is an underrun. Marked below `health.min_dac_queue_ms_warn`. |
| DAC format | Latest | Sample format and rate sent to the output device. Needs `publish_raw`. |

The fault chips count the latest window. "Dropouts in 10 min" sums them over the plot's span.

On iPhone or iPad, Share → Add to Home Screen installs it as an app.

When the server can't be reached, for example away from home, the page shows "Server unreachable" and comes back by itself once it can. To show that when the app is opened while away, the phone must have opened it once at home, over HTTPS ([deployment.md](deployment.md#nginx)).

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
| `<republish.topic>/state` | `unknown`, `down`, `stalled`, `playing`, `idle` |
| `<republish.topic>/health` | `clean`, `degraded`, `faulty`, `none` |
| `<republish.topic>/playing` | `1` while `state` is `playing`, else `0` |

Each is published on change and again after every reconnect. `state` becomes `unknown` when the service stops, or through the broker's last will if it dies.

| State | Meaning |
|---|---|
| `playing` | Audio is playing and statistics arrive. |
| `stalled` | Shairport Sync says it is playing, but statistics stopped. |
| `idle` | Online, nothing playing. |
| `down` | Shairport Sync stopped, crashed or lost its broker connection. |
| `unknown` | This service isn't connected to the broker. |

Transport commands go straight to Shairport Sync's `<player.topic>/remote`; this service adds no command topic.

## HTTP API

Every path is under `web.base_path`.

| Request | Response |
|---|---|
| `GET /api/snapshot` | The full state as JSON. |
| `POST /cmd/{action}` | `action` is `play`, `pause`, `playpause`, `next`, `prev` or `stop`. 204 when sent; 409 when the player is down or unknown; 503 when the MQTT client is gone. |
| `GET /healthz` | 200 when the service runs and is connected to the broker, else 503. |
| `GET /sse` | Server-sent events that keep the page current. |
| `GET /offline`, `GET /sw.js` | The page shown when the server can't be reached, and the service worker that stores it. |
| `GET /cover` | The current cover art; 404 when there is none. |
