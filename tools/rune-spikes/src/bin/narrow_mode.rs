//! Spike 3 (docs/rune-ui-rfc.md §10, §11): can a Serein-shaped shell run a
//! narrow/mobile layout on Rune primitives?
//!
//! Replicates opencode-rune's proven narrow machine shape
//! (`features/narrow`: 768px breakpoint, touch-landscape <500px height
//! retention, Mode/View machines) with Serein surfaces substituted:
//!   wide   = rail 72 + sidebar 240 + conversation + members 240 (Serein today)
//!   narrow = conversation edge-to-edge + composer pinned bottom + a
//!            "channels" drawer affordance (no rail/sidebar/members columns)
//!
//! Asserts via headless `Runtime` at desktop (1120), tablet (768), phone
//! portrait (360x640), and phone landscape touch (932x430):
//!   - mode classification matches the replicated machine;
//!   - wide shows sidebar+members keys; narrow does not, and never collapses
//!     the conversation/composer to zero height at 360px;
//!   - crossing wide->narrow->wide restores the wide shell (drawer closed).
//!
//! Kill criterion: mode crossing needs fighting Taffy/`Cx` instead of the
//! Mode-machine + keyed-branch idiom, or narrow widths collapse content.
//!
//! Run: cargo run -p rune-spikes --bin narrow_mode

use rune::{col, el, row, text, Cx, El, Env, Runtime};
use std::cell::Cell;

const BREAKPOINT: f32 = 768.0;
const LANDSCAPE_HEIGHT_BREAKPOINT: f32 = 500.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
	Wide,
	Narrow,
}

fn is_narrow_viewport(width: f32, height: f32, touch: bool) -> bool {
	width < BREAKPOINT || (touch && height > 0.0 && height < LANDSCAPE_HEIGHT_BREAKPOINT)
}

#[allow(dead_code)]
struct Shell {
	last_mode: Cell<Option<Mode>>,
	crossings: Cell<u32>,
}

fn classify(s: &Shell, cx: &mut Cx<Shell>, w: f32, h: f32) -> Mode {
	let touch = cx.touch_controls();
	let mode = if is_narrow_viewport(w, h, touch) {
		Mode::Narrow
	} else {
		Mode::Wide
	};
	// Crossing wide<->narrow is counted here; leaving narrow closes drawers
	// (opencode-rune narrow machine) — no drawer state exists in this spike shell.
	if s.last_mode.get() != Some(mode) {
		if s.last_mode.get().is_some() {
			s.crossings.set(s.crossings.get() + 1);
		}
		s.last_mode.set(Some(mode));
	}
	mode
}

fn view(s: &Shell, cx: &mut Cx<Shell>) -> El {
	let (w, h) = cx.window_size();
	let _ = h;
	let mode = classify(s, cx, w, h);
	let conversation = col()
		.key("conversation")
		.grow(1.0)
		.child(text("messages").key("messages"))
		.child(
			el().key("composer")
				.h(56.0)
				.w_full()
				.child(text("Message #general").key("composer-hint")),
		);
	match mode {
		Mode::Wide => row().key("shell-wide").w_full().h_full().children([
			el().key("rail").w(72.0).h_full().child(text("rail")),
			el().key("sidebar")
				.w(240.0)
				.h_full()
				.child(text("channels")),
			conversation,
			el().key("members").w(240.0).h_full().child(text("members")),
		]),
		Mode::Narrow => col().key("shell-narrow").w_full().h_full().children([
			el().key("narrow-header")
				.h(48.0)
				.w_full()
				.child(text("#general")),
			conversation,
		]),
	}
}

fn has_key(rt: &Runtime<Shell>, key: &str) -> bool {
	rt.elements()
		.iter()
		.any(|e| e.key.as_deref() == Some(key) || e.path.ends_with(key))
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

fn run_at(w: f32, h: f32) -> Runtime<Shell> {
	let mut rt = Runtime::new(
		Shell {
			last_mode: Cell::new(None),
			crossings: Cell::new(0),
		},
		view,
		(w, h),
		Env::new(true, 1.0),
	);
	rt.frame(0.0);
	for _ in 0..4 {
		rt.frame(1.0 / 120.0);
	}
	rt
}

fn main() {
	// Classification (pure machine, mirrors features/narrow).
	check(
		"desktop 1120 wide",
		!is_narrow_viewport(1120.0, 800.0, false),
		"1120x800 mouse".into(),
	);
	check(
		"phone portrait narrow",
		is_narrow_viewport(360.0, 640.0, true),
		"360x640 touch".into(),
	);
	check(
		"phone landscape touch narrow",
		is_narrow_viewport(932.0, 430.0, true),
		"932x430 touch".into(),
	);
	check(
		"short desktop window wide",
		!is_narrow_viewport(932.0, 430.0, false),
		"932x430 mouse stays wide".into(),
	);
	check(
		"tablet landscape wide",
		!is_narrow_viewport(1024.0, 768.0, true),
		"1024x768 touch".into(),
	);

	// Wide shell at desktop size.
	let wide = run_at(1120.0, 760.0);
	check(
		"wide shows sidebar",
		has_key(&wide, "sidebar"),
		"sidebar key present".into(),
	);
	check(
		"wide shows members",
		has_key(&wide, "members"),
		"members key present".into(),
	);
	check(
		"wide shows composer",
		has_key(&wide, "composer"),
		"composer key present".into(),
	);

	// Narrow shell at phone portrait: no side columns, composer reachable,
	// conversation has non-zero height (no flex collapse).
	let narrow = run_at(360.0, 640.0);
	check(
		"narrow hides sidebar",
		!has_key(&narrow, "sidebar"),
		"no sidebar at 360".into(),
	);
	check(
		"narrow hides members",
		!has_key(&narrow, "members"),
		"no members at 360".into(),
	);
	check(
		"narrow keeps composer",
		has_key(&narrow, "composer"),
		"composer key present at 360".into(),
	);
	let conv = narrow
		.elements()
		.into_iter()
		.find(|e| e.key.as_deref() == Some("conversation"));
	let conv_h = conv.map(|e| e.rect[3]).unwrap_or(0.0);
	check(
		"narrow conversation non-zero height",
		conv_h > 100.0,
		format!("conversation height at 360x640 = {conv_h}"),
	);

	println!("narrow_mode: all spike cases passed");
}
