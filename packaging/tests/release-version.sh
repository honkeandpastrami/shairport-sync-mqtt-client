#!/usr/bin/env bash
# release-version.sh: packaging/release-type, and packaging/release-version on a
# scratch repository, with a stand-in for `gh` that answers each commit's pull
# request (number, author, labels) from $LABELS_DIR/<commit>.
#
#   packaging/tests/release-version.sh

set -euo pipefail

here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

type_is() { # the type, or "error", then the author and labels
    want=$1 && shift
    got=$("$here/packaging/release-type" "$@" 2> /dev/null) || got=error
    [ "$got" = "$want" ] || { echo "expected $want, got $got: $*"; exit 1; }
}
type_is patch someone release:patch documentation
type_is minor someone documentation release:minor
type_is major someone release:major
type_is error someone
type_is error someone documentation
type_is error someone release:minor release:patch
type_is error someone release:other
type_is patch 'dependabot[bot]' dependencies release:patch
type_is error 'dependabot[bot]' release:minor
type_is error 'dependabot[bot]' release:major
type_is error 'dependabot[bot]' dependencies

mkdir -p "$work/repo/packaging" "$work/bin" "$work/labels"
cp "$here/packaging/release-version" "$here/packaging/release-type" "$work/repo/packaging/"
cat > "$work/bin/gh" << 'GH'
#!/usr/bin/env bash
# gh api repos/<repo>/commits/<commit>/pulls --jq ...: the number, the author, then one label per line.
commit=$(basename "$(dirname "$2")")
cat "$LABELS_DIR/$commit" 2> /dev/null || true
GH
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" LABELS_DIR="$work/labels" GITHUB_REPOSITORY=example/shairport-sync-mqtt-client

cd "$work/repo"
git init -q -b main
git config user.name test && git config user.email test@example.com
merge() { # a merged pull request by $author with these labels
    git commit -q --allow-empty -m "pr"
    printf '%s\n' 1 "${author:-someone}" "$@" > "$LABELS_DIR/$(git rev-parse HEAD)"
}
expect() {
    got=$(packaging/release-version)
    [ "$got" = "$1" ] || { echo "expected $1, got $got"; exit 1; }
}

fails() {
    ! got=$(packaging/release-version 2> /dev/null) || { echo "expected an error, got $got"; exit 1; }
}

author='dependabot[bot]' merge release:patch dependencies
expect 0.0.1                   # no release yet: from 0.0.0
merge release:minor
expect 0.1.0
git tag -a v0.1.0 -m v0.1.0
expect 0.1.0                   # already tagged: the same version again
merge release:patch
expect 0.1.1
merge release:minor
expect 0.2.0                   # the largest bump since the last release
merge release:patch
expect 0.2.0
merge release:major
expect 1.0.0
merge release:minor
expect 1.0.0
git tag -a v1.0.0 -m v1.0.0
merge release:patch
git commit -q --allow-empty -m "no pull request"
expect 1.0.1
merge
fails                          # no label
git tag -a v1.0.1 -m v1.0.1
git commit -q --allow-empty -m "no pull request"
fails                          # nothing says what it is
echo "release-version: ok"
