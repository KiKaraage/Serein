//! Spike 6 (RFC §6, owner Q3/Q8): Discord's overlapping hover toolbar +
//! touch equivalents (long-press, swipe) on Rune primitives.
//!
//! Current Serein (egui): the floating toolbar is painted in a child `Ui`
//! whose rect overlaps the row ABOVE (`toolbar_top` above the row rect,
//! `timeline.rs:5187`); pointer-inside-toolbar keeps the row active;
//! Shift reveals more actions. Owner decision: overlapping placement is
//! required (Discord UX fidelity), not a popover above the row.
//!
//! Rune idiom checked here:
//!  - toolbar as `El::anchored(key, Side::Top, Align::End, gap)` attached at
//!    the ROOT (to escape the scroll viewport's clipping ancestors, per
//!    `anchor.rs` docs), anchored to the hovered row's key;
//!  - hover state in app state (`hovered: Option<msg_id>` set from
//!    `on_hover`-style handlers / pointer position in tests);
//!  - long-press: `El::on_long_press` (0.5s default via
//!    `Runtime::touch_long_press`);
//!  - swipe: kit `SwipeRow` is exercised only as API surface (compile +
//!    mount); gesture physics need a windowed pass.
//!
//! Asserts headlessly:
//!  - an anchored toolbar mounted at root for a virtual row is present in
//!    the element tree and painted ABOVE its anchor row (rect.y < row.y);
//!  - it stays inside the window (clamped) at the top row (flip behaviour);
//!  - long-press handler is wired (state flips when the runtime's
//!    long-press fires — driven via pointer hold frames if exposed,
//!    otherwise API presence is recorded honestly).
//!
//! Kill criterion: overlapping placement cannot be expressed without a
//! custom compositor, or anchored overlays are clipped by the scroll
//! viewport even when mounted at root.
//!
//! Run: cargo run -p rune-spikes --bin hover_toolbar

use rune::{col, el, row, text, Align, Cx, El, Env, GrowthSpec, Runtime, ScrollSpec, Side};

#[derive(Default)]
struct Chat {
	hovered: Option<u64>,
	long_pressed: bool,
	swiped: Option<String>,
	lp_at: f64,
}

fn view(s: &Chat, _: &mut Cx<Chat>) -> El {
	let rows = col()
		.key("rows")
		.w_full()
		.growth(GrowthSpec::default())
		.virtual_rows(
			20,
			64.0,
			|_: &Chat, i| i.to_string().into(),
			|_: &Chat, i| {
				el().key(format!("row{i}"))
					.w_full()
					.h(64.0)
					.on_hover(move |s: &mut Chat| s.hovered = Some(i as u64))
					.on_long_press(|s: &mut Chat, _p, _tx| s.long_pressed = true)
					.on_drag(|s: &mut Chat, drag, _tx| {
						let dx = drag.dx;
						if dx.abs() > 60.0 {
							s.swiped = Some(if dx > 0.0 {
								"right".into()
							} else {
								"left".into()
							});
						}
					})
					.child(text(format!("message {i}")))
			},
		);
	let scroller = col()
		.key("scroll")
		.w_full()
		.grow(1.0)
		.scroll(ScrollSpec {
			stick_bottom: false,
		})
		.child(rows);
	let mut root = col().key("root").w_full().h_full().children([scroller]);
	if let Some(id) = s.hovered {
		// Mounted at root (escapes the scroll clip), above the hovered row,
		// aligned to its end — Discord's overlapping toolbar geometry.
		let toolbar = row()
			.key("hover-toolbar")
			.anchored(id.to_string(), Side::Top, Align::End, 0.0)
			.children([text("react").key("tb-react"), text("reply").key("tb-reply")]);
		root = root.child(toolbar);
	}
	root
}

fn check(name: &str, ok: bool, detail: String) {
	println!(
		"[{}] {}: {}",
		if ok { "PASS" } else { "FAIL" },
		name,
		detail
	);
	if !ok {
		std::process::exit(1);
	}
}

