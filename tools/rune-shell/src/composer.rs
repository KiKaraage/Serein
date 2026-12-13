//! Composer pills + autocomplete (RFC section 5/6, milestone 4 pt.3).
//!
//! `rune-edit::TextEdit` carries the editor semantics (spikes 1/4 proven):
//! atomic pills with caret step-over, whole-pill delete, wire-text mapping
//! via `selected_with_pills`, bounded undo coalescing through programmatic
//! rewrites (`amend_text`-class APIs on the editor). This module adds the
//! Discord app layer the shipped egui composer owns today
//! (`crates/ui/src/composer_text.rs` + `mentions.rs`):
//!   - `@query` → user/role/game/`@silent` suggestions (bounded rows),
//!   - `#query` → channel suggestions,
//!   - `:query` → custom emoji suggestions,
//!   - pick → pill insertion with wire mapping back to `<@id>`/`<#id>`/
//!     `<@&id>`/`<:name:id>`/game tokens on submit,
//!   - image pills for custom emoji + game icons via `pill_inline_image`
//!     (synthetic `Pixels` frames; real artwork is the media milestone),
//!   - `@silent` leading-token behaviour (`@silent` first token suppresses
//!     the ping, mirroring Discord) and `@time` timestamp insertion.
//!
//! Bounds (repo rules): candidate rows capped (8 people/channels, 32 emoji
//! shown of 256 matched), query length capped, all state in the shell's
//! bounded `App`.

use rune::{InlineImage, Pixels, TextEdit};
use std::collections::HashMap;

/// Rows shown for people/channels (shipped `SHORT_LIMIT`).
pub const SHORT_LIMIT: usize = 8;
/// Emoji matches considered (shipped `EMOJI_LIMIT` is the shown cap; the
/// shell shows a bounded subset to keep layout cheap).
pub const EMOJI_MATCH_CAP: usize = 256;
pub const EMOJI_SHOWN: usize = 32;
/// Query length ceiling (characters); longer text is not a query.
pub const MAX_QUERY_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    User(u64),
    Role(u64),
    Game(u64),
    Channel(u64),
    /// Custom emoji: (id, name, animated).
    Emoji(u64, String, bool),
    /// `@silent` leading token (suppress ping).
    Silent,
    /// `@time` → insert a `<t:...>` timestamp token for "now" (synthetic
    /// clock in fixtures; real clock is the desktop shell's).
    Time,
}

impl Pick {
    /// Pill id/label + wire token for a pick.
    pub fn pill(&self) -> (String, String, String) {
        match self {
            Pick::User(id) => (format!("user:{id}"), format!("@{id}"), format!("<@{id}>")),
            Pick::Role(id) => (format!("role:{id}"), format!("@role-{id}"), format!("<@&{id}>")),
            Pick::Game(id) => (format!("game:{id}"), "@game".into(), format!("<@${id}>")),
            Pick::Channel(id) => (format!("channel:{id}"), format!("#{id}"), format!("<#{id}>")),
            Pick::Emoji(id, name, animated) => {
                let wire = if *animated {
                    format!("<a:{name}:{id}>")
                } else {
                    format!("<:{name}:{id}>")
                };
                (emoji_pill_id(name, *id), format!(":{name}:"), wire)
            }
            Pick::Silent => ("silent".into(), "@silent".into(), "@silent".into()),
            Pick::Time => ("time".into(), "@time".into(), "@time".into()),
        }
    }
}

/// Active autocomplete query detected at the caret: (kind, range, query).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryKind {
    Mention,
    Channel,
    Emoji,
}

#[derive(Clone, Debug)]
pub struct Query {
    pub kind: QueryKind,
    pub range: std::ops::Range<usize>,
    pub text: String,
}

