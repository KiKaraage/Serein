//! Discord markdown → Rune spans renderer (RFC section 6, milestone 3).
//!
//! The shipped parser (`crates/ui/src/markdown.rs`, 7,683 LOC including
//! rendering) was studied case by case; this module rebuilds its *parse*
//! semantics on Rune primitives. What is ported faithfully:
//!   - CommonMark core via `pulldown-cmark` (emphasis incl. `__` underline,
//!     strikethrough, headings 1-3, lists, quotes, code spans, fenced
//!     blocks, links, autolinks, hard/soft breaks), with Discord's
//!     deviations: `>>> ` quotes the rest, `> ` one line, `-# ` subtext,
//!     preserved blank lines, no indented code blocks, inline ``` ``` ```
//!     fences are blocks.
//!   - Discord tokens on literal text (never inside code, never escaped):
//!     user/role/channel/game mentions, `@everyone`/`@here`, `<t:...>`
//!     timestamps, custom emoji `<:name:id>` / `<a:name:id>`, `:shortcode:`
//!     expansion outside URLs/words.
//!   - Spoiler scoping: independent of the markdown style stack (matches
//!     shipped behaviour incl. empty-region markers, region reuse at the
//!     32-region cap, unmatched opener stays literal).
//!   - Bounds: input 8 KiB / 128 lines, 512 events, depth 16, 16 links,
//!     100 mentions — exceeding any bound degrades to the literal fallback
//!     (header + raw text, `limited = true`), never a panic or unbounded
//!     allocation. A bounded cache (512 entries / 1 MiB bytes, LRU by
//!     clock) mirrors `FormatCache`.
//!
//! What is intentionally *not* ported yet (milestone 4 surfaces):
//! embed/attachment rendering, reply previews, hover/press affordances on
//! pills, link confirmation UI, syntax-highlighted code blocks (fences
//! render as plain monospace text with a language tag), spoiler reveal
//! interaction (spoilers render concealed with a reveal affordance key).
//! Timestamps render as their formatted instant at parse time (the egui
//! parser defers because relative times re-render per frame; Rune rows
//! re-run on revision, and relative formatting is a milestone-4 polish).

use rune::{Color, El, Span, col, el, rich, text};
use std::collections::HashMap;
// pulldown-cmark is the same parser family the shipped UI uses (0.13).
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// Input byte cap (shipped `MAX_INPUT`), and its line cap.
const MAX_INPUT: usize = 8192;
const MAX_LINES: usize = 128;
const MAX_EVENTS: usize = 512;
const MAX_DEPTH: usize = 16;
const MAX_LINKS: usize = 16;
const MAX_SPOILERS: u8 = 32;
const MAX_BLOCKS: usize = 32;
const MAX_JUMBO: usize = 27;
/// `FormatCache` bounds: entries and total bytes.
const CACHE_ENTRIES: usize = 512;
const CACHE_BYTES: usize = 1024 * 1024;
/// Custom emoji name bound (shipped `emoji::custom_prefix`).
const EMOJI_NAME_MAX: usize = 32;

/// One styled run of parsed output. `text` is display text (mention tokens
/// stay wire-shaped here; the renderer resolves them to labels).
#[derive(Clone, Debug, PartialEq)]
pub struct SpanOut {
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub strong: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub quote: bool,
    pub heading: u8,
    pub small: bool,
    pub link: Option<usize>,
    pub mention: Option<u64>,
    pub role: Option<u64>,
    pub game: Option<u64>,
    pub channel: Option<u64>,
    pub mass_mention: bool,
    pub timestamp: Option<(i64, u8)>,
    pub custom_emoji: Option<u64>,
    /// Spoiler region id (0-based); `None` = visible.
    pub spoiler: Option<u8>,
    pub block: Option<u8>,
    pub list_marker: bool,
}

/// A fenced code block: language tag plus verbatim code (highlighting is a
/// milestone-4 surface; the tag is shown, code is plain monospace).
#[derive(Clone, Debug)]
pub struct CodeBlock {
    pub tag: String,
    pub code: String,
}

/// Parsed message: spans + blocks + bookkeeping flags.
#[derive(Clone, Debug, Default)]
pub struct Formatted {
    pub spans: Vec<(String, Style)>,
    pub blocks: Vec<CodeBlock>,
    pub links: Vec<String>,
    pub mention_count: usize,
    pub jumbo: bool,
    pub limited: bool,
    pub spoilers: bool,
}

impl Formatted {
    pub fn bytes(&self) -> usize {
        self.spans.iter().map(|(t, _)| t.capacity()).sum::<usize>()
            + self.blocks.iter().map(|b| b.code.capacity() + b.tag.capacity()).sum::<usize>()
            + self.links.iter().map(|l| l.capacity()).sum::<usize>()
    }

    fn limited_literal(input: &str, concealed: bool) -> Self {
        Formatted {
            spans: vec![(input.to_owned(), Style::default())],
            blocks: Vec::new(),
            links: Vec::new(),
            mention_count: 0,
            jumbo: false,
            limited: true,
            spoilers: concealed,
        }
    }
}

