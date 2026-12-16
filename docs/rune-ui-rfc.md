# RFC: porting Serein from egui to Rune (parallel UI, feature-frozen)

Status: **draft; all big spikes explored, implementation not yet planned**.
§11 lists the spike harnesses and results; §13 records the owner's answers
to the earlier open questions. Nothing in `crates/ui` or `apps/desktop` has
changed yet.

This RFC evaluates replacing Serein's egui/eframe UI with
[Rune](https://github.com/anomalyco/rune) behind a feature-frozen, parallel
implementation. The non-UI crates (`model`, `discord-protocol`, `discord-api`,
`discord-gateway`, `discord-voice`, `client-core`, `local-store`, `platform`) are
not in scope: they are already UI-agnostic and would not change. The scope is
`crates/ui` (~240k lines including `apps/desktop`) replaced by a new Rune UI
crate and a new desktop shell, consuming Rune as a git dependency at a pinned
revision (journal J26).

Labels in this document follow the repo convention: **documented** (stated in
upstream docs), **restricted** (verified in source), **unofficial** (we rely on
behaviour upstream does not promise), and **unverified** (plausible but not yet
proven). Claims about Rune are restricted-source claims from the checkouts at
`~/serein-rune/{rune,opencode-rune,egui}` unless marked otherwise.

## 1. Owner decisions recorded for this RFC

These were settled by the owner before the spikes below and are not relitigated
here:

1. **Motivation:** easier iteration and less fork maintenance; better usage
   efficiency (headless tooling, synthetic fixtures) is a goal, not a side
   effect.
2. **Shape:** feature-frozen parallel UI replacement. The egui UI remains
   shippable until the Rune UI reaches parity; no new features land in either
   UI during the port.
3. **Composer:** Rune's `TextEdit` is expected to carry Serein's composer; every
   spike potential is to be checked case by case (§5).
4. **Timeline/custom paint:** assumed covered by Rune, to be verified (§6).
5. **Media:** adopt `rune-media` where it suits, keep Serein-owned pipelines
   where absolutely needed (§7).
6. **Login webview:** Servo embedding to be evaluated (§8).
7. **i18n:** try `rune-i18n` (§9).
8. **Vendoring (superseded by J26):** the original decision was to vendor
   Rune at a pinned revision (like `vendor/egui`). J26 reversed this: Rune is
   a git dependency at anomalyco/opencode's exact dev pin, bumped at
   milestone boundaries (roughly every day or two), since upstream retired
   its patched fork crates and Serein carried no local library patches.
9. **Packaging:** x86_64 Flatpak first; all existing packaging formats later.
10. **Design:** Discord-like layout with new chrome is acceptable; pixel
    fidelity to the egui UI is not required.
11. **Responsive/mobile (added later):** the Rune UI must implement a
    mobile-compatible responsive layout: usable at narrow widths and on mobile
    Linux OSes (touch, small portrait viewports, no hover). See §10.
12. **Build budget (Q1):** measure first; acceptable while Rune build time
    does not exceed **130% of the egui Serein build time** on the same host
    and profile. Measured 2026-12-12, see §3 (currently **over budget** on
    cold builds — see journal J1).
13. **Image pills are structural (Q2):** custom emoji and game icons inline
    in the editor are a core Discord-client requirement, not a fast follow;
    spiked in §5 (spike 4).
14. **Hover toolbar overlaps (Q3):** overlapping-the-previous-row placement
    is the required Discord UX, not an anchored popover; spiked in §6
    (spike 6).
15. **Login (Q5):** `native_view` hosting where supported, plus the existing
    separate ephemeral GTK login window on Linux, is fine. (Whether
    WebKitGTK currently renders on the login path is a separate, pre-existing
    issue.)
16. **i18n (Q6):** stay on **Fluent**; do not migrate to `rune-i18n`. §9 is
    retained as the evaluated-and-rejected record.
17. **Narrow navigation (Q7):** follow Discord Mobile: at narrow widths the
    server rail + channel list become a page you navigate *back* from the
    chat page (like Settings becoming the main page) — a navigation stack,
    not drawers over columns.
18. **Touch actions (Q8):** long-press plus message-row swipe first
    (`El::on_long_press`, kit `SwipeRow`).
19. **Breakpoint (Q9):** 500px as the narrow breakpoint (owner-set; see §10
    for how this differs from opencode-rune's 768px and what it implies).
20. **Memory target (Q10):** Serein currently uses 100–300 MB; the ideal is
    to consistently go **below 100 MB**, iterated along the way (not a gate).
21. **Extensions (Q11):** port the UI glue; Wasm plugins stay (they are good
    today). `crates/extensions` ports as-is per §9.
22. **Upstream engagement (Q12):** all port iterations stay local on
    `KiKaraage/Serein` branch `rune`; use docs as the journal; patch
    `rune-edit`/`rune-text` locally when needed, reporting upstream to
    anomalyco/rune **only when absolutely needed and proven**.

## 2. Why consider leaving egui at all

Staying on egui is not standing still, and this RFC is not “egui is dead”.
Serein pins egui `41a2b3f6` (0.37 + Nov 30 main); upstream `main` was only 23
commits ahead at the time of writing and has since released 0.38 with real
wins (EmbeddedView, faster mixed-size text, pixel-snapped TextEdit). The cost
of staying is concentrated, not general:

- **The fork.** `vendor/egui/SEREIN-PATCH.md` carries 31 patches (7,468 patch
  lines). Most are small upstream PRs awaiting review, but the stubborn core
  is behaviour we own forever: paint-only frames (0026), managed texture
  updates while hidden (0029), RTL shaping metadata (0007/0021/0022),
  emoji-presentation font routing (0020), glyph-atlas byte budget (0023),
  selection-focus reporting (0030), colour-transfer gamma (0028). Every egui
  bump means rebasing that series; upstream accepts PRs, so the series can
  shrink, but it will not reach zero on any realistic timescale.
- **Text quality workarounds.** egui rasterizes CPU grayscale coverage. Serein
  compensates with `design.rs` machinery (hinting off, subpixel binning,
  dark-mode gamma 0.5 via patch 0028, on-accent twin faces). This is
  permanent, app-owned complexity in the most visible surface of the client.
- **Hand-rolled infrastructure.** Mixed-height virtualization, anchoring,
  jump-to-present, selection-across-virtualization (patch 0024), hover
  toolbars, and shape-scraping test assertions are Serein inventions because
  egui does not provide them.

Against that, egui is eight years old, MIT OR Apache-2.0, has a large example
ecosystem, and moves slowly (~235 commits/90 days, effectively one maintainer
plus contributors). Slow is dependable. Any port must beat that baseline on
the specific costs above, not on novelty.

## 3. What Rune is (restricted-source facts)

- Native GPU-rendered Rust UI framework: wgpu rendering, Taffy layout, Parley
  text shaping, analytic springs. MIT. First commit 2026-10-22; ~6,226
  commits in 90 days, ~97% from two authors (Luke Parker, Kit Langton).
  **Pre-release**: pin a `dev` revision; `dev` is never rewritten. Upstream
  takes no pull requests (“open an issue; our agents usually turn it around”).
- Programming model is retained/declarative: `fn view(s: &S, cx: &mut Cx<S>) -> El`
  builds an element tree; handlers are queued between frames
  (`.on_press(|s: &mut S| …)`); `Tracked`/`Selector`/`region`/`memo` provide
  reactive caching; `Live<T>` binds high-frequency values (scroll offsets,
  audio levels) with zero view commits; `virtual_rows` virtualizes lists with
  per-item height estimates and measured-height caching designed to avoid
  scroll jumps on estimate drift.
- Companion crates that matter here: `rune-edit` (rich text editing: pills,
  bidi display maps, IME bridges, bounded undo, HTML clipboard), `rune-media`
  (audio output/mixer, video, zero-copy `NativeSurface`:
  IOSurface/D3D shared textures/dmabuf, recorder, thumbnails), `rune-kit`
  (themed components matching `@opencode/ui`, not Discord), `rune-i18n`
  (JSON catalogs, CLDR plurals, compile-time keys, reactive locale switching),
  `rune-psychoscript` (sandboxed JS UI plugins), `rune-spell` (platform
  spellcheck; Hunspell on Linux).
- Headless tooling is first-class: `--snap` (PNG), `--tree` (element dump),
  `--script` (scripted input), deterministic virtual clock, `Runtime` unit
  tests that drive pointer/keyboard without a window.
- `opencode-rune` is a full Electron replacement built on Rune, including a
  production virtualized chat timeline (`crates/session-view`, ~11k LOC) and
  a narrow-viewport machine (`features/narrow`, §10). It is a reference, not a
  dependency: its kernel/feature/JS-plugin architecture is opinionated and
  would import OpenCode assumptions.

### Dependency and toolchain facts (measured)

- Older Rune revisions needed five `[patch.crates-io]` entries (`winit`,
  `wgpu-hal`, `naga`, `sctk-adwaita`, `parley_engine`) at the **same git rev**
  as the `rune` dependency, or Cargo silently built duplicate copies. Those
  forks were retired upstream before the J26 pin (`8da48832ac`), so the Rune
  git dependency needs no fork patches. Keep every `anomalyco/rune` line on
  one rev; `cargo vendor --locked` vendors git sources too, so the Flatpak
  offline build still works.
- Rune pins rustc 1.99.1; Serein pins 1.100.1 and the Flatpak manifest asserts
  equality with Serein's pin. Verified externally:
  `cargo check -p hello` at Rune `be0b669b` compiles clean under 1.100.1, so
  the vendored copy can drop its `rust-toolchain.toml` and build with the
  repo toolchain.
- Linux runtime: Rune dlopens `libxkbcommon.so.0` / `libwayland-client.so.0`
  (present in the GNOME Flatpak runtime). Default features pull media, PDF
  preview, SVG, embedded fonts (~1.25 MB), web video; opencode-rune builds
  with `default-features = false, features = ["hunspell", "media"]` as a
  template for trimming.
- Scale: Rune is ~1.4M LOC / 36 crates vs egui ~143k LOC / 17 crates.
- **Build budget (Q1, measured 2026-12-12, same host: 2 cores, 3 GB RAM,
  fresh target dirs):** egui `cargo check -p ui` 3m01s (+ `cargo build -p
  serein` 3m22s); Rune `cargo check` of the tiny `hello` example 6m43s and
  its debug link 18m55s (319 MB binary, 5.8 GB target dir). Even `hello`
  alone exceeds the owner's 130% budget on **cold** builds; warm incremental
  checks are seconds on both sides. The debug-link figure is dominated by
  one host with 3 GB RAM (linking is RAM-bound) and by Rune's default
  features (media/pdf/svg/tooling); it is not a Flatpak-builder prediction.
  Levers before judging: trim features (opencode-rune template), measure
  release+thin-LTO in the builder, and compare *like-for-like* (full Serein
  UI on Rune vs full Serein UI on egui). Until then, Q1 remains open with a
  failing cold-build signal — see journal J1.

## 4. The egui → Rune trade, briefly

| Dimension | egui today | Rune | Verdict |
|---|---|---|---|
| Programming model | Immediate mode; rerun `ui()` per repaint; own caches and repaint-discipline patches | Retained; keyed identity; `Live<T>` zero-commit updates; springs without re-running `view` | Rune wins runtime behaviour; idioms must be relearned; semantic rewrite, not translation |
| Fork/dependency burden | 31 own patches; upstream takes PRs; slow base | No own patches, no fork patches at the J26 rev; pre-release, no PRs, no releases | Converts semantic rebasing into mechanical rev bumps; see §3, J26 |
| Text rendering/editing | CPU grayscale; Serein gamma/RTL/emoji patches | Parley + Windfoil GPU outlines; selectable smoothing; `rune-edit` with pills/bidi/IME/undo | Biggest visible win; biggest spike (§5) |
| Layout/virtualization | Manual placer; fixed-height `show_rows`; Serein hand-rolled the rest | Taffy flex/grid; `virtual_rows` with estimates/sections/append-only; anchored popovers | Better primitives; different footguns; spike (§6) |
| Custom paint | `ui.painter().add(Shape::…)` anywhere | `Shape` ops; `El::effect` + `Compositor` escape hatch | Loses spontaneity for one-offs; wins retained damage |
| Media | CPU RGBA texture uploads; patch 0029 for hidden updates | `Pixels`; zero-copy `NativeSurface` | Wins only if producers emit GPU handles (§7) |
| A11y/i18n | AccessKit (patched narrowly); Fluent, 15 locales, no reactive switching | AccessKit incl. vendored patched adapters; `rune-i18n` reactive, compile-time keys | Slight win both; i18n migration is its own project (§9) |
| Testing/tooling fit | `egui_kittest` + shape-scraping in several Serein tests | Headless `--snap`/`--tree`/`--script`; `Runtime` tests, no window | Clear fit win for Serein's synthetic-fixture policy |
| Longevity | 8 years, crates.io, docs.rs | ~7 weeks of history at writing, git-rev pinning, two-author bus factor | Structural risk, not just age; mitigated by vendoring |

## 5. Spike: composer (case by case)

Serein's composer surface (`crates/ui/src/composer_text.rs`, 1,462 LOC;
`rtl.rs`; `mentions.rs`; patches 0007/0020/0021/0022/0025) exists largely to
fight egui: inline artwork over retained wire text, manual logical↔visual
bidi mapping, deleted-inline selection snapping, link-paste rewriting inside
`TextEdit` events, explicit undo checkpoints.

Each case, checked against `rune-edit` source and its tests:

| Serein requirement | Rune `TextEdit` | Status |
|---|---|---|
| Mention/channel/game pills: atomic, delete-whole, caret steps over, wire text ≠ display label | `Mark::Pill(id)` with exactly these semantics; `insert_pill`/`replace_with_pill`; `selected_with_pills(\|id\| …)` maps ids back to wire text while `selected()` returns labels. Tests cover adjacent pills, multiline UTF-8, RTL pills (§10 tests replicate) | **Covered (restricted)** |
| Bidi: logical caret/selection, visual pointer, Arabic End→Ctrl+Left bug (egui patch 0021) | Parley bidi levels; `display_map` bidirectional byte-offset mapping; `CaretMotion::Logical/Visual`; `Flow::Ltr/Rtl`, `forced_dir`; direction-key handling | Designed-in; regression replicated in §10 tests; live-keyboard verification still needed |
| Emoji presentation (🆕, ♾️+FE0F) without text-font fallback (patch 0020) | Font fallback routes `is_emoji` runs (U+FE0F / default-emoji) to colour emoji faces; grapheme-aware | **Covered (restricted)** |
| Undo checkpoints for programmatic rewrites (patch 0025) | `amend_text` preserves/coalesces undo through rewrites and IME commits; `undo_group`; bounded undo | **Strictly better** |
| IME composition (CJK), idle IME events non-composing (HEAD commit) | Native IME bridges: macOS `NSTextInputClient`, Windows IMM32, Wayland `zwp_text_input_v3`, Android `InputConnection`, web sliding textarea; `ime.rs` + tests | Covered in source; per-OS live verification still required |
| Inline custom emoji / game icons inside draft (atoms with images) | `El::pill_with_image` / `pill_inline_image` exist on the element side; `Mark::Pill` carries the id, app draws the image | Element-side covered; editor caret/geometry with image pills is the remaining spike (§11 Q2) |
| Link-paste onto selection rewriting to `[label](url)` preserving undo | HTML clipboard import/export exists; the Discord-specific rewrite is app code over `replace_text_recorded`/`amend_text`, bounded by char limit | App-side work, no framework blocker expected |
| `@silent` / `@time` leading-token behaviour, autocomplete interplay | App-layer state machines over the draft string (watch leading text, open dialog, replace range) | Unaffected by framework choice |
| Spellcheck | `rune-spell` (Hunspell Linux); Serein already ships `spellbook` and `spelling.rs` | Either; keeping Serein's avoids a second stack |

**Catch:** `rune-edit` is 16,667 LOC against egui `text_edit`'s 2,750. The
extra surface is capability we want, but also API we must learn and track
across rev bumps. The kill criterion for the composer spike is precise: if
any case above requires forking `rune-edit`, the port recreates today's
problem in a new place and should stop.

## 6. Spike: timeline, virtualization, custom paint

Serein timeline requirements (`crates/ui/src/timeline.rs`, 12.4k LOC) checked
against Rune primitives and opencode-rune's proven `session-view`:

- **Mixed-height rows with anchor preservation.** `virtual_rows(count,
  estimated_row_height, …)` plus per-item `El::virtual_row_estimates`:
  measured heights win forever; estimate drift never clears a measured row —
  the exact anti-scroll-jump property Serein's estimator tests assert.
  `virtual_rows_append_only` + `virtual_rows_version` gives the fast path for
  appends and the explicit version bump for prepends/edits/deletes (Discord
  history pagination).
- **Date dividers / section headers.** `virtual_rows` sections with header
  estimates — a designed-for feature, not a workaround.
- **Selection surviving virtualization (today: egui patch 0024).** Rune's
  virtual list has pinned-selection machinery (`Pins::Pinned`, stored source,
  bounded collection stops at 10,000 unbuilt rows / 4 MiB). Covered.
- **Hover toolbar overlapping the row above; context menus.** `anchored*`
  popovers flip/clamp inside the window (`anchored_fit` scrolls long menus);
  kit `context_menu` with nested WAI-ARIA navigation; `paint_order` and
  portals. Placement overlapping the previous row is the one behaviour to
  spike visually (§11 Q3).
- **Custom paint (83 files use `ui.painter()` in Serein).** `Shape` ops
  (fill/stroke/rect/triangles/gradients) are painted over the element fill,
  under text — maps onto Serein's rect/text painting. `El::effect` + a
  `Compositor` is the escape hatch for GPU-shaped work. The painful case is
  gradient *text* (name styles in `name_styles.rs`, today `Shape::Vec`
  layering); expect either `Live` gradient text colour or a small compositor
  pass.
- **Discord markdown rebuild (unavoidable, either way).** Kit markdown is
  CommonMark/GFM: no spoilers, mention/channel pills, `<t:>` timestamps,
  jumbo emoji. Serein's `markdown.rs` (parse + `Formatted`/`FormatCache` +
  spoilers/pills/embeds rendering) must be reimplemented on Rune text layout.
  This is the largest single work item in the port and is framework-shaped,
  not framework-blocked.