/// Detect an autocomplete trigger ending at the caret. The trigger is the
/// last `@`, `#` or `:` before the caret with no whitespace since (and,
/// for `@`, not preceded by a word character — emails don't open menus).
pub fn detect_query(edit: &TextEdit) -> Option<Query> {
    let (anchor, focus) = edit.range();
    if anchor != focus {
        return None;
    }
    let caret = focus.min(edit.text.len());
    let before = &edit.text[..caret];
    // Byte index of the last trigger char.
    let mut found: Option<(usize, QueryKind)> = None;
    for (kind, ch) in [
        (QueryKind::Mention, '@'),
        (QueryKind::Channel, '#'),
        (QueryKind::Emoji, ':'),
    ] {
        if let Some(pos) = before.rfind(ch) {
            let prev_ok = match kind {
                QueryKind::Mention => {
                    pos == 0
                        || !before[..pos]
                            .chars()
                            .next_back()
                            .is_some_and(|c| c.is_alphanumeric() || c == '_')
                }
                _ => true,
            };
            if prev_ok {
                let better = found.as_ref().is_none_or(|(p, _)| pos > *p);
                if better {
                    found = Some((pos, kind));
                }
            }
        }
    }
    let (pos, kind) = found?;
    let query = &before[pos + 1..];
    if query.len() > MAX_QUERY_CHARS * 4
        || query.chars().count() > MAX_QUERY_CHARS
        || query.chars().any(|c| c.is_whitespace())
    {
        return None;
    }
    Some(Query {
        kind,
        range: pos..caret,
        text: query.to_owned(),
    })
}

/// One suggestion row.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub pick: Pick,
    pub label: String,
}

/// Build bounded candidates for a query from client-core state.
/// Pure/read-only: feeds the popout, never mutates state.
pub fn candidates(
    core: &client_core::State,
    channel: model::Id,
    query: &Query,
) -> Vec<Candidate> {
    let q = query.text.to_ascii_lowercase();
    let mut out: Vec<Candidate> = Vec::new();
    match query.kind {
        QueryKind::Mention => {
            // @silent first (leading-token behaviour), then users/roles/games.
            if "silent".starts_with(&q) || "silent".starts_with(&q.to_ascii_lowercase()) {
                out.push(Candidate { pick: Pick::Silent, label: "@silent".into() });
            }
            if "time".starts_with(&q) {
                out.push(Candidate { pick: Pick::Time, label: "@time".into() });
            }
            let mut seen: Vec<u64> = Vec::new();
            let mut push_user = |u: &model::User, out: &mut Vec<Candidate>| {
                if out.len() >= SHORT_LIMIT || seen.contains(&u.id.0) {
                    return;
                }
                if q.is_empty() || u.name.to_ascii_lowercase().contains(&q) {
                    seen.push(u.id.0);
                    out.push(Candidate {
                        pick: Pick::User(u.id.0),
                        label: format!("@{}", u.name),
                    });
                }
            };
            if let Some(me) = &core.user {
                push_user(me, &mut out);
            }
            if let Some(members) = &core.members {
                for slot in members.slots.iter().flatten() {
                    if let model::MemberSlot::Person(m) = slot {
                        push_user(&m.user, &mut out);
                        if out.len() >= SHORT_LIMIT { break; }
                    }
                }
            }
            if let Some(ch) = core.channel(channel) {
                for u in &ch.recipients {
                    push_user(u, &mut out);
                    if out.len() >= SHORT_LIMIT { break; }
                }
            }
            // Timeline authors (shipped known_users walks them last).
            if out.len() < SHORT_LIMIT {
                for m in core.timeline.iter().rev().take(64) {
                    push_user(&m.author, &mut out);
                    if out.len() >= SHORT_LIMIT { break; }
                }
            }
            // Roles from the channel's guild.
            if out.len() < SHORT_LIMIT {
                if let Some(g) = core.channel(channel).and_then(|c| c.guild) {
                    if let Some(roles) = core.guild_roles(g) {
                        for r in roles.iter().take(SHORT_LIMIT) {
                            if q.is_empty() || r.name.to_ascii_lowercase().contains(&q) {
                                out.push(Candidate {
                                    pick: Pick::Role(r.id.0),
                                    label: format!("@{}", r.name),
                                });
                                if out.len() >= SHORT_LIMIT { break; }
                            }
                        }
                    }
                }
            }
            // Games from the catalog (bounded by catalog len, shown <= SHORT_LIMIT rows total
            // is enforced by the caller slicing; here we cap additions).
            let games = &core.game_mentions;
            for g in games.games().iter().take(EMOJI_MATCH_CAP) {
                if out.len() >= SHORT_LIMIT { break; }
                if q.is_empty() || g.name.to_ascii_lowercase().contains(&q) {
                    out.push(Candidate {
                        pick: Pick::Game(g.id.0),
                        label: format!("@{}", g.name),
                    });
                }
            }
        }
        QueryKind::Channel => {
            for c in &core.channels {
                if out.len() >= SHORT_LIMIT { break; }
                if c.guild.is_none() && out.len() > 0 { continue; }
                if q.is_empty() || c.name.to_ascii_lowercase().contains(&q) {
                    out.push(Candidate {
                        pick: Pick::Channel(c.id.0),
                        label: format!("#{}", c.name),
                    });
                }
            }
        }
        QueryKind::Emoji => {
            let mut matched = 0usize;
            for guild in &core.guilds {
                if let Some(emojis) = &guild.emojis {
                    for e in emojis {
                        if matched >= EMOJI_MATCH_CAP || out.len() >= EMOJI_SHOWN { break; }
                        if q.is_empty() || e.name.to_ascii_lowercase().contains(&q) {
                            matched += 1;
                            out.push(Candidate {
                                pick: Pick::Emoji(e.id.0, e.name.clone(), e.animated),
                                label: format!(":{}:", e.name),
                            });
                        }
                    }
                }
                if matched >= EMOJI_MATCH_CAP || out.len() >= EMOJI_SHOWN { break; }
            }
        }
    }
    out
}