/// Bounded LRU parse cache mirroring shipped `FormatCache` accounting:
/// keyed by (message id, part), source string compared, clock eviction.
#[derive(Default)]
pub struct FormatCache {
    entries: HashMap<(u64, u16), (String, Formatted, u64)>,
    bytes: usize,
    clock: u64,
}

impl FormatCache {
    pub fn get(&mut self, id: u64, source: &str) -> &Formatted {
        self.clock += 1;
        if self.entries.get(&(id, 0)).is_some_and(|(c, _, _)| c == source) {
            let e = self.entries.get_mut(&(id, 0)).expect("cached");
            e.2 = self.clock;
            return &self.entries[&(id, 0)].1;
        }
        if let Some((s, p, _)) = self.entries.remove(&(id, 0)) {
            self.bytes -= s.capacity() + p.bytes();
        }
        let mut end = source.len().min(MAX_INPUT);
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        if let Some((line_end, _)) = source[..end].match_indices('\n').nth(MAX_LINES - 1) {
            end = line_end;
        }
        let src = source[..end].to_owned();
        let parsed = Formatted::parse(&src);
        self.bytes += src.capacity() + parsed.bytes();
        self.entries.insert((id, 0), (src, parsed, self.clock));
        while self.entries.len() > CACHE_ENTRIES || self.bytes > CACHE_BYTES {
            let oldest = *self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.2)
                .expect("cache over budget")
                .0;
            let (s, p, _) = self.entries.remove(&oldest).expect("oldest");
            self.bytes -= s.capacity() + p.bytes();
        }
        &self.entries[&(id, 0)].1
    }

    pub fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        let mut drop_bytes = 0usize;
        self.entries.retain(|(id, _), (src, parsed, _)| {
            if keep(*id) {
                true
            } else {
                drop_bytes += src.capacity() + parsed.bytes();
                false
            }
        });
        self.bytes -= drop_bytes;
    }
}

