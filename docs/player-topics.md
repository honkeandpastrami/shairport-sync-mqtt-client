# Topics read from Shairport Sync

What this service reads from Shairport Sync, as published by [this build](https://github.com/hgonzale/shairport-sync/pull/3). [deployment.md](deployment.md#shairport-sync) has the settings it needs.

## State and track

| Topic | Payload |
|---|---|
| `<topic>/status` | `online` or `offline` |
| `<topic>/active`, `<topic>/playing` | `1` or `0` |
| `<topic>/stream_type` | `Classic`, `Realtime`, `Buffered`, or `AirPlay` from a build without AirPlay 2 |
| `<topic>/ssnc/sdsc` | Source format, e.g. `ALAC/44100/S16_LE/2`. Needs `publish_raw`. |
| `<topic>/ssnc/odsc` | Output format, e.g. `44100/S32_LE/2`. Needs `publish_raw`. |
| `<topic>/title`, `artist`, `album`, `client_name`, `volume`, `cover` | What is playing |

## Statistics

| Topic | Payload |
|---|---|
| `<topic>/play_start` | A play session begins. The totals below start again from 0. |
| `<topic>/receiver_statistics` | `missing/too_late/retries`, totals for the play session |
| `<topic>/player_statistics` | `sync_error/corrections/dac_queue/input_buffer/underruns/resyncs`, sent just after the above |
| `<topic>/ssnc/abrt` | `bytes/frames/rate` of compressed audio since the last reset. Needs `publish_raw`. |

Example of `player_statistics`: `-0.41/22.7/195.7/1548.5/0/0`.

| Item | Unit | Over |
|---|---|---|
| `sync_error` | ms, positive is late, or `n/a` | average since the previous message |
| `corrections` | ppm, inserted plus deleted | since the previous message |
| `dac_queue` | ms, or `n/a` | lowest since the previous message |
| `input_buffer` | ms | lowest since the previous message |
| `underruns`, `resyncs` | count | total for the play session |

## Rules

- **Figures** cover the time between two `player_statistics` messages. The first message of a play session is only the baseline.
- **Dropouts** are the increases of `missing`, `underruns` and `resyncs` since the previous message.
- **DOWN** is `offline`. Shairport Sync doesn't tell a clean stop from a crash or a lost connection, so the service doesn't either.
- **Interval** is the median time between the last few statistics during uninterrupted play. It is measured again when the player connects.
- **STALLED** is 3 intervals without statistics while playing. It needs three messages in a row first.
- **Retained** statistics are ignored, and so is a retained `playing` of an offline player.
