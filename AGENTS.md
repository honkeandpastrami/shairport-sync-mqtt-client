# Agent guidelines

Read [docs/development.md](docs/development.md) for the layout, commands, CI and releases. [docs/player-topics.md](docs/player-topics.md) is the contract with Shairport Sync, and [docs/MQTT-RECEIVER.md](docs/MQTT-RECEIVER.md) specifies the topics of its counters build: when they and the code disagree, they win; flag the conflict instead of guessing. "spec §N" in code comments refers to the original design spec, which is not in the repo.

## Hard rules

- No real hostnames, domains, machine names or people's names anywhere: code, tests, fixtures, docs, commits. Use `example.com` and made-up names.
- Never log the MQTT password or anything read from the credential.
- Do only what was asked. A new dependency, config key, topic or route needs a reason stated in the PR.
- Never put a version in the repo; it comes from the tag.

## Code

- The engine never reads a clock or does I/O; time is passed in. State lives only in the engine task: no locks, no shared mutable state.
- Bad MQTT payloads are logged and dropped. Nothing parsed from the network may panic.
- `cargo fmt`, and clippy with `-D warnings`, clean.

## Tests

- Every behaviour change comes with a test that fails without the change.
- Unit tests live in a `tests.rs` beside their module, never inline: `foo.rs` declares `#[cfg(test)] mod tests;` and the tests go in `foo/tests.rs` (`mod.rs` uses the sibling `tests.rs`). Code scanning skips these files through `.github/codeql.yml`, and `just check` fails on an inline `mod tests {`.
- Engine behaviour is tested by feeding the `Engine` messages and ticks on an injected clock, as in `src/engine/tests.rs`. Payload fixtures come from the examples in those two documents. Scenarios run with both builds of the player.
- Rendering is tested on the zone HTML: the expected text is present, and nothing forbidden (see UX) is.
- Never skip, ignore or loosen a test to get green; fix the cause.
- Run `just check` before every push. Changes under `packaging/`, `Cargo.toml`'s `[package.metadata.deb]` or the workflows also need `just deb-smoke` on both architectures.

## CI

- `gate` is the only required check. A new job must be added to its `needs`.
- Pin every action to a full commit hash with the version in a comment.
- Logic lives in `just` recipes and `packaging/` scripts that run the same locally; workflows call them instead of inlining steps. Add new shell scripts to the shellcheck line in the `justfile`.
- A red job gets a root cause, not a re-run.

## UX

- The page is the same whichever build of Shairport Sync runs. Show only what both can provide.
- The page is a pure renderer. Keep it fast, snappy and simple: htmx and its SSE extension, from jsDelivr, pinned with integrity hashes, and small hand-written JavaScript only for what the server can't do, such as `assets/connection.js` and `assets/sw.js` when it is unreachable. State, logic and time strings ("3 min ago") are computed on the server.
- Every kind of information has a fixed place, the same in every state; a state change only changes content and accent colour.
- Never truncate text (no ellipsis, no `text-overflow`); wrap it.
- Never show instance ids, session ids, pids or hashes.
- A figure with no value is hidden, never shown as "n/a" or "—". The cover is small by default.
- Dark only, colours from CSS custom properties, 4.5:1 contrast including dimmed content, touch targets of at least 44 px, real `<button>`s with `aria-label`, and `prefers-reduced-motion` respected.
- Check UI changes in a real browser at phone, tablet and laptop widths, with `dev/sample-player.sh` feeding a local broker ([development.md](docs/development.md#run-it-with-sample-data)). Look at the playing, stalled and down states.

## PRs

- One change per PR, labelled `release:major`, `release:minor` or `release:patch`. Its title becomes the release note: short and factual.
- Update `docs/` in the same PR when behaviour, config or packaging changes.