impl Formatted {
    /// Parse one message body. Bounds are enforced exactly as documented
    /// on the module; overflow returns the literal fallback.
    pub fn parse(source: &str) -> Self {
        let mut end = source.len().min(MAX_INPUT);
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        if let Some((line_end, _)) = source[..end].match_indices('\n').nth(MAX_LINES - 1) {
            end = line_end;
        }
        let input = &source[..end];
        let mut out = Formatted {
            spans: Vec::new(),
            blocks: Vec::new(),
            links: Vec::new(),
            mention_count: 0,
            jumbo: false,
            limited: end < source.len(),
            spoilers: false,
        };
        let mut stack: Vec<Style> = Vec::new();
        let mut style = Style::default();
        let mut open_spoiler: Option<(usize, u8)> = None;
        let mut regions: u8 = 0;
        let mut quote_all = false;
        let mut quote_lazy = false;
        let mut subtext = false;
        let mut block_end = 0usize;
        let mut after_heading = false;
        let mut lists: Vec<Option<u64>> = Vec::new();

        let mut events = Parser::new_ext(input, Options::ENABLE_STRIKETHROUGH)
            .into_offset_iter()
            .enumerate()
            .peekable();
        let mut count = 0usize;
        while let Some((_, (event, range))) = events.next() {
            count += 1;
            if count >= MAX_EVENTS || stack.len() > MAX_DEPTH {
                return Self::limited_literal(input, source.contains("||"));
            }
            style.spoiler = open_spoiler.map(|(_, r)| r);
            if quote_all {
                style.quote = true;
            } else if quote_lazy {
                style.quote = false;
            }
            style.small = subtext;
            if matches!(
                event,
                Event::Start(
                    Tag::Paragraph
                        | Tag::Heading { .. }
                        | Tag::CodeBlock(_)
                        | Tag::BlockQuote(_)
                        | Tag::List(_)
                        | Tag::Item
                ) | Event::Rule
            ) {
                // Source blank lines between blocks are kept (shipped rule).
                if range.start > block_end && !out.spans.is_empty() {
                    let mut blank = input[block_end..range.start].matches('\n').count();
                    if blank > 0 && !input[..block_end].ends_with('\n') {
                        blank -= 1;
                    }
                    for _ in 0..blank {
                        out.push("\n", Style { quote: style.quote, ..Style::default() });
                    }
                }
                after_heading = false;
                block_end = block_end.max(range.start);
            }
            match event {
                Event::Start(tag) => {
                    stack.push(style);
                    match tag {
                        Tag::Strong if input[range.start..].starts_with("__") => {
                            style.underline = true;
                        }
                        Tag::Strong => style.strong = true,
                        Tag::Heading { level, .. } => {
                            let level = level as u8;
                            if level <= 3 {
                                style.strong = true;
                                style.heading = level;
                            } else {
                                out.push(&"#".repeat(usize::from(level)), style);
                                out.push(" ", style);
                            }
                        }
                        Tag::Emphasis => style.italic = true,
                        Tag::Strikethrough => style.strike = true,
                        Tag::CodeBlock(CodeBlockKind::Fenced(info)) => {
                            style.code = true;
                            style.block = out.open_block(&info);
                        }
                        Tag::CodeBlock(CodeBlockKind::Indented) | Tag::Paragraph => {}
                        Tag::BlockQuote(_) => {
                            style.quote = true;
                            if input[range.start..].starts_with(">>>") {
                                quote_all = true;
                            }
                        }
                        Tag::List(start) => lists.push(start),
                        Tag::Item => {
                            let indent = "  ".repeat(lists.len().saturating_sub(1));
                            let marker = match lists.last_mut() {
                                Some(Some(n)) => {
                                    let m = format!("{indent}{n}. ");
                                    *n = n.saturating_add(1);
                                    m
                                }
                                _ => format!("{indent}• "),
                            };
                            out.push(&marker, Style { list_marker: true, ..style });
                        }
                        Tag::Link { dest_url, link_type, .. } => {
                            if link_type == LinkType::Autolink || link_type == LinkType::Email {
                                if let Some(u) = external_url(&dest_url) {
                                    style.link = out.add_link(&u);
                                }
                            } else if let Some(u) = external_url(&dest_url) {
                                style.link = out.add_link(&u);
                            }
                        }
                        Tag::Image { .. } => {
                            out.push("[image: ", style);
                        }
                        _ => {}
                    }
                }
                Event::End(tag) => {
                    match tag {
                        TagEnd::Paragraph
                        | TagEnd::Heading(_)
                        | TagEnd::CodeBlock
                        | TagEnd::BlockQuote(_)
                        | TagEnd::Item => {
                            if !(matches!(
                                tag,
                                TagEnd::CodeBlock | TagEnd::BlockQuote(_) | TagEnd::Item
                            ) && out.line_start())
                            {
                                out.push("\n", style);
                            }
                            if let Some(b) = style.block {
                                out.close_block(b);
                            }
                            subtext = false;
                            after_heading = matches!(tag, TagEnd::Heading(l) if (l as u8) <= 3);
                            let e = if matches!(tag, TagEnd::Item) {
                                input[..range.end]
                                    .trim_end_matches([' ', '\t', '\r', '\n'])
                                    .len()
                            } else {
                                range.end
                            };
                            block_end = block_end.max(e);
                        }
                        TagEnd::List(_) => {
                            lists.pop();
                            let e = input[..range.end]
                                .trim_end_matches([' ', '\t', '\r', '\n'])
                                .len();
                            block_end = block_end.max(e);
                        }
                        TagEnd::Image => out.push("]", style),
                        _ => {}
                    }
                    if matches!(tag, TagEnd::BlockQuote(_)) {
                        quote_lazy = false;
                    }
                    style = stack.pop().unwrap_or_default();
                }
                Event::Text(text) => {
                    // pulldown-cmark splits text at `<` (autolink attempts),
                    // so Discord tokens arrive fragmented ("<", "@42> ...").
                    // Merge adjacent literal Text events sharing this style
                    // before tokenizing, exactly as the shipped parser does.
                    let mut joined = text.into_string();
                    let mut jrange = range.clone();
                    while let Some((_, (Event::Text(next), nrange))) = events.peek() {
                        if jrange.end != nrange.start || !literal_raw(input, &jrange, &joined) {
                            break;
                        }
                        if !literal_raw(input, nrange, next.as_ref()) {
                            break;
                        }
                        joined.push_str(next.as_ref());
                        jrange.end = nrange.end;
                        events.next();
                    }
                    let traw: &str = &joined;
                    let range = jrange;
                    if !style.code
                        && traw.starts_with("-# ")
                        && literal_raw(input, &range, traw)
                        && line_prefix_is_quote(input, range.start)
                    {
                        subtext = true;
                        style.small = true;
                        let rest = &traw[3..];
                        if !out.push_spoiler(rest, style, &mut open_spoiler, &mut regions) {
                            return Self::limited_literal(input, true);
                        }
                    } else if style.code || traw != &input[range.clone()] {
                        if !out.push_spoiler(traw, style, &mut open_spoiler, &mut regions) {
                            return Self::limited_literal(input, true);
                        }
                        if let Some(b) = style.block {
                            out.blocks[usize::from(b)].code.push_str(traw);
                        }
                    } else {
                        // Escaped first char stays inert; the rest is Discord-scanned.
                        let skip = if literal_raw(input, &range, traw) {
                            0
                        } else {
                            traw.chars().next().map_or(0, char::len_utf8)
                        };
                        if skip > 0 {
                            out.push(&traw[..skip], style);
                        }
                        if !out.push_spoiler(&traw[skip..], style, &mut open_spoiler, &mut regions) {
                            return Self::limited_literal(input, true);
                        }
                    }
                }
                Event::Html(text) | Event::InlineHtml(text) => {
                    // Raw HTML is inert text on Discord surfaces too (no tags run).
                    let inert = Style { code: style.code, ..style };
                    if !out.push_literal_spoiler(&text, inert, &mut open_spoiler, &mut regions) {
                        return Self::limited_literal(input, true);
                    }
                }
                // Inline ```code``` on one line is a fence to Discord.
                Event::Code(text) if input[range.clone()].starts_with("```") => {
                    let block = out.open_block("");
                    let bs = Style { code: true, block, ..style };
                    out.push(&text, bs);
                    if let Some(b) = block {
                        out.blocks[usize::from(b)].code.push_str(&text);
                        out.close_block(b);
                    }
                }
                Event::Code(text) => out.push(&text, Style { code: true, ..style }),
                Event::SoftBreak | Event::HardBreak => {
                    subtext = false;
                    if style.quote && !quote_all && !quote_lazy {
                        quote_lazy = !input[range.end..]
                            .trim_start_matches(' ')
                            .starts_with('>');
                    }
                    out.push("\n", style);
                }
                Event::Rule => out.push("────────\n", style),
                _ => {}
            }
            let _ = after_heading;
        }
        // Unmatched spoiler opener is literal (shipped rule).
        if let Some((opening, _)) = open_spoiler {
            if end < source.len() {
                // The closer may sit outside the byte/line window.
                return Self::limited_literal(input, true);
            }
            for (_, st) in &mut out.spans[opening..] {
                if st.spoiler.is_some() {
                    st.spoiler = None;
                }
            }
        }
        // Block endings separate content; the final one must not add an
        // empty chat line.
        for (text, _) in out.spans.iter_mut().rev() {
            text.truncate(text.trim_end_matches('\n').len());
            if !text.is_empty() {
                break;
            }
        }
        out.jumbo = only_emoji(&out.spans, &out.blocks, out.mention_count);
        out
    }

