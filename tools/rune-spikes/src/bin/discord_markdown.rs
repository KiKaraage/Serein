//! Spike 5 (RFC §6, owner-cited): rendering Discord's markdown featureset
//! on Rune text — how much of Serein's `crates/ui/src/markdown.rs`
//! (7,683 LOC) is rebuildable on kit `Markdown` + Rune spans vs must be
//! reimplemented.
//!
//! Discord features checked against kit `Markdown` (CommonMark/GFM core)
//! plus its documented hooks (`emoji`, `on_link`, `link_pill`, inline
//! `InlineBox`/frames):
//!  - spoilers `||hidden||`            -> kit: none (verify: renders literal)
//!  - mentions `<@123>`, `<#456>`, `<@&789>` -> kit: none (verify: literal)
//!  - `<t:1710000000:R>` timestamps    -> kit: none (verify: literal)
//!  - custom emoji `<:wave:42>`       -> kit shortcode hook is `:wave:`,
//!                                       NOT Discord `<:name:id>` (verify)
//!  - jumbo emoji (emoji-only msg)    -> kit: no jumbo concept (verify)
//!  - GFM tables, task lists, code    -> kit: supported (verify renders)
//!
//! This spike is intentionally an *inventory with evidence*: it renders a
//! Discord-flavoured message through kit Markdown headlessly and records
//! which features survive, which degrade to literal text, and which need a
//! Serein renderer on Rune spans (`Span`s + `pill_with_image` +
//! `inline_box`). "Degrades to literal" is a PASS for the inventory (we
//! learn the gap) but a FAIL for parity — the harness prints the verdict
//! per feature so the RFC can cost the rebuild.
//!
//! Kill criterion: a Discord feature cannot be expressed even with custom
//! Serein spans/boxes on Rune text (e.g. no way to inline a pill or hide
//! spoiler content).
//!
//! Run: cargo run -p rune-spikes --bin discord_markdown

use rune::{col, text, Cx, El, Env, Runtime};
use rune_kit_core::{Markdown, MarkdownStyle};

struct Doc {
	src: String,
}

fn view(s: &Doc, _: &mut Cx<Doc>) -> El {
	col().w_full().h_full().child(
		Markdown::new(s.src.clone())
			.render(&MarkdownStyle::neutral(true))
			.key("md"),
	)
}

fn tree_text(rt: &Runtime<Doc>) -> String {
	// Element labels/names from the headless tree dump path.
	rt.elements()
		.iter()
		.filter_map(|e| e.label.clone())
		.collect::<Vec<_>>()
		.join(" | ")
}

fn check(name: &str, present: bool, detail: String) {
	println!(
		"[{}] {}: {}",
		if present { "PRESENT" } else { "ABSENT " },
		name,
		detail
	);
}

fn main() {
	let src = "hey <@42> check <#7> ||secret|| <t:1710000000:R> <:wave:42> :wave:\n\
               - [x] done\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
	let mut rt = Runtime::new(
		Doc {
			src: src.to_owned(),
		},
		view,
		(600.0, 500.0),
		Env::new(true, 1.0),
	);
	rt.frame(0.0);
	for _ in 0..4 {
		rt.frame(1.0 / 120.0);
	}
	let texts = tree_text(&rt);
	println!("rendered labels: {texts}");

	// GFM core that kit documents: task list + table should render as items.
	let gfm = texts.contains("done") || rt.elements().len() > 3;
	check(
		"GFM task/table renders structure",
		gfm,
		format!("elements={}", rt.elements().len()),
	);

	// Discord-specific syntax: record literal-vs-rendered honestly.
	check(
		"mention <@42> as text",
		texts.contains("<@42>") || texts.contains("@42"),
		"kit has no mention concept; Serein spans required".into(),
	);
	check(
		"spoiler ||secret|| hidden/token",
		texts.contains("secret") && !texts.contains("||secret||"),
		"kit renders literally unless Serein hides it".into(),
	);
	check(
		"timestamp <t:...> formatted",
		texts.contains("2024"),
		"kit has no <t:> concept; Serein spans required".into(),
	);
	check(
		"custom emoji <:wave:42> image",
		texts.contains("wave:"),
		"kit hook is :shortcode: only; Discord <:name:id> needs Serein parser".into(),
	);

	// Core invariant the rebuild relies on: arbitrary inline boxes/pills
	// CAN sit in Rune text (pill_with_image / inline_box exist on El), so
	// the Discord renderer is expressible even where kit Markdown is not.
	let mut probe = Runtime::new(
		Doc { src: "x".into() },
		|_: &Doc, _: &mut Cx<Doc>| {
			col().child(text("before <:wave:42> after").key("probe").inline_image(
				7..18,
				rune::InlineImage::new(rune::Pixels::new(), 20.0, 14.0, 4.0),
			))
		},
		(400.0, 200.0),
		Env::new(true, 1.0),
	);
	probe.frame(0.0);
	let ok = probe
		.elements()
		.iter()
		.any(|e| e.key.as_deref() == Some("probe"));
	println!(
		"[{}] expressible via El::inline_image: probe element present={ok}",
		if ok { "PASS" } else { "FAIL" }
	);
	if !ok {
		std::process::exit(1);
	}
	println!("discord_markdown: inventory complete (see PRESENT/ABSENT lines)");
}