- **Growth stacks** (`GrowthSpec`): streaming/appending rows reveal without
  re-layout storms; opencode-rune's timeline builds on these plus
  `virtual_rows_version`.

**Verdict:** covered as primitives; the risk is behavioural (anchoring feel,
toolbar overlap, gradient text), which is why §10 includes a harness rather
than a claim.

## 7. Spike: voice, video, screen share, attachment media

`rune-media` is ~128k LOC: audio output/mixer/devices, video playback,
`NativeSurface` zero-copy surfaces, recorder, thumbnails, frame-clock
synchronization.

Recommended split:

- **Adopt `rune-media` for presentation.** `NativeSurface` for voice tiles,
  screen-share and camera preview; `Pixels` (dynamic RGBA, no view re-run)
  as the universal fallback for CPU frames. Attachment video decode on Linux
  can stay GStreamer (already built in the Flatpak manifest as
  `gst-plugins-good-ximagesrc`) feeding either path; whether dmabuf import
  works inside the Flatpak sandbox is the one open question (§11 Q4).
- **Keep Serein-owned:** Discord voice transport (`discord-voice`), capture
  gateways (camera, PipeWire screen share), DeepFilterNet. Audio *output*:
  running cpal for voice and `rune-media` audio side by side is two stacks to
  bound; default to keeping Serein's cpal path for voice playback unless the
  spike shows otherwise. Media processing stays outside UI rendering and
  audio callbacks per `AGENTS.md` on both stacks.
- **Voice levels** map to `Live<T>` (zero view commits per level change),
  replacing repaint-through-egui meter painting in `voice.rs`.
- Zero-copy only pays if producers emit GPU handles (IOSurface / D3D shared
  texture / dmabuf). If frames arrive as CPU bytes from GStreamer anyway,
  presentation is parity with today — still fine, no loss.

#### Q4 explained: `NativeSurface` vs `Pixels` (which frames, which copies)

Discord voice/screen-share/camera and attachment video all end as *decoded
frames* in some buffer. Presenting a frame means getting it onto the GPU as
a texture the renderer can sample:

- **`Pixels` (CPU path, always available):** the producer writes RGBA bytes
  (`Pixels::set(w, h, bytes)`); Rune keeps a CPU-side atlas and uploads dirty
  rows to the GPU each frame they change. Cost: one CPU→GPU copy per frame
  plus the producer's own decode copy. Simple, works everywhere (Vulkan,
  Metal, software), and bounded by frame size × fps. This is what Serein
  does today with egui textures (plus patch 0029 for hidden updates).
- **`NativeSurface` (zero-copy path):** the producer hands Rune a *GPU-native
  handle* to a frame that already lives in GPU/driver memory — dmabuf fd on
  Linux, `IOSurface`/`CVPixelBuffer` on macOS, D3D12 shared texture on
  Windows — and Rune imports that handle directly (Vulkan external memory /
  Metal texture / D3D shared handle) with **no CPU copy**. Cost: the
  producer must *produce* GPU handles. On Linux that means the decoder must
  emit dmabufs (GStreamer `gbm`/VAAPI/NVDEC paths can; a plain `appsrc` +
  software decode cannot), and inside Flatpak the dmabuf must be importable
  through `/dev/dri` (granted by `--device=dri`) with correct fences —
  hence “unproven in-sandbox”.
- **When it matters:** 1080p30 RGBA is ~25 MB/s of copies per stream; 4K
  attachment playback or a 6-tile voice stage multiplies that. On desktop
  GPUs this is noise; on mobile-Linux iGPUs/software Vulkan it is the
  difference between smooth and janky, and it directly serves the Q10
  <100 MB goal (no double-buffered CPU copies). It does **not** affect
  correctness, only cost — which is why `Pixels` is an acceptable v1 and
  `NativeSurface` is a measured follow-up once a dmabuf-producing decoder
  path exists in-sandbox.

**Verdict:** adopt presentation only; no protocol risk.

## 8. Login webview and Servo

**Servo is the wrong tool.** There is no Servo anywhere in Rune or
opencode-rune, and there is no stable embeddable Servo library API comparable
to `wry` (Servo embedding is a multi-quarter project with a build footprint
that would dwarf Rune's inside the GNOME SDK). It is also unnecessary:
Discord's hosted login needs current-web behaviour — `fetch` interception
(Serein's 39-line `login-handoff.js` wraps `window.fetch` and observes
same-origin `Authorization`), hCaptcha, QR pairing, passkeys/WebAuthn, MFA —
which WebKitGTK already provides and Servo does not guarantee. “Media embed”
is not a browser problem: Serein renders Discord embeds natively.

Current Serein posture (unchanged by framework choice): temporary ephemeral
webviews only (WKWebView / WebView2 / GTK WebKit6), pumped only during auth,
top-frame scripts only, bounded capability + origin + length validation in
Rust, no persistent storage (`docs/authentication.md`).

What Rune offers instead: `native_view` hosting — a real `WKWebView` subview
on macOS, child `HWND` on Windows, X11 child window / Wayland `wl_subsurface`
on Linux — with honest v1 limits: GTK/WebKitGTK opens its own `wl_display`
and is **not** supported inline on Linux; hosts hide when clipped/occluded;
no programmatic Tab entry. For the x64 Flatpak-first scope, keep the current
separate ephemeral GTK window and pump it only during auth alongside Rune's
winit loop (coexistence spike, §11 Q5). Embedded `WKWebView` via
`native_view` is possible later polish on macOS.

## 9. i18n: stay on Fluent (owner decision Q6)

**Decision: stay on Fluent.** `rune-i18n` was evaluated (below, retained as
the record) and rejected for this port: Serein's 15 Fluent catalogs, the
“every English message formats in every catalog” test, and translator
context notes all favour not migrating; Fluent is framework-agnostic and the
Rune UI can call `fluent-templates` exactly as the egui UI does. Revisit
only if reactive locale switching becomes a product requirement.

Serein today: 15 locale folders, `en-US/main.ftl` 5,476 lines / 2,960
messages, Fluent via `fluent-templates`. Usage is shallow: no terms, no
attributes, `{ $name }` interpolation, ~20 plural/select sites. That converts
cleanly, but migration is its own change and must not ride along with the
framework swap:

1. Ship the Rune UI on Fluent first (framework-agnostic; keeps the existing
   “every English message formats in every catalog” test green).
2. Convert FTL → flat JSON per locale (`rune-i18n` codegen): `{ $name }` →
   `{{name}}`, plural selects → CLDR category keys (`base.one`/`base.other`).
   Scripted conversion; ~2,960 keys × 15 locales.
3. Gains: compile-time-checked keys (typo fails the build — stricter than
   today), reactive locale switching via `Tracked` invalidation, ICU4X
   CLDR plural/number/list formatting.
4. Losses to pre-empt: Fluent `# Context:` translator notes have nowhere to
   live in flat JSON (keep them as a JSON sidecar or drop — Q6); `rune-i18n`
   silently falls back to the source locale for missing keys, so the
   completeness test must be re-expressed explicitly or the guarantee
   evaporates; ICU4X data adds build weight on native.

Recommendation (superseded by Q6): ~~try `rune-i18n` after parity~~ — stay on
Fluent; the analysis above stands as the evaluated alternative.

### Extensions SDK weight

Owner asked how to weight extensions compatibility: **2/10 as a decision
driver, 6/10 as scheduled work.** `crates/extensions` (~6,172 LOC: manifest,
capabilities, wasmi plugin runtime, themes, validation) is egui-free and
ports as-is. The cost is the UI glue (~22k LOC in
`crates/ui/src/extension_*.rs` + `apps/desktop/src/extension*.rs`): themes →
Rune theme/Kit palettes, tweaks → style flags, actions/menus → Rune commands
and kit menus. Psychoscript JS plugins are a *different authoring surface*
(hot-reload, 250 ms budgets, 64 MB heap) — a product decision about extension
authors, not a framework consequence; two plugin systems (Wasm + JS) is a
maintenance smell. With a feature-frozen parallel UI, the Rune UI can ship
with extensions gated off initially, which removes even the residual risk
from the critical path.

## 10. Responsive / mobile-compatible layout (owner requirement)

Serein today has **no narrow layout**. The desktop layout is fixed:
72px server rail + 240px channel sidebar (resizable) + conversation + 240px
member list, minimum window 600×520 (relaxed only to fit smaller displays).
At 360px wide the app is simply unusable; there is no breakpoint, no drawer,
no touch-specific behaviour, and hover is assumed everywhere (hover toolbars,
quick reactions on hover, Shift-hover variants).

Mobile Linux (Phosh, postmarketOS-class devices, Librem-like hardware,
small tablets in portrait) adds: portrait viewports ~360×640 CSS px, touch as
primary input, no hover, no right-click, software rendering often, limited
RAM, and platform on-screen keyboards. The requirement is therefore twofold:
(a) narrow windows on desktop, (b) genuinely usable touch layouts on mobile
Linux.

What Rune/opencode-rune already prove:

- **A narrow machine exists and is proven.** opencode-rune's
  `features/narrow` implements a `<768px` breakpoint (plus touch-landscape
  retention below 500px height), conversation edge-to-edge, drawers for tabs
  and “More” panels, 240/200ms slide presence, and scroll-preserving crossing
  effects — built on Rune's `machine` state machines, exactly our idiom.
  We would reimplement the *shape* (Mode/View/Drawer machines) for Discord
  surfaces, not import the crate.
- **Kit shell primitives:** `SplitView` with `PaneState` (dock/peek/closed),
  `SidebarPeek` (edge-peek a closed sidebar over content), `scale_with_width`
  (panes scale/fade as width shrinks), navigation stacks. These map onto:
  server rail → bottom bar or drawer at narrow widths; channel sidebar →
  drawer; member list → overlay sheet.
- **Touch is a first-class pointer kind** (`PointerKind::Touch/Pen/Mouse`,
  `PointerMetrics`, touch-hold, drag, haptics via `Tx::haptic`), and kit ships
  `SwipeRow` (leading/trailing swipe actions, swipe-to-menu) designed for
  rows including virtualized ones — directly applicable to message rows
  (swipe → reply/react) and DM/channel rows.
- **Zoom/scale:** Rune has app zoom (window points over zoom) which the
  narrow machine consumes; Serein's reading zoom (`ctx.zoom_factor()`,
  50–150%) maps onto it.

