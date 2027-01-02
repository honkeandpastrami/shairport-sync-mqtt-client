# Developer commands. `just --list` shows them all. CI runs the same recipes.

[private]
default:
    @just --list

# Format, lint and test everything.
check:
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo deny --locked check licenses bans sources
    shellcheck packaging/version packaging/release-type packaging/release-version packaging/tag-release packaging/build-deb packaging/tests/deb-smoke.sh packaging/tests/release-version.sh dev/sample-player.sh
    packaging/tests/release-version.sh
    ! grep -rn --include='*.rs' 'mod tests {' src
    cargo test --locked

# Build the Debian package for one architecture (amd64, arm64 or armhf).
deb arch:
    packaging/build-deb {{arch}}

# Build a package and install and run it on Debian (bookworm or trixie) in a container.
deb-smoke arch release:
    packaging/tests/deb-smoke.sh "$(packaging/build-deb {{arch}})" {{release}} "$(packaging/version)"
