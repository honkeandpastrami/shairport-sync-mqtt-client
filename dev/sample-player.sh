#!/usr/bin/env bash
# sample-player.sh: pretend to be Shairport Sync playing a track, for
# developing and checking the page without a real receiver.
#
#   dev/sample-player.sh [stall | summary]
#
# Publishes the retained topics of docs/MQTT-RECEIVER.md, then a stats message
# every 2 s. With `stall`, it stops sending stats after 10 s, so the service
# reports STALLED. With `summary`, it is the build in docs/MQTT-SUMMARY.md
# instead, whose `offline` shows as DOWN. Ctrl-C publishes `offline` (STOPPED). Needs mosquitto_pub;
# MQTT_HOST (localhost) and MQTT_TOPIC (shairport) pick the broker and topic.

set -euo pipefail

host=${MQTT_HOST:-localhost}
topic=${MQTT_TOPIC:-shairport}
session=9f1c2a7be04d5531

pub() { mosquitto_pub -h "$host" -q 1 "$@"; }
retain() { pub -r -t "$topic/$1" -m "$2"; }

if [ "${1:-}" = summary ]; then
    trap 'retain playing 0; retain status offline; exit 0' INT TERM
    retain active 1
    retain status online
    retain play_start --
    retain playing 1
    retain stream_type Classic
    retain ssnc/sdsc ALAC/44100/S16_LE/2
    retain ssnc/odsc 44100/S32_LE/2
    retain title "Sample Track"
    retain artist "Sample Artist"
    retain album "Sample Album"
    retain client_name "Test iPhone"
    n=0
    while :; do
        n=$((n + 1))
        retain ssnc/abrt "$((n * 176400 + n % 3 * 20000))/$((n * 88200))/44100"
        retain receiver_statistics 0/0/0
        retain player_statistics "-0.4$((n % 5))/11.$((n % 4))/$((109 + n % 4 * 7)).0/$((1600 + n % 3 * 40)).0/0/0"
        sleep 2
    done
fi

retain status online
retain instance "{\"v\":1,\"instance\":\"$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')\",\"pid\":1234,\"start_time\":$(date +%s),\"version\":\"5.8.3\",\"backend\":\"alsa\",\"stats_interval\":2}"
retain session_source "$session/Classic/ALAC/44100/S16_LE/2"
retain session_output "$session/44100/S32_LE/2"
retain device_state playing
retain active 1
retain playing 1
retain title "Sample Track"
retain artist "Sample Artist"
retain album "Sample Album"
retain client_name "Test iPhone"
trap 'retain playing 0; retain status offline; exit 0' INT TERM

seq=0
while :; do
    seq=$((seq + 1))
    frames=$((seq * 88200))
    # Wobble the gauges and the byte count so tiles show low/high ranges.
    queue=$((4800 + seq % 4 * 300))
    bytes=$((frames * 2 + seq % 3 * 20000))
    packets=$((210 + seq % 3 * 10))
    us=$((seq * 2000000))
    if [ "${1:-}" != stall ] || [ "$seq" -le 5 ]; then
        retain stats "{\"v\":1,\"session\":\"$session\",\"seq\":$seq,\"t_us\":$us,
\"input\":{\"rx_frames\":$frames,\"rx_bytes\":$bytes,\"missing_packets\":0,\"late_packets\":0,\"too_late_packets\":0,\"resend_requests\":0,\"buffer_packets\":$packets,\"ap2_buffer_bytes\":null},
\"processing\":{\"sync_samples\":$((seq * 250)),\"sync_error_sum\":$((seq * -60)),\"sync_window_sum_us\":$((seq * 100000)),\"frames_inserted\":0,\"frames_deleted\":$seq,\"resyncs\":0,\"late_frame_drops\":0,\"silence_frames\":0,\"sync_error_frames\":-1},
\"output\":{\"frames_sent\":$frames,\"dac_frames\":$((frames - queue)),\"dac_raw_us\":$us,\"dac_corrected_us\":$us,\"output_breaks\":0,\"dac_queue_frames\":$queue}}"
    fi
    sleep 2
done