What Rune does **not** give us, and we must design (Q7–Q9):

- Serein's surface inventory at narrow widths: server rail (collapse to
  leading button opening a drawer, or bottom tab bar?), channel sidebar
  (drawer; categories collapse), timeline (full-width; hover toolbar →
  long-press actions / selection mode), composer (sticky bottom, emoji/sticker
  picker as sheet, autocomplete above keyboard), voice stage (tiles stack),
  settings (single-column stack instead of two-pane), profile popouts
  (full-screen sheets), search (full-screen with filters sheet).
- Hover-dependent affordances must get touch equivalents: quick reactions →
  long-press or swipe; message hover toolbar → long-press menu; unread pills
  and badges stay visual.
- On-screen keyboard behaviour: composer must resize/avoid covered content
  (Wayland text-input/input-method interplay); virtual-list anchoring must
  survive viewport shrinks.
- Minimum sizes: the 600×520 desktop minimum must become mode-dependent
  (narrow mode allows ~320px wide), and window-placement persistence must not
  fight mobile compositors (Phosh controls placement; Wayland already gives
  no global coordinates — `docs/platform-support.md`).

Performance on mobile-class hardware (software GL/Vulkan, 3–4 GB RAM) is an
open measurement, not an assumption: Windfoil GPU text and 128-byte instanced
quads are GPU-friendly, but cold-start and scroll should be measured on real
or emulated low-end targets before claiming mobile support (Q10).

**Recommendation:** design the narrow layout as part of the Rune UI from its
first commit (not retrofitted), modelled on the opencode-rune narrow machine
shape (Mode machine + View machine + navigation presence), with Serein
surfaces substituted. Owner decisions refine the shape (Q7–Q9):

- **Navigation (Q7):** follow Discord Mobile — at narrow widths the server
  rail + channel list become a *page* you go back from the chat page to
  (navigation stack), like Settings becoming the main page. Not drawers over
  columns. Kit's navigation-stack primitives fit this better than
  `SplitView` peeks at phone widths.
- **Touch (Q8):** long-press (`El::on_long_press`, 0.5s default) plus
  message-row swipe (kit `SwipeRow`) from the start.
- **Breakpoint (Q9): 500px.** This is *narrower* than opencode-rune's
  768px: a 600px window (Serein's current desktop minimum is 600×520) stays
  in wide mode. Consequence: between 500–768px we show the full desktop
  columns compressed (sidebar/members must shrink or hide by width steps,
  not by mode), and only below 500px do we switch to the stacked
  page-navigation layout. The `narrow_mode` spike uses 768px because that is
  opencode-rune's constant; changing it to 500px is a one-constant change in
  the replicated machine and does not affect the spike's conclusions, but
  the *intermediate* 500–768px behaviour is new design work (stepped column
  hiding) not covered by the spike.

## 11. Spike tests created with this RFC

Runnable harnesses live in `tools/rune-spikes/` (not part of the shipped
workspace; they depend on the vendored Rune tree once vendoring lands, and on
the upstream checkout until then). They assert the load-bearing assumptions
above **without a display** (workspace rule: synthetic/offline only):

1. `composer_pills` — `TextEdit` pill insert/copy/undo semantics:
   atomic caret stepping, whole-pill delete, `selected_with_pills` wire-text
   mapping, undo coalescing through `amend_text`, RTL pill copy.
2. `timeline_virtual` — `virtual_rows` behaviour via `Runtime` headless
   frames: append-only fast path, version-bump prepend/anchor preservation,
   per-item estimates vs measured heights, section headers (date dividers),
   pinned selection surviving virtualization.
3. `narrow_mode` — breakpoint machine replication (768px / touch-landscape
   500px) + `Runtime` at 360px vs 1120px widths: layout mode correct, no
   zero-height collapse, composer still reachable.
4. `inline_images` — image pills in the editor (`pill_inline_image`) and in
   timeline text (`El::inline_image`, kit `Markdown::emoji`): atomicity,
   wire-text retention, missing-image fallback.
5. `discord_markdown` — Discord featureset inventory on kit Markdown:
   spoilers, mentions, `<t:>` timestamps, `<:name:id>` emoji, jumbo,
   vs expressibility via Serein spans/`inline_image`.
6. `hover_toolbar` — root-mounted `El::anchored(Top)` overlapping toolbar
   inside a virtualized scroll, top-row flip/clamp, exit transition;
   long-press wired on rows.

Each harness states its kill criterion in its header. Failing a kill
criterion is a successful spike result (it tells us to stop or narrow scope).

### Results (run 2026-12-12, x86_64 host, no display, Rune `be0b669b`)

All three harnesses pass. This is **evidence, not proof**: headless
`Runtime` tests exercise layout, hit keys and the editor model without a
window, GPU surface, or live IME — per-OS live verification remains open
(§5, §6).

- `composer_pills`: **PASS** (9/9). Pill wire mapping
  (`hey @sam in #general!` ⇄ `hey <@42> in <#7>!`), caret snapping out of a
  pill interior, whole-pill replacement, adjacent Arabic/Hebrew/Japanese
  pill copy, `amend_text` undo coalescing with no lowercase intermediate,
  emoji clusters (`🆕`, `♾️`) editing whole. No `rune-edit` fork needed for
  these cases; the kill criterion is not triggered. Caveat: the bidi caret
  case is exercised at the model/copy level, not with a live Arabic keyboard
  (the Serein patch-0021 scenario needs a device/VM pass before parity).
- `timeline_virtual`: **PASS** (4/4). 5,000-row mixed-height timeline builds
  40 rows initially (window + overscan only), sticks to the bottom tail on
  load, prepends 60 history rows with the reader row anchored in place,
  and appends building 1 row. This matches the properties Serein asserts in
  `mixed_height_virtualization_visits_only_viewport`; the Discord markdown
  rebuild (§6) is still the cost centre, not virtualization.
- `narrow_mode`: **PASS** (12/12). The 768px / touch-landscape <500px
  machine classifies desktop, phone portrait, phone landscape, short desktop
  windows and tablet correctly; a Serein-shaped shell at 1120px shows
  rail/sidebar/members/composer, and at 360×640 shows no side columns with
  the composer reachable and the conversation at 592pt height (no flex
  collapse). It does **not** prove touch input, IME-avoidance, or on-device
  performance — those are Q8–Q10 (now partly answered, §1/§10).
- `inline_images`: **PASS** (5/5). Editor pills keep wire text
  (`cast <:wave:42> now @game`) while drawing images by id; a pill with no
  registered image keeps its label (chip fallback, no text loss); timeline
  `inline_image` and kit shortcode emoji both mount. Custom emoji/game icons
  are structural (Q2) and are expressible without forking `rune-edit`.
  Caveat: geometry was asserted by element presence/labels, not pixels —
  baseline alignment and line-growth need a visual `--snap` pass.
- `discord_markdown`: **inventory** (expected gaps confirmed). Kit Markdown
  renders GFM core (task list/table present) but Discord syntax degrades to
  literal text: mentions, spoilers, `<t:>` timestamps and `<:name:id>`
  custom emoji are **absent** (kit's emoji hook is `:shortcode:` only).
  Crucially the probe proves the rebuild path: `El::inline_image` over a
  Discord emoji range mounts fine, so a Serein renderer on Rune spans +
  `pill_with_image`/`inline_box` is expressible. Cost centre remains §6:
  reimplementing `markdown.rs` semantics (spoiler scoping, jumbo,
  mention colours, link pills) on Rune text.
- `hover_toolbar`: **PASS** (5/5) after two spike corrections (anchor gap
  sign; `Transition` exit semantics). A root-mounted
  `anchored(row, Top, End)` toolbar paints above its virtual row
  (y=303.75 vs row y=320), flips inside the window at the top row
  (y=64, not off-screen), and unmounts only after its exit transition
  settles (`exiting=true` → gone). Overlapping placement (Q3) is expressible
  without a compositor. Long-press handler compiles/wires on rows;
  gesture timing itself needs a windowed pass.

## 12. Package/build consequences (x64 Flatpak first)

- Consume Rune as a git dependency pinned to `8da48832ac1b05584ce58d46d963120a4530b344`
  (J26), not a tracked source subtree: `cargo vendor --locked` in Flatpak prep
  vendors git sources too, and `build.py`'s `git ls-files` copy no longer needs
  a Rune tree. Keep Serein's 1.100.1 toolchain pin (upstream's 1.99.1 code was
  verified compatible at J4).
- Trim Rune features for Flatpak (opencode-rune's
  `default-features=false, features=["hunspell","media"]` is the template);
  keep WebKitGTK 6.0 + GStreamer modules from the GNOME runtime/SDK as today.
- Later formats (AppImage/deb/rpm, then Windows/macOS) are downstream of the
  same vendored tree; each needs re-validation of platform quirks Serein
  already solved on egui (Windows Intel-Vulkan workaround, DWM corners,
  caption-button hit testing, ad-hoc codesign).

## 13. Owner answers (2026-12-12) and remaining unknowns

- **Q1 build budget:** measure first; ≤130% of egui Serein build time is
  fine. Measured cold builds exceed this on the 3 GB spike host (§3, J1);
  judgement deferred to a like-for-like Flatpak-builder measurement.
- **Q2 composer images:** structural — explore immediately (done, §11 spike 4).
- **Q3 hover toolbar:** overlapping placement is correct (Discord UX);
  spiked (§11 spike 6).
- **Q4 video import:** explained in §7 (`Pixels` copies vs `NativeSurface`
  zero-copy); owner decision pending after explanation.
- **Q5 login:** `native_view` hosting + separate ephemeral GTK window on
  Linux is fine (§8). Pre-existing question whether WebKitGTK renders on
  the current login path is separate.
- **Q6 i18n:** stay on Fluent (§9).
- **Q7 narrow navigation:** Discord Mobile model — rail + channel list as a
  back-navigable page (§10).
- **Q8 touch:** long-press + message swipe first (§10).
- **Q9 breakpoint:** 500px (§10; implies stepped column hiding 500–768px).
- **Q10 memory:** ideal <100 MB consistently (today 100–300 MB); iterate,
  don't gate.
- **Q11 extensions:** port the UI glue; Wasm plugins stay (§9).
- **Q12 upstream:** local-only iterations on `KiKaraage/Serein` branch
  `rune`; docs as journal; local `rune-edit`/`rune-text` patches allowed,
  upstream reports only when absolutely needed and proven.

Remaining unknowns (not owner questions — evidence gaps): like-for-like
release build time/size on the Flatpak builder (Q1); dmabuf import inside
Flatpak (Q4); visual `--snap` geometry for image pills (spike 4 caveat);
windowed gesture/IME passes (spikes 1, 3, 6 caveats); Discord markdown
rebuild estimate (§6).

## 14. Recommendation

Proceed, in this order, honouring the kill criteria in §11:

1. Pin Rune as a git dependency (J26 rev, Serein toolchain) behind the Flatpak
   x64 build; prove a linked `hello`-class binary and `--snap`/`--tree` run in
   the builder environment (Q1 evidence).
2. Composer spike (§5 cases as tests). Kill: any case needs a `rune-edit` fork.
3. Timeline spike (§6) including Discord markdown rebuild estimate. Kill:
   anchoring/toolbar-overlap fights the layout model.
4. Login coexistence spike on Linux (§8). Kill: loop conflicts force a
   sidecar process.
5. Build the parallel Rune UI shell-first with the narrow machine (§10)
   designed in from the first commit; Discord markdown and member/voice
   surfaces follow; `rune-i18n` conversion and extensions glue after parity.

The honest framing: we exchange a small, slow, PR-accepting upstream plus 31
own patches for a fast, pre-release, no-PR upstream plus pinned-rev churn —
and we gain a text editor, virtual list, headless tooling, and a narrow-mode
machine that egui would require us to invent. On this repo's evidence
(composer and timeline primitives are designed-in, not adapted), that trade
is favourable **if** the spikes in §11 pass and the owner accepts Q1/Q12.

## Appendix: port journal (local `rune` branch only, per Q12)

Append-only notes; newest last. No upstream reports filed from this work.

### J1 — 2026-12-12: workspace exclusion + build-budget measurement

- Adding `tools/rune-spikes` broke every shipped cargo command:
  `tools/*` glob in the root workspace picked up the spike crate's own
  `[workspace]`. Fixed with `exclude = ["tools/rune-spikes"]` in the root
  `Cargo.toml` (the only shipped-workspace change in this branch so far).
  Lesson: spike crates must always be excluded or live outside `tools/*`.
- Cold-build measurement (2 cores, 3 GB RAM, fresh target dirs):
  egui `check -p ui` 3m01s; Rune `hello` check 6m43s, debug link 18m55s
  (319 MB binary). Warm incremental checks are ~seconds both sides.
  `hello --snap`/`--tree` verified headless (12 instances, GPU init 1.6s
  cold on this host). Q1 verdict deferred to the Flatpak builder (§3).
- First spike build also proved the five `[patch.crates-io]` fork entries
  are load-bearing for resolution, not ceremony (§3).
### J2 — 2026-12-12: parallelisation rules for implementation

Owner direction: yes, use parallel subagents for implementation lanes
(read-heavy spikes, surface-by-surface UI work, docs/journal), because the
port is long-running. Cargo is the exception: **one cargo build/check/link
at a time on this host.** Reasons, measured this session: 2 cores / 3 GB RAM;
parallel cargo invocations contend for the same `target` lock, thrash RAM
during links (hello debug link alone is a 319 MB binary in a 5.8 GB target
dir), and corrupt timing measurements. Rules:

- Subagents may read, edit disjoint files, and run non-cargo checks in
  parallel. Any `cargo build/check/test/run` goes through a single queue;
  if a build is running, wait — do not start a second.
- Build-budget measurement (Q1) is invalid under parallel load; run it
  alone, with the command/host/profile recorded.
- On a bigger builder (Flatpak CI), revisit: parallel cargo is fine there
  once RAM ≥ link requirements; keep the recorded timings comparable.
### J3 — 2026-12-13: spike 6 windowed pass + Q1 like-for-like cold builds

**Spike 6 driven pass (headless `Runtime`, no display exists on this host;
Xvfb present but unused — the offscreen renderer is the deterministic path):**
pointer-move hover sets the hovered row (row 3 via measured rect); touch
hold fires long-press between 0.49s (no) and 0.55s (yes), matching the 0.5s
default; a 100pt touch drag records `swiped=right` via `drag.dx`. PNG snaps
via `Renderer`+`Offscreen`+`write_png`: hovered frame shows `react`/`reply`
overlapping above message 3 (visually confirmed); the rest-state snap in
the same run came back black — recorded honestly as a snap-harness/settle
question (earlier `hello --snap` repeated reliably), not a framework
finding. 10/10 assertions pass.

**Q1 measurement (serial, same host: 2 cores, 3.8 GB RAM, fresh target
dirs, dev profile, `cargo check`):**

| Build | Cold time | Target dir | Warm recheck |
|---|---|---|---|
| egui `cargo check -p ui` (Serein UI crate) | 3m03s wall / 3m01s cargo | 1.4 GB | 3.6s |
| Rune default features (`hello` example) | 7m47s wall / 7m43s cargo | 1.5 GB | 3.0s |
| Rune trimmed (`default-features=false` + accessibility, dbus, hunspell, media, png, x11) | 6m54s wall / 6m42s cargo | 1.8 GB | 1.0s |

Ratio: Rune cold check is **2.2–2.5×** the egui UI-crate check — over the
owner's 130% budget on this host, *before* any Serein UI code exists on
Rune. Caveats that cut both ways: (a) 3 GB RAM host, link unmeasured here
(check only; earlier debug link of `hello` was 18m55s); (b) egui number is
the `ui` crate with warm registry deps, Rune number is the whole framework
from a bare binary — the honest denominator (full Serein-on-Rune vs full
Serein-on-egui) does not exist yet; (c) feature trimming barely moved the
check time (framework core dominates: rune-text, rune-render, rune-gpu,
rune-kit-core). Warm incremental iteration is at parity (seconds).
Disk note: host at 91% (19 GB free) after target dirs; cleaned up after.
Verdict: **Q1 gate not yet passable on this evidence; re-measure on the
Flatpak builder with the real UI crate before large-scale writing.**

### J4 — 2026-12-13: Rune vendored, spikes repointed green, Q1 gate shell measured

**Vendoring (milestone 1a).** Rune is now vendored under `vendor/rune/`
(tracked-tree copy, not a submodule) at the pinned full SHA
`be0b669b885086a0d3000b19c61b16df40f912b8`: the 22-crate dependency closure
of `rune` + `rune-edit` + `rune-kit-core[markdown]` plus upstream's ten
`vendor/` fork/adapter trees (the five patched forks — `winit`, `wgpu-hal`,
`naga`, `sctk-adwaita`, `parley_engine` — wired as path patches in the new
vendored root manifest, and the patched AccessKit adapters /
`tiny-skia-path` which upstream already path-depends). Upstream
`rust-toolchain.toml` (1.99.1) was not copied; Serein's 1.100.1 pin builds
the tree (verified). Upstream crates outside the closure
(`rune-cli`, `rune-i18n`, `rune-kit`, `rune-psychoscript`, …), `examples/`,
`themes/`, `www/`, and `tools/` were not vendored. Serein edits inside the
tree are confined to the new root `Cargo.toml` and removing
`rune-theme-opencode` from `rune-kit-core`'s dev-dependencies (theme crate
not vendored); provenance and the bump procedure are in
`vendor/rune/SEREIN-PATCH.md`. `tools/rune-spikes` now points at
`vendor/rune/...` (README updated); all six spikes were re-run against the
vendored tree and stay green with identical assertions (composer 9/9,
timeline 4/4, narrow 12/12, inline_images 5/5, discord_markdown inventory
unchanged, hover_toolbar 10/10).

