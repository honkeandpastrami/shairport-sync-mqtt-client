#!/usr/bin/env bash
# sample-player.sh: pretend to be Shairport Sync playing a track, for
# developing and checking the page without a real receiver.
#
#   dev/sample-player.sh [stall]
#
# Publishes the topics of docs/player-topics.md, with statistics every 2 s.
# With `stall`, statistics stop after 10 s, so the service reports STALLED.
# Ctrl-C publishes `offline` (DOWN). Needs mosquitto_pub. MQTT_HOST (localhost)
# and MQTT_TOPIC (shairport) pick the broker and topic.

set -euo pipefail

host=${MQTT_HOST:-localhost}
topic=${MQTT_TOPIC:-shairport}

retain() { mosquitto_pub -h "$host" -q 1 -r -t "$topic/$1" -m "$2"; }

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
    if [ "${1:-}" != stall ] || [ "$n" -le 5 ]; then
        # Wobble the levels and the byte count so tiles show low/high ranges.
        retain ssnc/abrt "$((n * 176400 + n % 3 * 20000))/$((n * 88200))/44100"
        retain receiver_statistics 0/0/0
        retain player_statistics "-0.4$((n % 5))/11.$((n % 4))/$((109 + n % 4 * 7)).0/$((1600 + n % 3 * 40)).0/0/0"
    fi
    sleep 2
done
