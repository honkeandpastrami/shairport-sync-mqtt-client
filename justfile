# Developer commands. `just --list` shows them all. CI runs the same recipes.

[private]
default:
    @just --list

# Format, lint and test everything.
check:
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo deny --locked check licenses bans sources
    shellcheck packaging/version packaging/release-version packaging/build-deb packaging/tests/deb-smoke.sh
    cargo test --locked

# Build the Debian package for one architecture (amd64 or armhf).
deb arch:
    packaging/build-deb {{arch}}

# Build the package for one architecture and install it on a Debian release
# (bookworm or trixie) in a container. armhf needs qemu-user with binfmt_misc.
deb-smoke arch release:
    packaging/tests/deb-smoke.sh "$(packaging/build-deb {{arch}})" {{release}} "$(packaging/version)"