**Gate shell (milestone 1b).** `tools/rune-shell` (standalone workspace,
excluded from the shipped build like the spikes) is the smallest linked
Rune binary: one window/page, trimmed features
(`default-features = false` + accessibility, dbus, hunspell, media, png,
x11 — the opencode-rune template plus png/x11 for headless tooling). It
already encodes the settled responsive rules: 500px narrow breakpoint,
stepped hiding 500–768px (members hide first, sidebar narrows below 640px),
Discord-Mobile page navigation below 500px, azure `#1a72e8`. Verified
headless: 3/3 `Runtime` unit tests, `--tree OUT.json` shows
rail/sidebar/members/conversation/composer at 1120px, `--snap` renders a
PNG (exit 0, 44 instances).

**Q1 measurement (milestone 1c, serial, this host: 2 cores, 3.7 GB RAM,
fresh target dirs, dev profile, toolchain 1.100.1):**

| Build | Cold time | Target dir | Binary |
|---|---|---|---|
| egui `cargo check -p ui` | 2m58s | 1.4 GB | — |
| Rune shell `cargo check` (trimmed) | 6m19s | 1.8 GB | — |
| Rune shell `cargo build` (check + link) | 25m15s | 12 GB (build) | 1.2 GB debug |
| egui `cargo build -p serein` | — (cannot run here) | — | — |

Ratio (cold check): Rune trimmed shell is 2.12× the egui `ui` crate —
still **over the owner's 130% budget** on this host, essentially unchanged
from J3 (feature trimming again barely helps; the framework core
dominates). Warm incremental rechecks are parity (Rune 2.4s, egui 3.1s).
The egui full-binary cold build could not be measured on this host:
`gdk4-sys` needs GTK ≥ 4.10, which exists only inside the GNOME 51 Flatpak
SDK (`~/.local/share/flatpak/runtime/org.gnome.Sdk/.../gtk4.pc`), not on
the host — so no honest linked-binary denominator exists here, and the
25m15s Rune link above (1.2 GB debug binary, ~1.8 GB peak RSS) has no
egui counterpart on this machine. The only other linked T3 environment
(`X230`) is unreachable. Disk: host hit 91% (19 GB free) mid-measurement
with spike/shell target dirs present; cleaned to 35 GB free (82%) after;
≥15 GB free rule held at every stop point.

**Verdict: Q1 gate FAILS on the available evidence** (2.12× cold check vs
the 130% budget, on a RAM-starved 2-core host with no linked egui
denominator and no bigger builder reachable). Per the milestone-1 rule,
mass UI writing stops here pending the owner's decision: accept the
overage, reduce scope (e.g. Flatpak-builder-only measurement on ≥16-core /
≥16 GB hardware), wait for upstream perf, or stay on egui. The vendored
tree, repointed spikes, and gate shell are in place so any of those paths
resumes without redoing 1a/1b.

### J5 — 2026-12-13: Q1 gate accepted by owner; benchmarking means app performance

**Gate decision.** The owner accepts the cold-build overage measured in J4
(Rune cold check 2.12× the egui `ui` crate on the 2-core/3.7 GB host).
Milestone 1 proceeds to implementation. Build-time figures remain recorded
for honesty but are **not** a gate.

**Benchmarking rule (binding).** "Performance" in this port means the
*application's* runtime performance — frame CPU time, first-frame latency,
scroll/append behaviour, RSS against the <100 MB goal (Q10) — measured
headless via Rune tooling (`--snap` frame stats, `--tree`, `Runtime` frame
drives) and, where a window exists, real-window runs. Build-process time
is informational only. Memory is iterated toward, not gated on, per Q10.

**Workspace-shape finding (milestone 2 blocker, recorded before working
around it).** The gate shell and spikes live in standalone workspaces
because the shipped workspace's root `[patch.crates-io]` table cannot also
patch the Rune forks: the shipped lockfile resolves `wgpu-hal 30.0.2`,
`naga 30.0.2` from crates.io (via egui-wgpu), while vendored Rune pins its
patched forks at 30.0.1. A root patch entry forces one copy for both UIs
and breaks resolution/ABI for the egui side. Promoting the Rune UI into
the shipped workspace therefore needs an explicit, tested decision (align
wgpu-hal/naga patch versions and re-verify the egui GPU path, or keep the
Rune UI as a separate binary/workspace lane until parity). Milestone 2
grows the standalone shell with the real architecture (client-core state
seam, Fluent, synthetic fixtures) and defers the promotion question; no
egui build may regress for the port.

**Atomic checkpoint.** Milestone-1 state committed locally on `rune` as
five commits (RFC/journal, spikes, workspace exclusion, vendor import,
gate shell); nothing pushed.

### J6 — 2026-12-13: workspace-merge blocker for the client-core seam (proven)

Milestone 2 tried to wire the gate shell to the shipped crates
(`client-core` without `transport`, `model`, `test-support`) from its
standalone workspace. Resolution fails deterministically:

```
error inheriting `blake3` from workspace root manifest's `workspace.dependencies.blake3`
`dependency.blake3` was not found in `workspace.dependencies`
```

