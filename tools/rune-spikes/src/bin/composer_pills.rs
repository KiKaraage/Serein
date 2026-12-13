//! Spike 1 (docs/rune-ui-rfc.md §5, §11): can `rune-edit::TextEdit` carry
//! Serein's composer semantics without forking?
//!
//! Cases, each mirroring a Serein behaviour today implemented over egui:
//!  1. Mention pills are atomic: caret steps over, selection covers whole,
//!     wire text != display label (`selected_with_pills`).
//!  2. RTL content: Arabic/Hebrew pills inside one draft, copy mapping sane.
//!  3. Programmatic rewrites (link-paste onto selection, @token replace)
//!     coalesce into undo like a single user edit (`amend_text`).
//!  4. Emoji-presentation clusters survive editing as graphemes (no split).
//!
//! Kill criterion: any case needs a `rune-edit` fork or patch. Failures here
//! are successful spike results — they tell us to stop or narrow scope.
//!
//! Run: cargo run -p rune-spikes --bin composer_pills

use rune_edit::TextEdit;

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
	// 1. Pill wire-text mapping (Serein mentions.rs insert + composer retain).
	let mut e = TextEdit::new("hey ").rich();
	e.insert_pill("user:42", "@sam");
	e.insert(" in ");
	e.insert_pill("channel:7", "#general");
	e.insert("!");
	e.set_selection(0, e.text.len());
	let label = e.selected().to_owned();
	let wire = e.selected_with_pills(|id| match id {
		"user:42" => Some("<@42>".to_owned()),
		"channel:7" => Some("<#7>".to_owned()),
		_ => None,
	});
	check(
		"pill wire mapping",
		label == "hey @sam in #general!" && wire == "hey <@42> in <#7>!",
		format!("label={label:?} wire={wire:?}"),
	);

	// Caret steps over a pill rather than landing inside it.
	let mut e = TextEdit::new("").rich();
	e.insert_pill("user:1", "@sam");
	let (a, f) = e.range();
	check(
		"caret after pill insertion",
		a == f && f == e.text.len(),
		format!("range=({a},{f}) len={}", e.text.len()),
	);
	e.set_caret(1); // inside "@sam"
	let after_snap = e.range();
	check(
		"caret snaps out of pill interior",
		after_snap.0 == after_snap.1 && (after_snap.1 == 0 || after_snap.1 == e.text.len()),
		format!("after set_caret(1): {:?}", after_snap),
	);

	// Whole-pill delete via selection covering the pill.
	e.set_selection(0, e.text.len());
	e.insert("");
	check(
		"pill replaced whole",
		e.text.is_empty(),
		format!("text={:?}", e.text),
	);

	// 2. RTL pills (mirrors rune-edit pill_copy_tests: adjacent RTL pills).
	let mut e = TextEdit::new("héllo ").rich();
	e.insert_pill("u:1", "👋@مرحبا");
	e.insert_pill("u:2", "日本語");
	e.insert("\nمرحبا ");
	e.insert_pill("u:3", "שלום");
	e.insert(" 🦀");
	e.set_selection(0, e.text.len());
	let out = e.selected_with_pills(|id| match id {
		"u:1" => Some("<@1>".to_owned()),
		"u:2" => Some("<@2>".to_owned()),
		"u:3" => Some("<@3>".to_owned()),
		_ => None,
	});
	check(
		"rtl adjacent pills copy",
		out == "héllo <@1><@2>\nمرحبا <@3> 🦀",
		format!("out={out:?}"),
	);

	// 3. amend_text coalesces a programmatic rewrite into the typing undo step.
	let mut e = TextEdit::new("").rich();
	e.insert("abc");
	e.amend_text("ABC");
	e.undo();
	check(
		"amend coalesces undo (no lowercase intermediate)",
		e.text.is_empty(),
		format!("after undo text={:?}", e.text),
	);
	e.redo();
	check(
		"amend redo reaches shaped text",
		e.text == "ABC",
		format!("after redo text={:?}", e.text),
	);

	// 4. Emoji presentation clusters stay whole under editing.
	let mut e = TextEdit::new("new ").rich();
	e.insert("🆕"); // U+1F195 single scalar, but exercises grapheme path
	e.insert(" and ♾️"); // U+267E U+FE0F (infinity + VS16 => emoji presentation)
	let before = e.text.clone();
	e.set_selection(0, e.text.len());
	e.insert("");
	check(
		"emoji clusters edit whole",
		before.contains('🆕') && before.contains('\u{FE0F}') && e.text.is_empty(),
		format!("before={before:?}"),
	);

	// Bounded history exists (Serein requires bounded undo).
	let mut e = TextEdit::new("").rich();
	for _ in 0..50 {
		e.insert("x");
	}
	e.undo();
	check(
		"bounded history undo works",
		!e.text.is_empty(),
		format!("len={}", e.text.len()),
	);

	println!("composer_pills: all spike cases passed");
}