fn rect_of(rt: &Runtime<Chat>, key: &str) -> Option<[f32; 4]> {
	rt.elements()
		.iter()
		.find(|e| e.key.as_deref() == Some(key))
		.map(|e| e.rect)
}

fn main() {
	let mut rt = Runtime::new(Chat::default(), view, (600.0, 500.0), Env::new(true, 1.0));
	rt.frame(0.0);
	for _ in 0..4 {
		rt.frame(1.0 / 120.0);
	}
	if std::env::var("SPIKE_DEBUG").is_ok() {
		for e in rt.elements().iter().take(30) {
			println!("  el key={:?} path={} rect={:?}", e.key, e.path, e.rect);
		}
	}
	check(
		"rows mounted",
		rect_of(&rt, "0").is_some(),
		"row 0 present".into(),
	);

	// Hover a middle row: toolbar should mount and sit above it (overlap).
	rt.state.hovered = Some(5);
	rt.invalidate();
	rt.frame(1.0 / 120.0);
	for _ in 0..3 {
		rt.frame(1.0 / 120.0);
	}
	let (row5, tb) = (rect_of(&rt, "5"), rect_of(&rt, "hover-toolbar"));
	check(
		"toolbar mounted at root for hovered row",
		tb.is_some(),
		format!("toolbar={tb:?} row5={row5:?}"),
	);
	if let (Some(r), Some(t)) = (row5, tb) {
		check(
			"toolbar overlaps above its row",
			t[1] < r[1],
			format!("toolbar y={} row5 y={}", t[1], r[1]),
		);
	}

	// Hover the first row: anchored must flip/clamp inside the window
	// instead of painting off-screen above y=0 (Discord toolbar at top).
	rt.state.hovered = Some(0);
	rt.invalidate();
	rt.frame(1.0 / 120.0);
	for _ in 0..3 {
		rt.frame(1.0 / 120.0);
	}
	let tb0 = rect_of(&rt, "hover-toolbar");
	check(
		"top-row toolbar stays in window",
		tb0.map(|t| t[1] >= 0.0).unwrap_or(false),
		format!("toolbar at row0 = {tb0:?}"),
	);

	// No hover -> no toolbar.
	rt.state.hovered = None;
	rt.invalidate();
	rt.frame(1.0 / 120.0);
	for _ in 0..3 {
		rt.frame(1.0 / 120.0);
	}
	// Transition keeps a removed element mounted until its exit settles
	// (rune README: "`Transition` keeps removed keyed elements mounted until
	// their exit settles"). Assert that, plus eventual removal.
	let exiting = rt
		.elements()
		.iter()
		.any(|e| e.key.as_deref() == Some("hover-toolbar") && e.exiting);
	let still = rect_of(&rt, "hover-toolbar").is_some();
	for _ in 0..40 {
		rt.frame(1.0 / 120.0);
	}
	let gone = rect_of(&rt, "hover-toolbar").is_none();
	check(
		"exit transition then unmount",
		(exiting || still) && gone,
		format!("exiting={exiting} still_mounted={still} gone_after_settle={gone}"),
	);

	// --- Driven pass (owner Q3/Q8 windowed intent, headless Runtime) ---
	// Real pointer hover: move over row 3's centre. Rows are 64pt from y=0.
	// (Virtual list may remount; use the row's measured rect.)
	if let Some(r) = rect_of(&rt, "3") {
		rt.state.hovered = None;
		rt.invalidate();
		rt.frame(1.0 / 120.0);
		rt.pointer_move(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
		for _ in 0..4 {
			rt.frame(1.0 / 120.0);
		}
		check(
			"pointer_move hover sets row",
			rt.state.hovered == Some(3),
			format!("hovered={:?} (row3 rect={r:?})", rt.state.hovered),
		);
		// Snap hovered state (toolbar visible) vs not, via offscreen renderer.
		snap(&mut rt, "/tmp/spike6-hover.png");
		let hover_png = std::fs::metadata("/tmp/spike6-hover.png")
			.map(|m| m.len())
			.unwrap_or(0);
		check(
			"hover snap written",
			hover_png > 0,
			format!("bytes={hover_png} -> /tmp/spike6-hover.png"),
		);
		rt.state.hovered = None;
		rt.invalidate();
		rt.frame(1.0 / 120.0);
		for _ in 0..4 {
			rt.frame(1.0 / 120.0);
		}
		snap(&mut rt, "/tmp/spike6-rest.png");
		let rest_png = std::fs::metadata("/tmp/spike6-rest.png")
			.map(|m| m.len())
			.unwrap_or(0);
		check(
			"rest snap written",
			rest_png > 0,
			format!("bytes={rest_png} -> /tmp/spike6-rest.png"),
		);
	}

	// Touch long-press threshold: hold 0.49s (no fire), then 0.51s+ (fire).
	// Rune touch API takes an explicit timestamp.
	if let Some(r) = rect_of(&rt, "2") {
		let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
		rt.state.long_pressed = false;
		rt.touch(7, rune::TouchPhase::Started, cx, cy, 10.0);
		for i in 0..49 {
			rt.touch(
				7,
				rune::TouchPhase::Moved,
				cx,
				cy,
				10.0 + (i as f64 + 1.0) * 0.01,
			);
			rt.frame(0.01);
		}
		let early = rt.state.long_pressed;
		rt.touch(7, rune::TouchPhase::Moved, cx, cy, 10.55);
		for _ in 0..8 {
			rt.frame(0.01);
		}
		let late = rt.state.long_pressed;
		rt.touch(7, rune::TouchPhase::Ended, cx, cy, 10.65);
		rt.frame(0.01);
		check(
			"long-press threshold ~0.5s",
			!early && late,
			format!("fired_at_0.49s={early} fired_after_0.55s={late}"),
		);
	}

	// Swipe: drag right across a row beyond the 60pt threshold.
	if let Some(r) = rect_of(&rt, "4") {
		let y = r[1] + r[3] / 2.0;
		rt.state.swiped = None;
		rt.touch(9, rune::TouchPhase::Started, 40.0, y, 20.0);
		for i in 1..=10u32 {
			rt.touch(
				9,
				rune::TouchPhase::Moved,
				40.0 + i as f32 * 10.0,
				y,
				20.0 + i as f64 * 0.02,
			);
			rt.frame(0.02);
		}
		rt.touch(9, rune::TouchPhase::Ended, 140.0, y, 20.25);
		rt.frame(0.02);
		check(
			"swipe right recorded",
			rt.state.swiped.as_deref() == Some("right"),
			format!("swiped={:?}", rt.state.swiped),
		);
	}

	println!("hover_toolbar: all spike cases passed");
}

/// Render the current runtime to a PNG via Rune's offscreen renderer.
/// Skips silently (returns false) when no GPU adapter is available.
fn snap(rt: &mut Runtime<Chat>, path: &str) -> bool {
	use rune::render::{Gpu, Offscreen, Renderer, OFFSCREEN_FORMAT};
	let Some(gpu) = Gpu::test_headless() else {
		println!("  [SKIP] snap: no headless GPU adapter");
		return false;
	};
	let (w, h) = (600u32, 500u32);
	let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
	renderer.prepare(
		&gpu.device,
		&gpu.queue,
		&mut rt.text.atlas,
		&rt.instances,
		(w, h),
	);
	renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
	let target = Offscreen::new(&gpu.device, w, h).with_readback(&gpu.device);
	let mut enc = gpu.device.create_command_encoder(&Default::default());
	renderer.draw(&mut enc, &target.view, [0.0, 0.0, 0.0, 1.0]);
	target.copy(&mut enc);
	gpu.queue.submit([enc.finish()]);
	let out = target.read(&gpu.device);
	rune::render::write_png(std::path::Path::new(path), w, h, &out).is_ok()
}