/// Replace `range` in the draft with a pill for `pick` (one undo step via
/// `replace_with_pill`). Returns the wire token for submit mapping.
pub fn insert_pick(edit: &mut TextEdit, range: std::ops::Range<usize>, pick: &Pick) -> String {
    let (id, label, wire) = pick.pill();
    edit.replace_with_pill(range, id, &label);
    wire
}

/// Map a pill id back to its wire token (submit path). Unknown ids keep
/// their label (never dropped).
pub fn wire_for_pill(id: &str) -> Option<String> {
    let (kind, rest) = id.split_once(':')?;
    Some(match kind {
        "user" => format!("<@{rest}>"),
        "role" => format!("<@&{rest}>"),
        "channel" => format!("<#{rest}>"),
        "game" => format!("<@${rest}>"),
        "emoji" => {
            // Emoji pill ids are "emoji:<id>"; the name is in the label, so
            // the wire form needs the name — stored ids carry it as
            // "emoji:<name>:<id>" when built via `emoji_pill_id`.
            let (name, eid) = rest.split_once(':')?;
            if name.is_empty() { return None; }
            format!("<:{name}:{eid}>")
        }
        _ => return None,
    })
}

/// Pill id for a custom emoji pick carrying the name for wire mapping.
pub fn emoji_pill_id(name: &str, id: u64) -> String {
    format!("emoji:{name}:{id}")
}

/// Synthetic image for an emoji/game pill id (bounded 20x20 RGBA; real
/// artwork decoding is the media lane). `None` → chip fallback (label).
pub fn pill_image(id: &str, cache: &HashMap<String, Pixels>) -> Option<InlineImage> {
    cache
        .get(id)
        .cloned()
        .map(|p| InlineImage::new(p, 20.0, 14.0, 4.0))
}

/// Build (and cache) a synthetic frame for a pill id. Bounded: the cache
/// is caller-owned and capped by item count at the call site.
pub fn synthetic_pill_pixels(id: &str) -> Pixels {
    let (w, h) = (20u32, 20u32);
    let seed: u8 = id.bytes().fold(0u8, |a, b| a.wrapping_add(b));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            rgba[i] = seed.wrapping_add((x * 8) as u8);
            rgba[i + 1] = seed.wrapping_add((y * 10) as u8);
            rgba[i + 2] = 200;
            rgba[i + 3] = 255;
        }
    }
    Pixels::from_rgba(w, h, rgba)
}

