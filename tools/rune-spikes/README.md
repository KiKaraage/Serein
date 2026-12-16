# Rune spikes

Headless spike harnesses for `docs/rune-ui-rfc.md` §11. They are **not** part of the shipped workspace, and they assert behaviour only (no window, GPU, network, or account) per the repo's synthetic-fixture policy.

Run from the repo root:

```sh
cargo run --manifest-path tools/rune-spikes/Cargo.toml --bin composer_pills
cargo run --manifest-path tools/rune-spikes/Cargo.toml --bin timeline_virtual
cargo run --manifest-path tools/rune-spikes/Cargo.toml --bin narrow_mode
```

The Rune crates are git dependencies pinned to `8da48832ac1b05584ce58d46d963120a4530b344` (anomalyco/opencode's exact dev pin; `docs/rune-ui-rfc.md` §3, §12 and journal J26). Bump all three Rune lines together with `tools/rune-shell` at milestone boundaries, roughly every day or two. Upstream retired its patched fork crates at this rev, so no `[patch.crates-io]` entries are needed. Each binary prints `PASS`/`FAIL` per case and exits non-zero on the first failure; its header states the kill criterion it tests.

Spikes 4–6 (`inline_images`, `discord_markdown`, `hover_toolbar`) need `rune-kit-core` with the `markdown` feature; expect a longer first build (kit-core is the largest Rune crate). All six binaries are headless; the `hover_toolbar` harness honours the runtime's exit-transition semantics (a removed toolbar stays mounted as `exiting` until it settles).
