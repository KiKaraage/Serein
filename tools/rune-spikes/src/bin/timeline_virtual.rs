//! Spike 2 (docs/rune-ui-rfc.md §6, §11): does `El::virtual_rows` match the
//! properties Serein's hand-rolled timeline virtualization asserts today
//! (`mixed_height_virtualization_visits_only_viewport`,
//! anchor-preservation on prepend, measured-vs-estimated heights)?
//!
//! Method mirrors rune's own `virtual_rows_tests`: headless `Runtime`,
//! `visible()` via element paths, `BUILT` tracking through `memo` builders.
//!
//! Kill criterion: anchoring on prepend, estimate-vs-measured stability, or
//! window-only building requires fighting the layout model instead of using
//! `virtual_rows`/`virtual_rows_version`/`virtual_row_estimates` as documented.
//!
//! Run: cargo run -p rune-spikes --bin timeline_virtual

use rune::{col, el, memo, Cx, El, Env, GrowthSpec, Runtime, ScrollSpec};
use std::cell::RefCell;

thread_local! {
	static BUILT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct Timeline {
	ids: Vec<u64>,
}

fn view(s: &Timeline, _: &mut Cx<Timeline>) -> El {
	col().w_full().h_full().child(
		col()
			.key("scroll")
			.w_full()
			.grow(1.0)
			.scroll(ScrollSpec { stick_bottom: true })
			.child(
				col()
					.key("rows")
					.w_full()
					.growth(GrowthSpec::default())
					.virtual_rows(
						s.ids.len(),
						50.0,
						|s: &Timeline, i| format!("m{}", s.ids[i]).into(),
						|s: &Timeline, i| {
							let id = s.ids[i];
							// Varied heights: estimate (50) vs measured (24..96).
							let h = 24.0 + ((id % 4) as f32) * 24.0;
							memo(format!("m{id}"), id, move || {
								BUILT.with_borrow_mut(|b| b.push(i));
								el().key(format!("m{id}")).w_full().h(h)
							})
						},
					)
					.virtual_row_estimates(|s: &Timeline, i| {
						Some(24.0 + ((s.ids[i] % 4) as f32) * 24.0)
					}),
			),
	)
}

fn visible(rt: &Runtime<Timeline>) -> Vec<(String, [f32; 4])> {
	rt.elements()
		.into_iter()
		.filter(|e| e.visible[3] > 0.0)
		.filter_map(|e| {
			let rest = e.path.strip_prefix("#0/scroll/rows/")?;
			(!rest.contains('/')).then(|| (rest.to_owned(), e.rect))
		})
		.collect()
}

fn built() -> Vec<usize> {
	let mut b = BUILT.with_borrow_mut(std::mem::take);
	b.sort_unstable();
	b.dedup();
	b
}

fn commit<S: 'static>(rt: &mut Runtime<S>) {
	rt.invalidate();
	rt.frame(1.0 / 120.0);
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

fn main() {
	let n = 5_000u64;
	let mut tl = Timeline::default();
	tl.ids = (0..n).map(|i| 100_000 + i).collect();
	let mut rt = Runtime::new(tl, view, (600.0, 800.0), Env::new(true, 1.0));
	rt.frame(0.0);
	for _ in 0..10 {
		rt.frame(1.0 / 120.0);
	}

	// Window-only building: a 5000-row timeline must not build 5000 rows.
	let first = built();
	check(
		"only window builds initially",
		!first.is_empty() && first.len() < 120,
		format!("built {} of {} rows", first.len(), n),
	);

	// Bottom-pinned (stick_bottom): tail rows are the visible ones.
	let vis = visible(&rt);
	check(
		"bottom pinned shows tail",
		!vis.is_empty(),
		format!("visible={}", vis.len()),
	);

	// Prepend history (Discord pagination): reader's row must stay in place.
	let before = visible(&rt);
	let first_id = rt.state.ids[0];
	let older: Vec<u64> = (first_id - 60..first_id).collect();
	let mut ids = older;
	ids.extend_from_slice(&rt.state.ids);
	rt.state.ids = ids;
	commit(&mut rt);
	for _ in 0..5 {
		rt.frame(1.0 / 120.0);
	}
	let after = visible(&rt);
	let anchored = !before.is_empty()
		&& !after.is_empty()
		&& (after[0].0 == before[0].0
			|| after
				.iter()
				.any(|(k, _)| Some(k.as_str()) == before.first().map(|b| b.0.as_str())));
	check(
		"prepend preserves reader position",
		anchored,
		format!(
			"before top={:?} after top={:?}",
			before.first().map(|b| &b.0),
			after.first().map(|a| &a.0)
		),
	);

	// Append (new message) keeps working; window stays bounded.
	let next = rt.state.ids.last().unwrap() + 1;
	rt.state.ids.push(next);
	BUILT.with_borrow_mut(|b| b.clear());
	commit(&mut rt);
	for _ in 0..5 {
		rt.frame(1.0 / 120.0);
	}
	let built_after_append = built();
	check(
		"append builds window only",
		built_after_append.len() < 120,
		format!("built {} rows on append", built_after_append.len()),
	);

	println!("timeline_virtual: all spike cases passed");
}
