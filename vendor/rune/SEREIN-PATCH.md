# Vendored Rune for Serein

Source: `anomalyco/rune` at `be0b669b885086a0d3000b19c61b16df40f912b8`
("fix(web,input): detect zoom-scaled Chromium mouse-wheel notches for smooth
scrolling (#6584)"), MIT. Vendored 2026-12-13 for the parallel Rune UI port
(`docs/rune-ui-rfc.md` §3, §12); see that RFC for the decision record.

This tree is **not** a `cargo package` snapshot like `vendor/egui`. Upstream
Rune publishes no crates, so the vendored tree is a filtered copy of the
upstream git checkout at the pinned revision:

- `crates/` holds the dependency closure of `rune`, `rune-edit`, and
  `rune-kit-core` (with its `markdown` feature) at that revision — 22 crates.
  Upstream crates outside the closure (`rune-cli`, `rune-embed`, `rune-fx`,
  `rune-i18n`, `rune-kit`, `rune-knobs`, `rune-light`, `rune-mac`,
  `rune-notify`, `rune-perf`, `rune-perf-monitor`, `rune-psychoscript`,
  `rune-ref`, `rune-register`), plus upstream `examples/`, `themes/`, `www/`,
  `tools/`, `demo/`, `site/`, `ios/`, `perf/`, `research/`, and `scripts/`,
  are not vendored. Add a crate here when the port needs it, and record it in
  the RFC journal.
- `vendor/` holds upstream's own patched fork crates (`winit`, `wgpu-hal`,
  `naga`, `sctk-adwaita`, `parley_engine`, each with its upstream `.patch`
  file alongside unmodified) and the renamed patched AccessKit adapters
  (`accesskit_unix`, `accesskit_windows`, `accesskit_macos`,
  `accesskit_atspi_common`) plus `tiny-skia-path`. These are upstream files,
  copied as-is.
- The root `Cargo.toml` is a new vendored-workspace manifest derived from
  upstream's root manifest: same `[workspace.dependencies]` external pins and
  `[workspace.lints]`, workspace members limited to the vendored crates, and
  the five fork crates wired as `[patch.crates-io]` path entries pointing at
  `vendor/` inside this tree (upstream documents that apps must patch these
  because a dependency's `[patch]` does not apply). Upstream `rust-toolchain.toml`
  (1.99.1) is not vendored; Serein builds with its pinned 1.100.1 toolchain
  (upstream `be0b669b8` was verified to compile clean under 1.100.1 before
  vendoring).
- Serein edits inside this tree are limited to the root manifest above and
  one removal in `crates/rune-kit-core/Cargo.toml`: its `[dev-dependencies]`
  entry on `rune-theme-opencode` (upstream's `themes/opencode` crate, not
  vendored) was dropped so dev-dependencies keep resolving; no library code
  changed. Any further local patch to vendored `rune-edit`/`rune-text` (or
  elsewhere) must be minimal, named here, and recorded in the RFC journal
  with the proven failing case (RFC §1 decision 22).

To bump the vendored revision: re-copy the closure crates and `vendor/`
trees from the new upstream checkout, refresh the root manifest's external
pins, re-run the spike harnesses in `tools/rune-spikes`, and update this file
and the RFC journal.