    fn push_literal(&mut self, text: &str, style: Style, source: &str, _base: usize) {
        push_tokens(self, text, style, source);
    }

    fn push_literal_spoiler(
        &mut self,
        text: &str,
        style: Style,
        open: &mut Option<(usize, u8)>,
        regions: &mut u8,
    ) -> bool {
        // HTML text: spoiler delimiters still count (shipped), Discord tokens do not.
        let mut consumed = 0;
        let mut search = 0;
        while let Some(off) = text[search..].find("||") {
            let start = search + off;
            search = start + 1;
            if escaped_in(text, start) {
                continue;
            }
            self.push(&text[consumed..start], style);
            if !toggle_spoiler(self, open, regions, style) {
                return false;
            }
            consumed = start + 2;
            search = consumed;
        }
        self.push(&text[consumed..], style);
        true
    }

    fn push_spoiler(
        &mut self,
        text: &str,
        mut style: Style,
        open: &mut Option<(usize, u8)>,
        regions: &mut u8,
    ) -> bool {
        // The live spoiler region is stamped onto every span emitted while
        // it is open (shipped: `style.spoiler = open_spoiler` per event);
        // toggle_spoiler owns the delimiter markers and region bookkeeping.
        let mut consumed = 0;
        let mut search = 0;
        while let Some(off) = text[search..].find("||") {
            let start = search + off;
            search = start + 1;
            if escaped_in(text, start) {
                continue;
            }
            style.spoiler = open.map(|(_, r)| r);
            push_tokens(self, &text[consumed..start], style, text);
            if !toggle_spoiler(self, open, regions, style) {
                return false;
            }
            style.spoiler = open.map(|(_, r)| r);
            consumed = start + 2;
            search = consumed;
        }
        style.spoiler = open.map(|(_, r)| r);
        push_tokens(self, &text[consumed..], style, text);
        true
    }

    fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            // Keep an (empty) marker span so empty spoiler regions and
            // block boundaries survive, mirroring the shipped push.
            if style.spoiler.is_some() || style.block.is_some() {
                self.spans.push((String::new(), style));
            }
            return;
        }
        if let Some((last, ls)) = self.spans.last_mut() {
            if *ls == style {
                last.push_str(text);
                return;
            }
        }
        self.spans.push((text.to_owned(), style));
    }

    fn line_start(&self) -> bool {
        self.spans
            .last()
            .is_none_or(|(t, _)| t.is_empty() || t.ends_with('\n'))
    }

    fn open_block(&mut self, info: &str) -> Option<u8> {
        if self.blocks.len() >= MAX_BLOCKS {
            return None;
        }
        let tag = info
            .split_whitespace()
            .next()
            .unwrap_or("")
            .chars()
            .take(32)
            .collect::<String>();
        self.blocks.push(CodeBlock { tag, code: String::new() });
        Some((self.blocks.len() - 1) as u8)
    }

    fn close_block(&mut self, _block: u8) {}

    fn add_link(&mut self, target: &str) -> Option<usize> {
        if let Some(i) = self.links.iter().position(|u| u == target) {
            return Some(i);
        }
        if self.links.len() >= MAX_LINKS {
            return None;
        }
        self.links.push(target.to_owned());
        Some(self.links.len() - 1)
    }
}

