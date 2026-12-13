//! Milestone-1 gate shell for the Serein egui -> Rune port
//! (docs/rune-ui-rfc.md, journal J4).
//!
//! Smallest linked Rune binary against the vendored tree: one window, one
//! page, trimmed features. Its job is the Q1 build-budget measurement
//! (cold check + cold build incl. link + binary size vs the egui `ui`
//! crate, same host/profile) — no product surfaces yet.
//!
//! The layout stub already encodes the settled responsive decisions so the
//! shell is not thrown away after the gate: 500px narrow breakpoint
//! (owner-set, RFC §1 decision 19), stepped column hiding between
//! 500-768px (members hide first, then the sidebar narrows), and below
//! 500px the Discord-Mobile page navigation (rail+channels as a
//! back-navigable page, not drawers). Accent is Serein azure #1a72e8
//! (crates/ui/src/design.rs DEFAULT_PRIMARY_RGB).
//!
//! Headless verification (no display needed):
//!   cargo run --manifest-path tools/rune-shell/Cargo.toml -- --tree
//!   cargo run --manifest-path tools/rune-shell/Cargo.toml -- --snap /tmp/shell.png

#![forbid(unsafe_code)]

use rune::{AppSpec, Color, Cx, El, col, el, row, text};

/// Serein azure house accent (crates/ui/src/design.rs).
fn azure() -> Color {
    Color::srgb(0x1a72e8)
}

/// Narrow breakpoint in points (owner-set; differs from opencode-rune's 768).
const NARROW_BREAKPOINT: f32 = 500.0;
/// Above this width the member list is shown; between the breakpoint and
/// here it hides first (stepped hiding, RFC §10).
const MEMBERS_BREAKPOINT: f32 = 768.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    /// Rail + channels page (narrow mode) / sidebar context (wide mode).
    Channels,
    Chat,
    Settings,
}

#[derive(Default)]
struct State {
    page: Page,
}

impl Default for Page {
    fn default() -> Self {
        Page::Chat
    }
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, _h) = cx.window_size();
    let narrow = w < NARROW_BREAKPOINT;
    let show_members = w >= MEMBERS_BREAKPOINT;
    let sidebar_w = if w < 640.0 { 200.0 } else { 240.0 };

    let conversation = col()
        .key("conversation")
        .grow(1.0)
        .child(text("messages").key("messages"))
        .child(
            el()
                .key("composer")
                .h(56.0)
                .w_full()
                .fill(azure())
                .child(text("Message #general").key("composer-hint")),
        );

    if narrow {
        // Discord-Mobile page navigation: chat is the home page; the
        // rail+channels page and settings are reached by navigation and
        // come back with the back affordance. Stub pages for the gate;
        // real surfaces land in milestone 2.
        let body = match s.page {
            Page::Channels => el()
                .key("channels-page")
                .grow(1.0)
                .w_full()
                .child(text("servers and channels")),
            Page::Settings => el()
                .key("settings-page")
                .grow(1.0)
                .w_full()
                .child(text("settings")),
            Page::Chat => conversation,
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
                    .child(text("#general")),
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
                            .on_press(|s: &mut State| s.page = Page::Channels)
                            .child(text("Servers")),
                    )
                    .child(
                        el()
                            .key("nav-chat")
                            .w_full()
                            .h_full()
                            .on_press(|s: &mut State| s.page = Page::Chat)
                            .child(text("Chat")),
                    )
                    .child(
                        el()
                            .key("nav-settings")
                            .w_full()
                            .h_full()
                            .on_press(|s: &mut State| s.page = Page::Settings)
                            .child(text("Settings")),
                    ),
            );
    }

    let mut shell = row().key("shell-wide").w_full().h_full();
    shell = shell.child(
        el()
            .key("rail")
            .w(72.0)
            .h_full()
            .fill(azure())
            .child(text("rail")),
    );
    shell = shell.child(
        el()
            .key("sidebar")
            .w(sidebar_w)
            .h_full()
            .child(text("channels")),
    );
    shell = shell.child(conversation);
    if show_members {
        shell = shell.child(
            el()
                .key("members")
                .w(240.0)
                .h_full()
                .child(text("members")),
        );
    }
    shell
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[
            ("channels", |s| s.page = Page::Channels),
            ("settings", |s| s.page = Page::Settings),
        ],
        ..AppSpec::new("Serein (Rune shell)", (1120.0, 760.0), State::default, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn run_at(w: f32, h: f32) -> Runtime<State> {
        let mut rt = Runtime::new(State::default(), view, (w, h), Env::new(true, 1.0));
        rt.frame(0.0);
        for _ in 0..4 {
            rt.frame(1.0 / 120.0);
        }
        rt
    }

    fn has_key(rt: &Runtime<State>, key: &str) -> bool {
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some(key) || e.path.ends_with(key))
    }

    #[test]
    fn wide_shows_all_columns() {
        let rt = run_at(1120.0, 760.0);
        assert!(has_key(&rt, "rail") && has_key(&rt, "sidebar") && has_key(&rt, "members"));
        assert!(has_key(&rt, "composer"));
    }

    #[test]
    fn stepped_hiding_between_500_and_768() {
        // 600px: above the 500px narrow breakpoint, below the members
        // breakpoint — full desktop chrome minus the member list.
        let rt = run_at(600.0, 700.0);
        assert!(has_key(&rt, "sidebar"));
        assert!(!has_key(&rt, "members"));
        assert!(has_key(&rt, "composer"));
        // 499px: narrow page navigation, no side columns.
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
}
