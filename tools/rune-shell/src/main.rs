//! Milestone-2 shell skeleton for the Serein egui -> Rune port
//! (docs/rune-ui-rfc.md, journal J5/J6).
//!
//! The gate shell (J4) grows into the real architecture here. Ideally this
//! binary would own a shipped `client_core::State` and seed it from
//! `test_support` demo states, but that seam is currently blocked: Cargo
//! merges all workspaces in one graph, and the vendored crates'
//! `workspace = true` inheritance then resolves against the shipped root
//! manifest (proven failure + options recorded in journal J6). Until the
//! workspace question is decided, [`App`] is a deliberately local port of
//! the shipped shapes — bounded timeline (500 rows / 4 MiB, mirroring
//! `session-cache`), guild/channel lists, a bounded composer — over
//! synthetic offline fixture data only. No network imports exist in this
//! crate, so it cannot talk to Discord. Swapping [`App::demo`] for a real
//! `client_core::State` is the one-line change the workspace decision
//! unlocks; send still goes through a `Command`-shaped queue bounded by
//! item count, drained into a debug log here.
//!
//! Layout carries the settled responsive decisions from commit 1 (RFC §10):
//! 500px narrow breakpoint (Discord-Mobile page navigation: rail+channels
//! as a back-navigable page), stepped column hiding between 500-768px
//! (members hide first, sidebar narrows), long-press rows. Brand accent is
//! Serein azure #1a72e8 (crates/ui/src/design.rs DEFAULT_PRIMARY_RGB).
//!
//! Headless verification (no display needed):
//!   cargo run --manifest-path tools/rune-shell/Cargo.toml -- --tree out.json
//!   cargo run --manifest-path tools/rune-shell/Cargo.toml -- --snap out.png

#![forbid(unsafe_code)]

use rune::{
    AppSpec, Color, Cx, El, GrowthSpec, PointerEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, el,
    memo, row, text, text_input,
};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Serein azure house accent (crates/ui/src/design.rs).
fn azure() -> Color {
    Color::srgb(0x1a72e8)
}

/// Narrow breakpoint in points (owner-set; differs from opencode-rune's 768).
const NARROW_BREAKPOINT: f32 = 500.0;
/// Above this width the member list is shown; between the breakpoint and
/// here it hides first (stepped hiding, RFC section 10).
const MEMBERS_BREAKPOINT: f32 = 768.0;
/// Discord message content ceiling (client-core `MAX_CONTENT`); the editor
/// mirrors it as a char budget so a paste cannot grow past what a send
/// would accept. Premium accounts get 4000 once the shell learns the
/// account limit; the budget seam is `El::max_len`.
const MAX_CONTENT_CHARS: usize = 2000;
/// Timeline bounds mirroring `session-cache` (500 rows / 4 MiB): the local
/// port keeps the same ceilings the real state enforces.
const MAX_TIMELINE_ROWS: usize = 500;
const MAX_TIMELINE_BYTES: usize = 4 * 1024 * 1024;
/// Pending-send queue bound (item count), mirroring client-core's cap.
const MAX_PENDING: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    /// Rail + channels page (narrow mode) / sidebar context (wide mode).
    Channels,
    Chat,
    Settings,
}

impl Default for Page {
    fn default() -> Self {
        Page::Chat
    }
}

#[derive(Clone)]
struct Message {
    id: u64,
    author: String,
    body: String,
    revision: u64,
}

impl Message {
    fn bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.author.capacity() + self.body.capacity()
    }
}

/// Bounded timeline port: BTreeMap keyed by message id (insertion order =
/// id order, like the real cache), trimmed to row/byte budgets on insert.
#[derive(Default)]
struct Timeline {
    messages: BTreeMap<u64, Message>,
    bytes: usize,
}

impl Timeline {
    fn insert(&mut self, message: Message) {
        if let Some(old) = self.messages.insert(message.id, message.clone()) {
            self.bytes = self.bytes.saturating_sub(old.bytes());
        }
        self.bytes += message.bytes();
        while self.messages.len() > MAX_TIMELINE_ROWS || self.bytes > MAX_TIMELINE_BYTES {
            let Some((_, evicted)) = self.messages.pop_first() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(evicted.bytes());
        }
    }

    fn row_count(&self) -> usize {
        self.messages.len()
    }
}

