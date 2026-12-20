#!/bin/sh
# deb-smoke.sh: install a built package on a Debian release and check it works.
#
#   packaging/tests/deb-smoke.sh DEB bookworm|trixie [VERSION]
#
# Installs the package with apt next to mosquitto, checks its files and
# version, runs the service against that broker until /healthz answers 200,
# then purges it. An armhf package needs qemu-user registered with binfmt_misc.
# Uses docker unless CONTAINER is set (e.g. CONTAINER=podman).

set -eu

deb=$(realpath "$1")
release=$2
version=${3:-}
run=${CONTAINER:-docker}
case $deb in
    *_amd64.deb) platform=linux/amd64 ;;
    *_armhf.deb) platform=linux/arm/v7 ;;
    *) echo "not an amd64 or armhf package: $deb" >&2; exit 2 ;;
esac

# shellcheck disable=SC2016 # the script runs in the container
$run run --rm --platform "$platform" -e VERSION="$version" \
    -v "$deb:/tmp/$(basename "$deb"):ro" "docker.io/library/debian:$release" sh -euc '
    apt-get update -q
    apt-get install -yq --no-install-recommends curl mosquitto /tmp/*.deb
    name=shairport-sync-mqtt-client
    test -x /usr/bin/$name
    test -f /usr/lib/systemd/system/$name.service || test -f /lib/systemd/system/$name.service
    dpkg-query -W -f "\${Conffiles}\n" $name | grep -q " /etc/$name/config.toml "
    $name --version
    if [ -n "$VERSION" ]; then
        test "$(dpkg-query -W -f "\${Version}" $name)" = "$VERSION"
        test "$($name --version)" = "$name $VERSION"
    fi

    mosquitto -d
    printf "[events]\npath = \"/tmp/events.jsonl\"\n" > /tmp/config.toml
    $name serve --config /tmp/config.toml &
    for _ in $(seq 60); do
        if curl -fsS http://127.0.0.1:8088/airplay/healthz; then
            ok=1
            break
        fi
        sleep 1
    done
    kill $!
    test "${ok:-}" = 1

    apt-get purge -yq $name
    test ! -e /usr/bin/$name
'