Proven by minimal repro (rune-only passes; rune + any shipped-workspace
path dep fails): **Cargo merges every workspace in one dependency graph
into a single workspace**, and `workspace = true` in the vendored crates
then resolves against the *shipped* root manifest, which has no `blake3`
(and ~60 other Rune pins). The spikes never hit this because their graphs
contain no shipped-workspace crate. Adding the missing keys to the shipped
root merely moves the failure (`procwatch` then resolves to the
non-existent `crates/procwatch`): inherited *path* deps cannot point into
`vendor/rune` from the shipped table without breaking the shipped build's
own resolution. This is the same class of blocker as J5's `[patch]`
conflict, now proven at the manifest level, and it means the Rune UI
cannot consume `client-core` until the workspace question is decided:
either (a) the Rune UI becomes a shipped-workspace member with vendored
inherited deps repointed (large, touches the egui build), or (b) the
vendored crates' `workspace = true` references are rewritten to explicit
versions/paths inside `vendor/rune` (a named vendored patch, against the
"minimal edits" rule in `vendor/rune/SEREIN-PATCH.md` — recorded here
before doing it), or (c) the shell keeps a local state port until parity.
Milestone 2 continues on the gate shell without the seam; the decision is
the owner's, with (b) recommended as the smallest reversible step.

### J7 — 2026-12-13: milestone 2 shell skeleton on a local state port (app-perf baseline)

**What landed.** `tools/rune-shell` is now the milestone-2 skeleton (still
a standalone workspace, excluded from the shipped build): guild rail,
channel sidebar, members, virtualized conversation, bounded `TextEdit`
composer, long-press message menu stub, and the settled responsive rules
(500px breakpoint, stepped hiding 500–768px, Discord-Mobile page
navigation). Because the `client-core` seam is blocked (J6), state is a
documented local port: BTreeMap timeline bounded at 500 rows / 4 MiB
(mirroring `session-cache`), pending-send queue bounded at 64 items,
composer char budget 2000 via `El::max_len`, synthetic fixture data only
(shapes/texts mirroring `test_support::chat_demo_state`; no network
imports in the crate). Swapping the local port for a real
`client_core::State` is a one-line `App::demo` change once the workspace
decision (J6 options a/b/c) is taken; everything above it (view, rows,
composer wiring) is written against the shipped shapes so it survives the
swap.

**Verified headless.** 5/5 `Runtime` unit tests (wide render, stepped
hiding at 600/499px, narrow page navigation, bounded submit, timeline
budget). `--tree` at 1120px shows the full wide shell with all 9 demo
rows mounted under `rows/msg-<id>/author|body`; `--snap` renders
(129 KB PNG, 583 instances, 46 layout nodes). Two API facts recorded
honestly: `El::on_long_press` takes `(state, PointerEvent, Tx)`, and
`virtual_rows` keys mounted rows by the *key closure's* output (the row
element's own `.key` is overridden in tree paths) — the shell's key
closure now returns the same `msg-<id>` the row builder uses.

**App-performance baseline (J5 rule: app perf, not build perf).** First
headless `--snap` frame on the 2-core/3.7 GB host: GPU init 1620 ms
(cold device), first frame 34.6 ms CPU, 583 instances. `--tree` first
frame 268.8 ms (includes the cold font/shaping warm-up on this starved
host). These are cold-host baselines for the synthetic shell, quoted for
trend, not gates; RSS and warm frame times get measured properly once
surfaces land and a bigger host is available.

**Open.** Workspace decision (J6) blocks the real state seam; Discord
markdown rendering on Rune spans (milestone 3, the §6 cost centre);
Fluent wiring (keys exist in `crates/ui/locales`; shell strings move to
Fluent keys with milestone 3); windowed/long-press gesture pass.

### J8 — 2026-12-13: option (b) de-workspacing done; real client-core seam live

Owner chose option (b) from J6. All 22 vendored crate manifests were
rewritten to remove workspace inheritance (367 `workspace = true`
occurrences → 0): edition/license literals, every dependency inlined from
the vendored root's `[workspace.dependencies]` merged with crate-local
extras (internal crates → relative `../<crate>` paths), `[lints]` blocks
dropped. Two multi-line `web-sys` tables (`rune-kit-core`, `rune-text`)
were fixed manually (same semantics). Zero library code changed;
`vendor/rune/SEREIN-PATCH.md` documents the rewrite and the bump
procedure. A second, unrelated pin surfaced during wiring: the shell's
graph needs the shipped workspace's `wreq`/`btls` git-rev patches
(crates.io wreq lacks fields `wreq-util` sets — proven compile failure);
they are mirrored in `tools/rune-shell/Cargo.toml` with a comment.
Feature unification pulls `client-core/transport` (wreq/BoringSSL) via
`test-support`, exactly as the shipped desktop `demo` feature does; the
shell itself opens no connection.

**The seam is now real.** `tools/rune-shell` depends on `rune` +
`client-core` + `model` + `test-support` in one graph (548 packages
resolve). `App` owns a shipped `client_core::State` seeded from
`test_support::chat_demo_state()`; the J7 local port types are deleted.
Channel switching uses `State::select`, timeline rows come from the
bounded session-cache `Timeline`, submit uses `prepare_text_send`
(command logged by variant name only — `Command` has no `Debug` impl by
shipped design; a note for the desktop shell). Verified: 4/4 `Runtime`
tests (wide render incl. all 9 demo rows keyed `msg-<id>`, stepped hiding,
narrow navigation, submit queues through client-core), `--tree` (52
elements, rail/sidebar/members/conversation/composer present), `--snap`
(675 instances, 52 layout nodes; first frame 54.7 ms CPU after 1.6 s cold
GPU init — starved-host baseline per J5). Spikes still resolve; shipped
`cargo check -p ui` still passes; shipped `Cargo.toml`/`Cargo.lock`
untouched (md5-verified) — the de-workspacing cost the shipped build
nothing, as designed. The J5 `[patch]` version alignment (30.0.1 forks
vs shipped registry 30.0.2) remains deferred to UI-merge time.

### J9 — 2026-12-13: milestone 3 Discord markdown on Rune spans

**What landed.** `tools/rune-shell/src/markdown.rs`: a faithful parse
rebuild of the shipped `crates/ui/src/markdown.rs` semantics (studied
case by case, not translated blindly) on `pulldown-cmark` + Rune `Span`s:
CommonMark core with Discord deviations (`>>>` quote-all, `>` one-line
quote with lazy continuation off, `-# ` subtext, blank lines preserved,
headings >3 literal, inline ``` ``` ``` fences are blocks, `[image: ]`
placeholders, bare-URL chips); Discord tokens on literal text only
(user `<@id>`/`<@!id>`, role `<@&id>`, channel `<#id>`, game `<@$id>`,
`@everyone`/`@here`, `<t:secs[:style]>`, custom emoji `<:name:id>`/
`<a:name:id>`) via the shipped `model::` prefix parsers, never in code,
never when escaped; spoiler scoping independent of the style stack
(merged empty regions, 32-region cap with reuse, unmatched opener
literal); adjacent literal `Text` events merged before tokenizing
(pulldown-cmark fragments at `<` — the main porting trap, found by probe);
identical bounds (8 KiB/128 lines, 512 events, depth 16, 16 links, 100
mentions → literal fallback). Bounded `FormatCache` (512 entries/1 MiB,
LRU clock) ported and unit-tested, though row-local parsing is used for
now (see below). Timestamps format deterministically in UTC (Hinnant
civil-from-days; an initial u64 `doe` overflow for negative days was
caught by test and rewritten in signed math); `R` renders the absolute
form until a clock-seeded relative lands. Jumbo follows the shipped rule
(emoji-only, ≤27; custom emoji counts as artwork, not a mention).

**Verified.** 13/13 tests (9 parser + 4 shell): typed mention/channel/
role/game spans, timestamps + custom emoji, spoiler scoping incl.
crossing emphasis and unmatched-literal, code never tokenizes, escapes
inert, heading/quote/list/subtext, bounds degrade, jumbo, cache bounds.
Headless `--tree`: demo message `Hey <@2> — see <#21>` renders resolved
as `Hey @𝖘𝖓𝖎𝖎𝖝. (synthetic) — see #long-form` through the real
`client_core::State` resolution path; `--snap` OK (696 instances, 692
glyphs on this host vs 583/581 pre-markdown — the demo bodies now shape
through `rich()` spans). Token resolution mirrors shipped order
(mentions → self → friend → recipients → member list) without the
egui-only nickname/role-colour layers (milestone 4).

**Recorded gaps (milestone 4, not hidden).** Rune `Span` has no
strikethrough field — strike renders plain until a compositor/effect
pass. Spoilers conceal via transparent ink + dark plate (width
preserved, no reflow on reveal) with `spoiler-<region>` keys; the reveal
store + press handling are milestone 4. Custom emoji render `:name:`
labels (artwork via `Pixels` is the media milestone). Code fences render
plain monospace with tag (syntax highlighting is a surface). The
`FormatCache` is built and tested but rows currently parse fresh per
build (bounded 8 KiB input, window-only rows); wiring the cache through
`&S`-only lazy row builders needs memo-lifetime work, noted so the
duplicate path is not mistaken for the design. Height estimates still
use the simple line estimator (embeds/attachments are milestone 4).

### J10 — 2026-12-13: milestone 4 (part 1) hover toolbar, swipe, spoiler reveal, Fluent

**Hover toolbar (Q3).** Rows carry `on_hover` → `hovered` id; the
conversation root mounts `El::anchored(msg-<id>, Side::Top, Align::End, 0)`
toolbar (react/reply stubs) — the spike-6 root pattern, overlapping the
previous row. Headless test proves the toolbar rect sits above its row.
Long-press still opens the message menu; swipe-right (>60pt drag) now
records a `reply_to` target and shows a reply bar stub (spike-6 drag
pattern, `Phase::Up` gated).

**Spoiler reveal.** Bounded reveal store `Vec<(Id, region)>` (512 cap,
FIFO eviction) on `App`; rows clear `style.spoiler` for revealed regions
before render (widths preserved, no reflow). The long-press menu lists
`Reveal spoiler` buttons per concealed region of the target message.
Scene `spoiler` reveals region 0 of the last message for headless proof.

**Fluent (Q6).** Stayed on Fluent. Shell strings now go through
`tools/rune-shell/src/i18n.rs`: a miniature of the shipped loader
(one bundle per language — adding all 15 catalogs to one bundle errors
with `Overriding` on every message, proven; active bundle en-US this
milestone, system detection with the settings page). Five new keys
(`rune-nav-servers/chat/settings`, `rune-nav-message-placeholder`,
`rune-nav-reveal-spoiler`) added to **all 15 catalogs**, translated.
Shipped completeness tests still pass (5/5 i18n); shell tests assert
every catalog parses and carries the keys.

**Verified.** 16/16 shell tests (incl. hover-overlap rect assertion).
Remaining milestone-4 surfaces: members/profiles polish, voice stage
(`Pixels` presentation), forum, search, settings page (incl. language
detection), embeds/attachments, extensions glue, strike compositor.

### J11 — 2026-12-13: milestone 4 (part 2) voice/forum/search/settings surfaces

**Voice stage.** Wide-mode `Page::Voice` renders the stage from the real
`client_core::voice` state: active-call participants first (bounded at
`MAX_PARTICIPANTS` = 64 tiles), else the channel roster; phase label from
`Phase::label()`; muted badges; video/streaming tiles present a
synthetic bounded 160x90 RGBA frame via `Pixels::from_rgba` + `El::pixels`
(RFC section 7 v1 CPU presentation — no `NativeSurface`, no media
pipeline touched; frames are fixture-generated, never captured).
Scenes `voice` (roster fixture, 3 tiles on channel 25) and `call`
(DM-call fixture, 2 tiles) mount headlessly; `--snap` of the voice scene
renders (249 instances, 51 ms first frame on this host).

**Forum / search / settings.** `Page::Forum` lists forum channels
(kind 15/16, bounded 64) from the shipped forum fixture; `Page::Search`
stubs the page over the bounded timeline (64 hits); `Page::Settings`
renders the language picker over all 15 catalog tags (selection wiring
with the active-bundle switch is the next settings step; the loader's
`from_tag` negotiation is in place). Scene support in tests drives
`rt.state.apply_scene` + `invalidate()` (Runtime state is a public field;
direct mutation without invalidation leaves stale frames — recorded so
future tests don't rediscover it).

**Verified.** 18/18 shell tests. Headless `--tree` per scene: voice (34
elements, 3 tiles), call (28, 2 tiles), forum (23), search (31), settings
(53, language rows). Disk hit 91% again with the shell target present;
cleaned to 35 GB free. Remaining: members/profiles polish, embeds/
attachments, composer pills + autocomplete (milestone 5 in the original
sequence, now folded here), extensions glue, login coexistence spike,
Flatpak wiring.

### J12 — 2026-12-13: milestone 4 (part 3) composer pills + autocomplete

`tools/rune-shell/src/composer.rs` ports the shipped composer's app layer
(`composer_text.rs`/`mentions.rs` semantics, not the egui rendering):
query detection at the caret (`@`/`#`/`:` triggers, word-char guard,
64-char/bounded), candidate building from client-core state in shipped
order (self → members → recipients → timeline authors → roles → games;
channels; guild custom emoji), caps at the shipped values (8 rows,
256 emoji matched / 32 shown), pick → `replace_with_pill` (one undo
step), submit wire-mapping through `selected_with_pills` (unknown pills
keep labels, never dropped), synthetic image pills for emoji/game picks
via `pill_inline_image` (bounded 256-entry cache), `@silent` leading
token, `@time` pick. The composer mounts the popout above the field when
a query is active.

Verified: 22/22 tests incl. an end-to-end Runtime drive (type `@ro` →
popout → press first candidate → pill in draft → submit → exactly one
`pending` optimistic message + `Send` command logged). Knownusers
ordering note: the demo fixture's Robin is reachable via timeline
authors (the shipped known_users walk order), which the first test run
caught — candidates now include that source.

Remaining for parity surfaces: members/profiles polish, embeds/
attachments in rows, extensions UI glue, login coexistence, Flatpak.

### J13 — 2026-12-13: milestone 4 (part 4) embeds/attachments in rows

Rows now append bounded embed + attachment cards under the markdown body:
rich embeds (author, title, markdown description, fields capped at 25,
footer, image plate) and attachment cards (video/audio/image/file
labels, image attachments show a synthetic `Pixels` frame) — model caps
(10/10) honoured, URLs never fetched (media lane owns decoding).
`estimate_height` now mirrors the shipped estimators' shape (embed
line terms + image 200; attachment cards 200/138/62) so virtualization
anchors don't jump when cards mount. Verified headless against
`embed_spacing_demo_state` (embed cards mounted in tree) plus the
estimator terms in unit tests via the demo timeline; 23/23 tests.
Attachment-card visual proof rides the `message(500)` load_page fixture
in a later surface pass; the card code path is shared with embeds.