struct App {
    guilds: Vec<(u64, String)>,
    /// (channel id, guild id, name, position)
    channels: Vec<(u64, u64, String, i32)>,
    timeline: Timeline,
    selected: Option<u64>,
    members: Vec<String>,
    page: Page,
    draft: TextEdit,
    /// Bounded pending-send queue (item count); drained commands are
    /// recorded in `command_log` (debug surface until a desktop shell
    /// executes them).
    pending: Vec<String>,
    command_log: Vec<String>,
    menu_for: Option<u64>,
    revision: u64,
    status: &'static str,
}

impl Default for App {
    fn default() -> Self {
        Self::demo()
    }
}

impl App {
    fn demo() -> Self {
        // Synthetic offline fixtures mirroring test_support::chat_demo_state
        // shapes (ids, names, texts). Never evidence of live compatibility.
        let guilds = vec![(10u64, "Synthetic workspace".to_owned())];
        let channels = vec![
            (20u64, 10u64, "getting-started".to_owned(), 0),
            (21u64, 10u64, "long-form".to_owned(), 0),
            (23u64, 10u64, "WELCOME".to_owned(), 0),
        ];
        let texts = [
            "Can we keep the conversation simple?",
            "Names and times, with room for the messages.",
            "And keep my place when earlier history arrives.",
            "Yes. History loads in small pages as you scroll up.",
            "Only nearby messages are rendered. The cache has a fixed memory budget.",
            "A new day, same conversation.",
            "Hey @Robin — see #long-form. This looks much easier to read.",
            "Two new messages arrived while you were away.",
            "Welcome back. All of this is synthetic, offline data.",
        ];
        let mut timeline = Timeline::default();
        for (i, body) in texts.iter().enumerate() {
            let author = if (3..7).contains(&i) {
                "Robin (synthetic)"
            } else {
                "You (synthetic)"
            };
            timeline.insert(Message {
                id: 1_788_998_100_000u64.wrapping_sub(1_420_070_400_000)
                    .wrapping_add(i as u64 * 60_000)
                    .wrapping_shl(22)
                    | 1,
                author: author.to_owned(),
                body: (*body).to_owned(),
                revision: 0,
            });
        }
        App {
            guilds,
            channels,
            timeline,
            selected: Some(20),
            members: vec![
                "You (synthetic)".to_owned(),
                "Robin (synthetic)".to_owned(),
            ],
            page: Page::Chat,
            draft: TextEdit::new("").rich(),
            pending: Vec::new(),
            command_log: Vec::new(),
            menu_for: None,
            revision: 1,
            status: "",
        }
    }

    fn open_channel(&mut self, channel: u64) {
        if !self.channels.iter().any(|c| c.0 == channel) {
            return;
        }
        self.selected = Some(channel);
        self.draft = TextEdit::new("").rich();
        self.menu_for = None;
        self.page = Page::Chat;
        self.revision += 1;
    }

    fn submit_draft(&mut self, _tx: &mut Tx) {
        let content = self.draft.text.trim().to_owned();
        if content.is_empty() || self.pending.len() >= MAX_PENDING {
            return;
        }
        self.pending.push(content);
        self.command_log
            .push(format!("Send(channel={:?})", self.selected));
        if self.command_log.len() > 32 {
            self.command_log.remove(0);
        }
        self.draft = TextEdit::new("").rich();
        self.revision += 1;
    }

    fn apply_scene(&mut self, name: &str) {
        match name {
            "channels" => self.page = Page::Channels,
            "settings" => self.page = Page::Settings,
            "menu" => {
                self.menu_for = self.timeline.messages.keys().next_back().copied();
            }
            _ => {}
        }
    }
}

/// Height estimate mirroring the shipped timeline estimator's shape
/// (`crates/ui/src/timeline.rs`): a base row plus wrapped content lines,
/// clamped. Real embed/attachment estimates land with those surfaces;
/// `virtual_rows` keeps measured heights once a row renders.
fn estimate_height(body: &str, chars_per_line: f32) -> f32 {
    let lines = body
        .lines()
        .map(|line| {
            (line.chars().count() as f32 / chars_per_line.max(1.0))
                .ceil()
                .max(1.0)
        })
        .sum::<f32>()
        .min(128.0);
    (58.0 + 18.0 * lines).clamp(24.0, 1200.0)
}

fn message_row(message: &Message) -> El {
    col()
        .key(format!("msg-{}", message.id))
        .w_full()
        .child(text(message.author.clone()).key("author"))
        .child(text(message.body.clone()).key("body"))
}

