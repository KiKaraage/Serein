# Vendored Rune for Serein

Source: `anomalyco/rune` at `a817ed3c46eb1dd930d62928e90cc3eb87308d60`
("perf(hot,cli): single-frame HotViewSlot runtime dispatch, unfocused
urgent bypass, and opt-in shared dylib foundation (#7226)"), MIT.
Vendored 2026-12-13; rev-bumped 2026-12-14 (6310d1424, journal J19) and
again at journal J22 (139 upstream commits) for the parallel Rune UI port
(`docs/rune-ui-rfc.md` §3, §12); see that RFC for the decision record.

This tree is **not** a `cargo package` snapshot like `vendor/egui`. Upstream
Rune publishes no crates, so the vendored tree is a filtered copy of the
upstream git checkout at the pinned revision:

- `crates/` holds the dependency closure of `rune`, `rune-edit`, and
  `rune-kit-core` (with its `markdown` feature) at that revision — 23 crates
  (`rune-speech` joined the closure upstream between be0b669b and 6310d14).
  Upstream crates outside the closure (`rune-cli`, `rune-embed`, `rune-fx`,
  `rune-i18n`, `rune-kit`, `rune-knobs`, `rune-light`, `rune-mac`,
  `rune-notify`, `rune-perf`, `rune-perf-monitor`, `rune-psychoscript`,
  `rune-ref`, `rune-register`), plus upstream `examples/`, `themes/`, `www/`,
  `tools/`, `demo/`, `site/`, `ios/`, `perf/`, `research/`, and `scripts/`,
  are not vendored. Add a crate here when the port needs it, and record it in
  the RFC journal.
- `vendor/` holds upstream's own patched fork crates (`wgpu`, `winit`,
  `wgpu-hal`, `naga`, `sctk-adwaita`, `parley_engine`, each with its
  upstream `.patch` file alongside unmodified; `wgpu` is the sixth fork,
  vendored since journal J22, with `wgpu = { path = "vendor/wgpu" }` in
  the root `[patch.crates-io]` and `"vendor/wgpu"` in the workspace
  `exclude`) and the renamed patched AccessKit adapters
  (`accesskit_unix`, `accesskit_windows`, `accesskit_macos`,
  `accesskit_atspi_common`) plus `tiny-skia-path`. These are upstream files,
  copied as-is.
- The root `Cargo.toml` is a new vendored-workspace manifest derived from
  upstream's root manifest: same `[workspace.dependencies]` external pins and
  `[workspace.lints]`, workspace members limited to the vendored crates, and
  the six fork crates wired as `[patch.crates-io]` path entries pointing at
  `vendor/` inside this tree (upstream documents that apps must patch these
  because a dependency's `[patch]` does not apply). Upstream `rust-toolchain.toml`
  (1.99.1) is not vendored; Serein builds with its pinned 1.100.1 toolchain
  (upstream `be0b669b8` was verified to compile clean under 1.100.1 before
  vendoring).
- Serein edits inside this tree are limited to the root manifest above, one
  removal in `crates/rune-kit-core/Cargo.toml` (its `[dev-dependencies]`
  entry on `rune-theme-opencode`, upstream's `themes/opencode` crate, not
  vendored), and the de-workspacing rewrite below (journal J8); no library
  code changed. Any further local patch to vendored `rune-edit`/`rune-text`
  (or elsewhere) must be minimal, named here, and recorded in the RFC
  journal with the proven failing case (RFC §1 decision 22).

### De-workspacing (journal J8, owner-approved option b)

All 22 vendored crate manifests were rewritten to remove workspace
inheritance: `edition.workspace`/`license.workspace` became literals
(`"2024"`/`"MIT"`; `rune-highlights` kept its own `"MIT AND Apache-2.0"`),
every `dep = { workspace = true, ... }` became the explicit spec from the
vendored root's `[workspace.dependencies]` merged with the crate's local
extras (internal crates rewritten to relative `../<crate>` paths), and
`[lints] workspace = true` blocks were dropped. No other manifest content
changed. Reason: Cargo merges all workspaces in one dependency graph, so
the shipped crates could not be depended on alongside vendored crates
whose `workspace = true` resolved against the shipped root (journal J6,
proven failing case). The vendored root `Cargo.toml` is retained for
standalone builds of this tree and as the patch/workspace table for
consumers that build vendored crates directly; its
`[workspace.dependencies]` no longer feeds the crates. To bump the
revision, re-copy upstream manifests and re-run the de-workspace rewrite
(all `workspace = true` hits must be back to zero afterwards; two
multi-line `web-sys` tables in `rune-kit-core`/`rune-text` need the manual
fix applied in J8).

To bump the vendored revision: re-copy the closure crates and `vendor/`
trees from the new upstream checkout, refresh the root manifest's external
pins, re-run the spike harnesses in `tools/rune-spikes`, and update this file
and the RFC journal.