### J14 — 2026-12-13: login coexistence spike (spike 7) + extensions assessment

**Spike 7 (`login_coexistence`, new).** The shipped Linux views
(`platform::LoginView`/`CaptchaView`) already expose the exact contract a
foreign-loop host needs: separate GTK window, nonblocking bounded
`pump()` (≤16 GLib iterations / ≤2 ms + display flush), 100 ms throttled
handoff query, `wake()` callback. The spike proves headlessly that
Rune's `AppSpec::poll` seam hosts that pump shape: 6/6 cases pass (poll
drives the bounded pump without starving frames; budget respected;
handshake delivers and surfaces in the same frame; spec carries the
hook). `native_view` inline hosting remains NOT the Linux path (GTK
opens its own display — documented v1 limit); the separate-window plan
from RFC section 8 stands. Not proven (needs a display): actual GTK/
WebKit window creation under Wayland and keyboard interplay — windowed
passes, recorded honestly. One fake-fidelity fix along the way: the
100 ms wall throttle is meaningless under Rune's virtual clock, so the
spike throttles by pump ticks (the real view keeps its wall throttle;
the shell's poll runs on both clocks).

**Extensions (Q11).** `crates/extensions` (6,172 LOC) is egui-free and
stays as-is; the UI glue (themes → palettes, tweaks → flags, actions →
commands) ports with the surfaces. No Psychoscript. The shell currently
does not link `crates/extensions`; wiring the manifest/catalog types
into a settings/extensions page is the next glue step and needs no
framework decision — noted so it isn't mistaken for done.

**Open.** Flatpak wiring (sequence step 7): vendored Rune must enter
`packaging/flatpak/build.py`'s tracked-files copy + `cargo vendor
--locked` flow, with `tools/rune-shell` promoted or excluded per the
packaging decision; the shipped egui Flatpak build must stay green
throughout (the shell is not shipped yet, so the safe step is: prove
the vendored tree survives `git ls-files` copy + offline `cargo vendor`
for the shell graph, without touching the shipped manifest's build).

### J15 — 2026-12-13: Flatpak offline proof for the vendored tree + shell graph

Proved the packaging mechanics without touching the shipped manifest:
`packaging/flatpak/build.py` copies tracked files via `git ls-files
--stage` (skipping gitlinks, refusing symlinks). Running that exact copy
into a scratch tree: all 7,040 `vendor/rune` files (135 MB, no symlinks,
mode 100644) and the shell sources copy cleanly. `cargo vendor --locked`
succeeds for **both** graphs in the copied tree — shipped (1.2 GB vendor
dir) and shell (832 MB) — and the shell then passes `cargo check
--offline` with `CARGO_NET_OFFLINE=true` and a fresh empty `CARGO_HOME`,
i.e. the Rune graph builds from the tracked tree + vendor dir alone,
exactly the Flatpak builder shape. No `build.py` change yet: the shipped
Flatpak still builds the egui app; wiring the shell in waits for the
packaging decision (promote the shell into the shipped build vs a
separate Rune manifest), which is a release-surface call, not a spike.
Disk: probes cleaned, host back above 25 GB free.

### J16 — 2026-12-13: settings language switching wired

The settings page language rows now call `i18n::set_language` (first-class
selection instead of the J11 no-op stub, which was recorded as such); the
loader rebuilds the active bundle lazily on the next lookup (Mutex-held
tag + bundle pair; rebuild is one catalog parse, ~2,960 messages, off the
frame path's hot loop). `from_tag` negotiation mirrors the shipped
posture (BCP-47 prefix match, zh-Hant/TW/HK → zh-TW, other zh → zh-CN,
unknown → en-US). Test: en-US → de (`General` → `Allgemein`) → unknown
tag falls back; 24/24 tests green. Note for parallel tests: the active
language is process-global (like the shipped loader's non-test path);
the shell's tests set it explicitly and restore en-US semantics via the
fallback assertion order — future debug-fixture work should prefer the
shipped thread-local test posture if parallelism grows.

### J17 — 2026-12-13: member list groups + presence

`member_list` now renders the shipped slot shape faithfully: `Group`
slots as section headers, `Person` slots as nick-or-name rows with a
presence dot (online/idle/dnd/offline colours) and custom status text,
bounded at 64 rendered slots (lazy paging for large guilds is a later
surface; the shipped state already windows slots at 200). Verified with
a synthetic `MemberList` fixture through the real Runtime (25/25 tests).

### J18 — 2026-12-13: extensions glue stub (wasmi pin trap recorded)

`crates/extensions` links unchanged into the shell (read-only
presentation: manifest rows, bounded capability/action lists, settings
catalog section, theme palette hex → Rune colour mapping). No execution
path is wired (desktop shell owns the extension host); no Psychoscript.

**Version-pin trap (proven).** Fresh resolution of the shell graph pulls
`wasmi_ir/core/collections 2.0.6` (caret deps of wasmi 2.0.4), whose
renamed ops (`branch_*_sz/_rz` gone) break wasmi 2.0.4's dispatch loop —
8× E0425, in a graph that looks identical to the shipped one. The
shipped workspace never sees it because its lockfile pins the family at
2.0.4. Fix: `cargo update --precise 2.0.4` for the whole family in the
shell lockfile, which is now **tracked** (it encodes the pin; header
comment in `tools/rune-shell/Cargo.toml` warns against unpinned updates).
An earlier wrong hypothesis (profile opt-level pin) was tested, falsified
by the fingerprint diff, and removed before commit. 27/27 tests green.

### J19 — 2026-12-14: upstream catch-up + Rune rev bump to 6310d1424

**Serein upstream.** Merged `upstream/main` into `rune`: 58 commits
(PRs #1319–#1471 — stage UI, sticker surfaces, 1 GiB upload limits,
in-app video embeds work, updater release notes, egui-wgpu surface clamp
patch #1471, Flatpak Pulse-cookie fix #1447, dependency bumps off yanked
`owned_ttf_parser`, serde 1.0.230/1.0.157). Only conflicts were the 15
locale catalogs (upstream appended new keys at file end exactly where
the `rune-nav-*` block sits); resolved by keeping both blocks, one
`rune-nav-servers =` per catalog verified, shipped i18n tests 6/6.
Shipped API drift into the shell's seam is additive only (new `Command`
variants fall through the logger's `_` arm, new State fields defaulted);
markdown.rs changes are rendering-side (`show_with_images` gained a
channel param), the parse half the shell mirrors is unchanged.

**Rune rev bump.** `anomalyco/rune` dev moved 298 commits
(be0b669b → `6310d1424`, "node-graph HitSpace… (#7053)"): 2,559 files
including the five vendor forks. Re-vendored the same way as J8 (closure
recomputed — `rune-speech` joined the closure upstream, now 23 crates;
new upstream crate `rune-update` outside it), vendored root manifest
regenerated from the new upstream pins (67 workspace.dependencies),
de-workspacing re-run (367+ hits → 0; the two multi-line `web-sys` tables
fixed manually again), `rune-theme-opencode` dev-dep dropped again,
`SEREIN-PATCH.md` updated with the new SHA and the closure-count note.
No upstream crate sources are patched.

**Re-validation on the new rev (all serial).** Shell: 27/27 `Runtime`
tests against new Rune + merged crates, twice (cold build then warm tmux
confirmation, EXIT:0). Spikes: all 7 green — composer_pills 9/9,
timeline_virtual 4/4, narrow_mode 12/12, inline_images 5/5,
discord_markdown inventory unchanged, hover_toolbar 10/10,
login_coexistence 6/6. First shell/spike builds were cold (~20 min each
on this host; spikes target ~13 GB — disk reached 94% mid-run, shell
target reclaimed to keep ≥15 GB, spikes target reclaimed after).
`.gitignore` now covers `tools/*/target/` and the untracked
`tools/rune-spikes/Cargo.lock` (the shell's lockfile stays tracked for
the wasmi pin).

**Flatpak output.** Built next (J20 records the build).

### J20 — 2026-12-14: Flatpak built and installed (upstream + rev-bump tree)

**Flow** (upstream `packaging/flatpak/README.md` verbatim): flathub
remote + `org.freedesktop.Sdk.Extension.llvm22//26.08` installed (was
missing on this host), preparation regression tests 4/4, then
`python3 packaging/flatpak/build.py target/flatpak-build` inside tmux.
The stale Nov-2 build directory was removed first (build.py refuses an
existing destination; the old 44 MB bundle was superseded anyway).

**Result: BUILDEXIT:0**, wall clock 07:26→11:14 (~3 h 48 min, 2-core /
3.7 GB host). Phases: prepare (~6 min: tracked-files copy incl.
`vendor/rune` at 6310d14, rust sysroot copy, `cargo vendor --locked` of
the merged lockfile); GNOME runtime already present; gst-plugins-good
ximagesrc module downloaded + SHA-verified by flatpak-builder; sandbox
offline release build (`cargo xtask package --format dir` →
`cargo build --release --locked -p serein --no-default-features`) —
the fat-LTO codegen of the final binary thrashed swap for ~2.5 h (final
rustc: ~15 min CPU over 2 h 36 min wall, RAM saturated, 10–13 GB of
23 GB swap used; host proved it completes — the Nov 2 build did the
same); then OSTree export, static deltas, bundle.

**Outputs** (`target/flatpak-build/`, gitignored):
- `Serein-linux.flatpak` — 55 MB standalone bundle (magic `flatpak\x00`).
- `repo/` — 72 MB OSTree repo, `app/cz.viceverse.serein/x86_64/master`
  at delta `d0a7d5b0a6`.
- `serein.flatpakref` — one-click repo install file.

**Installed** per README Option B: `flatpak install --user` replaced the
stale Nov 2 build (`app/cz.viceverse.serein/x86_64/master`, 115.3 MB).
Sandbox contents verified without launching the app (no display on this
host; no login or account activity attempted, per the synthetic-data
gate): `/app/bin/serein` 109.7 MB release binary, metainfo, icons,
app-info, exit 0 from `flatpak run --command=sh`.

**Pre-build gates:** packaging unittest 4/4, shipped i18n 6/6 (the only
files we changed vs upstream are the 15 locale catalogs), shell 27/27,
all 7 spikes green (J19). `cargo xtask check` (full fmt + clippy + test
matrix) was **not** run locally — the Rust tree is upstream's CI-green
merge plus our excluded-workspace port code, but run it before any
push/PR. Nothing pushed (local-only per Q12 and the working agreements).

### J21 — 2026-12-14: Flatpak shipping decision — Rune shell replaces the egui app under the same app-id

**Correction to J20's framing.** The J20 bundle (`Serein-linux.flatpak`,
55 MB, uploaded to storage.to as user education copy) is the **shipped
egui app** at upstream `563203da`, not the Rune UI. Verified inside the
installed bundle: `/app/bin/` holds only `serein`; that binary carries
136 `egui` strings and `crates/ui/src/` panic paths, zero `rune-shell`
strings and zero `vendor/rune/` paths. How it happened: the manifest's
module builds `cargo xtask package --format dir` → `-p serein`
(`apps/desktop` → egui `ui`), and `tools/rune-shell` was never wired
into packaging (J15 deferred it). J20's "Flatpak output" wording
obscured that; this entry supersedes it. The bundle is a valid upstream
build but it proves nothing about the port — do not mistake it for the
Rune app (its last-side verification method is recorded below).

**Decision (owner, 2026-12-14): same app-id, overwrite the shipped app.**
The Rune Flatpak ships as **`cz.viceverse.serein`**, replacing the egui
build for installs/updates under that id. Consequences, accepted by the
owner as the packaging direction for the port:

- **One app, one id, one install home.** `~/.var/app/cz.viceverse.serein`
  (caches, preferences, PulseAudio cookie, keyring-backed sessions) is
  shared: an installing user keeps their data dir, and `flatpak update`
  swaps the binary under them. Data formats on disk are the shipped
  `local-store`/platform ones the shell already consumes read-only in
  demo mode — but the shell's local-session story is not yet at parity
  (no credential store, no transport, no login; see J14), so overwrite
  installs must wait until the shell can actually sign in, or must carry
  the proven fallback (native login window present on the same id
  before any user-facing overwrite).
- **Command/binary name.** `command: "serein"` stays; the Rune binary is
  staged as `/app/bin/serein` (rename at package time, `tools/rune-shell`
  keeps its crate name). Desktop entry, icon, activatable services and
  the `serein` launch path are unchanged for users.
- **Manifest shape.** A dedicated Rune module replaces the `serein`
  module's build-commands: offline `cargo build --release --locked`
  inside `tools/rune-shell` (its path deps into `vendor/rune/` +
  `crates/*` are tracked-tree copies, proven in J15), staged to
  `/app/bin/serein`, reusing the existing GNOME 51 runtime, finish-args
  (incl. the `--filesystem=xdg-config/pulse:ro` line upstream added),
  metainfo install, and the GStreamer `ximagesrc` module. `build.py`
  needs a shell-graph vendor step in addition to the shipped one (the
  shell lockfile is tracked and pins the wasmi family, J18) — or a
  Rune-specific prepare path; either way `--prepare-only` must still
  produce a fully offline-capable tree. The shipped `-p serein`
  build-commands remain in git history (`f2242b32` merge) for revert.
- **Updates.** The hosted OSTree repo / `.flatpakref` flow is unchanged;
  a Rune bundle pushed under `master` replaces the egui one for every
  subscriber at next update. That is the owner's stated intent and is
  why this is recorded before any manifest edit: downstream users get
  the Rune UI by updating, with no re-install step.
- **Revert.** Rebuilding the egui manifest from `f2242b32..` history
  restores the shipped app under the same id; the data dir survives
  either direction (formats unchanged).

**Verification (how to tell a Rune bundle from an egui one).** Inside
the sandbox: `ls /app/bin` shows the staged `serein`; `file`/`strings`
on it shows `Serein (Rune shell)` window titles and `vendor/rune/crates/`
debuginfo paths, and **zero** `egui` strings / `crates/ui/src/` paths.
From the host: `flatpak run --command=sh cz.viceverse.serein -c
'grep -a -c Rune /app/bin/serein'` ≥ 1, and launching shows the Rune
shell (narrow-responsive, swift-dark Discord-like chrome per RFC §10 —
visibly different from the egui desktop, formatting-only differences
are expected; identical behaviour is the egui build by definition).

**Status:** decision recorded; manifest wiring + build is the next
milestone step. Nothing in `packaging/flatpak/` changes until that step
lands, so the J20 build remains reproducible as the egui baseline.

### J22 — 2026-12-14: Rune rev-bump to a817ed3c4 + Flatpak Rune build (same app-id overwrite landed)

**Rune bump.** `anomalyco/rune` dev moved 139 commits (`6310d1424` →
`a817ed3c46eb1dd930d62928e90cc3eb87308d60`, "perf(hot,cli): single-frame
HotViewSlot runtime dispatch, unfocused urgent bypass, and opt-in shared
dylib foundation (#7226)"; fetch-time head was already past the brief's
expected `4cf9d2201`). Closure recomputed from the new checkout
(workspace-dependency walk over `rune`/`rune-edit`/`rune-kit-core[markdown]`):
still the same 23 crates, no additions or removals. Re-vendored via
`git archive` of the closure + all of upstream `vendor/` (`.mjs` web test
files excluded as before, 13; `.patch` files kept alongside each fork),
wiring the **sixth fork `wgpu`** (upstream added `vendor/wgpu`, ~30.0.1,
2.2 MB with `wgpu.patch`) into the vendored root `[patch.crates-io]` +
workspace `exclude`, and into both consuming workspaces
(`tools/rune-shell`, `tools/rune-spikes`) — upstream documents apps must
patch all forks themselves. Root manifest regenerated from the new
upstream root: external `[workspace.dependencies]` pins and
`[workspace.lints]` verified unchanged vs the old vendored root (66
entries; only internal/dead entries differ), `rune-theme-opencode` dev-dep
dropped from `rune-kit-core` again, de-workspacing re-run with
`/tmp/deworkspace.py` (367 hits → 0; the two multi-line `web-sys` tables in
`rune-kit-core`/`rune-text` fixed manually to `version = "0.3"` again).
`vendor/rune/Cargo.lock` needed one hand fix: its pre-existing `wgpu
30.0.2` (registry) entry made the new path patch "not used"; rewritten to
`30.0.1` path (the vendored fork's version) — cargo then resolves
`wgpu`/`wgpu-hal`/`naga`/`winit` all to `vendor/` paths under `--locked`.
The shell/spikes lockfiles got the same wgpu line; their remaining
re-resolution (objc2-ui-kit 0.2.2→0.3.2, wasmparser 0.245→0.239 in spikes,
Apple-only crates dropping out) is cargo's forced consequence of the new
manifests, wasmi stays pinned at 2.0.4 throughout (J18 trap intact).
Shipped `Cargo.toml`/`Cargo.lock` md5-identical before/after.

**Release profile decision.** Upstream's root release profile is now
`opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`
(plus six `opt-level = 3` leaf pins: `rune-motion`, `rune-paint`,
`rune-taffy`, `zeno`, `blake3`, `rune-tiny-skia-path`; and `opt-level =
"z"` wasmi pins for Rune's optional `math` sandbox). `tools/rune-shell`
is its own workspace and does not inherit the vendored root's profiles,
so it now carries an explicit `[profile.release]` mirroring upstream's
(s/lto-thin/cgu-1/strip plus the six leaf pins) instead of silently
shipping at cargo defaults; the wasmi `z` pins are deliberately omitted
(the shell graph's wasmi arrives via shipped `extensions`, not Rune's
`math`). Recorded here rather than silently keeping defaults, per brief.

**Re-validation (all serial).** `cargo metadata --locked` on `vendor/rune`
clean (six path patches resolve); shell tests
`cargo test --locked --manifest-path tools/rune-shell/Cargo.toml` **30/30**
(1.43 s, EXIT:0 — font work at `67011c92` intact); all 7 spikes green with
exact expected counts (composer_pills 9/9, timeline_virtual 4/4,
narrow_mode 12/12, inline_images 5/5, discord_markdown inventory
unchanged, hover_toolbar 10/10, login_coexistence 6/6);
`cargo check --quiet -p ui` still green. Bump committed alone as
`cdb2e0f0` ("vendor(rune): rev-bump to a817ed3c4 (139 upstream commits) +
re-validation").

**Flatpak (J21 overwrite landed).** Packaging unittest 4/4 pass (fixture
mock extended for the additive second vendor call). Manifest first-module
build-commands now: toolchain assert (unchanged); offline
`cargo build --release --locked --offline` in `tools/rune-shell` (see
deviations below), staged `install -Dm755 ... /app/bin/serein`
(fonts are `include_bytes!` from tracked `assets/fonts/`, no staging
step); desktop entry + hicolor tree installed from tracked
`packaging/linux/` (see below), icon `rm` and metainfo install kept;
runtime/SDK/finish-args (incl. `--filesystem=xdg-config/pulse:ro`) and
the gst module unchanged. `build.py` additively vendors the shell graph
(`cargo vendor --locked` on the shell manifest into
`tools/rune-shell/cargo-vendor`, config written build-time-only to
`tools/rune-shell/.cargo/config.toml`, directory rewritten to
`cargo-vendor` relative to that config's parent; never committed).
Offline proof in the copied tree (fresh `CARGO_HOME`,
`cargo check --offline --locked` from `tools/rune-shell/`, 9m45s,
EXIT:0) passed before the long build. J20 egui bundle preserved at
`/tmp/serein-egui-baseline.flatpak` (55 MB); `target/flatpak-build`
removed and rebuilt in tmux → **BUILDEXIT:0** (~45 min prepare+build on
this host; in-sandbox release compile 18m30s). Output:
`target/flatpak-build/Serein-linux.flatpak` (**13 MB**, vs 55 MB egui —
the `strip = "symbols"` profile plus no egui stack), OSTree repo +
`.flatpakref` alongside.

**Deviations forced by Cargo/flatpak-builder semantics (recorded, not
silent).** (1) The build command is a single
`cd tools/rune-shell && cargo build ... --target-dir target/rune-shell`
shell string, because each flatpak-builder build-command runs in its own
subshell (a separate `cd` line does not persist — proven: it built the
shipped `serein` egui binary into the wrong target dir and was killed),
and building from the tree root with `--manifest-path` silently uses the
shipped root `.cargo/config.toml` vendor dir (getrandom 0.4.3 shipped vs
0.4.4 shell-locked → offline resolution failure, proven in the J15-style
copied tree). `--target-dir` stays inside the module dir
(`tools/rune-shell/target/rune-shell/`); an earlier `../../target/...`
variant failed with `No space left on device` because `/run/build`
parent is tmpfs on this host. (2) Desktop entry + hicolor icons are now
installed explicitly from tracked `packaging/linux/` (desktop
`install -Dm644 .../serein.desktop`, `mkdir -p` + `cp -a hicolor/.`,
then the briefed 1024 `rm`): the shipped path got them via
`cargo xtask package` staging, and without them flatpak-builder's
post-build export fails with `icon serein not found` (proven). The
shipped prepare path in `build.py` is otherwise unchanged.

**In-sandbox verification (mandatory, J21).** Installed with
`flatpak install --user --noninteractive`; inside the sandbox
`/app/bin` contains only `serein` (43,915,536 bytes). Greps on
`/app/bin/serein`: `Serein (Rune shell)` = **1** (≥1 ✓);
`vendor/rune/crates/` = **102** (debuginfo/panic paths under
`/run/build/serein/vendor/rune/crates/rune/src/...` ✓); `egui` = 53 and
`crates/ui/src` = 1113 — **not** zero, and investigated rather than
waved through: there is no `egui`/`ui` package in the shell graph
(`cargo tree -i ui` finds nothing; lockfile grep = 0), the `egui` hits
are substring noise inside bundled locale text ("seguir"/"seguire"/
"conseguir"…; `eframe` hit is `...frame.first.`), and every
`crates/ui/src/*.rs` / `apps/desktop/src/main.rs` string is a Fluent
catalog section comment (`## crates/ui/src/components.rs`) embedded via
`include_str!` from `crates/ui/locales/*/main.ftl` by the shell's i18n
module — i.e. the shell legitimately embeds the shipped catalogs, it
does not link the egui `ui` crate. Discriminators that the binary is
not the egui app: `epaint` = 0, `egui-wgpu` = 0, no `tools/rune-shell/src`
debuginfo paths needed (stripped profile), `rune-shell` crate compiled
in-sandbox (`Compiling rune-shell ... /run/build/serein/tools/rune-shell`).
**This bundle is the Rune shell**, installed under the same app-id
`cz.viceverse.serein` as J21 decided. No launch/login attempted (no
display on this host; synthetic-data gate). Nothing pushed.

### J23 — 2026-12-14: headless layout runs (host binary green; Flatpak binary cannot headless)

Exercised Rune's headless tooling (`--tree` element dumps + `--snap` PNG
renders, `--settle`) against the debug host binary built from
`tools/rune-shell` at the J22 rev, at five sizes. All ten runs exit 0 and
produce a tree JSON + a valid PNG (2240×1520 px at 1120×760pt = 2×
scale, 720×1280 at 360×640, etc.):

- wide 1120×760: `rail`+`sidebar`+`members`+`composer` present, 9 demo
  `msg-` rows, no `narrow-nav`;
- stepped 600×700: `sidebar` present, `members` hidden (500–768 stepped
  hiding), 9 rows;
- edge 768×700: `members` back (boundary is ≥768 wide);
- narrow 360×640 and edge 499×700: `sidebar`/`members`/`rail` gone,
  `narrow-nav` + `nav-channels`/`nav-chat` present, `conversation` +
  `composer` present, 9 rows.

This matches the in-process `Runtime` layout tests (30/30, J22) through
the real binary entry points (`rune::run` → `tooling::try_headless`).
**Flatpak binary limitation (proven):** the installed
`/app/bin/serein` exits 1 on `--tree` with `neither WAYLAND_DISPLAY nor
WAYLAND_SOCKET nor DISPLAY is set` (winit event-loop init in
`vendor/winit/.../mod.rs:765` happens before headless dispatch), even
inside `flatpak run --command=sh`; stubbing `WAYLAND_DISPLAY` just
moves the failure to `Could not find wayland compositor`. So headless
layout verification must use the host binary, not the sandbox binary —
the sandbox binary's headless path needs a display socket (Xvfb/Wayland
compositor) that this host does not provide. No code changed; outputs
in `/tmp/headless-layout/` (regenerable), shell target reclaimed.

### J24 — 2026-12-15: proper Discord skeleton (shell-only look fixed)

Owner feedback on the J23 snaps: they read as a text dump, not Discord,
and the layout tests only asserted key presence. The shell surfaces
were transparent/unpadded (one black void), text was unclipped (guild/
channel names bled over the conversation column: `guild-10` text
120.85pt in a 56pt box, `channel-42` 332.77pt in the 240pt sidebar),
the narrow nav used `.w_full()` per child (pushing `nav-chat`/
`nav-settings` offscreen at x=360/720), and the seeded demo had no
members (dead 240pt column). Fixed in `tools/rune-shell/src/main.rs`:

- Discord dark surfaces with per-column fills (`#1e1f22` rail, `#2b2d31`
  sidebar/members, `#313338` main, `#383a40` composer input), padding/
  gaps, rounded selected/hover rows, truncated single-line labels
  (`.truncate()`) so nothing bleeds; sidebar scrolls (`sidebar-body`).
