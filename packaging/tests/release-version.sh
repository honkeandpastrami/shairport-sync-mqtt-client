#!/usr/bin/env bash
# release-version.sh: packaging/release-version on a scratch repository, with a
# stand-in for `gh` that answers each commit's pull request author and labels
# from $LABELS_DIR/<commit>.
#
#   packaging/tests/release-version.sh

set -euo pipefail

here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/repo/packaging" "$work/bin" "$work/labels"
cp "$here/packaging/release-version" "$work/repo/packaging/"
cat > "$work/bin/gh" << 'GH'
#!/usr/bin/env bash
# gh api repos/<repo>/commits/<commit>/pulls --jq ...: the author, then one label per line.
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
    printf '%s\n' "${author:-someone}" "$@" > "$LABELS_DIR/$(git rev-parse HEAD)"
}
expect() {
    got=$(packaging/release-version)
    [ "$got" = "$1" ] || { echo "expected $1, got $got"; exit 1; }
}

author='dependabot[bot]' merge release:minor
expect 0.0.1                   # no release yet: from 0.0.0, dependabot still a patch
merge
expect 0.1.0                   # no label: minor
git tag -a v0.1.0 -m v0.1.0
expect 0.1.0                   # already tagged: the same version again
merge release:patch
expect 0.1.1
merge release:major release:patch
expect 1.0.0                   # the largest bump since the last release
git tag -a v1.0.0 -m v1.0.0
author='dependabot[bot]' merge release:major dependencies
expect 1.0.1                   # dependabot: always a patch, whatever its labels
author='dependabot[bot]' merge release:minor
expect 1.0.1
author='dependabot[bot]' merge
expect 1.0.1
merge
expect 1.1.0                   # anyone else's pull request still counts
git tag -a v1.1.0 -m v1.1.0
merge release:minor release:patch
expect 1.2.0                   # release:minor beats release:patch
echo "release-version: ok"
