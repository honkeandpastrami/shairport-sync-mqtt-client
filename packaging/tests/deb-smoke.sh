#!/bin/sh
# deb-smoke.sh: install a built package on a Debian release and check it works.
#
#   packaging/tests/deb-smoke.sh DEB bookworm|trixie [VERSION]
#
# Installs the package with dpkg, checks its files and version, runs the
# service until /healthz answers 200, then purges it. The package has no
# dependencies, so the container needs no apt: the broker runs in a separate
# container (eclipse-mosquitto, native), and both share the host's network.
# That keeps the slow part, apt under qemu, out of the Arm tests.
# On an x86 machine, the Arm packages need qemu-user registered with binfmt_misc.
# Uses ports 1883 and 8497 on the host.
# Uses docker unless CONTAINER is set (e.g. CONTAINER=podman).

set -eu

deb=$(realpath "$1")
release=$2
version=${3:-}
run=${CONTAINER:-docker}
case $deb in
    *_amd64.deb) platform=linux/amd64 ;;
    *_arm64.deb) platform=linux/arm64 ;;
    *_armhf.deb) platform=linux/arm/v7 ;;
    *) echo "not an amd64, arm64 or armhf package: $deb" >&2; exit 2 ;;
esac

broker=$($run run -d --rm --network host docker.io/library/eclipse-mosquitto:2)
trap '$run stop -t 1 "$broker" > /dev/null' EXIT

# shellcheck disable=SC2016 # the script runs in the container
$run run --rm --network host --platform "$platform" -e VERSION="$version" \
    -v "$deb:/tmp/$(basename "$deb"):ro" "docker.io/library/debian:$release" bash -euc '
    dpkg -i /tmp/*.deb
    name=shairport-sync-mqtt-client
    test -x /usr/bin/$name
    test -f /usr/lib/systemd/system/$name.service || test -f /lib/systemd/system/$name.service
    dpkg-query -W -f "\${Conffiles}\n" $name | grep -q " /etc/$name/config.toml "
    $name --version
    if [ -n "$VERSION" ]; then
        test "$(dpkg-query -W -f "\${Version}" $name)" = "$VERSION"
        test "$($name --version)" = "$name $VERSION"
    fi

    # No curl in the image: ask with bash'"'"'s /dev/tcp.
    healthz() {
        exec 3<> /dev/tcp/127.0.0.1/8497 || return 1
        printf "GET /airplay/healthz HTTP/1.0\r\nHost: localhost\r\n\r\n" >&3
        read -r status <&3
        exec 3<&-
        case $status in "HTTP/1."?" 200 "*) ;; *) return 1 ;; esac
    }
    printf "[events]\npath = \"/tmp/events.jsonl\"\n" > /tmp/config.toml
    $name serve --config /tmp/config.toml &
    for _ in $(seq 60); do
        if healthz 2> /dev/null; then
            ok=1
            break
        fi
        sleep 1
    done
    kill $!
    test "${ok:-}" = 1

    dpkg --purge $name
    test ! -e /usr/bin/$name
'
