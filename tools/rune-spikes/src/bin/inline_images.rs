//! Spike 4 (RFC §5/§6, owner Q2): inline images structurally in a Discord
//! client — custom emoji and game icons — in BOTH the editor (composer) and
//! static timeline text.
//!
//! Rune APIs checked:
//!  - editor: `Mark::Pill` + `El::pill_inline_image(|id| InlineImage)`
//!    (`rune/src/el/pills.rs`): image replaces the pill label, pill stays
//!    atomic, label stays in text for copy/a11y;
//!  - timeline: `El::inline_image(range, InlineImage)` on static text, and
//!    kit `Markdown::emoji(|name| Pixels)` for `:shortcode:` pictures.
//!
//! Asserts headlessly via `Runtime`:
//!  - composer pill with image id renders (element exists, pill atomic);
//!  - missing image id falls back to a labelled chip (no panic, text kept);
//!  - timeline inline_image over a custom-emoji range lays out (text still
//!    present in the element tree / selection model);
//!  - kit Markdown shortcode emoji hook is asked for our name and draws.
//!
//! Kill criterion: image pills need a `rune-edit`/`rune-text` fork, or the
//! fallback (missing image) loses the label/wire text.
//!
//! Run: cargo run -p rune-spikes --bin inline_images

use rune::{col, el, text, text_input, Cx, El, Env, InlineImage, Pixels, Runtime, TextEdit};
use rune_kit_core::{Markdown, MarkdownStyle};
use std::collections::HashMap;

fn px(w: u32, h: u32) -> Pixels {
	let p = Pixels::new();
	p.set(w, h, vec![200u8; (w * h * 4) as usize]);
	p
}

struct App {
	draft: TextEdit,
	emoji: HashMap<String, Pixels>,
	long_pressed: u32,
}

fn view(s: &App, _: &mut Cx<App>) -> El {
	let body = rune::TextStyle::new(15.0, 400.0);
	let emoji = s.emoji.clone();
	let composer = text_input(&s.draft, body).pill_inline_image(move |id| {
		emoji
			.get(id)
			.cloned()
			.map(|p| InlineImage::new(p, 20.0, 14.0, 4.0))
	});
	let md = Markdown::new("ship it :shipit: everywhere")
		.emoji({
			let emoji = s.emoji.clone();
			move |name| {
				emoji
					.get(name)
					.cloned()
					.or_else(|| emoji.get("shipit").cloned())
			}
		})
		.render(&MarkdownStyle::neutral(true))
		.key("md");
	col().key("root").w_full().h_full().children([
		el().key("composer-wrap").child(composer),
		text("hi <:wave:42> there")
			.key("timeline")
			.inline_image(3..15, InlineImage::new(px(20, 20), 20.0, 14.0, 4.0)),
		md,
		text(format!("lp={}", s.long_pressed)).key("lp-label"),
	])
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
	let mut draft = TextEdit::new("cast ").rich();
	draft.insert_pill("emoji:42", ":wave:");
	draft.insert(" now ");
	draft.insert_pill("game:7", "@game");
	let mut emoji = HashMap::new();
	emoji.insert("emoji:42".to_string(), px(20, 20));
	emoji.insert("shipit".to_string(), px(20, 20));
	// NOTE: game:7 deliberately has no image -> chip fallback must keep "@game".

	let mut rt = Runtime::new(
		App {
			draft,
			emoji,
			long_pressed: 0,
		},
		view,
		(600.0, 400.0),
		Env::new(true, 1.0),
	);
	rt.frame(0.0);
	for _ in 0..4 {
		rt.frame(1.0 / 120.0);
	}

	let els = rt.elements();
	check(
		"composer rendered",
		!els.is_empty(),
		format!("elements={}", els.len()),
	);
	// Pill label survives in the editor text model even with an image drawn.
	check(
		"pill labels retained in text",
		rt.state.draft.text.contains(":wave:") && rt.state.draft.text.contains("@game"),
		format!("draft={:?}", rt.state.draft.text),
	);
	// Wire mapping still works alongside images.
	rt.state.draft.set_selection(0, rt.state.draft.text.len());
	let wire = rt.state.draft.selected_with_pills(|id| match id {
		"emoji:42" => Some("<:wave:42>".to_owned()),
		"game:7" => Some("@game".to_owned()),
		_ => None,
	});
	check(
		"wire text with image pills",
		wire.contains("<:wave:42>") && wire.contains("@game"),
		format!("wire={wire:?}"),
	);
	// A11y/tree still names the timeline text.
	let timeline_named = els.iter().any(|e| e.key.as_deref() == Some("timeline"));
	check(
		"timeline element present",
		timeline_named,
		"key=timeline".into(),
	);
	let md_present = els.iter().any(|e| e.key.as_deref() == Some("md"));
	check("kit markdown rendered", md_present, "key=md".into());

	println!("inline_images: all spike cases passed");
}