- Proper skeleton matching the egui reference: rail gets a home/DMs
  pill (`guild-home` @), separator, guild initial avatars (azure
  selected), and a `+` add pill; sidebar gets a guild header
  (`Synthetic workspace` + chevron), `FAVORITES` shortcut, categorized
  sections from kind-4 channels (`WELCOME`, `CONVERSATIONS`) with
  children by `parent_id` sorted by `position` (voice `#`→speaker
  glyph rows included), then unparented/tail channels each emitted
  once, and a bottom user panel (avatar, name, `Offline preview`,
  mic/headphones/settings icons). Conversation gets a channel header
  (`# getting-started | Synthetic workspace` + thread/bell/pin/
  members/search/inbox/help actions), message rows become avatar +
  author/timestamp line + body (`avatar-<id>`, snowflake-derived
  `MM/DD/YYYY HH:MM` timestamps, reaction chips via `reaction_row`),
  and the composer becomes a rounded input row with `+`, placeholder
  `Message #<channel>`, and gift/GIF/emoji actions. Demo members are
  seeded in `App::seeded` when absent (fixture-only) so the wide
  right column is not dead space.
- Chrome icons are real vectors now: emoji text placeholders tofu’d in
  Hanken Grotesk (no emoji coverage), so the shell depends on
  `rune-kit-core` (default-features off) and draws
  `rune::icon(&glyphs::MIC/SEARCH/PLUS/STAR/..., size)` tinted muted;
  initials skip parenthetical qualifiers (`Robin (synthetic)` → `R`,
  `Synthetic workspace` → `SW`). Composer placeholder is vertically
  centered (`.align_y(Align::Center)`).
