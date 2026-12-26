# Topics read from Shairport Sync

Two Shairport Sync builds publish statistics. This service follows either, and shows the same page for both: the same figures, labels, states and events. There is nothing to configure in the service, and one build can replace the other while it runs.

| Build | Statistics |
|---|---|
| Counters ([PR 1](https://github.com/hgonzale/shairport-sync/pull/1)) | Raw counters. Specified in [MQTT-RECEIVER.md](MQTT-RECEIVER.md). |
| Summary ([PR 3](https://github.com/hgonzale/shairport-sync/pull/3)) | Ready-made figures. Specified here. |

## From both builds

| Topic | Payload |
|---|---|
| `<topic>/status` | `online`, `offline`, or `lost` (counters build only) |
| `<topic>/active`, `<topic>/playing` | `1` or `0` |
| `<topic>/stream_type` | `Classic`, `Realtime`, `Buffered`, or `AirPlay` from a build without AirPlay 2 |
| `<topic>/ssnc/sdsc` | Source format, e.g. `ALAC/44100/S16_LE/2`. Needs `publish_raw`. |
| `<topic>/ssnc/odsc` | Output format, e.g. `44100/S32_LE/2`. Needs `publish_raw`. |
| `<topic>/title`, `artist`, `album`, `client_name`, `volume`, `cover` | What is playing |

## From the counters build

`stats`, `session_source` and `session_output`. The service doesn't use `instance`, `clock_status` and `device_state`, nor the receiver rules in MQTT-RECEIVER.md sections 5.2 and 5.3, because the summary build has no equivalent.

## From the summary build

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

## Figures

Each covers the time between two statistics messages. The first message of a play session is only the baseline.

| Figure | Counters build | Summary build |
|---|---|---|
| Sync error | `sync_error_sum` / `sync_samples` | `sync_error` |
| Corrections | (`frames_inserted` + `frames_deleted`) / `frames_sent` | `corrections` |
| Min DAC queue | the lower of the two `dac_queue_frames` | `dac_queue` |
| Min buffer | the lower of the two `buffer_packets`, at 352 frames per ALAC packet and 1024 per AAC packet | `input_buffer` |
| Input bitrate | `rx_bytes` over `t_us` | `ssnc/abrt` |
| Missing packets | `missing_packets` | `missing` |
| Resyncs | `resyncs` + `late_frame_drops` | `resyncs` |
| Underruns | `output_breaks` | `underruns` |
| Formats | `session_source`, `session_output`, unless `publish_raw` is on | `ssnc/sdsc`, `ssnc/odsc` |

The counters build reads both levels once per message. The summary build checks them with every packet, so it catches shorter dips and its minimums can be lower.

## Rules

- **DOWN** is `offline` or `lost`. The summary build doesn't tell a clean stop from a crash or a lost connection, so the service doesn't either.
- **Interval** is the median time between the last few statistics during uninterrupted play. It is measured again when a player connects.
- **STALLED** is 3 intervals without statistics while playing. It needs three messages in a row first.
- **Leftovers**: a build that is gone leaves retained topics on the broker. Retained statistics are ignored, and so is a retained `playing` of an offline player.
