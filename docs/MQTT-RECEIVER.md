# MQTT Status and Statistics

This is the specification for a program that monitors Shairport Sync over MQTT (a "receiver"). It lists the topics Shairport Sync publishes, defines each value, and gives the rules for turning them into a player state and playback statistics.

Shairport Sync publishes states, counters and instantaneous values. The receiver computes rates and averages from the differences between messages.

For MQTT setup, see [MQTT.md](MQTT.md).

## 1. Configuration

```
mqtt =
{
	enabled = "yes";
	hostname = "...";
	topic = "shairport";     // <topic> below
	publish_parsed = "yes";  // active and playing
	publish_retain = "yes";  // required, see section 6
//	stats_interval = 2.0;    // seconds of audio between stats messages, 0.5 to 60.0; 0.0 is off
//	keep_alive = 20;         // seconds, 5 to 3600, see section 3.2
};
```

All other topics in section 2 are published whenever MQTT is enabled.

`stats_interval` does not change the statistics in the log. `instance` publishes its value (section 4.1), which the STALLED rule in section 5.2 needs.

## 2. Topics

| Topic | Payload | Retained | QoS | Published |
|---|---|---|---|---|
| `<topic>/status` | `online`, `offline` or `lost` | `publish_retain` | 1 | section 3 |
| `<topic>/instance` | JSON, section 4.1 | `publish_retain` | 1 | on connect |
| `<topic>/active` | `1` or `0` | `publish_retain` | 0 | on change and on connect |
| `<topic>/playing` | `1` or `0` | `publish_retain` | 0 | on change and on connect |
| `<topic>/session_source` | text, section 4.2 | `publish_retain` | 1 | at session start and on connect |
| `<topic>/session_output` | text, section 4.2 | `publish_retain` | 1 | at session start and on connect |
| `<topic>/clock_status` | text, section 4.3 | `publish_retain` | 1 | on change and on connect |
| `<topic>/device_state` | text, section 4.3 | `publish_retain` | 1 | on change and on connect |
| `<topic>/stats` | JSON, section 4.4 | `publish_retain` | 0 | every `stats_interval` seconds of audio output, and at session end |

"On connect" means every time Shairport Sync connects to the broker, including reconnections.