- Tests tightened to geometry, not presence: wide test pins column
  abutment/full-height/right-edge, ≥3 seeded member rows, skeleton
  keys (`guild-header`, `section-favorites`, ≥3 `section-*`,
  `user-panel`, `channel-header`, `avatar-*`, `guild-home`), and
  `assert_no_text_overflow` (no `text` leaf past its column's right
  edge); narrow test pins the three nav thirds (x=0/120/240, w=120).
  One regression caught en route: the header action key
  `header-members` matched `path.ends_with("members")` in the stepped-
  hiding check — renamed to `header-member-list`.

Re-validation (serial, cold): shell tests **30/30** (`cargo test
--locked`, EXIT:0); headless `--snap` at 1120×760 and 360×640 exit 0
(`/tmp/headless-layout3/`). The wide snap now reads as Discord:
categorized sidebar with selected `# getting-started`, channel header
with actions, avatar message rows with timestamps, member list with
presence dots, user panel, and a proper composer row. Remaining
known gaps (not skeleton): header action icons reuse INFO/STAR where
the catalog has no bell/pin/inbox/threads glyph; the `@𝖘𝖓𝖎𝖎𝖝.`
mention pill still tofus (mathematical-alphanumeric glyphs absent
from Hanken — fixture name, not layout). Nothing pushed.

### J25 — 2026-12-15: full feature parity + Serein palette/dimensions + Discord improvements

**Inventory (egui → Rune).** Every egui surface was inventoried
against the Rune shell: 16 settings pages (`crates/ui/src/settings.rs`
`Page::ALL`), Friends (Online/All/Pending/Blocked/Add), Search pane
+ Pins popout, Forum post list + post composer, Voice channel/call
stage, DM docked profile, Thread view/start, server rail folders,
channel browser/menus, profiles, polls, reactions, embeds,
attachments, stickers, components, onboarding, switcher, archives,
new-message, invites, server settings/admin, keybinds, storage,
updates, themes/extensions catalogs. The Rune shell previously had:
Chat (timeline/composer/markdown/embeds/attachments/reactions/spoiler
reveal), Channels sidebar, Voice stage (tiles), Forum overview stub,
Search stub, Settings stub (fonts+language+extensions catalog).

**Landed in `tools/rune-shell` (demo/offline seam, real state):**

- **Dimensions/palette:** Serein Standard dark (`#0e0e10` base,
  `#141416` sidebar, `#18181b` chat, `#202023` raised, `#27272a`
  border, `#ededed`/`#cfcfd4`/`#94949c` text, azure `#1a72e8`)
  replaces J24's Discord greys. Rail 64pt/40pt tiles (was 72/48),
  sidebar 236pt clamped 190..=360 preserving 260pt for conversation
  (egui `prepare_reading_sidebar`), channel rows 34pt, headers 48pt
  with bottom hairline, member rows 42pt, message avatars 40pt.
- **Timeline parity:** grouped rows (egui `RowGrouping`: same author,
  <300 s, no reply/system/unsupported) collapse to gutter-clock rows
  (40pt gutter, `HH:MM`), day dividers (`MM/DD/YYYY` with rules),
  egui header time (`Yesterday at …` / clock today / full date),
  virtual-row keys include grouping/day, estimates subtract the 52pt
  grouped savings and reserve embeds/attachments/reactions/
  components/stickers/poll chrome per egui's estimators.
- **Channel header:** `# name | topic` + border, thread/pin/members
  vector actions (local `ICON_THREAD/PIN/PEOPLE/BELL/GEAR/
  HEADPHONES/SEND` in `pages.rs` filling kit-glyph gaps), 144×28
  search pill opening the Search pane; pin toggles the Pins pane
  (`request_pins`), members toggles the member pane.
- **Friends page** (`Page::Friends`, rail Home navigates here):
  header tabs Online/All/Pending(n)/Blocked & Ignored/Add Friend
  (green), search field, `Heading — N` counts, 56pt person rows
  (40pt avatar + presence dot + name/status), empty states, Add
  Friend username field draining `add_friend`, Pending segmented
  Incoming/Outgoing with accept/reject affordances (display in
  demo; resolution drains via `resolve_friend_request` when wired
  by the desktop host — shell never connects).
- **Search/Pins panes** (320pt right panes): query field draining
  `request_search`, hit cards (avatar/author/time/excerpt) from
  `core.search.page`, pins list from the pins view; close returns
  to conversation.
- **Forum posts page:** for a selected forum (kind 15/16), New Post
  composer card (close/title/body/Cancel/Post draining
  `create_post`), Activity/Created sort toggle, post cards
  (thumb, title, pinned star, last-activity time, NEW badge via
  `post_unread`) opening the Thread page; empty state parity.
- **Voice detail:** tile grid (call participants → roster fallback,
  bounded 64) with video placeholders and muted badges, plus a
  controls row (mute/deafen/video/leave affordances). Wide
  selection of a voice channel routes here; `Page::Voice` too.
- **DM profile pane:** 1:1 DMs dock the recipient card (340pt,
  banner/avatar/name/username/bio/Message) instead of members,
  matching egui `dm_profile_panel`.
- **Thread page:** starter header (title + `Started from #parent`)
  over the normal conversation timeline, plus a Create Thread row
  (name field + button draining `Action::CreateThread`) when
  `can_create_thread` — Discord's thread chrome over Serein's
  timeline renderer.
- **Settings modal (full-window, Discord shape + Serein inventory):**
  232pt nav (search field filtering by label/description, three
  sections User/App/Customization, all 16 pages, logout row,
  `Serein <version>` + unofficial line), content pane with
  heading/description/close and a 720pt-capped scroll;
  narrow widths keep the page list stacked (egui pivots to a
  select at <620pt; shell stacks — recorded deviation). Pages:
  Account (banner/avatar/display-name/Managed-in-Discord/session),
  Profile (display name/bio/pronouns drafts draining
  `save_own_profile`), Messaging Permissions (spam radios,
  guild-scoped DM/filter switches, friend-source toggles,
  personalized + connected-games draining
  `update_messaging_permissions` Changes), Storage (clear-cache
  row), Appearance (theme preset swatches, accent swatch/reset,
  text-size steppers 80–125%, cosmetics switches, layout
  sidebar-width/members switches, font picker), Chat (reading
  switches bound to session prefs: animate GIFs, hide media
  links, blur spoilers, hide blocked, compact spacing, confirm
  links, emoticons, hidden channels, nitro suggestions),
  Notifications (overview/idle, sound volume + per-sound switches
  on `notification_preferences::Device`, badges), Voice (device
  selects, PTT switch, camera list, processing hint), Keybinds
  (Navigation/Chat/Voice action lists), Activity (share switch,
  current game, added games), Language & Time (language select
  draining `i18n::set_language`, 12/24h radios), General
  (startup/window/graphics rows), Network (mode select), Updates
  (version card + check button, disabled in demo), Themes +
  Extensions (catalog sections). Switches/sliders actually mutate
  shell prefs (session-local; persistence belongs to the desktop
  shell, as with reading prefs in egui). Settings is a
  full-window modal: `view()` returns it directly, replacing
  rail+sidebar+chat like egui's modal.
- **Skeleton placeholders:** `pages::skeleton_rows` (circle + two
  bars, muted@22% per egui `skeleton::fill`) for loading-shaped
  surfaces; forum/search empty states use it indirectly via
  `empty_state`.

**Still display/demo-only (honest boundaries, unchanged from J24):**
no transport/login/credential store (demo fixtures only by the
synthetic-data rule); avatar/nameplate artwork is initials tiles
(real CDN art is the media milestone); voice join/mute/camera and
friend accept/reject, profile save, and theme/accent selection
apply to session state/demo drains only — the desktop shell owns
persistence and the gateway. Server settings/admin, channel
browser/menus, onboarding, switcher, archives UI, polls authoring,
sticker/emoji/GIF pickers, and components rendering remain
unported surfaces (listed here so parity is not overstated);
message rendering itself (markdown/embeds/attachments/reactions/
spoilers via the earlier spikes) is at parity for the fixture.
Times are UTC (no TZ layer in the shell yet).

**Tests (serial, cold):** shell **32/32** (`cargo test --locked`,
EXIT:0) including new `settings_all_pages_mount` (all 16 nav
entries + modal) and `friends_page_mounts_tabs`; wide geometry
pins now assert rail 64 / sidebar 236 / day-divider / search pill /
grouped gutter-time. Headless `--snap` wide/settings/friends exit
0 (`/tmp/headless-layout5/`): wide reads Discord (grouped rows,
day dividers, search pill, vector header icons); settings is a
proper two-pane modal with working switches/steppers. Nothing
pushed.

### J26 — 2026-12-16: Rune as a pinned git dependency (opencode's exact rev)

Owner reversed decision #8: Rune is no longer a vendored source tree. Both
standalone Rune workspaces (`tools/rune-shell`, `tools/rune-spikes`) now use
git dependencies at anomalyco/opencode's exact dev pin,
`8da48832ac1b05584ce58d46d963120a4530b344` (2026-12-16, #8185), with all
Rune lines on the same URL and rev. Bump policy: only when a milestone or big
feature is finished, practically every day or two, not on upstream's own
~12-20 bumps/day cadence. Bumps must move the shell and spikes together and
keep the rev identical across every line.

Why the switch is safe now: at the J22 rev (`a817ed3c4`) upstream still had
six patched fork crates requiring downstream `[patch.crates-io]` entries;
at this rev upstream's root manifest has no patch table and no `vendor/`
directory, so the git dependency needs no fork patches. Serein's vendored
tree had zero local library edits (`SEREIN-PATCH.md`); its only changes were
manifest de-workspacing, which git dependencies resolve upstream instead.
Deleted `vendor/rune/` (7,807 tracked files, 155 MB) and its provenance file.
`cargo vendor --locked` vendors git sources too, so Flatpak's offline prep
keeps working; only the `git ls-files` copy of the Rune tree disappears.

Lockfiles regenerated for both workspaces. The shell's wasmi family was
re-pinned to 2.0.4 across `wasmi`, `wasmi_collections`, `wasmi_core`, and
`wasmi_ir` (J18: 2.0.6 renamed ops break 2.0.4's dispatch loop). Verified:
`cargo metadata --locked` for both workspaces, and `cargo check --locked` on
`tools/rune-shell` (7 pre-existing lint warnings, no errors). Not re-run:
the 32 shell tests, seven spikes, headless snaps, and Flatpak build; those
are the next milestone's validation, not blockers for the source switch.