fn guild_rail(s: &App) -> El {
    let mut rail = col().key("rail").w(72.0).h_full().fill(azure());
    for (id, name) in &s.guilds {
        rail = rail.child(
            el()
                .key(format!("guild-{id}"))
                .w(56.0)
                .h(56.0)
                .child(text(name.clone())),
        );
    }
    rail
}

fn channel_list(s: &App) -> El {
    let selected = s.selected;
    let mut list = col().key("sidebar").h_full();
    for (id, _guild, name, _pos) in &s.channels {
        let id = *id;
        let label = format!("# {name}");
        let row_el = el()
            .key(format!("channel-{id}"))
            .w_full()
            .h(36.0)
            .on_press(move |a: &mut App| a.open_channel(id))
            .on_long_press(move |a: &mut App, _ev: PointerEvent, _tx: &mut Tx| {
                a.page = Page::Settings;
            })
            .child(text(label));
        list = list.child(if Some(id) == selected {
            row_el.fill(azure())
        } else {
            row_el
        });
    }
    list
}

fn member_list(s: &App) -> El {
    let mut list = col().key("members").w(240.0).h_full();
    for name in s.members.iter().take(64) {
        list = list.child(text(name.clone()));
    }
    list
}

fn conversation(s: &App, cx: &mut Cx<App>) -> El {
    let (w, _) = cx.window_size();
    let chars_per_line = ((w - 380.0) / 8.0).max(8.0);
    let revision = s.revision;
    let count = s.timeline.row_count();
    let scroll = col()
        .key("scroll")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(
            col()
                .key("rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(count, 72.0, |a: &App, i| {
                    a.timeline
                        .messages
                        .values()
                        .nth(i)
                        .map_or_else(|| Cow::Borrowed(""), |m| Cow::Owned(format!("msg-{}", m.id)))
                }, |a: &App, i| {
                    let Some(message) = a.timeline.messages.values().nth(i) else {
                        return el().w_full().h(24.0);
                    };
                    let id = message.id;
                    let rev = message.revision;
                    let shared = message.clone();
                    memo(format!("msg-{id}"), (id, rev), move || {
                        message_row(&shared).on_long_press({
                            let id = shared.id;
                            move |a: &mut App, _ev: PointerEvent, _tx: &mut Tx| a.menu_for = Some(id)
                        })
                    })
                })
                .virtual_rows_version(revision)
                .virtual_rows_append_only()
                .virtual_row_estimates({
                    let cpl = chars_per_line;
                    move |a: &App, i: usize| {
                        a.timeline
                            .messages
                            .values()
                            .nth(i)
                            .map(|m| estimate_height(&m.body, cpl))
                    }
                })
                .virtual_row_estimates_version(revision),
        );
    let composer = el()
        .key("composer")
        .w_full()
        .child(
            text_input(&s.draft, TextStyle::new(16.0, 400.0))
                .key("composer-input")
                .max_len(MAX_CONTENT_CHARS)
                .on_edit(|a: &mut App| &mut a.draft)
                .on_submit(|a: &mut App, tx: &mut Tx| a.submit_draft(tx)),
        );
    let mut body = col().key("conversation").grow(1.0).child(scroll).child(composer);
    if let Some(target) = s.menu_for {
        body = body.child(
            el()
                .key("message-menu")
                .w_full()
                .h(48.0)
                .child(text(format!("message {target} actions (stub)"))),
        );
    }
    body
}

fn settings_stub() -> El {
    el()
        .key("settings-page")
        .grow(1.0)
        .w_full()
        .child(text("settings (stub)"))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let (w, _h) = cx.window_size();
    let narrow = w < NARROW_BREAKPOINT;
    let show_members = w >= MEMBERS_BREAKPOINT;
    let sidebar_w = if w < 640.0 { 200.0 } else { 240.0 };

    if narrow {
        let body = match s.page {
            Page::Channels => col()
                .key("channels-page")
                .grow(1.0)
                .w_full()
                .child(el().key("narrow-rail").w_full().h(64.0).child(text("servers")))
                .child(channel_list(s)),
            Page::Settings => settings_stub(),
            Page::Chat => conversation(s, cx),
        };
        return col()
            .key("shell-narrow")
            .w_full()
            .h_full()
            .child(
                el()
                    .key("narrow-header")
                    .h(48.0)
                    .w_full()
                    .child(text(s.status)),
            )
            .child(body)
            .child(
                row()
                    .key("narrow-nav")
                    .h(56.0)
                    .w_full()
                    .child(
                        el()
                            .key("nav-channels")
                            .w_full()
                            .h_full()
                            .on_press(|a: &mut App| a.page = Page::Channels)
                            .child(text("Servers")),
                    )
                    .child(
                        el()
                            .key("nav-chat")
                            .w_full()
                            .h_full()
                            .on_press(|a: &mut App| a.page = Page::Chat)
                            .child(text("Chat")),
                    )
                    .child(
                        el()
                            .key("nav-settings")
                            .w_full()
                            .h_full()
                            .on_press(|a: &mut App| a.page = Page::Settings)
                            .child(text("Settings")),
                    ),
            );
    }

    let mut shell = row().key("shell-wide").w_full().h_full();
    shell = shell.child(guild_rail(s));
    shell = shell.child(channel_list(s).w(sidebar_w));
    shell = shell.child(conversation(s, cx));
    if show_members {
        shell = shell.child(member_list(s));
    }
    shell
}