`active` is the AirPlay session state, see [MQTT.md](MQTT.md#overall-active-states). `playing` is 1 while audio is being played. An AirPlay 2 pause or the end of the queue sets it to 0, and a resume back to 1, without ending the play session.

The last five topics are also sent as `ssnc` metadata, so they appear on the metadata pipe (with `metadata.enabled`) and, with `publish_raw`, at `<topic>/ssnc/<code>`:

| Topic | Code |
|---|---|
| `session_source` | `sesr` |
| `session_output` | `seso` |
| `clock_status` | `clks` |
| `device_state` | `dvst` |
| `stats` | `stat` |

## 3. Status

### 3.1 Values

| Value | Published by | Meaning |
|---|---|---|
| `online` | Shairport Sync, on connect | Running and connected. |
| `offline` | Shairport Sync, on `SIGTERM` or `SIGINT` (e.g. `systemctl stop`) | Stopped as requested. |
| `lost` | The broker, as the MQTT last will | Ended without disconnecting: crash, fatal error, kill, power or network failure. |

Shairport Sync publishes `offline` and disconnects only when asked to stop by a signal. Every other exit, including fatal errors it detects itself, ends without a disconnect, so the broker publishes `lost`. If stopping is interrupted, the result is `lost`, so a failure is never reported as a clean stop.

### 3.2 Timing

| Event | `lost` is published |
|---|---|
| Crash, fatal error, kill | Immediately: the operating system closes the connection. |
| Power or network failure | Within 1.5 × `keep_alive` of the last message from Shairport Sync: 30 s with the default of 20. With `keep_alive = 5`, a cut connection showed `lost` after about 3.5 s. |
| Broker restart | Mosquitto publishes the wills of all clients when it shuts down, so `lost` appears, then `online` when Shairport Sync reconnects. |

After a network failure or a broker restart, Shairport Sync reconnects and publishes `online` with the same instance.

### 3.3 Limits

* A process that hangs while idle keeps its connection alive and stays `online`. While playing, a hang shows as STALLED (section 5.2).
* `status` covers the process and its broker connection, not the audio.

## 4. Data model

### 4.1 `instance`

```json
{"v":1,"instance":"9f1c2a7be04d5531","pid":1234,"start_time":1766059200,"version":"5.8.3-dev-...","backend":"alsa","stats_interval":2}
```

| Field | Type | Meaning |
|---|---|---|
| `v` | uint | Data model version, `1`. |
| `instance` | string | 16 hex digits, random per process. A new value means Shairport Sync restarted. |
| `pid` | uint | Process ID. Can repeat. |
| `start_time` | uint | Start time, Unix seconds, by the player's clock, which may be wrong before NTP sync. |
| `version` | string | Version string. |
| `backend` | string | Output backend, e.g. `alsa`. |
| `stats_interval` | number | `mqtt.stats_interval`: seconds of audio output between `stats` messages, or `0` when statistics are off. |

### 4.2 Sessions: `session_source` and `session_output`

A session is a stretch of playback with one source format and one output format. Its identifier is 16 random hex digits and never repeats, across processes too. `stats`, `session_source` and `session_output` all carry it, so the receiver matches each `stats` message to its formats by identifier, regardless of arrival order.

A new session starts when playback starts, and when the format of the audio reaching the output changes. Format changes happen in AirPlay 2 buffered streams, e.g. ALAC 44100 to AAC 48000. Buffered audio of the old format plays out in the old session.

Both descriptions are sent before the session's first `stats` message. Fields are separated by `/`.

`session_source`: `<session>/<stream type>/<codec>/<rate>/<format>/<channels>`

```
9f1c2a7be04d5531/Classic/ALAC/44100/S16_LE/2
3b8e01d4c2a97f60/Buffered/AAC/48000/F24/5.1
```

| Field | Values |
|---|---|
| stream type | `Classic` (AirPlay 1), `Realtime` or `Buffered` (AirPlay 2) |
| codec | `ALAC`, `AAC` |
| rate | Source frames per second. Compare received FPS with it. |
| format | Source sample format, e.g. `S16_LE`, `S24_LE`, `F24` |
| channels | `2`, `5.1`, `7.1` |

`session_output`: `<session>/<rate>/<format>/<channels>`

```
9f1c2a7be04d5531/44100/S32_LE/2
```

| Field | Values |
|---|---|
| rate | Output frames per second. Converts the frame counts in `stats` to time. |
| format | Output sample format, e.g. `S16_LE`, `S24_3LE`, `S32_LE` |
| channels | Number of output channels |

### 4.3 States: `clock_status` and `device_state`

`clock_status` is the AirPlay 2 timing clock (NQPTP) while an AirPlay 2 session plays. Audio plays only when it is `ok`.

| Value | Meaning |
|---|---|
| `ok` | Clock usable. |
| `not_ready`, `not_valid`, `no_anchor_info`, `no_master`, `not_synchronised`, `data_unavailable`, `unknown` | Clock not usable yet or lost. |
| `service_unavailable` | NQPTP has not run since boot: its shared memory is not set up. |
| `access_error` | NQPTP cannot be read. |
| `version_mismatch` | NQPTP needs updating. |
| empty | No AirPlay 2 session playing. The empty payload deletes the retained value. Classic AirPlay never sets this topic. |

Stopping NQPTP during playback is not detected: Shairport Sync keeps reading the last clock data NQPTP left in shared memory, and the status stays `ok`.

`device_state` is the output device state. The `alsa`, `pipewire`, `pulseaudio`, `sndio` and `coreaudio` backends publish it, from startup.

| Value | Meaning |
|---|---|
| `playing` | Open, playing. |
| `connected` | Open, idle. |
| `disconnected` | Closed, e.g. not needed. |
| `busy` | Another program holds the device. `alsa` only. |

### 4.4 `stats`

A snapshot every `stats_interval` seconds of audio output, plus a final one at session end covering the rest. Inserted silence counts as output, so short gaps in the source don't stop messages. Nothing is sent between play sessions.

```json
{"v":1,"session":"9f1c2a7be04d5531","seq":1530,"t_us":81234567890,
 "input":{"rx_frames":3087000,"rx_bytes":12348000,"missing_packets":2,"late_packets":0,"too_late_packets":0,"resend_requests":3,"buffer_packets":220,"ap2_buffer_bytes":null},
 "processing":{"sync_samples":8771,"sync_error_sum":-2311,"sync_window_sum_us":3508400,"frames_inserted":12,"frames_deleted":31,"resyncs":0,"late_frame_drops":0,"silence_frames":3520,"sync_error_frames":-1},
 "output":{"frames_sent":3090520,"dac_frames":3084960,"dac_raw_us":81234560012,"dac_corrected_us":81234571034,"output_breaks":0,"dac_queue_frames":5560}}
```

Groups: `input` is network to buffer, `processing` is synchronisation and correction, `output` is what the backend receives.

Every field is always present. Any field can be `null` (not available) unless marked "never null".

| Type | JSON |
|---|---|
| uint | integer, 0 or more |
| int | integer |
| string | string |

All values stay far below 2^53, so a JSON parser that uses doubles holds them exactly.

| Kind | Meaning |
|---|---|
| counter | Cumulative from 0 at session start, or process start where marked "(process)". Never decreases. |
| gauge | Value at the time of the snapshot. |
| constant | Fixed for the session. |

#### Envelope

| Field | Type | Kind | Meaning |
|---|---|---|---|
| `v` | uint | constant | Data model version, `1`. Reject unknown versions. Never null. |
| `session` | string | constant | Session identifier, section 4.2. Never null. |
| `seq` | uint | counter (process) | +1 per message. A gap means lost messages. Never null. |
| `t_us` | uint | gauge | Snapshot time, `CLOCK_MONOTONIC_RAW`, microseconds. Differences only. Never null. |

#### `input`

| Field | Type | Kind | Meaning |
|---|---|---|---|
| `rx_frames` | uint | counter | Frames received and decoded, in source frames. |
| `rx_bytes` | uint | counter | Audio bytes received, compressed and encrypted. Classic and Realtime: every packet that arrives, including late and resent ones. Buffered: counted as blocks leave the TCP buffer. |
| `missing_packets` | uint | counter | Packets absent when needed, replaced by silence. Each is an audible dropout. Packets recovered by a resend are not counted. An outage longer than the buffer shows as `resyncs` and `output_breaks` instead. |
| `late_packets` | uint | counter | Packets out of order but in time. Harmless. |
| `too_late_packets` | uint | counter | Packets that arrived after their slot, discarded. Also counted in `missing_packets` unless a resend arrived first. |
| `resend_requests` | uint | counter | Packets requested again. |
| `buffer_packets` | int | gauge | Packets waiting to be played. |
| `ap2_buffer_bytes` | uint | gauge | Bytes in the AirPlay 2 buffered-audio buffer. `null` unless Buffered. |

For Buffered streams, audio arrives over TCP: `late_packets`, `too_late_packets` and `resend_requests` stay near 0, and `ap2_buffer_bytes` is the input health signal.

Input counters advance as audio arrives, while sessions follow the output. When a Buffered stream changes format, the old session's input counters include some audio of the new format.

#### `processing`

| Field | Type | Kind | Meaning |
|---|---|---|---|
| `sync_samples` | uint | counter | Sync measurements, one per block played. Denominator for averages. |
| `sync_error_sum` | int | counter | Sum of sync errors in output frames. Positive is late. Signed, so not used to detect resets. |
| `sync_window_sum_us` | int | counter | Sum of sync windows (spread of recent sync errors), microseconds. |
| `frames_inserted` | uint | counter | Frames added to correct early playback. |
| `frames_deleted` | uint | counter | Frames removed to correct late playback. |
| `resyncs` | uint | counter | Resyncs requested because playback was too far ahead to correct gradually. Audible. |
| `late_frame_drops` | uint | counter | Blocks dropped because playback was too far behind to correct gradually. Audible. |
| `silence_frames` | uint | counter | Silence inserted for missing packets, source timestamp gaps, and to align the first frame of play, also after a resync. Included in `frames_sent`. |
| `sync_error_frames` | int | gauge | Latest sync error, output frames. |

#### `output`

| Field | Type | Kind | Meaning |
|---|---|---|---|
| `frames_sent` | uint | counter | Stream frames sent to the backend, including `silence_frames`. Denominator of the log's PPM. |
| `dac_frames` | uint | counter | Frames played by the device: everything written this session, including device fill silence, minus `dac_queue_frames`. `null` if the backend can't report its delay, and in the first message after a flush or a format change. |
| `dac_raw_us` | uint | gauge | Time `dac_frames` was measured, same clock as `t_us`. |
| `dac_corrected_us` | uint | gauge | Same moment, `CLOCK_MONOTONIC` (NTP disciplined). |
| `output_breaks` | uint | counter (process) | Output underruns. Audible. See below. |
| `dac_queue_frames` | uint | gauge | Frames in the device buffer. Near 0 means close to an underrun. `null` if the backend can't report its delay. |

`output_breaks` by backend:

| Backend | Counts |
|---|---|
| `alsa` | Device underruns and write errors. |
| `pipewire` | Shairport Sync's buffer running empty while playing, and graph cycles that skipped Shairport Sync's stream. |
| `pulseaudio` | Server underflows. |
| `coreaudio` | Shairport Sync's buffer running empty while playing. |
| others | Nothing: `null`. |

## 5. Receiver rules

### 5.1 Statistics

**Formats.** Store `session_source` and `session_output` by session identifier. Use a `stats` message only once its session's descriptions are known: hold or skip it until then. Below, `output_rate` and `source_rate` are the rates from those descriptions.

**Comparable messages.** Messages A (older) and B (newer) are comparable if:

1. they have the same `session`, and
2. B's `seq` is greater than A's.

Otherwise B becomes the new baseline. A gap in `seq` is fine: the window is just longer.

With `d(x) = B.x - A.x`, the log's figures over the window are:

| Figure | Formula |
|---|---|
| Average sync error, ms | `d(sync_error_sum) / d(sync_samples) / output_rate * 1000` |
| Net sync PPM | `(d(frames_inserted) - d(frames_deleted)) / d(frames_sent) * 1e6` |
| All sync PPM | `(d(frames_inserted) + d(frames_deleted)) / d(frames_sent) * 1e6` |
| Average sync window, ms | `d(sync_window_sum_us) / d(sync_samples) / 1000` |
| Output FPS, raw | `d(dac_frames) / d(dac_raw_us) * 1e6`, compare with `output_rate` |
| Output FPS, corrected | `d(dac_frames) / d(dac_corrected_us) * 1e6` |
| Missing, late, too late, resend requests | `d()` of each counter |
| Minimum DAC queue, min and max buffer | min or max of `dac_queue_frames` and `buffer_packets` over the window's messages |

Other figures:

| Figure | Formula |
|---|---|
| Received FPS | `d(rx_frames) / d(t_us) * 1e6`, compare with `source_rate`. Frames actually received, so it drops with loss. The log's Received FPS uses RTP timestamps since session start and doesn't; the two agree without loss. |
| Input bitrate, bit/s | `d(rx_bytes) * 8 / d(t_us) * 1e6` |
| Silence fraction | `d(silence_frames) / d(frames_sent)` |
| Audible faults | `d()` of `missing_packets`, `resyncs`, `late_frame_drops`, `output_breaks` |

Rules:

* Skip a figure if its denominator is 0 or an input is `null`.
* Output FPS: use only if `dac_frames` is non-null in A and B and `d(output_breaks)` is 0. Otherwise B becomes the baseline for output figures.
* Received FPS is valid for Classic and Realtime only. Buffered audio arrives in bursts ahead of time.
* Minimums and maximums come from snapshots and can miss dips shorter than `stats_interval`.
* Precision depends on the window length, not on `stats_interval`.

### 5.2 State

Track per player: whether the receiver is connected to the broker, the latest `status`, `instance`, `active`, `playing`, `clock_status` and `device_state`, and the arrival time of the latest `stats` message by the receiver's clock. Never use `t_us` for age.

First match wins:

| State | Condition |
|---|---|
| UNKNOWN | Receiver not connected to the broker, or no `status` received yet. |
| DOWN | `status` is `lost`. |
| STOPPED | `status` is `offline`. |
| STALLED | `status` is `online`, `playing` is `1`, statistics are enabled, and no `stats` arrived for 3 × `stats_interval` (from `instance`). |
| PLAYING | `status` is `online` and `playing` is `1`. |
| IDLE | `status` is `online`. |

When `status` is not `online`, ignore the other topics: their retained values may predate a failure.

Audio is clean over a window when: state is PLAYING, `clock_status` is `ok` (AirPlay 2), `device_state` is `playing` (if published), volume is not muted (`volume` in [MQTT.md](MQTT.md)), and all audible faults are 0.

### 5.3 Restarts and crashes

| Observation | Meaning |
|---|---|
| New `instance`, last `status` seen was `offline` | Stopped and restarted. |
| New `instance`, any other case | Crash. This holds even if a fast restart overwrote the retained `lost` before the receiver saw it. |
| Same `instance`, `lost` then `online` | Lost connection or broker restart. Shairport Sync did not restart. |

### 5.4 Subscribing

* Subscribe to `<topic>/#`.
* Use QoS 1, a fixed client ID and clean session off, so the broker queues `status` and `instance` changes while the receiver is away.
* Enable broker persistence (`persistence true` in Mosquitto) so retained messages survive a broker restart.

## 6. Retained messages

`publish_retain = "yes"` is required. It applies to every topic, including `status` and the last will. Without it, a receiver sees only what is published after it connects:

* A crash before the receiver connected leaves no `lost`.
* A session that started earlier has no `session_source` or `session_output` to join its `stats` to.

`status`, `instance`, `session_source`, `session_output`, `clock_status` and `device_state` use QoS 1. `active`, `playing` and `stats` use QoS 0. A lost `stats` message only lengthens the next window.