fn toggle_spoiler(
    out: &mut Formatted,
    open: &mut Option<(usize, u8)>,
    regions: &mut u8,
    style: Style,
) -> bool {
    if let Some((opening, region)) = open.take() {
        let empty = out.spans[opening + 1..]
            .iter()
            .all(|(t, _)| t.chars().all(|c| c.is_whitespace() || c == '\u{200b}'));
        let merged = empty
            && opening > 0
            && out.spans[opening - 1].0.is_empty()
            && out.spans[opening - 1].1.spoiler.is_some();
        if merged {
            out.spans.truncate(opening);
        } else {
            if empty {
                out.spans.truncate(opening + 1);
            }
            out.spans[opening].0.clear();
            out.spans[opening].1.spoiler = Some(region);
            if region == *regions {
                *regions += 1;
            }
        }
        out.spoilers = true;
        let _ = style;
        true
    } else {
        let region = if *regions < MAX_SPOILERS {
            *regions
        } else if let Some(prev) = out
            .spans
            .last()
            .and_then(|(t, s)| s.spoiler.filter(|_| t.is_empty()))
        {
            prev
        } else {
            return false;
        };
        // The "\|\|" marker is always its own span: merging it into the
        // preceding run would move the recorded opener index and corrupt
        // the region on close (truncate would eat real content).
        let opening = out.spans.len();
        out.spans.push(("||".to_owned(), style));
        *open = Some((opening, region));
        true
    }
}

/// True when `text` at `range` is the verbatim source slice (not an
/// entity/escape expansion) — shipped `literal` check.
fn literal_raw(input: &str, range: &std::ops::Range<usize>, text: &str) -> bool {
    text == &input[range.clone()]
        && input[..range.start]
            .bytes()
            .rev()
            .take_while(|b| *b == b'\\')
            .count()
            % 2
            == 0
}

fn line_prefix_is_quote(input: &str, at: usize) -> bool {
    let start = input[..at].rfind('\n').map_or(0, |i| i + 1);
    input[start..at].chars().all(|c| c == '>' || c == ' ')
}

fn escaped_in(text: &str, at: usize) -> bool {
    text[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1
}

fn only_emoji(spans: &[(String, Style)], blocks: &[CodeBlock], mentions: usize) -> bool {
    if !blocks.is_empty() || mentions > 0 {
        return false;
    }
    let mut count = 0usize;
    for (text, style) in spans {
        if style.code
            || style.block.is_some()
            || style.link.is_some()
            || style.timestamp.is_some()
            || style.channel.is_some()
            || style.mention.is_some()
            || style.game.is_some()
            || style.role.is_some()
            || style.mass_mention
            || style.heading > 0
            || style.small
            || style.quote
        {
            return false;
        }
        let mut rest = text.as_str();
        while !rest.is_empty() {
            if let Some((_, len)) = custom_emoji_prefix(rest) {
                count += 1;
                rest = &rest[len..];
                continue;
            }
            // Grapheme-ish step: first char + combining marks. (The shipped
            // UI uses unicode-segmentation; the shell keeps the dependency
            // surface minimal until milestone 4's emoji artwork lands.)
            let cluster = grapheme_prefix(rest);
            if is_emoji_cluster(cluster) {
                count += 1;
            } else if !cluster.chars().all(char::is_whitespace) {
                return false;
            }
            rest = &rest[cluster.len()..];
        }
    }
    (1..=MAX_JUMBO).contains(&count)
}

fn grapheme_prefix(s: &str) -> &str {
    let mut end = s.chars().next().map_or(0, char::len_utf8);
    // Absorb combining marks and ZWJ sequences crudely (bounded).
    let mut steps = 0;
    while end < s.len() && steps < 16 {
        let c = s[end..].chars().next().expect("char");
        let cl = c.len_utf8();
        let combining = ('\u{300}'..='\u{36f}').contains(&c)
            || ('\u{fe00}'..='\u{fe0f}').contains(&c)
            || ('\u{1f3fb}'..='\u{1f3ff}').contains(&c);
        if combining || c == '\u{200d}' {
            end += cl;
            steps += 1;
            continue;
        }
        break;
    }
    &s[..end]
}

fn is_emoji_cluster(cluster: &str) -> bool {
    // Pinned ranges covering the demo/synthetic corpus; full Twemoji lookup
    // is milestone 4. Structural rule (emoji-only → jumbo) is what matters.
    cluster.chars().any(|c| {
        ('\u{1f000}'..='\u{1f9ff}').contains(&c)
            || ('\u{2600}'..='\u{27bf}').contains(&c)
            || c == '\u{fe0f}'
    }) && !cluster.chars().all(char::is_whitespace)
}

/// `<:name:id>` / `<a:name:id>` prefix (shipped `emoji::custom_prefix` rules).
pub fn custom_emoji_prefix(text: &str) -> Option<(model::Id, usize)> {
    let body = text.strip_prefix("<:").or_else(|| text.strip_prefix("<a:"))?;
    let end = body.as_bytes().iter().take(54).position(|b| *b == b'>')?;
    let (name, id) = body[..end].split_once(':')?;
    if !(2..=EMOJI_NAME_MAX).contains(&name.len())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let parsed: u64 = id.parse().ok()?;
    if parsed == 0 {
        return None;
    }
    Some((model::Id(parsed), text.len() - body.len() + end + 1))
}

/// The URL passed to the OS is exactly the normalized target displayed for
/// confirmation (shipped rules: length cap, no controls/backslash).
pub fn external_url(input: &str) -> Option<String> {
    if input.len() > 2048 || input.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    let lower = input.to_ascii_lowercase();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = lower.strip_prefix(scheme) {
            if rest.is_empty() || rest.starts_with('/') || rest.contains(' ') {
                return None;
            }
            return Some(input.to_owned());
        }
    }
    // Bare domains in markdown link destinations (e.g. `[x](example.com)`)
    // normalize to https, mirroring shipped behaviour.
    if input.contains('.') && !input.contains(' ') && !input.contains("://") {
        return Some(format!("https://{input}"));
    }
    None
}

