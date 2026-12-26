# MQTT summary statistics

This service follows either of two Shairport Sync builds. [MQTT-RECEIVER.md](MQTT-RECEIVER.md) specifies the one that publishes raw counters. This page covers the one that publishes ready-made figures ([this pull request](https://github.com/hgonzale/shairport-sync/pull/3)), and how the service tells them apart. There is nothing to configure in the service.

## Topics

All are retained when `publish_retain` is on, and use QoS 0.

| Topic | Payload |
|---|---|
| `<topic>/status` | `online`, or `offline` as the last will. `offline` covers a clean stop, a crash and a lost connection. |
| `<topic>/active`, `<topic>/playing` | `1` or `0`, on change and on connect. |
| `<topic>/play_start` | A play session begins. The totals below start again from 0. |
| `<topic>/stream_type` | `Classic`, `Realtime`, `Buffered`, or `AirPlay` from a build without AirPlay 2. |
| `<topic>/receiver_statistics` | `missing/too_late/retries`, totals for the play session. |
| `<topic>/player_statistics` | `sync_error/corrections/dac_queue/input_buffer/underruns/resyncs`, sent just after the above. |

Example of `player_statistics`: `-0.41/22.7/195.7/1548.5/0/0`.

| Item | Unit | Over |
|---|---|---|
| `sync_error` | ms, positive is late, or `n/a` | average since the previous message |
| `corrections` | ppm, inserted plus deleted | since the previous message |
| `dac_queue` | ms, or `n/a` | lowest since the previous message |
| `input_buffer` | ms | lowest since the previous message |
| `underruns`, `resyncs` | count | total for the play session |

With `publish_raw` on, the service also reads:

| Topic | Payload |
|---|---|
| `<topic>/ssnc/sdsc` | Source format, e.g. `ALAC/44100/S16_LE/2`. |
| `<topic>/ssnc/odsc` | Output format, e.g. `44100/S32_LE/2`. |
| `<topic>/ssnc/abrt` | `bytes/frames/rate` of compressed audio since the last reset, for the input bitrate. |

## Rules

- **Faults** are the increases of `missing`, `underruns` and `resyncs`. The first message of a play session is only the baseline. A total that goes down means a new play session.
- **Interval**: the median time between the last few messages of uninterrupted play. STALLED is 3 intervals without one, so it needs two messages first.
- **DOWN** is `offline`. The builds can't be compared here: this one doesn't say if it was a clean stop, and a failure must not pass for one.

## Telling the builds apart

Either build can replace the other while the service runs, and the retained topics of the one that left stay on the broker. So live messages decide:

| Observation | Build |
|---|---|
| `online` followed by `instance` | counters |
| `online` with no `instance` within 3 s | summary |
| live `session_source` or `stats`, or status `lost` | counters |
| live `player_statistics` | summary |

When the service starts, retained topics give a first guess. If both `instance` and `player_statistics` are there, it shows the state but no version, clock or device until a live message decides.

A retained `instance` is ignored when it belongs to a player that stopped cleanly or that a summary build has replaced.