fn main() {
    rune::run(AppSpec::<App> {
        scenes: &[
            ("channels", |s| s.apply_scene("channels")),
            ("settings", |s| s.apply_scene("settings")),
            ("menu", |s| s.apply_scene("menu")),
        ],
        ..AppSpec::new("Serein (Rune shell)", (1120.0, 760.0), App::demo, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn run_at(w: f32, h: f32) -> Runtime<App> {
        let mut rt = Runtime::new(App::demo(), view, (w, h), Env::new(true, 1.0));
        rt.frame(0.0);
        for _ in 0..4 {
            rt.frame(1.0 / 120.0);
        }
        rt
    }

    fn has_key(rt: &Runtime<App>, key: &str) -> bool {
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some(key) || e.path.ends_with(key))
    }

    fn visible_rows(rt: &Runtime<App>) -> usize {
        rt.elements()
            .iter()
            .filter(|e| e.visible[3] > 0.0 && e.path.contains("rows"))
            .count()
    }

    #[test]
    fn wide_renders_demo_timeline() {
        let rt = run_at(1120.0, 760.0);
        assert!(has_key(&rt, "rail") && has_key(&rt, "sidebar") && has_key(&rt, "members"));
        assert!(has_key(&rt, "composer"), "composer present");
        // The 9 seeded demo messages fit the viewport, so the visible
        // window is the demo content itself.
        let rows = visible_rows(&rt);
        assert!(rows >= 9, "all demo rows visible, got {rows}");
        // virtual_rows keys rows by the key closure ("msg-<id>"); the tree
        // path nests them under the virtual container (journal J7).
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("msg-"))
                    || e.path.contains("/rows/msg-")),
            "message rows mounted"
        );
    }

    #[test]
    fn stepped_hiding_between_500_and_768() {
        let rt = run_at(600.0, 700.0);
        assert!(has_key(&rt, "sidebar"));
        assert!(!has_key(&rt, "members"));
        assert!(has_key(&rt, "composer"));
        let rt = run_at(499.0, 700.0);
        assert!(!has_key(&rt, "sidebar") && !has_key(&rt, "members"));
        assert!(has_key(&rt, "composer"));
        assert!(has_key(&rt, "narrow-nav"));
    }

    #[test]
    fn narrow_navigation_switches_pages() {
        let mut rt = run_at(360.0, 640.0);
        assert!(has_key(&rt, "conversation"));
        let (x, y) = rt.find("nav-channels").expect("channels nav present");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert!(has_key(&rt, "channels-page"));
        let (x, y) = rt.find("nav-chat").expect("chat nav present");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
        assert!(has_key(&rt, "conversation"));
    }

    #[test]
    fn submit_queues_bounded_pending() {
        let mut app = App::demo();
        app.draft = TextEdit::new("hello from the rune shell").rich();
        let mut tx = Tx::default();
        app.submit_draft(&mut tx);
        assert!(app.draft.text.is_empty(), "draft cleared after submit");
        assert_eq!(app.pending.len(), 1, "one pending optimistic message");
        assert!(
            app.command_log.iter().any(|c| c.contains("Send")),
            "send command recorded: {:?}",
            app.command_log
        );
    }

    #[test]
    fn timeline_respects_row_budget() {
        let mut tl = Timeline::default();
        for i in 0..(MAX_TIMELINE_ROWS as u64 + 50) {
            tl.insert(Message {
                id: i,
                author: "a".into(),
                body: "x".into(),
                revision: 0,
            });
        }
        assert_eq!(tl.row_count(), MAX_TIMELINE_ROWS);
        assert!(tl.bytes <= MAX_TIMELINE_BYTES);
    }
}