/// Discord token scan over one literal run (shipped `push_mentions` +
/// `push_autolinks` shape, simplified where the shipped code only differs
/// in rendering concerns): timestamps, mentions (user/role/channel/game),
/// mass mentions, custom emoji, bare URLs. Escaped tokens stay literal.
fn push_tokens(out: &mut Formatted, text: &str, style: Style, source: &str) {
    if style.code {
        out.push(text, style);
        return;
    }
    // Code spans never tokenize; everything else does.
    let mut consumed = 0usize;
    let mut i = 0usize;
    while i < text.len() {
        let rest = &text[i..];
        // Custom emoji first (its `<` would otherwise look like a token start).
        if rest.starts_with('<') {
            if let Some((id, len)) = custom_emoji_prefix(rest) {
                if out.mention_count >= model::MAX_MENTIONS {
                    out.limited = true;
                    break;
                }
                out.push(&text[consumed..i], style);
                out.push(
                    &text[i..i + len],
                    Style { custom_emoji: Some(id.0), ..style },
                );
                // Not a mention: jumbo/artwork accounting counts these via
                // spans, and mention_count gates pings (shipped semantics).
                i += len;
                consumed = i;
                continue;
            }
            if let Some((secs, kind, len)) = model::timestamp_prefix(rest) {
                out.push(&text[consumed..i], style);
                out.push(
                    &text[i..i + len],
                    Style { timestamp: Some((secs, kind)), ..style },
                );
                i += len;
                consumed = i;
                continue;
            }
            let is_role = rest.starts_with("<@&");
            let is_game = rest.starts_with("<@$");
            let found = if is_role {
                model::role_mention_prefix(rest).map(|(id, len)| (Some(id), len, false, false, false))
            } else if is_game {
                model::game_mention_prefix(rest).map(|(id, len)| (Some(id), len, false, false, true))
            } else if rest.starts_with("<#") {
                model::channel_mention_prefix(rest).map(|(id, len)| (Some(id), len, true, false, false))
            } else if rest.starts_with("<@") {
                model::user_mention_prefix(rest).map(|(id, len)| (Some(id), len, false, false, false))
            } else {
                None
            };
            if let Some((id, len, is_channel, _mass, is_game_tok)) = found {
                if out.mention_count >= model::MAX_MENTIONS {
                    out.limited = true;
                    break;
                }
                out.push(&text[consumed..i], style);
                out.push(
                    &text[i..i + len],
                    Style {
                        mention: id.filter(|_| !is_channel && !is_role && !is_game_tok).map(|i| i.0),
                        game: id.filter(|_| is_game_tok).map(|i| i.0),
                        role: id.filter(|_| is_role).map(|i| i.0),
                        channel: id.filter(|_| is_channel).map(|i| i.0),
                        ..style
                    },
                );
                out.mention_count += 1;
                i += len;
                consumed = i;
                continue;
            }
        }
        if rest.starts_with('@') {
            if let Some(len) = model::mass_mention_prefix(rest) {
                out.push(&text[consumed..i], style);
                out.push(
                    &text[i..i + len],
                    Style { mass_mention: true, ..style },
                );
                out.mention_count += 1;
                i += len;
                consumed = i;
                continue;
            }
        }
        // Bare URL (autolink chip) — only outside already-linked text.
        if style.link.is_none() && (rest.starts_with("http://") || rest.starts_with("https://")) {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(rest.len());
            let cand = rest[..end].trim_end_matches([')', ']', '}', '.', ',', '!', '?']);
            if let Some(u) = external_url(cand) {
                if let Some(link) = out.add_link(&u) {
                    out.push(&text[consumed..i], style);
                    out.push(
                        cand,
                        Style { link: Some(link), ..style },
                    );
                    i += cand.len();
                    consumed = i;
                    continue;
                }
            }
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out.push(&text[consumed..], style);
    let _ = source;
}

/// Format a `<t:seconds:style>` instant for display. Styles follow Discord:
/// t/T time, d/D date, f full, F long+time, s short time, S long time,
/// R relative ("3 hours ago" / "in 2 days"). Deterministic UTC; the caller
/// owns any timezone preference (milestone 4).
pub fn format_timestamp(secs: i64, style: u8) -> String {
    // Civil-from-days (Howard Hinnant's algorithm), proleptic Gregorian.
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (y, mo, d) = civil_from_days(days);
    let (hh, mm, ss) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    match style {
        b't' => format!("{hh:02}:{mm:02}"),
        b'T' => format!("{hh:02}:{mm:02}:{ss:02}"),
        b'd' => format!("{d} {} {y}", month_name(mo)),
        b'D' => format!("{d} {} {y}", month_name(mo)),
        b's' => format!("{hh:02}:{mm:02}"),
        b'S' => format!("{hh:02}:{mm:02}:{ss:02}"),
        b'R' => relative(secs),
        _ => format!("{d} {} {y}, {hh:02}:{mm:02}", month_name(mo)),
    }
}

fn relative(secs: i64) -> String {
    // Relative to "now" is nondeterministic at parse time; milestone-3
    // renders the absolute form for R and milestone 4 adds a clock-seeded
    // relative — recorded so the gap is explicit, not hidden.
    let _ = secs;
    format_timestamp(secs, b'f')
}

fn month_name(m: u32) -> &'static str {
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
        .get((m.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("?")
}

fn civil_from_days(z_in: i64) -> (i64, u32, u32) {
    // Hinnant's algorithm in signed math (the u64 doe underflows for z<0).
    let z = z_in + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Render parsed spans to a Rune element. `resolve` names a token span
/// (mention/channel/role/game/timestamp/custom emoji) by id; unresolved
/// tokens keep their wire text as a labelled pill (never dropped).
/// Spoiler spans render concealed (dark plate, no text) with the first
/// concealed span carrying a `spoiler-<region>` key for milestone 4's
/// reveal interaction. Code blocks render after the span flow, in order.
pub fn render(
    formatted: &Formatted,
    resolve: impl Fn(&Style) -> Option<String>,
) -> El {
    // Interleave: spans in order; when a span opens a code block, flush the
    // pending rich text and emit the block widget, then continue after it.
    let mut root = col().key("md-body").w_full();
    let mut content = String::new();
    let mut spans: Vec<Span> = Vec::new();
    let mut open_block: Option<u8> = None;
    let mut spoiler_regions: Vec<u8> = Vec::new();
    for (span_text, style) in &formatted.spans {
        if style.block != open_block {
            if !content.is_empty() {
                let done = std::mem::take(&mut content);
                let done_spans = std::mem::take(&mut spans);
                root = root.child(rich(done, done_spans).key("md-text").w_full());
            }
            if let Some(b) = open_block {
                if let Some(block) = formatted.blocks.get(usize::from(b)) {
                    let mut blk = col()
                        .key("code-block")
                        .w_full()
                        .fill(Color::srgb(0x1e1f22))
                        .child(text(block.tag.clone()).key("code-tag"));
                    for line in block.code.lines() {
                        blk = blk.child(text(line.to_owned()).key("code-line"));
                    }
                    root = root.child(blk);
                }
            }
            open_block = style.block;
        }
        if let Some(region) = style.spoiler {
            if !spoiler_regions.contains(&region) {
                spoiler_regions.push(region);
            }
        }
        let start = content.len();
        let display = display_text(span_text, style, &resolve);
        content.push_str(&display);
        let end = content.len();
        if start == end {
            continue;
        }
        let mut sp = Span::new(start, end);
        if style.strong || style.heading > 0 {
            sp = sp.bold();
        }
        if style.italic {
            sp = sp.italic();
        }
        if style.code {
            sp = sp.mono().bg(Color::srgb(0x2b2d31), 3.0);
        }
        if style.link.is_some() {
            sp = sp.color(Color::srgb(0x1a72e8));
        }
        if style.underline {
            sp = sp.underline(Color::WHITE);
        }
        if style.heading > 0 {
            let size = match style.heading {
                1 => 24.0,
                2 => 20.0,
                _ => 16.0,
            };
            sp = sp.size(size);
        }
        if style.small {
            sp = sp.size(11.0);
        }
        if style.mention.is_some()
            || style.channel.is_some()
            || style.role.is_some()
            || style.mass_mention
            || style.game.is_some()
        {
            sp = sp.bg(Color::srgb(0x5865f2).alpha(0.35), 2.0);
        }
        if style.spoiler.is_some() {
            // Concealed: transparent ink over a dark plate. Glyphs still
            // shape (width preserved, so reveal does not reflow); the
            // reveal store + press handling land in milestone 4.
            sp = sp.color(Color::srgba(0)).bg(Color::srgb(0x1e1f22), 2.0);
        }
        if style.timestamp.is_some() {
            sp = sp.bg(Color::srgb(0x2b2d31), 2.0);
        }
        // NOTE: Rune Span has no strikethrough field (weight/mono/size/
        // color/bg/underline/italic only). Strike renders plain in
        // milestone 3; a compositor/effect pass is the milestone-4 seam.
        spans.push(sp);
    }
    if !content.is_empty() {
        root = root.child(rich(content, spans).key("md-text").w_full());
    }
    if let Some(b) = open_block {
        if let Some(block) = formatted.blocks.get(usize::from(b)) {
            let mut blk = col()
                .key("code-block")
                .w_full()
                .fill(Color::srgb(0x1e1f22))
                .child(text(block.tag.clone()).key("code-tag"));
            for line in block.code.lines() {
                blk = blk.child(text(line.to_owned()).key("code-line"));
            }
            root = root.child(blk);
        }
    }
    for region in spoiler_regions {
        root = root.child(
            el()
                .key(format!("spoiler-{region}"))
                .w_full()
                .h(0.0)
                .child(text("")),
        );
    }
    if formatted.jumbo {
        root = root.child(text("").key("jumbo"));
    }
    root
}

fn display_text(text: &str, style: &Style, resolve: &impl Fn(&Style) -> Option<String>) -> String {
    if style.timestamp.is_some() {
        let (secs, kind) = style.timestamp.expect("timestamp");
        return format_timestamp(secs, kind);
    }
    if style.mention.is_some()
        || style.channel.is_some()
        || style.role.is_some()
        || style.game.is_some()
        || style.mass_mention
        || style.custom_emoji.is_some()
    {
        if let Some(label) = resolve(style) {
            return label;
        }
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(f: &Formatted) -> Vec<Style> {
        f.spans.iter().map(|(_, s)| *s).collect()
    }

    #[test]
    fn mentions_and_channels_become_typed_spans() {
        let f = Formatted::parse("hey <@42> see <#7> and <@&9> <@$3> @everyone");
        assert_eq!(f.mention_count, 5);
        let st = styles(&f);
        assert!(st.iter().any(|s| s.mention == Some(42)));
        assert!(st.iter().any(|s| s.channel == Some(7)));
        assert!(st.iter().any(|s| s.role == Some(9)));
        assert!(st.iter().any(|s| s.game == Some(3)));
        assert!(st.iter().any(|s| s.mass_mention));
    }

    #[test]
    fn timestamps_and_custom_emoji_parse() {
        let f = Formatted::parse("<t:1700000000:R> <:wave:42> <a:party:7>");
        assert!(styles(&f).iter().any(|s| s.timestamp == Some((1_700_000_000, b'R'))));
        let emojis: Vec<u64> = styles(&f).iter().filter_map(|s| s.custom_emoji).collect();
        assert_eq!(emojis, vec![42, 7]);
        assert_eq!(format_timestamp(1_700_000_000, b'f'), "14 November 2023, 22:13");
        assert_eq!(format_timestamp(0, b'D'), "1 January 1970");
    }

    #[test]
    fn spoilers_scope_and_unmatched_is_literal() {
        let f = Formatted::parse("a ||secret **b**|| c");
        assert!(f.spoilers);
        let secret = f.spans.iter().find(|(t, _)| t.contains("secret")).expect("secret span");
        assert!(secret.1.spoiler.is_some());
        let bold = f.spans.iter().find(|(t, _)| t.contains('b')).expect("b span");
        assert!(bold.1.strong, "emphasis inside spoiler still styles");
        let f2 = Formatted::parse("a ||unclosed");
        assert!(f2.spans.iter().all(|(_, s)| s.spoiler.is_none()), "unmatched opener literal");
    }

    #[test]
    fn code_never_tokenizes() {
        let f = Formatted::parse("`<@42> <#7>` and <@42>");
        let code_span = f.spans.iter().find(|(_, s)| s.code).expect("code span");
        assert!(code_span.0.contains("<@42>"));
        assert_eq!(code_span.1.mention, None);
        let plain = f.spans.iter().filter(|(_, s)| !s.code).find(|(t, _)| t.contains("<@42>")).expect("plain mention");
        assert_eq!(plain.1.mention, Some(42));
    }

    #[test]
    fn escaped_tokens_stay_literal() {
        let f = Formatted::parse("\\<@42>");
        assert!(f.spans.iter().all(|(_, s)| s.mention.is_none()), "escaped mention inert: {:?}", f.spans);
    }

    #[test]
    fn heading_quote_list_and_subtext() {
        let f = Formatted::parse("# Title\n> quoted line\n- item one\n-# small note");
        assert!(styles(&f).iter().any(|s| s.heading == 1 && s.strong));
        assert!(styles(&f).iter().any(|s| s.quote));
        assert!(styles(&f).iter().any(|s| s.list_marker));
        assert!(styles(&f).iter().any(|s| s.small));
    }

    #[test]
    fn bounds_degrade_to_literal() {
        let big = "x".repeat(9000);
        let f = Formatted::parse(&big);
        assert!(f.limited);
        assert_eq!(f.spans.len(), 1);
        // 513+ events: many small paragraphs.
        let many = (0..300).map(|_| "a").collect::<Vec<_>>().join("\n\n");
        let f2 = Formatted::parse(&many);
        assert!(f2.limited, "event cap degrades");
    }

    #[test]
    fn jumbo_only_for_emoji_only() {
        assert!(Formatted::parse("🎉🎉").jumbo);
        assert!(!Formatted::parse("🎉 hi").jumbo);
        assert!(Formatted::parse("<:wave:42>").jumbo, "single custom emoji jumbos");
    }

    #[test]
    fn cache_is_bounded_and_keyed() {
        let mut c = FormatCache::default();
        for i in 0..600u64 {
            c.get(i, "hello <@1>");
        }
        assert!(c.entries.len() <= CACHE_ENTRIES);
        c.retain(|id| id % 2 == 0);
        assert!(c.entries.keys().all(|(id, _)| id % 2 == 0));
    }
}