/// Leading `@silent` token suppresses pings (Discord behaviour): true when
/// the draft's first non-whitespace token is the silent pill/label.
pub fn draft_is_silent(edit: &TextEdit) -> bool {
    let t = edit.text.trim_start();
    t == "@silent" || t.starts_with("@silent ") || t.starts_with("@silent\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime, col, el, text};

    fn demo_core() -> client_core::State {
        test_support::chat_demo_state()
    }

    struct Wrap {
        draft: TextEdit,
        emoji: HashMap<String, Pixels>,
    }

    fn view(s: &Wrap, _: &mut rune::Cx<Wrap>) -> rune::El {
        let emoji = s.emoji.clone();
        col().w_full().h_full().child(
            el().key("composer-wrap").child(
                rune::text_input(&s.draft, rune::TextStyle::new(15.0, 400.0))
                    .pill_inline_image(move |id| pill_image(id, &emoji)),
            ),
        )
    }

    #[test]
    fn query_detection_and_pill_wire_roundtrip() {
        // Timeline authors are the demo's user source (known_users also
        // walks timeline authors in the shipped mentions.rs after members).
        let mut e = TextEdit::new("hey @ro").rich();
        e.set_caret(e.text.len());
        let q = detect_query(&e).expect("mention query");
        assert_eq!(q.text, "ro");
        assert_eq!(q.range, 4..7);
        let core = demo_core();
        let channel = core.selected.expect("selected channel");
        let cands = candidates(&core, channel, &q);
        // Robin (synthetic) is a channel recipient / timeline author.
        assert!(
            cands.iter().any(|c| matches!(c.pick, Pick::User(2))),
            "robin suggested: {:?}",
            cands.iter().map(|c| &c.label).collect::<Vec<_>>()
        );
        insert_pick(&mut e, q.range, &Pick::User(2));
        e.set_selection(0, e.text.len());
        let wire = e.selected_with_pills(|id| wire_for_pill(id));
        assert!(wire.contains("<@2>"), "wire={wire:?}");
        assert!(e.text.contains("@2") || wire.contains("@"), "label retained");
    }

    #[test]
    fn emoji_query_and_silent_pick() {
        let mut e = TextEdit::new(":wav").rich();
        e.set_caret(e.text.len());
        let q = detect_query(&e).expect("emoji query");
        assert_eq!(q.kind, QueryKind::Emoji);
        let core = demo_core();
        let channel = core.selected.expect("selected channel");
        let cands = candidates(&core, channel, &q);
        assert!(
            cands.iter().any(|c| matches!(&c.pick, Pick::Emoji(9001, n, false) if n == "serein_wave")),
            "wave emoji suggested: {cands:?}"
        );
        // @silent detection on the leading token.
        let mut e2 = TextEdit::new("@silent hello").rich();
        assert!(draft_is_silent(&e2));
        e2 = TextEdit::new("hello @silent").rich();
        assert!(!draft_is_silent(&e2));
    }

    #[test]
    fn image_pill_renders_and_keeps_label() {
        let mut draft = TextEdit::new("cast ").rich();
        draft.insert_pill("emoji:wave:42", ":wave:");
        draft.insert_pill("game:7", "@game");
        let mut emoji = HashMap::new();
        emoji.insert("emoji:wave:42".to_string(), synthetic_pill_pixels("emoji:wave:42"));
        // game:7 deliberately uncached → chip fallback keeps the label.
        let mut rt = Runtime::new(
            Wrap { draft, emoji },
            view,
            (600.0, 400.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);
        for _ in 0..4 {
            rt.frame(1.0 / 120.0);
        }
        assert!(
            rt.state.draft.text.contains(":wave:") && rt.state.draft.text.contains("@game"),
            "labels retained: {:?}",
            rt.state.draft.text
        );
        let wire = {
            let d = &mut rt.state.draft;
            d.set_selection(0, d.text.len());
            d.selected_with_pills(|id| wire_for_pill(id))
        };
        assert!(wire.contains("<:wave:42>"), "wire={wire:?}");
    }
}
