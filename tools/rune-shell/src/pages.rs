//! Parity surfaces beyond the core shell (J25): Friends, Search/Pins,
//! Forum posts, Voice detail, DM profile, Thread view, and the full
//! 16-page Settings modal mirroring `crates/ui/src/settings.rs`.
//!
//! Everything renders from the shipped `client_core::State` seam (the
//! same single-owner state the egui app owns) plus session-local shell
//! prefs in `App` (reading prefs, text sizes, notification device prefs,
//! cosmetic prefs, drafts). No network: commands drain through
//! `App::drain` exactly like the composer submit path. All lists are
//! bounded by count and bytes; fixtures are synthetic/offline only.
//!
//! Discord-over-Serein improvements landed here (recorded in J25):
//! header search is a pill (egui parity), day dividers + grouped rows
//! (timeline parity), unread channel rows get a left pill (Discord),
//! and settings keeps Discord's two-pane modal shape with Serein's
//! page inventory (Serein has more pages than Discord; we keep them).

use rune::{Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};

use crate::{App, Page, avatar_tile, body_text, chrome_icon, col_border, col_faint, col_input, col_main, col_muted, col_selected, col_sidebar, col_strong, guild_initials, hairline_h, muted_text, section_text, spacer};
// NOTE: palette helpers live in main.rs (crate root); this module is a
// child of the binary crate so `crate::col_*` resolves.

pub const SETTINGS_PAGES: &[(&str, &str, &str)] = &[
    // (id, label_key, description_key) in egui `Page::ALL` sidebar order.
    ("account", "page-account", "description-account"),
    ("profile", "page-profile", "description-profile"),
    ("messaging", "page-messaging-permissions", "description-messaging-permissions"),
    ("storage", "page-storage", "description-storage"),
    ("appearance", "page-appearance", "description-appearance"),
    ("chat", "page-chat", "description-chat"),
    ("notifications", "page-notifications", "description-notifications"),
    ("voice", "page-voice", "description-voice"),
    ("keybinds", "page-keybinds", "description-keybinds"),
    ("activity", "page-registered-games", "description-registered-games"),
    ("language-time", "page-language-time", "description-language-time"),
    ("general", "page-general", "description-general"),
    ("network", "page-network", "description-network"),
    ("updates", "page-updates", "description-updates"),
    ("themes", "page-themes", "description-themes"),
    ("extensions", "page-extensions", "description-extensions"),
];

pub const SETTINGS_SECTIONS: &[(&str, &[usize])] = &[
    ("section-user", &[0, 1, 2, 3]),
    ("section-app", &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
    ("section-customization", &[14, 15]),
];

// Local chrome icons filling kit-glyphs gaps (bell, pin, people, gear,
// send, headphones). viewBox 16, currentColor strokes like the kit set.
pub static ICON_BELL: rune::Icon = rune::Icon { name: "shell-bell", view: 16.0, body: r#"<path d="M8 1.5a4.5 4.5 0 0 0-4.5 4.5c0 3-1 4-1.5 4.5h12c-.5-.5-1.5-1.5-1.5-4.5A4.5 4.5 0 0 0 8 1.5ZM6.5 13a1.5 1.5 0 0 0 3 0" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"# };
pub static ICON_PIN: rune::Icon = rune::Icon { name: "shell-pin", view: 16.0, body: r#"<path d="M9.5 1.5 14.5 6.5 10 7.5 12 12.5 9 14.5 7 9.5 2.5 11.5 4 7 1.5 5 4.5 2 9.5 1.5Z" stroke="currentColor" stroke-linejoin="round"/>"# };
pub static ICON_PEOPLE: rune::Icon = rune::Icon { name: "shell-people", view: 16.0, body: r#"<circle cx="6" cy="5.5" r="2.5" stroke="currentColor"/><path d="M1.5 14c.8-2.2 2.5-3.5 4.5-3.5s3.7 1.3 4.5 3.5M10.5 3.5a2.5 2.5 0 0 1 0 4.6M11.5 10.7c1.4.4 2.5 1.5 3 3.3" stroke="currentColor" stroke-linecap="round"/>"# };
pub static ICON_GEAR: rune::Icon = rune::Icon { name: "shell-gear", view: 16.0, body: r#"<circle cx="8" cy="8" r="2" stroke="currentColor"/><path d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M12.6 3.4l-1.4 1.4M4.8 11.2l-1.4 1.4" stroke="currentColor" stroke-linecap="round"/>"# };
pub static ICON_HEADPHONES: rune::Icon = rune::Icon { name: "shell-headphones", view: 16.0, body: r#"<path d="M3 12V8a5 5 0 0 1 10 0v4" stroke="currentColor" stroke-linecap="round"/><rect x="2" y="9" width="3" height="5" rx="1.5" stroke="currentColor"/><rect x="11" y="9" width="3" height="5" rx="1.5" stroke="currentColor"/>"# };
pub static ICON_SEND: rune::Icon = rune::Icon { name: "shell-send", view: 16.0, body: r#"<path d="M14.5 1.5 7 9M14.5 1.5 10 14.5 7 9 1.5 6Z" stroke="currentColor" stroke-linejoin="round"/>"# };
pub static ICON_THREAD: rune::Icon = rune::Icon { name: "shell-thread", view: 16.0, body: r#"<path d="M4 4h8M4 8h8M4 12h5" stroke="currentColor" stroke-linecap="round"/>"# };

fn t(key: &str) -> String {
    crate::i18n::translate(key)
}

fn hline() -> El {
    el().key("card-divider").w_full().h(1.0).fill(col_border())
}

fn eyebrow(label: String) -> El {
    section_text(label).color(col_muted())
}

fn group(title: String, body: El) -> El {
    col()
        .key("settings-group")
        .w_full()
        .gap(8.0)
        .child(eyebrow(title))
        .child(
            col()
                .key("settings-card")
                .w_full()
                .radius(8.0)
                .fill(col_input())
                .px(16.0)
                .py(8.0)
                .child(body),
        )
}

pub(crate) fn switch_row(key: &str, label: String, hint: Option<String>, on: bool, on_toggle: impl Fn(&mut App) + 'static) -> El {
    let mut r = row()
        .key(key.to_owned())
        .w_full()
        .h(40.0)
        .gap(12.0)
        .center_y()
        .on_press(move |a: &mut App| {
            on_toggle(a);
            a.core.revision += 1;
        })
        .child(
            col()
                .grow(1.0)
                .child(body_text(label).truncate().key("switch-label")),
        );
    if let Some(h) = hint {
        r = r.child(muted_text(h).truncate().key("switch-hint"));
    }
    // pill toggle visual (egui switch parity, simplified)
    let pill = el()
        .key("switch-pill")
        .w(36.0)
        .h(20.0)
        .radius(10.0)
        .fill(if on { crate::azure() } else { col_selected() })
        .center_y()
        .px(2.0)
        .justify_end()
        .child(
            el()
                .key("switch-knob")
                .w(16.0)
                .h(16.0)
                .radius(8.0)
                .ml(if on { 14.0 } else { 0.0 })
                .fill(col_strong()),
        );
    r.child(pill)
}

fn radio_row(key: &str, label: String, selected: bool, on_pick: impl Fn(&mut App) + 'static) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .h(36.0)
        .gap(10.0)
        .center_y()
        .on_press(move |a: &mut App| {
            on_pick(a);
            a.core.revision += 1;
        })
        .child(
            el()
                .key("radio-dot")
                .w(18.0)
                .h(18.0)
                .radius(9.0)
                .fill(if selected { crate::azure() } else { col_border() }),
        )
        .child(body_text(label).truncate().grow(1.0))
}

fn select_row<F>(key: &str, label: impl Into<String>, current: String, options: Vec<String>, pick: F) -> El
where
    F: Fn(&mut App, usize) + 'static,
{
    // Bounded option list (first 64) rendered as stacked rows; egui uses a
    // dropdown, Rune shell stacks for headless determinism.
    let label = label.into();
    let mut rows = col().key(key.to_owned()).w_full().gap(2.0);
    rows = rows.child(
        row()
            .w_full()
            .center_y()
            .gap(12.0)
            .child(body_text(label).truncate().grow(1.0))
            .child(muted_text(current).truncate().key("select-current")),
    );
    let pick = std::rc::Rc::new(pick);
    for (i, opt) in options.into_iter().take(64).enumerate() {
        let pick = pick.clone();
        rows = rows.child(
            el()
                .key(format!("{key}-opt-{i}"))
                .w_full()
                .h(32.0)
                .radius(6.0)
                .px(10.0)
                .center_y()
                .on_press(move |a: &mut App| {
                    pick(a, i);
                    a.core.revision += 1;
                })
                .child(body_text(opt).truncate()),
        );
    }
    rows
}

fn slider_row(key: &str, label: impl Into<String>, value: String, minus: &'static str, plus: &'static str) -> El {
    let label = label.into();
    let k = key.to_owned();
    let k_minus = k.clone();
    let k_plus = k.clone();
    row()
        .key(k.clone())
        .w_full()
        .h(36.0)
        .gap(10.0)
        .center_y()
        .child(body_text(label).truncate().grow(1.0))
        .child(el().key("slider-minus").w(28.0).h(28.0).radius(6.0).fill(col_sidebar()).center()
            .on_press(move |a: &mut App| { step_pref(a, &k_minus, -1); a.core.revision += 1; })
            .child(muted_text(minus.to_owned()).key("slider-minus-label")))
        .child(muted_text(value).key("slider-value"))
        .child(el().key("slider-plus").w(28.0).h(28.0).radius(6.0).fill(col_sidebar()).center()
            .on_press(move |a: &mut App| { step_pref(a, &k_plus, 1); a.core.revision += 1; })
            .child(muted_text(plus.to_owned()).key("slider-plus-label")))
}

fn step_pref(a: &mut App, key: &str, delta: i32) {
    fn clamp(v: u8, d: i32) -> u8 { (v as i32 + d).clamp(80, 125) as u8 }
    match key {
        "size-chat" => a.text_sizes.chat = clamp(a.text_sizes.chat, delta),
        "size-channels" => a.text_sizes.channels = clamp(a.text_sizes.channels, delta),
        "size-members" => a.text_sizes.members = clamp(a.text_sizes.members, delta),
        "layout-sidebar" => a.reading.sidebar_width = (a.reading.sidebar_width as i32 + delta * 4).clamp(190, 360) as u16,
        "notif-volume" => a.notif_device.volume = (a.notif_device.volume as i32 + delta * 5).clamp(0, 100) as u8,
        "notif-idle-min" => a.idle_timeout_secs = (a.idle_timeout_secs as i32 + delta * 60).max(0) as u32,
        _ => {}
    }
}


pub fn settings_page(s: &App) -> El {
    let mut nav = col()
        .key("settings-nav")
        .w(232.0)
        .h_full()
        .fill(col_sidebar())
        .px(12.0)
        .py(20.0)
        .gap(2.0);
    // Search field (filters pages by label/description keywords).
    nav = nav.child(
        row()
            .key("settings-search")
            .w_full()
            .h(36.0)
            .radius(6.0)
            .fill(col_input())
            .px(10.0)
            .gap(8.0)
            .center_y()
            .child(
                rune::text_input(&s.settings_query_edit, TextStyle::new(14.0, 400.0))
                    .key("settings-search-input")
                    .grow(1.0)
                    .placeholder(t("search"), col_faint())
                    .on_edit(|a: &mut App| &mut a.settings_query_edit)
                    .on_submit(|a: &mut App, _tx: &mut Tx| {
                        let q = a.settings_query_edit.text.trim().to_lowercase();
                        a.settings_query = q.clone();
                        if let Some(i) = SETTINGS_PAGES.iter().position(|(_, lk, dk)| {
                            t(lk).to_lowercase().contains(&q) || t(dk).to_lowercase().contains(&q)
                        }) {
                            a.settings_page = i;
                        }
                    }),
            )
            .child(chrome_icon(&rune_kit_core::glyphs::SEARCH, 16.0).key("settings-search-icon")),
    );
    let query = if s.settings_query.is_empty() { s.settings_query_edit.text.trim().to_lowercase() } else { s.settings_query.clone() };
    let body_scroll = col()
        .key("settings-nav-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false });
    let mut nav_body = body_scroll;
    for (heading_key, idxs) in SETTINGS_SECTIONS {
        let visible: Vec<usize> = idxs.iter().copied().filter(|&i| {
            query.is_empty()
                || t(SETTINGS_PAGES[i].1).to_lowercase().contains(&query)
                || t(SETTINGS_PAGES[i].2).to_lowercase().contains(&query)
        }).collect();
        if visible.is_empty() { continue; }
        nav_body = nav_body.child(spacer(0.0, 12.0)).child(eyebrow(t(heading_key)));
        for i in visible {
            let label = t(SETTINGS_PAGES[i].1);
            let selected = s.settings_page == i;
            nav_body = nav_body.child(
                el()
                    .key(format!("settings-nav-{}", SETTINGS_PAGES[i].0))
                    .w_full()
                    .h(32.0)
                    .radius(6.0)
                    .px(10.0)
                    .center_y()
                    .fill(if selected { col_selected() } else { col_sidebar() })
                    .on_press(move |a: &mut App| {
                        a.settings_page = i;
                        a.core.revision += 1;
                    })
                    .child(body_text(label).truncate().color(if selected { col_strong() } else { col_muted() })),
            );
        }
    }
    nav_body = nav_body.child(spacer(0.0, 12.0)).child(hairline_h());
    nav = nav.child(nav_body);
    nav = nav.child(
        row()
            .key("settings-logout")
            .w_full()
            .h(32.0)
            .px(10.0)
            .center_y()
            .child(body_text(t(if s.core.demo { "exit-preview" } else { "log-out" })).color(Color::srgb(0xef5561)).truncate().grow(1.0).key("logout-label"))
            .child(chrome_icon(&rune_kit_core::glyphs::ARROW_RIGHT, 16.0).color(Color::srgb(0xef5561)).key("logout-icon")),
    );
    nav = nav.child(muted_text(format!("Serein {}", env!("CARGO_PKG_VERSION"))).color(col_faint()).key("settings-version"));
    nav = nav.child(muted_text(t("unofficial")).color(col_faint()).key("settings-unofficial"));

    let (id, label_key, desc_key) = SETTINGS_PAGES[s.settings_page.min(SETTINGS_PAGES.len() - 1)];
    let mut content = col()
        .key("settings-content")
        .grow(1.0)
        .min_w(0.0)
        .px(20.0)
        .py(24.0)
        .gap(12.0);
    content = content
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(text(t(label_key)).font(TextStyle::new(20.0, 600.0)).color(col_strong()).key("settings-heading"))
                        .child(muted_text(t(desc_key)).key("settings-description")),
                )
                .child(
                    el()
                        .key("settings-close")
                        .w(32.0)
                        .h(32.0)
                        .radius(16.0)
                        .fill(col_input())
                        .center()
                        .on_press(|a: &mut App| {
                            a.page = Page::Chat;
                            a.core.revision += 1;
                        })
                        .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0).key("settings-close-icon")),
                ),
        );
    let page_body = match id {
        "account" => account_page(s),
        "profile" => crate::pages::profile_page(s),
        "messaging" => messaging_page(s),
        "storage" => storage_page(s),
        "appearance" => appearance_page(s),
        "chat" => chat_page(s),
        "notifications" => notifications_page(s),
        "voice" => voice_settings_page(s),
        "keybinds" => keybinds_page(s),
        "activity" => activity_page(s),
        "language-time" => language_time_page(s),
        "general" => general_page(s),
        "network" => network_page(s),
        "updates" => updates_page(s),
        "themes" => themes_page(s),
        "extensions" => crate::pages::extensions_page(s),
        _ => col().key("settings-empty").child(muted_text(t("no-settings-found"))),
    };
    content = content.child(
        col()
            .key("settings-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(page_body.max_w(720.0)),
    );
    if s.core.demo {
        content = content.child(muted_text(t("offline-preview")).color(col_faint()).key("settings-offline-hint"));
    }
    row()
        .key("settings-modal")
        .w_full()
        .h_full()
        .fill(col_main())
        .child(nav)
        .child(content)
}

fn account_page(s: &App) -> El {
    let name = s.core.user.as_ref().map(|u| u.name.clone()).unwrap_or_else(|| "Your account".into());
    let mut body = col().key("account-card").w_full().gap(12.0);
    body = body.child(
        col()
            .radius(8.0)
            .fill(col_input())
            .px(20.0)
            .py(16.0)
            .gap(8.0)
            .child(row().w_full().gap(16.0).center_y()
                .child(avatar_tile("account-avatar".into(), &guild_initials(&name), 80.0, crate::azure()))
                .child(col().grow(1.0).gap(2.0)
                    .child(text(name.clone()).font(TextStyle::new(20.0, 600.0)).color(col_strong()).key("account-name"))
                    .child(muted_text(if s.core.demo { t("settings-account-page-offline-preview-synthetic-account") } else { t("settings-account-page-signed-in-with-your-discord-account") }).key("account-sub"))))
            .child(spacer(0.0, 8.0))
            .child(
                col().radius(8.0).fill(col_sidebar()).px(16.0).py(12.0).gap(4.0)
                    .child(row().w_full().center_y().child(muted_text(t("settings-account-page-display-name")).truncate().grow(1.0)).child(body_text(name.clone()).truncate().key("account-display-name")))
                    .child(hline())
                    .child(row().w_full().center_y().child(muted_text(t("settings-account-page-email-password-and-security")).truncate().grow(1.0)).child(muted_text("Managed in Discord").key("account-managed"))),
            )
            .child(
                row().w_full().justify_end()
                    .child(el().key("account-edit-profile").radius(6.0).fill(col_input()).px(16.0).py(8.0).center().on_press(|a: &mut App| { a.settings_page = 1; a.core.revision += 1; }).child(body_text(t("settings-account-page-edit-profile")).key("account-edit-label"))),
            ),
    );
    body = body.child(group(t("settings-account-page-session"), row().w_full().gap(12.0).center_y()
        .child(col().grow(1.0).child(body_text(t(if s.core.demo { "exit-preview" } else { "log-out" })).key("session-label")).child(muted_text(t("settings-account-page-removes-the-saved-login-and-clears-this-account-s-local")).key("session-hint")))
        .child(el().key("session-logout").radius(6.0).fill(Color::srgb(0xef5561)).px(16.0).py(8.0).center().child(body_text(t(if s.core.demo { "exit-preview" } else { "log-out" })).color(col_strong()).key("session-logout-label")))));
    body
}

pub fn profile_page(s: &App) -> El {
    let user = s.core.user.clone();
    let data = s.core.own_profile.data.clone();
    let name = data.as_ref().and_then(|d| d.global_name.clone()).filter(|n| !n.is_empty())
        .unwrap_or_else(|| user.as_ref().map(|u| u.name.clone()).unwrap_or_default());
    let bio = data.as_ref().map(|d| d.bio.clone()).unwrap_or_default();
    let pronouns = data.as_ref().map(|d| d.pronouns.clone()).unwrap_or_default();
    let mut body = col().key("profile-page").w_full().gap(12.0);
    body = body.child(group(t("page-profile"), col().gap(8.0)
        .child(profile_field("profile-name", "profile-edit-form-display-name", &s.profile_name_edit, name.clone(), |a: &mut App| &mut a.profile_name_edit))
        .child(profile_field("profile-bio", "profile-edit-preview-about-me", &s.profile_bio_edit, bio, |a: &mut App| &mut a.profile_bio_edit))
        .child(profile_field("profile-pronouns", "profile-edit-form-pronouns", &s.profile_pronouns_edit, pronouns, |a: &mut App| &mut a.profile_pronouns_edit))
        .child(row().w_full().justify_end().gap(8.0)
            .child(el().key("profile-save").radius(6.0).fill(crate::azure()).px(16.0).py(8.0).center()
                .on_press(|a: &mut App| {
                    let name = a.profile_name_edit.text.trim().to_owned();
                    let bio = a.profile_bio_edit.text.trim().to_owned();
                    let pronouns = a.profile_pronouns_edit.text.trim().to_owned();
                    let edit = model::ProfileEdit {
                        global_name: Some((!name.is_empty()).then_some(name)),
                        bio: Some(bio),
                        pronouns: Some(pronouns),
                        accent_color: None,
                        avatar: None,
                    };
                    let cmd = a.core.save_own_profile(edit);
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(body_text(t("profile-edit-show-save-changes")).color(col_strong()).key("profile-save-label"))))));
    body
}

fn profile_field(
    key: &str,
    label_key: &str,
    edit: &rune::TextEdit,
    fallback: String,
    lens: impl for<'a> Fn(&'a mut App) -> &'a mut rune::TextEdit + 'static,
) -> El {
    let placeholder = if edit.text.is_empty() { fallback } else { String::new() };
    col().key(key.to_owned()).w_full().gap(4.0)
        .child(muted_text(t(label_key)).key("field-label"))
        .child(
            row().w_full().h(40.0).radius(6.0).fill(col_sidebar()).px(12.0).center_y()
                .child(rune::text_input(edit, TextStyle::new(14.0, 400.0))
                    .key(format!("{key}-input"))
                    .grow(1.0)
                    .placeholder(placeholder, col_faint())
                    .on_edit(lens)),
        )
}

fn messaging_page(s: &App) -> El {
    let snap = s.core.messaging_permissions.snapshot.clone().unwrap_or_default();
    let guild = s.msgperm_guild;
    let mut body = col().key("messaging-page").w_full().gap(12.0);
    body = body.child(group(t("messaging-permissions-heading-spam"), col().gap(2.0)
        .child(radio_row("spam-1", "Block all".into(), snap.spam_filter == 1, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::SpamFilter(1)); a.drain(c); }))
        .child(radio_row("spam-2", "Block non-friends".into(), snap.spam_filter == 0 || snap.spam_filter == 2, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::SpamFilter(2)); a.drain(c); }))
        .child(radio_row("spam-3", "Allow all".into(), snap.spam_filter == 3, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::SpamFilter(3)); a.drain(c); }))));
    let guilds: Vec<model::Id> = s.core.guilds.iter().map(|g| g.id).collect();
    body = body.child(group(t("messaging-permissions-heading-direct-messages"), col().gap(2.0)
        .child(select_row("msgperm-guild", t("messaging-permissions-messaging-permissions-settings-server"), guild.map(|g| g.0.to_string()).unwrap_or_else(|| t("messaging-permissions-messaging-permissions-settings-all-servers")),
            std::iter::once("All servers".to_owned()).chain(guilds.iter().map(|g| g.0.to_string())).collect(),
            move |a: &mut App, i: usize| { a.msgperm_guild = if i == 0 { None } else { guilds.get(i - 1).copied() }; }))
        .child(hline())
        .child(switch_row("allow-dms", "Allow DMs from other server members".into(), None, snap.allow_dms(guild), move |a: &mut App| {
            let cur = a.core.messaging_permissions.snapshot.clone().unwrap_or_default();
            let on = !cur.allow_dms(guild);
            let change = match guild { Some(id) => model::messaging_permissions::Change::AllowGuildDms(id, on), None => model::messaging_permissions::Change::AllowAllDms { guilds: a.core.guilds.iter().map(|g| g.id).collect(), enabled: on } };
            let c = a.core.update_messaging_permissions(change); a.drain(c);
        }))
        .child(hline())
        .child(switch_row("filter-req", "Filter all incoming party invites".into(), None, snap.filter_requests(guild), move |a: &mut App| {
            let cur = a.core.messaging_permissions.snapshot.clone().unwrap_or_default();
            let on = !cur.filter_requests(guild);
            let change = match guild { Some(id) => model::messaging_permissions::Change::FilterGuildRequests(id, on), None => model::messaging_permissions::Change::FilterAllRequests { guilds: a.core.guilds.iter().map(|g| g.id).collect(), enabled: on } };
            let c = a.core.update_messaging_permissions(change); a.drain(c);
        }))));
    body = body.child(group(t("messaging-permissions-heading-friend-requests"), col().gap(2.0)
        .child(switch_row("fr-everyone", "Everyone".into(), None, snap.friend_source_flags & 8 != 0, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::Everyone(true)); a.drain(c); }))
        .child(switch_row("fr-fof", "Friends of friends".into(), None, snap.friend_source_flags & 2 != 0, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::FriendsOfFriends(true)); a.drain(c); }))
        .child(switch_row("fr-server", "Server members".into(), None, snap.friend_source_flags & 4 != 0, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::ServerMembers(true)); a.drain(c); }))
        .child(hline())
        .child(switch_row("fr-personal", "Show personalized messages".into(), None, snap.personalized_requests, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::PersonalizedRequests(true)); a.drain(c); }))));
    body = body.child(group(t("messaging-permissions-heading-connected-games"), col().gap(2.0)
        .child(switch_row("game-dms", "Allow friends from games to send direct messages and invites".into(), None, snap.game_friend_dms, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::GameFriendDms(true)); a.drain(c); }))
        .child(radio_row("game-dms-all", "Show all DMs".into(), snap.game_dms == 0 || snap.game_dms == 1, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::GameDms(1)); a.drain(c); }))
        .child(radio_row("game-dms-same", "Show only DMs from people who also play the game".into(), snap.game_dms == 2, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::GameDms(2)); a.drain(c); }))
        .child(radio_row("game-dms-none", "Don't show DMs".into(), snap.game_dms == 3, move |a: &mut App| { let c = a.core.update_messaging_permissions(model::messaging_permissions::Change::GameDms(3)); a.drain(c); }))));
    body
}

fn storage_page(s: &App) -> El {
    group(t("settings-storage-page-local-storage"), col().gap(2.0)
        .child(row().w_full().h(44.0).gap(12.0).center_y()
            .child(col().grow(1.0).child(body_text(t("settings-storage-page-clear-cache")).key("storage-clear-label")).child(muted_text(t("settings-storage-page-removes-cached-messages-and-media-drafts-and-your-login-stay")).key("storage-clear-hint")))
            .child(el().key("storage-clear").radius(6.0).fill(col_input()).px(16.0).py(8.0).center()
                .on_press(|a: &mut App| {
                    let _ = a.core.clear_search();
                    a.notify(t("settings-storage-page-clear-cache"));
                    a.core.revision += 1;
                })
                .child(body_text(t("settings-storage-page-clear-cache")).key("storage-clear-btn"))))
        .child(hline())
        .child(row().w_full().h(44.0).gap(12.0).center_y()
            .child(col().grow(1.0).child(body_text("Cached messages and media").key("storage-cache-label")).child(muted_text(s.core.status.to_owned()).key("storage-status")))))
}

fn appearance_page(s: &App) -> El {
    let mut body = col().key("appearance-page").w_full().gap(12.0);
    body = body.child(eyebrow(t("settings-appearance-settings-theme")));
    body = body.child(
        row().key("theme-presets").w_full().gap(12.0)
            .child(preset_swatch("preset-standard", "Standard", Color::srgb(0x0e0e10), s.theme_preset == 0, |a: &mut App| a.theme_preset = 0))
            .child(preset_swatch("preset-slate", "Slate", Color::srgb(0x1a1d27), s.theme_preset == 1, |a: &mut App| a.theme_preset = 1))
            .child(preset_swatch("preset-eclipse", "Eclipse", Color::srgb(0x050506), s.theme_preset == 2, |a: &mut App| a.theme_preset = 2)),
    );
    let accent_fill = s.accent_color.map(|c| Color::srgb(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32)).unwrap_or_else(crate::azure);
    let accent_row = row().key("accent-row").w_full().gap(12.0).center_y()
        .child(body_text(t("settings-appearance-settings-primary-color")).truncate().grow(1.0))
        .child(el().key("accent-swatch").w(28.0).h(28.0).radius(6.0).fill(accent_fill).center()
            .on_press(|a: &mut App| {
                const PALETTE: [[u8; 3]; 6] = [
                    [0x1a, 0x72, 0xe8], [0x23, 0xa5, 0x5a], [0xf0, 0xb2, 0x32],
                    [0xef, 0x55, 0x61], [0xa3, 0x5b, 0xff], [0xff, 0x7a, 0xc1],
                ];
                let current = a.accent_color.unwrap_or([0x1a, 0x72, 0xe8]);
                let idx = PALETTE.iter().position(|c| *c == current).map(|i| (i + 1) % PALETTE.len()).unwrap_or(0);
                a.accent_color = Some(PALETTE[idx]);
                a.core.revision += 1;
            }));
    let accent_row = if s.accent_color.is_some() {
        accent_row.child(el().key("accent-reset").px(10.0).py(6.0).center().on_press(|a: &mut App| { a.accent_color = None; a.core.revision += 1; }).child(muted_text(t("settings-appearance-settings-reset")).key("accent-reset-label")))
    } else { accent_row };
    body = body.child(group(t("settings-colour-preset-settings-colour-preset"), accent_row));
    body = body.child(group(t("settings-text-sizes"), col().gap(2.0)
        .child(slider_row("size-chat", t("settings-text-size-chat"), format!("{}%", s.text_sizes.chat), "-", "+"))
        .child(hline())
        .child(slider_row("size-channels", t("settings-text-size-channels"), format!("{}%", s.text_sizes.channels), "-", "+"))
        .child(hline())
        .child(slider_row("size-members", t("settings-text-size-members"), format!("{}%", s.text_sizes.members), "-", "+"))));
    body = body.child(group(t("settings-cosmetics"), col().gap(2.0)
        .child(switch_row("cos-decorations", "Avatar decorations".into(), None, s.cosmetics.decorations, |a: &mut App| a.cosmetics.decorations = !a.cosmetics.decorations))
        .child(hline())
        .child(switch_row("cos-nameplates", "Nameplates".into(), None, s.cosmetics.nameplates, |a: &mut App| a.cosmetics.nameplates = !a.cosmetics.nameplates))
        .child(hline())
        .child(switch_row("cos-effects", "Profile effects".into(), None, s.cosmetics.effects, |a: &mut App| a.cosmetics.effects = !a.cosmetics.effects))
        .child(hline())
        .child(switch_row("cos-frames", "Avatar frames".into(), None, s.cosmetics.frames, |a: &mut App| a.cosmetics.frames = !a.cosmetics.frames))
        .child(hline())
        .child(switch_row("cos-clan-tags", "Server tags".into(), None, !s.cosmetics.hide_clan_tags, |a: &mut App| a.cosmetics.hide_clan_tags = !a.cosmetics.hide_clan_tags))));
    body = body.child(group(t("reading-layout-settings-layout"), col().gap(2.0)
        .child(slider_row("layout-sidebar", t("reading-layout-settings-sidebar-width"), format!("{} px", s.reading.sidebar_width), "-", "+"))
        .child(hline())
        .child(switch_row("layout-members", t("reading-layout-settings-show-people-in-servers"), None, s.reading.show_members, |a: &mut App| a.reading.show_members = !a.reading.show_members))
        .child(hline())
        .child(switch_row("layout-members-dm", t("reading-layout-settings-show-people-in-direct-messages"), None, s.reading.show_members_dms, |a: &mut App| a.reading.show_members_dms = !a.reading.show_members_dms))));
    body = body.child(crate::font_picker(s));
    body
}

fn preset_swatch(key: &str, label: &str, fill: Color, selected: bool, on_press: impl Fn(&mut App) + 'static) -> El {
    col().key(key.to_owned()).gap(6.0).child(
        el().key("preset-tile").w(56.0).h(40.0).radius(8.0).fill(fill).center()
            .on_press(move |a: &mut App| { on_press(a); a.core.revision += 1; })
            .child(if selected { chrome_icon(&rune_kit_core::glyphs::CHECK, 18.0).key("preset-check") } else { el().key("preset-empty").w(0.0).h(0.0) }),
    ).child(muted_text(label.to_owned()).color(if selected { col_strong() } else { col_muted() }).key("preset-label"))
}

fn chat_page(s: &App) -> El {
    let mut body = col().key("chat-settings").w_full().gap(12.0);
    body = body.child(group(t("reading-chat-reading-settings-messages-and-media"), col().gap(2.0)
        .child(switch_row("chat-animate-gifs", "Animate GIFs".into(), None, s.reading.animate_gifs, |a: &mut App| a.reading.animate_gifs = !a.reading.animate_gifs))
        .child(hline())
        .child(switch_row("chat-hide-media-links", "Hide image and GIF links".into(), None, s.reading.hide_media_links, |a: &mut App| a.reading.hide_media_links = !a.reading.hide_media_links))
        .child(hline())
        .child(switch_row("chat-blur-spoilers", "Blur spoiler media".into(), None, s.spoiler_media_style == model::SpoilerMediaStyle::Blur, |a: &mut App| a.spoiler_media_style = if a.spoiler_media_style == model::SpoilerMediaStyle::Blur { model::SpoilerMediaStyle::Button } else { model::SpoilerMediaStyle::Blur }))
        .child(hline())
        .child(switch_row("chat-hide-blocked", "Hide blocked messages".into(), None, s.hide_blocked, |a: &mut App| a.hide_blocked = !a.hide_blocked))
        .child(hline())
        .child(switch_row("chat-compact", "Compact message spacing".into(), None, s.reading.compact_messages, |a: &mut App| a.reading.compact_messages = !a.reading.compact_messages))
        .child(hline())
        .child(switch_row("chat-confirm-links", "Confirm before leaving Serein".into(), None, s.reading.confirm_external_links, |a: &mut App| a.reading.confirm_external_links = !a.reading.confirm_external_links))));
    body = body.child(group(t("settings-chat-box"), col().gap(2.0)
        .child(switch_row("chat-emoticons", t("settings-convert-emoticons"), Some(t("settings-convert-emoticons-description")), s.convert_emoticons, |a: &mut App| a.convert_emoticons = !a.convert_emoticons))
        .child(hline())
        .child(switch_row("chat-send-timestamps", t("settings-send-timestamps"), Some(t("settings-send-timestamps-description")), s.send_time_timestamps, |a: &mut App| a.send_time_timestamps = !a.send_time_timestamps))
        .child(hline())
        .child(switch_row("chat-unindent-code", t("settings-unindent-code-blocks"), Some(t("settings-unindent-code-blocks-description")), s.unindent_code_blocks, |a: &mut App| a.unindent_code_blocks = !a.unindent_code_blocks))));
    body = body.child(text_replace_settings(s));
    body = body.child(message_authors_settings(s));
    body = body.child(group(t("settings-chat-settings-channel-list"), col().gap(2.0)
        .child(switch_row("chat-show-hidden", t("settings-chat-settings-show-hidden-channels"), None, s.show_hidden_channels, |a: &mut App| a.show_hidden_channels = !a.show_hidden_channels))));
    body = body.child(group(t("settings-chat-settings-emoji"), switch_row("chat-nitro", t("settings-chat-settings-suggest-nitro-emojis"), None, !s.hide_nitro_emojis, |a: &mut App| a.hide_nitro_emojis = !a.hide_nitro_emojis)));
    body
}

fn text_replace_settings(s: &App) -> El {
    let mut rules = col().key("text-replace-rules").w_full().gap(2.0)
        .child(switch_row("text-replace-on-edits", t("settings-text-replace-on-edits"), Some(t("settings-text-replace-on-edits-description")), s.text_replace_on_edits, |a: &mut App| a.text_replace_on_edits = !a.text_replace_on_edits))
        .child(hline());
    if s.text_replace_rules.is_empty() {
        rules = rules.child(muted_text(t("settings-text-replace-empty")).key("text-replace-empty"));
    }
    for (i, (rule, find_edit)) in s.text_replace_rules.iter().zip(s.text_replace_find_edits.iter()).enumerate().take(model::MAX_TEXT_REPLACE_RULES) {
        let with_edit = s.text_replace_with_edits.get(i);
        let mut row_el = row().key(format!("text-replace-row-{i}")).w_full().gap(6.0).center_y()
            .child(
                row().grow(1.0).h(34.0).radius(6.0).fill(col_input()).px(8.0).center_y()
                    .child(rune::text_input(find_edit, TextStyle::new(13.0, 400.0))
                        .key(format!("text-replace-find-{i}"))
                        .grow(1.0)
                        .max_len(model::MAX_TEXT_REPLACE_FIND_CHARS)
                        .placeholder(t("settings-text-replace-find"), col_faint())
                        .on_edit(move |a: &mut App| &mut a.text_replace_find_edits[i])
                        .on_input_change(|a: &mut App, _tx: &mut Tx| crate::App::sync_replace_edits(a))),
            )
            .child(muted_text("→").key("text-replace-arrow"));
        if let Some(with_edit) = with_edit {
            row_el = row_el.child(
                row().grow(1.0).h(34.0).radius(6.0).fill(col_input()).px(8.0).center_y()
                    .child(rune::text_input(with_edit, TextStyle::new(13.0, 400.0))
                        .key(format!("text-replace-with-{i}"))
                        .grow(1.0)
                        .max_len(model::MAX_TEXT_REPLACE_REPLACEMENT_CHARS)
                        .placeholder(t("settings-text-replace-with"), col_faint())
                        .on_edit(move |a: &mut App| &mut a.text_replace_with_edits[i])
                        .on_input_change(|a: &mut App, _tx: &mut Tx| crate::App::sync_replace_edits(a))),
            );
        }
        let whole = rule.whole_word;
        row_el = row_el
            .child(
                el().key(format!("text-replace-word-{i}")).radius(6.0).px(8.0).py(6.0).center()
                    .fill(if whole { crate::azure() } else { col_input() })
                    .on_press(move |a: &mut App| {
                        if let Some(r) = a.text_replace_rules.get_mut(i) {
                            r.whole_word = !r.whole_word;
                        }
                        if let Some(w) = a.text_replace_with_edits.get(i) { let _ = w; }
                        a.core.revision += 1;
                    })
                    .child(section_text(t("settings-text-replace-whole-word")).color(if whole { col_strong() } else { col_muted() })),
            )
            .child(el().key(format!("text-replace-up-{i}")).w(26.0).h(26.0).radius(6.0).fill(col_input()).center()
                .on_press(move |a: &mut App| a.move_replace_rule(i, true))
                .child(muted_text("↑").key("text-replace-up-label")))
            .child(el().key(format!("text-replace-down-{i}")).w(26.0).h(26.0).radius(6.0).fill(col_input()).center()
                .on_press(move |a: &mut App| a.move_replace_rule(i, false))
                .child(muted_text("↓").key("text-replace-down-label")))
            .child(el().key(format!("text-replace-delete-{i}")).w(26.0).h(26.0).radius(6.0).fill(col_input()).center()
                .on_press(move |a: &mut App| a.delete_replace_rule(i))
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0)));
        rules = rules.child(row_el);
    }
    if let Some(key) = s.text_replace_rejection {
        rules = rules.child(muted_text(t(key)).color(Color::srgb(0xef5561)).key("text-replace-rejection"));
    }
    let can_add = s.text_replace_rules.len() < model::MAX_TEXT_REPLACE_RULES;
    let mut add = el().key("text-replace-add").radius(6.0).fill(col_input()).px(12.0).py(8.0).center()
        .child(body_text(t("settings-text-replace-add")));
    if can_add {
        add = add.on_press(|a: &mut App| a.add_replace_rule());
    }
    rules = rules.child(row().w_full().justify_end().child(add))
        .child(muted_text(t("settings-text-replace-description")).key("text-replace-description"));
    group(t("settings-text-replace"), rules)
}

fn message_authors_settings(s: &App) -> El {
    let mode = s.username_display;
    let mut row_el = row().key("username-display-row").w_full().h(36.0).gap(12.0).center_y()
        .child(body_text(t("settings-username-display")).truncate().grow(1.0));
    for (idx, key) in [
        (0usize, "settings-username-off"),
        (1usize, "settings-username-beside"),
        (2usize, "settings-username-replace"),
    ] {
        let selected = mode.index() == idx;
        row_el = row_el.child(
            el().key(format!("username-display-{idx}")).radius(6.0).px(10.0).py(6.0).center()
                .fill(if selected { crate::azure() } else { col_input() })
                .on_press(move |a: &mut App| {
                    if let Some(mode) = model::UsernameDisplay::from_index(idx) {
                        a.username_display = mode;
                    }
                    a.core.revision += 1;
                })
                .child(muted_text(t(key)).color(if selected { col_strong() } else { col_muted() })),
        );
    }
    let mut body = col().gap(2.0)
        .child(row_el)
        .child(muted_text(t("settings-username-display-description")).key("username-display-description"))
        .child(hline())
        .child(switch_row("show-device-indicator", t("settings-show-device-indicator"), Some(t("settings-show-device-indicator-description")), s.show_device_indicator, |a: &mut App| a.show_device_indicator = !a.show_device_indicator));
    body = group(t("settings-message-authors"), body);
    body
}

fn notifications_page(s: &App) -> El {
    let d = s.notif_device;
    let mut body = col().key("notifications-page").w_full().gap(12.0);
    body = body.child(group(t("notification-settings-tab-overview"), col().gap(2.0)
        .child(switch_row("notif-enabled", "Enable desktop notifications".into(), None, s.notifications_enabled, |a: &mut App| a.notifications_enabled = !a.notifications_enabled))
        .child(hline())
        .child(switch_row("notif-idle", "Idle after".into(), None, s.auto_idle, |a: &mut App| a.auto_idle = !a.auto_idle))
        .child(slider_row("notif-idle-min", "Idle timeout", if s.idle_timeout_secs == 0 { "5 minutes".into() } else { format!("{} minutes", (s.idle_timeout_secs + 30) / 60) }, "-", "+"))));
    let sounds: &[(&str, fn(model::notification_preferences::Device) -> bool)] = &[
        ("New Message", |d| d.new_message),
        ("New Message in the channel I'm currently reading", |d| d.current_channel),
        ("Incoming Ring", |d| d.incoming_ring),
        ("Outgoing Ring", |d| d.outgoing_ring),
        ("Microphone Muted", |d| d.mute),
        ("Microphone Unmuted", |d| d.unmute),
        ("Push to Talk Activate", |d| d.ptt_start),
        ("Push to Talk Deactivate", |d| d.ptt_stop),
        ("Deafen", |d| d.deafen),
        ("Undeafen", |d| d.undeafen),
        ("Camera On", |d| d.camera_on),
        ("Screen Share Started", |d| d.screen_share_on),
        ("Call Joined", |d| d.user_join),
        ("User Left Call", |d| d.user_leave),
        ("Viewer Joined Stream", |d| d.viewer_join),
    ];
    let mut sounds_col = col().key("notif-sounds").gap(2.0);
    sounds_col = sounds_col.child(switch_row("notif-disable-all", "Disable all notification sounds".into(), None, d.disable_sounds, |a: &mut App| a.notif_device.disable_sounds = !a.notif_device.disable_sounds));
    sounds_col = sounds_col.child(slider_row("notif-volume", "Sound volume", format!("{}%", d.volume), "-", "+"));
    for (i, (label, get)) in sounds.iter().enumerate() {
        sounds_col = sounds_col.child(hline()).child(switch_row(&format!("notif-sound-{i}"), (*label).into(), None, get(d), move |a: &mut App| {
            match i {
                0 => a.notif_device.new_message = !a.notif_device.new_message,
                1 => a.notif_device.current_channel = !a.notif_device.current_channel,
                2 => a.notif_device.incoming_ring = !a.notif_device.incoming_ring,
                3 => a.notif_device.outgoing_ring = !a.notif_device.outgoing_ring,
                4 => a.notif_device.mute = !a.notif_device.mute,
                5 => a.notif_device.unmute = !a.notif_device.unmute,
                6 => a.notif_device.ptt_start = !a.notif_device.ptt_start,
                7 => a.notif_device.ptt_stop = !a.notif_device.ptt_stop,
                8 => a.notif_device.deafen = !a.notif_device.deafen,
                9 => a.notif_device.undeafen = !a.notif_device.undeafen,
                10 => a.notif_device.camera_on = !a.notif_device.camera_on,
                11 => a.notif_device.screen_share_on = !a.notif_device.screen_share_on,
                12 => a.notif_device.user_join = !a.notif_device.user_join,
                13 => a.notif_device.user_leave = !a.notif_device.user_leave,
                14 => a.notif_device.viewer_join = !a.notif_device.viewer_join,
                _ => {}
            }
        }));
    }
    body = body.child(group(t("notification-settings-tab-sounds"), sounds_col));
    body = body.child(group(t("notification-settings-tab-badges"), switch_row("notif-badge", "Enable unread message badge".into(), None, d.unread_badge, |a: &mut App| a.notif_device.unread_badge = !a.notif_device.unread_badge)));
    body
}

fn voice_settings_page(s: &App) -> El {
    let mut body = col().key("voice-settings").w_full().gap(12.0);
    body = body.child(group(t("voice-voice-settings-content-devices-levels"), col().gap(2.0)
        .child(select_row("voice-input", "Input device", "Default microphone".into(), vec!["Default microphone".into(), "Synthetic microphone".into()], |a: &mut App, i: usize| a.voice_input_idx = i))
        .child(hline())
        .child(select_row("voice-output", "Output device", "Default speakers".into(), vec!["Default speakers".into(), "Synthetic speakers".into()], |a: &mut App, i: usize| a.voice_output_idx = i))
        .child(hline())
        .child(switch_row("voice-ptt", "Push to Talk".into(), None, s.voice_ptt, |a: &mut App| a.voice_ptt = !a.voice_ptt))));
    body = body.child(group(t("voice-voice-settings-content-camera"), col().gap(2.0)
        .child(muted_text("Integrated Camera (preview)").key("voice-camera-1"))
        .child(muted_text("USB Camera (preview)").key("voice-camera-2"))));
    body = body.child(group(t("voice-voice-settings-content-voice-processing-input-mode"), muted_text("Noise suppression: Medium (preview)").key("voice-processing-hint")));
    body
}

fn chord_label(chord: &model::keybinds::KeyChord) -> String {
    use model::keybinds::{ALT, CTRL, PRIMARY, SHIFT};
    let mut parts = Vec::new();
    if chord.modifiers & PRIMARY != 0 { parts.push("Ctrl".to_owned()); }
    if chord.modifiers & SHIFT != 0 { parts.push("Shift".to_owned()); }
    if chord.modifiers & ALT != 0 { parts.push("Alt".to_owned()); }
    if chord.modifiers & CTRL != 0 { parts.push("Ctrl".to_owned()); }
    if chord.key.is_empty() { return "Unassigned".into(); }
    parts.push(chord.key.clone());
    parts.join("+")
}

fn keybinds_page(s: &App) -> El {
    use model::keybinds::KeybindAction;
    let mut body = col().key("keybinds-page").w_full().gap(12.0);
    let sections: &[(&str, &[KeybindAction])] = &[
        ("Navigation", &[
            KeybindAction::ShowShortcuts, KeybindAction::SwitchConversation, KeybindAction::SearchConversation,
            KeybindAction::CloseOverlay, KeybindAction::NavigateBack, KeybindAction::NavigateForward,
            KeybindAction::PreviousChannel, KeybindAction::NextChannel,
        ]),
        ("Chat", &[
            KeybindAction::MarkChannelRead, KeybindAction::OpenEmojiPicker, KeybindAction::OpenGifPicker,
            KeybindAction::OpenStickerPicker, KeybindAction::SendMessage, KeybindAction::InsertNewLine,
            KeybindAction::EditLastMessage, KeybindAction::Bold, KeybindAction::Italic, KeybindAction::Underline,
            KeybindAction::Strikethrough, KeybindAction::InlineCode, KeybindAction::CodeBlock, KeybindAction::Spoiler,
        ]),
        ("Voice", &[
            KeybindAction::PushToTalk, KeybindAction::PushToMute, KeybindAction::ToggleMute, KeybindAction::ToggleDeafen,
        ]),
    ];
    for (title, actions) in sections {
        let mut col_body = col().key("keybinds-group").gap(2.0);
        for action in *actions {
            let label = format!("{action:?}").replace("InsertNewLine", "Insert new line")
                .replace("EditLastMessage", "Edit last message").replace("MarkChannelRead", "Mark channel read");
            col_body = col_body.child(row().key("keybind-row").w_full().h(36.0).gap(12.0).center_y()
                .child(body_text(label).truncate().grow(1.0))
                .child(muted_text(chord_label(s.keybinds.chord(*action))).key("keybind-chord")));
        }
        body = body.child(group((*title).to_owned(), col_body));
    }
    body
}

fn activity_page(s: &App) -> El {
    let mut body = col().key("activity-page").w_full().gap(12.0);
    body = body.child(group(t("page-registered-games"), col().gap(2.0)
        .child(switch_row("activity-share", "Share game activity".into(), None, true, |_a: &mut App| {}))
        .child(hline())
        .child(row().w_full().h(40.0).gap(12.0).center_y()
            .child(col().grow(1.0).child(body_text("Current game").key("activity-current")).child(muted_text(if s.core.demo { t("settings-activity-demo-detail") } else { "Not connected".to_string() }).key("activity-detail"))))));
    body = body.child(group("Added Games".to_string(), muted_text("No games added (preview)").key("activity-added-empty")));
    body
}

fn language_time_page(s: &App) -> El {
    let mut body = col().key("language-time-page").w_full().gap(12.0);
    let langs: Vec<String> = crate::i18n::tags().map(|tag| crate::i18n::endonym(tag).to_owned()).collect();
    let tags: Vec<&str> = crate::i18n::tags().collect();
    body = body.child(group(t("language-group"), col().gap(2.0)
        .child(select_row("language-select", t("language-label"), tags.iter().position(|t2| *t2 == crate::i18n::active_tag()).map(|i| langs[i].clone()).unwrap_or_else(|| "English".into()), langs.clone(), move |a: &mut App, i: usize| {
            let _ = a;
            if let Some(tag) = tags.get(i) { crate::i18n::set_language(tag); }
        }))));
    body = body.child(group(t("time-format-group"), col().gap(2.0)
        .child(radio_row("tf-auto", t("time-format-auto"), s.time_format == model::TimeFormat::Auto, |a: &mut App| a.time_format = model::TimeFormat::Auto))
        .child(radio_row("tf-12", t("time-format-12-hour"), s.time_format == model::TimeFormat::TwelveHour, |a: &mut App| a.time_format = model::TimeFormat::TwelveHour))
        .child(radio_row("tf-24", t("time-format-24-hour"), s.time_format == model::TimeFormat::TwentyFourHour, |a: &mut App| a.time_format = model::TimeFormat::TwentyFourHour))));
    body
}

fn general_page(_s: &App) -> El {
    let mut body = col().key("general-page").w_full().gap(12.0);
    body = body.child(group(t("general-startup"), col().gap(2.0)
        .child(switch_row("gen-startup", t("general-open-at-startup"), Some(t("general-open-at-startup-description")), false, |_a: &mut App| {}))
        .child(hline())
        .child(switch_row("gen-minimized", t("general-start-minimized"), Some(t("general-start-minimized-description")), false, |_a: &mut App| {}))));
    body = body.child(group(t("general-window"), col().gap(2.0)
        .child(switch_row("gen-tray", t("general-keep-system-tray"), Some(t("general-linux-tray-description")), true, |_a: &mut App| {}))));
    body = body.child(group(t("general-graphics"), col().gap(2.0)
        .child(select_row("gen-gpu", t("general-render-with"), "Automatic".into(), vec!["Automatic".into(), "High performance".into(), "Power saving".into()], |_a: &mut App, _i: usize| {}))
        .child(hline())
        .child(select_row("gen-api", t("general-graphics-api"), "Automatic".into(), vec!["Automatic".into()], |_a: &mut App, _i: usize| {}))
        .child(hline())
        .child(switch_row("gen-steady", t("general-steady-refresh-rate"), Some(t("general-steady-refresh-rate-description")), false, |_a: &mut App| {}))));
    body
}

fn network_page(_s: &App) -> El {
    group(t("network-mode-group"), col().gap(2.0)
        .child(select_row("net-mode", t("network-mode-label"), "Direct".into(), vec!["Direct".into(), "System".into(), "Auto".into(), "DPI bypass".into(), "Cloudflare WARP".into(), "Custom proxy".into()], |_a: &mut App, _i: usize| {}))
        .child(muted_text("Direct — no bypass (preview)").key("net-detail")))
}

fn updates_page(s: &App) -> El {
    group("Serein".into(), col().gap(8.0)
        .child(row().w_full().gap(14.0).center_y()
            .child(el().key("update-badge").w(44.0).h(44.0).radius(12.0).fill(crate::azure().alpha(0.16)).center().child(chrome_icon(&rune_kit_core::glyphs::STAR_FILLED, 22.0).color(crate::azure()).key("update-icon")))
            .child(col().grow(1.0).gap(2.0)
                .child(text(format!("Serein {}", env!("CARGO_PKG_VERSION"))).font(TextStyle::new(17.0, 600.0)).color(col_strong()).key("update-title"))
                .child(muted_text(if s.core.demo { "Offline preview — update checks disabled" } else { "Up to date" }).key("update-status")))
            .child(el().key("update-check").radius(6.0).fill(col_input()).px(16.0).py(8.0).center().child(body_text(t("updates-update-settings-check-for-updates")).key("update-check-label")))))
}

fn themes_page(s: &App) -> El {
    col().key("themes-page").w_full().gap(12.0)
        .child(group(t("page-themes"), muted_text("Community themes are managed by the desktop extension host (preview).").key("themes-empty")))
        .child(crate::pages::extensions_page(s))
}

pub fn extensions_page(s: &App) -> El {
    let mut body = col().key("extensions-page").w_full().gap(12.0);
    body = body.child(group(t("page-extensions"), muted_text("Installed extensions are managed by the desktop host (preview).").key("extensions-empty")));
    let _ = s;
    body.child(crate::extensions_ui::catalog_section(&[]))
}

// ---------- Friends (Home) ----------

fn presence_dot_color(status: Option<&str>) -> Color {
    match status {
        Some("online") => Color::srgb(0x23a55a),
        Some("idle") => Color::srgb(0xf0b232),
        Some("dnd") => Color::srgb(0xf23f43),
        _ => Color::srgb(0x80848e),
    }
}

fn friend_status(s: &App, user: model::User) -> Option<String> {
    if let Some(p) = s.core.presence_for(user.id) {
        return p.status.clone();
    }
    // Seeded demo members carry status on the member list.
    s.core.members.as_ref().and_then(|m| {
        m.slots.iter().flatten().find_map(|slot| match slot {
            model::MemberSlot::Person(mem) if mem.user.id == user.id => mem.status.clone(),
            _ => None,
        })
    })
}

pub fn friends_page(s: &App) -> El {
    let colors_hint = col_muted();
    let mut page = col().key("friends-page").w_full().h_full().fill(col_main());
    let tabs: [(&str, usize); 5] = [
        ("friends-online", 0),
        ("friends-all", 1),
        ("friends-pending", 2),
        ("friends-blocked-ignored", 3),
        ("friends-add", 4),
    ];
    let mut header = row().key("friends-header").w_full().h(48.0).px(16.0).gap(8.0).center_y()
        .child(chrome_icon(&rune_kit_core::glyphs::INFO, 20.0).key("friends-icon"))
        .child(text(t("friends")).font(TextStyle::new(16.0, 600.0)).color(col_strong()).key("friends-title"))
        .child(el().key("friends-rule").w(17.0).h(24.0).center().child(el().key("friends-rule-line").w(1.0).h(24.0).fill(col_border())));
    for (key, idx) in tabs {
        let selected = s.friends_tab == idx;
        let is_add = idx == 4;
        let count = if idx == 2 {
            let n = s.core.pending_friends().filter(|(_, _, inc)| *inc).count();
            if n > 0 { Some(format!("{n}")) } else { None }
        } else { None };
        let label = if let Some(c) = &count { format!("{} {}", t(key), c) } else { t(key) };
        header = header.child(
            el()
                .key(format!("friends-tab-{idx}"))
                .radius(6.0)
                .px(10.0)
                .py(4.0)
                .center()
                .fill(if is_add && !selected { crate::azure() } else if selected { col_selected() } else { col_main() })
                .on_press(move |a: &mut App| {
                    a.friends_tab = idx;
                    a.friends_query.clear();
                    a.friends_query_edit = rune::TextEdit::new("");
                    a.core.revision += 1;
                })
                .child(body_text(label).color(if is_add && !selected { col_strong() } else if selected { col_strong() } else { col_muted() }).truncate()),
        );
    }
    page = page.child(header).child(hairline_h());
    let inner = col().key("friends-body").w_full().grow(1.0).min_h(0.0).px(24.0).py(16.0).gap(12.0).scroll(ScrollSpec { stick_bottom: false });
    let mut body = inner;
    if s.friends_tab == 4 {
        body = body
            .child(text(t("friends-add")).font(TextStyle::new(20.0, 600.0)).color(col_strong()).key("add-title"))
            .child(muted_text(t("friends-add-description")).key("add-desc"))
            .child(muted_text(t("friends-username")).key("add-label"))
            .child(
                row().key("add-row").w_full().gap(8.0).center_y()
                    .child(
                        el().key("add-field").grow(1.0).h(40.0).radius(6.0).fill(col_input()).px(12.0).center_y()
                            .child(
                                rune::text_input(&s.add_friend_edit, TextStyle::new(15.0, 400.0))
                                    .key("add-username-input")
                                    .grow(1.0)
                                    .placeholder(t("friends-enter-username"), col_faint())
                                    .on_edit(|a: &mut App| &mut a.add_friend_edit)
                                    .on_submit(|a: &mut App, _tx: &mut Tx| {
                                        let name = a.add_friend_edit.text.trim().to_owned();
                                        if !name.is_empty() {
                                            let cmd = a.core.add_friend(&name);
                                            if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                                            a.drain(cmd);
                                        }
                                        a.core.revision += 1;
                                    }),
                            ),
                    )
                    .child(
                        el().key("add-send").radius(6.0).fill(crate::azure()).px(16.0).py(10.0).center()
                            .on_press(|a: &mut App| {
                                let name = a.add_friend_edit.text.trim().to_owned();
                                if !name.is_empty() {
                                    let cmd = a.core.add_friend(&name);
                                    if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                                    a.drain(cmd);
                                }
                                a.core.revision += 1;
                            })
                            .child(body_text(t("friends-send-request")).color(col_strong()).key("add-send-label")),
                    ),
            );
        if let Some(status) = s.core.user_action_status() {
            body = body.child(muted_text(status.to_owned()).key("add-status"));
        }
        page = page.child(body);
        return page;
    }
    if s.friends_tab == 2 {
        let incoming: Vec<_> = s.core.pending_friends().filter(|(_, _, inc)| *inc).collect();
        let outgoing: Vec<_> = s.core.pending_friends().filter(|(_, _, inc)| !*inc).collect();
        body = body
            .child(row().key("pending-segments").gap(8.0)
                .child(el().key("pending-in").radius(6.0).px(12.0).py(6.0).center().fill(if !s.friends_outgoing { col_selected() } else { col_input() }).on_press(|a: &mut App| { a.friends_outgoing = false; a.core.revision += 1; }).child(body_text(format!("{} — {}", t("friends-incoming"), incoming.len())).key("pending-in-label")))
                .child(el().key("pending-out").radius(6.0).px(12.0).py(6.0).center().fill(if s.friends_outgoing { col_selected() } else { col_input() }).on_press(|a: &mut App| { a.friends_outgoing = true; a.core.revision += 1; }).child(body_text(format!("{} — {}", t("friends-outgoing"), outgoing.len())).key("pending-out-label"))))
            .child(friends_search_row(s));
        let list: Vec<&(model::User, String, bool)> = if s.friends_outgoing { outgoing.iter().map(|r| *r).collect() } else { incoming.iter().map(|r| *r).collect() };
        if list.is_empty() {
            body = body.child(empty_state("No pending requests", "When someone sends you a friend request, it will appear here."));
        }
        let mut shown = 0;
        for (user, _name, incoming_flag) in list.iter().take(64) {
            shown += 1;
            if s.friends_tab == 2 && shown > 64 { break; }
            let accepted = *incoming_flag;
            let uid = user.id;
            let mut row_el = row().key(format!("pending-{shown}")).w_full().h(56.0).gap(12.0).center_y()
                .child(avatar_tile(format!("pending-avatar-{}", user.id.0), &guild_initials(&user.name), 40.0, col_input()))
                .child(col().grow(1.0).child(body_text(user.name.clone()).truncate().key("pending-name")).child(muted_text(if accepted { t("friends-incoming") } else { t("friends-outgoing") }).key("pending-kind")));
            if accepted {
                row_el = row_el.child(
                    el().key("pending-accept").w(36.0).h(36.0).radius(18.0).fill(col_input()).center()
                        .on_press(move |a: &mut App| {
                            let cmd = a.core.resolve_friend_request(uid, true);
                            if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                            a.drain(cmd);
                            a.core.revision += 1;
                        })
                        .child(chrome_icon(&rune_kit_core::glyphs::CHECK, 18.0).color(Color::srgb(0x23a55a)).key("pending-accept-icon")),
                );
            }
            row_el = row_el.child(
                el().key("pending-reject").w(36.0).h(36.0).radius(18.0).fill(col_input()).center()
                    .on_press(move |a: &mut App| {
                        let cmd = a.core.resolve_friend_request(uid, false);
                        if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                        a.drain(cmd);
                        a.core.revision += 1;
                    })
                    .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 18.0).color(Color::srgb(0xef5561)).key("pending-reject-icon")),
            );
            body = body.child(row_el);
        }
        page = page.child(body);
        return page;
    }
    body = body.child(friends_search_row(s));
    let heading = match s.friends_tab { 1 => t("friends-all-heading"), 3 => t("friends-blocked-heading"), _ => t("friends-online") };
    // Collect rows (bounded 128).
    let mut users: Vec<model::User> = Vec::new();
    if s.friends_tab == 3 {
        for (u, _, _) in s.core.restricted_users().take(128) { users.push(u.clone()); }
    } else {
        for u in s.core.friends().take(128) {
            if s.friends_tab == 0 {
                if friend_status(s, u.clone()).as_deref() == Some("online") { users.push(u.clone()); }
            } else { users.push(u.clone()); }
        }
    }
    let q = s.friends_query.trim().to_lowercase();
    if !q.is_empty() {
        users.retain(|u| u.name.to_lowercase().contains(&q));
    }
    body = body.child(eyebrow(format!("{heading} — {}", users.len())));
    if users.is_empty() {
        let (title, detail) = if s.friends_tab == 3 {
            (t("friends-no-blocked"), t("friends-blocked-help"))
        } else if s.friends_tab == 1 {
            (t("friends-none-yet"), t("friends-add-help"))
        } else {
            (t("friends-none-online"), t("friends-add-help"))
        };
        body = body.child(empty_state(&title, &detail));
    }
    for (i, user) in users.iter().enumerate().take(128) {
        let status = friend_status(s, user.clone());
        let dot = presence_dot_color(status.as_deref());
        let uid = user.id;
        let user_clone = user.clone();
        let mut row_el = row().key(format!("friend-{i}-{}", user.id.0)).w_full().h(56.0).gap(12.0).center_y()
            .child(
                el().key("friend-avatar-wrap").w(40.0).h(40.0).center()
                    .on_press(move |a: &mut App| a.open_profile(uid))
                    .child(avatar_tile(format!("friend-avatar-{}", user.id.0), &guild_initials(&user.name), 40.0, col_input()))
                    .child(el().key("friend-dot").w(12.0).h(12.0).radius(6.0).fill(dot)),
            )
            .child(col().grow(1.0).child(body_text(user.name.clone()).truncate().key("friend-name")).child(muted_text(status.clone().unwrap_or_else(|| "Offline".into())).key("friend-status")));
        if s.friends_tab == 3 {
            row_el = row_el.child(
                el().key("friend-unblock").radius(6.0).fill(col_input()).px(10.0).py(6.0).center()
                    .on_press(move |a: &mut App| {
                        let cmd = a.core.set_user_blocked(uid, false);
                        if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                        a.drain(cmd);
                        a.core.revision += 1;
                    })
                    .child(body_text("Unblock")),
            );
        } else {
            row_el = row_el
                .child(
                    el().key("friend-msg").w(32.0).h(32.0).radius(16.0).fill(col_input()).center()
                        .on_press(move |a: &mut App| {
                            let cmd = a.core.open_friend_dm(uid).or_else(|| a.core.open_user_dm(&user_clone));
                            if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                            a.drain(cmd);
                            if let Some(ch) = a.core.channels.iter().find(|c| c.guild.is_none() && c.kind == 1 && c.recipients.len() == 1 && c.recipients[0].id == uid).map(|c| c.id) {
                                a.open_channel(ch);
                            }
                            a.core.revision += 1;
                        })
                        .child(chrome_icon(&crate::pages::ICON_SEND, 16.0).key("friend-msg-icon")),
                )
                .child(
                    el().key("friend-remove").w(32.0).h(32.0).radius(16.0).fill(col_input()).center()
                        .on_press(move |a: &mut App| {
                            let cmd = a.core.remove_friend(uid);
                            if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                            a.drain(cmd);
                            a.core.revision += 1;
                        })
                        .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0).key("friend-remove-icon")),
                );
        }
        body = body.child(row_el);
    }
    let _ = colors_hint;
    page.child(body)
}

fn friends_search_row(s: &App) -> El {
    row().key("friends-search").w_full().h(40.0).radius(6.0).fill(col_input()).px(12.0).gap(8.0).center_y()
        .child(
            rune::text_input(&s.friends_query_edit, TextStyle::new(15.0, 400.0))
                .key("friends-search-input")
                .grow(1.0)
                .placeholder(t("friends-search"), col_faint())
                .on_edit(|a: &mut App| &mut a.friends_query_edit)
                .on_input_change(|a: &mut App, _tx: &mut Tx| {
                    a.friends_query = a.friends_query_edit.text.clone();
                    a.core.revision += 1;
                })
                .on_submit(|a: &mut App, _tx: &mut Tx| {
                    a.friends_query = a.friends_query_edit.text.clone();
                    a.core.revision += 1;
                }),
        )
        .child(chrome_icon(&rune_kit_core::glyphs::SEARCH, 18.0).key("friends-search-icon"))
}

fn empty_state(title: &str, detail: &str) -> El {
    col().key("empty-state").w_full().py(32.0).gap(6.0).items_center()
        .child(chrome_icon(&rune_kit_core::glyphs::INFO, 32.0).key("empty-icon"))
        .child(text(title.to_owned()).font(TextStyle::new(16.0, 600.0)).color(col_strong()).key("empty-title"))
        .child(muted_text(detail.to_owned()).key("empty-detail"))
}

// ---------- Search / Pins panes ----------

pub fn search_pane(s: &App) -> El {
    let mut pane = col().key("search-pane").w(320.0).h_full().fill(col_sidebar()).px(12.0).py(12.0).gap(10.0);
    pane = pane.child(
        row().w_full().gap(8.0).center_y()
            .child(text(t("search")).font(TextStyle::new(16.0, 600.0)).color(col_strong()).grow(1.0).key("search-title"))
            .child(el().key("search-close").w(28.0).h(28.0).radius(14.0).fill(col_input()).center().on_press(|a: &mut App| { a.search_pane_open = false; a.core.revision += 1; }).child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0).key("search-close-icon"))),
    );
    pane = pane.child(
        row().key("search-field").w_full().h(40.0).radius(6.0).fill(col_input()).px(10.0).gap(8.0).center_y()
            .child(rune::text_input(&s.search_query_edit, TextStyle::new(15.0, 400.0)).key("search-input").grow(1.0)
                .placeholder(t("search"), col_faint())
                .on_edit(|a: &mut App| &mut a.search_query_edit)
                .on_input_change(|a: &mut App, _tx: &mut Tx| {
                    a.search_query = a.search_query_edit.text.trim().to_owned();
                    a.core.revision += 1;
                })
                .on_submit(|a: &mut App, _tx: &mut Tx| {
                    let q = a.search_query_edit.text.trim().to_owned();
                    a.search_query = q.clone();
                    if !q.is_empty() {
                        let cmd = a.core.request_search(q, None);
                        a.drain(cmd);
                    }
                    a.core.revision += 1;
                }))
            .child(chrome_icon(&rune_kit_core::glyphs::SEARCH, 18.0).key("search-field-icon")),
    );
    let local: Vec<(model::Id, model::Id, model::User, String)> = {
        let q = s.search_query.trim().to_lowercase();
        if q.is_empty() {
            Vec::new()
        } else {
            s.core
                .timeline
                .iter()
                .rev()
                .filter(|m| m.content.to_lowercase().contains(&q))
                .take(64)
                .map(|m| (m.channel, m.id, m.author.clone(), m.content.chars().take(120).collect::<String>()))
                .collect()
        }
    };
    let hits: Vec<&model::SearchHit> = s.core.search.as_ref().and_then(|v| v.page.as_ref()).map(|p| p.hits.iter().collect()).unwrap_or_default();
    if hits.is_empty() && local.is_empty() {
        pane = pane.child(empty_state("No results yet", "Search the current conversation — results appear here."));
    }
    for (i, hit) in hits.iter().take(64).enumerate() {
        let hit_id = hit.id;
        let channel = hit.channel;
        let author = hit.author.clone();
        let excerpt = hit.excerpt.clone();
        pane = pane.child(
            col().key(format!("search-hit-{i}")).w_full().radius(8.0).fill(col_input()).px(12.0).py(10.0).gap(4.0)
                .on_press(move |a: &mut App| {
                    let cmd = a.core.open_search_hit(hit_id);
                    a.drain(cmd);
                    if a.core.channel(channel).is_some() { a.open_channel(channel); }
                    a.core.revision += 1;
                })
                .child(row().w_full().gap(8.0).center_y()
                    .child(avatar_tile(format!("hit-avatar-{i}"), &guild_initials(&author.name), 32.0, col_sidebar()))
                    .child(col().grow(1.0).child(body_text(author.name.clone()).truncate().key("hit-author")).child(muted_text(crate::message_time_label(hit_id)).key("hit-time"))))
                .child(muted_text(excerpt).key("hit-excerpt")),
        );
    }
    for (i, (channel, id, author, excerpt)) in local.iter().take(64).enumerate() {
        let channel = *channel;
        pane = pane.child(
            col().key(format!("search-local-{i}")).w_full().radius(8.0).fill(col_input()).px(12.0).py(10.0).gap(4.0)
                .on_press(move |a: &mut App| {
                    a.open_channel(channel);
                    a.search_pane_open = false;
                    a.core.revision += 1;
                })
                .child(row().w_full().gap(8.0).center_y()
                    .child(avatar_tile(format!("hit-avatar-{i}"), &guild_initials(&author.name), 32.0, col_sidebar()))
                    .child(col().grow(1.0).child(body_text(author.name.clone()).truncate().key("hit-author")).child(muted_text(crate::message_time_label(*id)).key("hit-time"))))
                .child(muted_text(excerpt.clone()).key("hit-excerpt")),
        );
    }
    pane
}

pub fn pins_pane(s: &App) -> El {
    let mut pane = col().key("pins-pane").w(320.0).h_full().fill(col_sidebar()).px(12.0).py(12.0).gap(10.0);
    pane = pane.child(
        row().w_full().gap(8.0).center_y()
            .child(text("Pinned Messages").font(TextStyle::new(16.0, 600.0)).color(col_strong()).grow(1.0).key("pins-title"))
            .child(el().key("pins-close").w(28.0).h(28.0).radius(14.0).fill(col_input()).center().on_press(|a: &mut App| { a.pins_pane_open = false; a.core.revision += 1; }).child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0).key("pins-close-icon"))),
    );
    let hits: Vec<&model::SearchHit> = s.core.search.as_ref().filter(|v| v.pins).and_then(|v| v.page.as_ref()).map(|p| p.hits.iter().collect()).unwrap_or_default();
    let local: Vec<(model::Id, model::Id, model::User, String)> = s.core.selected.map(|channel| {
        s.core.timeline.iter().filter(|m| m.channel == channel && s.core.is_pinned(channel, m.id)).take(64)
            .map(|m| (m.channel, m.id, m.author.clone(), m.content.chars().take(120).collect())).collect()
    }).unwrap_or_default();
    if hits.is_empty() && local.is_empty() {
        pane = pane.child(empty_state("No pinned messages", "Pinned messages will appear here."));
    }
    for (i, hit) in hits.iter().take(64).enumerate() {
        let hit_id = hit.id;
        let channel = hit.channel;
        let author = hit.author.clone();
        let excerpt = hit.excerpt.clone();
        pane = pane.child(
            row().key(format!("pin-{i}")).w_full().gap(10.0)
                .on_press(move |a: &mut App| { let cmd = a.core.open_search_hit(hit_id); a.drain(cmd); if a.core.channel(channel).is_some() { a.open_channel(channel); } a.core.revision += 1; })
                .child(avatar_tile(format!("pin-avatar-{i}"), &guild_initials(&author.name), 40.0, col_input()))
                .child(col().grow(1.0).child(body_text(author.name.clone()).truncate().key("pin-author")).child(muted_text(excerpt).key("pin-excerpt"))),
        );
    }
    for (i, (_channel, _id, author, excerpt)) in local.iter().take(64).enumerate() {
        pane = pane.child(
            row().key(format!("pin-local-{i}")).w_full().gap(10.0)
                .child(avatar_tile(format!("pin-avatar-{i}"), &guild_initials(&author.name), 40.0, col_input()))
                .child(col().grow(1.0).child(body_text(author.name.clone()).truncate().key("pin-author")).child(muted_text(excerpt.clone()).key("pin-excerpt"))),
        );
    }
    pane
}

// ---------- Forum ----------

pub fn forum_posts_page(s: &App, with_header: bool) -> El {
    let forum_id = s.core.selected.filter(|id| s.core.is_forum(*id));
    let mut page = col().key("forum-page").w_full().grow(1.0).min_w(0.0).fill(col_main());
    if with_header {
        page = page.child(crate::channel_header(s));
    }
    let mut body = col().key("forum-body").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false });
    let mut inner = col().key("forum-inner").w_full().px(16.0).py(12.0).gap(12.0);
    // Toolbar: New Post, search field, tag filter and sort toggle.
    inner = inner.child(
        row().key("forum-toolbar").w_full().gap(8.0).center_y()
            .child(el().key("forum-new-post").radius(6.0).fill(crate::azure()).px(14.0).py(8.0).center().on_press(|a: &mut App| { a.forum_composer_open = true; a.core.revision += 1; }).child(body_text(t("forum-composer-title")).color(col_strong()).key("forum-new-label")))
            .child(row().key("forum-search").grow(1.0).h(34.0).radius(6.0).fill(col_input()).px(8.0).center_y()
                .child(rune::text_input(&s.forum_query, TextStyle::new(14.0, 400.0)).key("forum-search-input").grow(1.0)
                    .placeholder(t("search"), col_faint())
                    .on_edit(|a: &mut App| &mut a.forum_query)))
            .child(el().key("forum-sort").radius(6.0).fill(col_input()).px(12.0).py(8.0).center().on_press(|a: &mut App| { a.forum_sort_activity = !a.forum_sort_activity; a.core.revision += 1; }).child(muted_text(if s.forum_sort_activity { t("forum-sort-label-recent-activity") } else { t("forum-sort-label-creation-date") }).key("forum-sort-label"))),
    );
    if let Some(forum) = forum_id {
        let tags: Vec<model::forum::Tag> = s.core.forum_tags(forum).iter().take(16).cloned().collect();
        if !tags.is_empty() {
            let mut tag_row = row().key("forum-tags").w_full().gap(6.0).flex_wrap();
            for tag in tags {
                let id = tag.id;
                let selected = s.forum_tag_filter == Some(id);
                let name = tag.name.clone();
                tag_row = tag_row.child(
                    el().key(format!("forum-tag-{}", id.0)).radius(10.0).px(10.0).py(5.0).center()
                        .fill(if selected { crate::azure() } else { col_input() })
                        .on_press(move |a: &mut App| {
                            a.forum_tag_filter = if a.forum_tag_filter == Some(id) { None } else { Some(id) };
                            a.core.revision += 1;
                        })
                        .child(muted_text(name).color(if selected { col_strong() } else { col_muted() })),
                );
            }
            inner = inner.child(tag_row);
        }
    }
    if s.forum_composer_open {
        let composer_card = col()
            .key("forum-composer")
            .w_full()
            .radius(12.0)
            .fill(col_input())
            .px(16.0)
            .py(14.0)
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(
                        el()
                            .key("forum-composer-close")
                            .w(28.0)
                            .h(28.0)
                            .radius(14.0)
                            .fill(col_sidebar())
                            .center()
                            .on_press(|a: &mut App| { a.forum_composer_open = false; a.core.revision += 1; })
                            .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0).key("forum-composer-close-icon")),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .gap(8.0)
                            .child(rune::text_input(&s.forum_title_edit, TextStyle::new(20.0, 600.0)).key("forum-title-input").w_full().placeholder(t("forum-composer-title"), col_faint()).on_edit(|a: &mut App| &mut a.forum_title_edit))
                            .child(rune::text_input(&s.forum_body_edit, TextStyle::new(15.0, 400.0)).key("forum-body-input").w_full().placeholder("Message", col_faint()).on_edit(|a: &mut App| &mut a.forum_body_edit)),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .gap(8.0)
                    .child(
                        el()
                            .key("forum-post-cancel")
                            .radius(6.0)
                            .fill(col_sidebar())
                            .px(14.0)
                            .py(8.0)
                            .center()
                            .on_press(|a: &mut App| { a.forum_composer_open = false; a.core.revision += 1; })
                            .child(body_text("Cancel").key("forum-cancel-label")),
                    )
                    .child(
                        el()
                            .key("forum-post-submit")
                            .radius(6.0)
                            .fill(crate::azure())
                            .px(16.0)
                            .py(8.0)
                            .center()
                            .on_press(|a: &mut App| {
                                if let Some(parent) = a.core.selected {
                                    let title = a.forum_title_edit.text.trim().to_owned();
                                    let content = a.forum_body_edit.text.trim().to_owned();
                                    if !title.is_empty() {
                                        let cmd = a.core.create_post(parent, &title, &content);
                                        a.drain(cmd);
                                        a.forum_title_edit = rune::TextEdit::new("");
                                        a.forum_body_edit = rune::TextEdit::new("").rich();
                                        a.forum_composer_open = false;
                                    }
                                }
                                a.core.revision += 1;
                            })
                            .child(body_text("Post").color(col_strong()).key("forum-submit-label")),
                    ),
            );
        inner = inner.child(composer_card);
    }
    let mut posts: Vec<model::Channel> = forum_id.map(|f| s.core.forum_posts(f).into_iter().cloned().collect()).unwrap_or_default();
    let q = s.forum_query.text.trim().to_lowercase();
    if !q.is_empty() {
        posts.retain(|p| p.name.to_lowercase().contains(&q));
    }
    if let Some(tag) = s.forum_tag_filter {
        posts.retain(|p| s.core.post_tags(p).iter().any(|t| t.id == tag));
    }
    if s.forum_sort_activity {
        posts.sort_by_key(|p| std::cmp::Reverse(p.last_message.map(|id| id.0).unwrap_or(0)));
    } else {
        posts.sort_by_key(|p| std::cmp::Reverse(p.id.0));
    }
    if posts.is_empty() {
        inner = inner.child(empty_state(&t("forum-show-no-posts-loaded"), &t("forum-show-no-posts-match")));
    }
    for post in posts.iter().take(64) {
        let post_id = post.id;
        let pinned = s.core.post_pinned(post.id);
        let is_new = s.core.post_unread(post);
        inner = inner.child(
            row().key(format!("forum-post-{}", post.id.0)).w_full().radius(8.0).fill(col_input()).px(14.0).py(12.0).gap(12.0).center_y()
                .on_press(move |a: &mut App| {
                    let cmd = a.core.select(post_id);
                    a.drain(cmd);
                    a.page = Page::Thread;
                    a.core.revision += 1;
                })
                .child(el().key("forum-post-thumb").w(64.0).h(48.0).radius(8.0).fill(col_sidebar()).center().child(chrome_icon(&rune_kit_core::glyphs::FILE_IMAGE, 24.0).key("forum-thumb-icon")))
                .child(
                    col().grow(1.0).gap(2.0)
                        .child(row().gap(8.0).center_y()
                            .child(body_text(post.name.clone()).truncate().grow(1.0).key("forum-post-title"))
                            .child(if pinned { chrome_icon(&rune_kit_core::glyphs::STAR_FILLED, 16.0).color(crate::azure()).key("forum-pinned") } else { el().key("forum-pin-empty").w(0.0).h(0.0) }))
                        .child(row().gap(4.0).flex_wrap().children(s.core.post_tags(post).into_iter().take(3).map(|tag| {
                            el().key(format!("post-tag-{}", tag.id.0)).radius(8.0).px(6.0).py(2.0).fill(col_sidebar())
                                .child(section_text(tag.name.clone()).color(col_muted()))
                        })))
                        .child(muted_text(post.last_message.map(|id| crate::header_time_label(id)).unwrap_or_default()).key("forum-post-meta")),
                )
                .child(if is_new { el().key("forum-new-badge").radius(10.0).fill(Color::srgb(0xd22d39)).px(8.0).py(2.0).center().child(body_text("NEW").color(col_strong()).key("forum-new-label")) } else { el().key("forum-badge-empty").w(0.0).h(0.0) })
        );
    }
    body = body.child(inner);
    page.child(body)
}

// ---------- Voice detail ----------

pub fn voice_detail_page(s: &App, with_header: bool) -> El {
    let mut page = col().key("voice-stage").w_full().grow(1.0).min_w(0.0).fill(col_main());
    if with_header {
        page = page.child(crate::channel_header(s));
    }
    let mut body = col().key("voice-stage-body").w_full().grow(1.0).min_h(0.0).px(16.0).py(12.0).gap(12.0).scroll(ScrollSpec { stick_bottom: false });
    // Tiles from roster/call (reuse voice_stage grid spirit, larger tiles + controls row).
    if let Some(call) = &s.core.voice.active {
        body = body.child(muted_text(call.phase.label().to_owned()).key("voice-detail-phase"));
    }
    let mut tiles: Vec<(u64, String, bool, bool, bool)> = Vec::new();
    if let Some(call) = &s.core.voice.active {
        for p in call.participants.iter().take(64) {
            let name = s.core.timeline.iter().find(|m| m.author.id == p.user).map(|m| m.author.name.clone()).unwrap_or_else(|| format!("user-{}", p.user.0));
            tiles.push((p.user.0, name, p.muted || p.deafened, p.video, p.streaming));
        }
    }
    if tiles.is_empty() {
        for e in s.core.voice.roster.iter().take(64) {
            let name = e.member.as_ref().map(|m| m.user.name.clone()).unwrap_or_else(|| format!("user-{}", e.participant.user.0));
            tiles.push((e.participant.user.0, name, e.participant.muted || e.participant.deafened, e.participant.video, e.participant.streaming));
        }
    }
    if tiles.is_empty() {
        body = body.child(empty_state("Not connected", "Join a voice channel to see participants here."));
    }
    for (id, name, muted, video, streaming) in &tiles {
        let mut tile = col().key(format!("voice-tile-{id}")).w_full().radius(12.0).fill(col_input()).px(12.0).py(12.0).gap(8.0)
            .child(row().w_full().gap(10.0).center_y()
                .child(avatar_tile(format!("voice-avatar-{id}"), &guild_initials(name), 40.0, col_sidebar()))
                .child(body_text(name.clone()).truncate().grow(1.0).key("voice-tile-name"))
                .child(if *muted { chrome_icon(&rune_kit_core::glyphs::MIC, 18.0).color(Color::srgb(0xef5561)).key("voice-tile-muted") } else { el().key("voice-tile-unmuted").w(0.0).h(0.0) }));
        if *video || *streaming {
            tile = tile.child(el().key("voice-tile-video").w_full().h(180.0).radius(8.0).fill(col_sidebar()).center().child(chrome_icon(&rune_kit_core::glyphs::FILE_IMAGE, 32.0).key("voice-video-icon")));
        }
        body = body.child(tile);
    }
    let selected_channel = s.core.selected.filter(|id| s.core.channel(*id).is_some_and(|c| c.is_guild_voice()));
    let active = s.core.voice.active.as_ref().filter(|call| Some(call.channel) == selected_channel);
    let mut controls = row().key("voice-controls").w_full().gap(8.0).center();
    if let Some(call) = active {
        let muted = call.self_muted();
        let deafened = call.deafened;
        let camera = call.camera;
        controls = controls
            .child(el().key("vc-mute").w(48.0).h(48.0).radius(24.0).fill(if muted { Color::srgb(0xef5561) } else { col_input() }).center()
                .on_press(move |a: &mut App| {
                    let (m, d) = match a.core.voice.active.as_ref() {
                        Some(call) => client_core::voice::toggle_self_voice(call.muted, call.deafened, false),
                        None => (false, false),
                    };
                    let cmd = a.core.set_call_mute(m, d);
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(chrome_icon(&rune_kit_core::glyphs::MIC, 22.0).key("vc-mute-icon")))
            .child(el().key("vc-deafen").w(48.0).h(48.0).radius(24.0).fill(if deafened { Color::srgb(0xef5561) } else { col_input() }).center()
                .on_press(move |a: &mut App| {
                    let (m, d) = match a.core.voice.active.as_ref() {
                        Some(call) => client_core::voice::toggle_self_voice(call.muted, call.deafened, true),
                        None => (false, false),
                    };
                    let cmd = a.core.set_call_mute(m, d);
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(chrome_icon(&rune_kit_core::glyphs::INFO, 22.0).key("vc-deafen-icon")))
            .child(el().key("vc-video").w(48.0).h(48.0).radius(24.0).fill(if camera { crate::azure() } else { col_input() }).center()
                .on_press(move |a: &mut App| {
                    let cmd = a.core.set_call_camera(!camera);
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(chrome_icon(&rune_kit_core::glyphs::FILE_IMAGE, 22.0).key("vc-video-icon")))
            .child(el().key("vc-leave").w(48.0).h(48.0).radius(24.0).fill(Color::srgb(0xef5561)).center()
                .on_press(|a: &mut App| {
                    let cmd = a.core.leave_call();
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 22.0).color(col_strong()).key("vc-leave-icon")));
    } else {
        let label = if selected_channel.is_some_and(|id| s.core.is_stage_channel(id)) {
            t("stage-speak-on-stage")
        } else {
            t("invites-show-join-voice")
        };
        let mut join = el().key("vc-join").radius(8.0).fill(crate::azure()).px(16.0).py(10.0).center()
            .child(body_text(label).color(col_strong()).key("vc-join-label"));
        if let Some(channel) = selected_channel {
            join = join.on_press(move |a: &mut App| {
                let cmd = if a.core.is_stage_channel(channel) {
                    a.core.request_to_speak(channel, true)
                } else {
                    a.core.start_call(channel, false)
                };
                if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                a.drain(cmd);
                a.core.revision += 1;
            });
        }
        controls = controls.child(join);
    }
    body = body.child(controls);
    page.child(body)
}

// ---------- Profile pane (clicked user/member) ----------

pub fn profile_pane(s: &App, user: &model::User) -> El {
    let profile = s.core.profile.as_ref().filter(|v| v.user == user.id).and_then(|v| v.data.clone());
    let bio = profile.as_ref().map(|p| p.bio.clone()).unwrap_or_default();
    let pronouns = profile.as_ref().map(|p| p.pronouns.clone()).unwrap_or_default();
    let blocked = s.core.user_blocked(user.id);
    let is_friend = s.core.friend(user.id).is_some();
    let self_user = s.core.user.as_ref().is_some_and(|u| u.id == user.id);
    let guild = s.core.channel(s.core.selected.unwrap_or(model::Id(0))).and_then(|c| c.guild);
    let mut roles: Vec<String> = Vec::new();
    if let Some(g) = guild
        && let Some(members) = &s.core.members
    {
        for slot in members.slots.iter().flatten() {
            if let model::MemberSlot::Person(m) = slot
                && m.user.id == user.id
                && let Some(all) = s.core.guild_roles(g)
            {
                for rid in &m.roles {
                    if let Some(role) = all.iter().find(|r| r.id == *rid) {
                        roles.push(role.name.clone());
                    }
                }
            }
        }
    }
    let uid = user.id;
    let user_for_msg = user.clone();
    let user_for_friend = user.clone();
    let mut pane = col().key("profile-pane").w(340.0).h_full().fill(col_main()).px(16.0).py(16.0).gap(12.0);
    let mut card = col().key("profile-card").w_full().radius(12.0).fill(col_input()).px(16.0).py(16.0).gap(10.0)
        .child(el().key("profile-banner").w_full().h(72.0).radius(8.0).fill(crate::azure()).center())
        .child(row().w_full().gap(12.0).center_y()
            .child(avatar_tile("profile-avatar".into(), &guild_initials(&user.name), 80.0, col_sidebar()))
            .child(col().grow(1.0).gap(2.0)
                .child(text(user.name.clone()).font(TextStyle::new(18.0, 600.0)).color(col_strong()).key("profile-name"))
                .child(muted_text(user.username.as_deref().map(|u| format!("@{u}")).unwrap_or_default()).key("profile-username"))
                .child(if pronouns.is_empty() { el().key("profile-pronouns-empty").w(0.0).h(0.0) } else { muted_text(pronouns).key("profile-pronouns") })));
    if !bio.is_empty() {
        card = card.child(muted_text(bio).key("profile-bio"));
    }
    if !roles.is_empty() {
        card = card.child(muted_text(roles.join(" · ")).key("profile-roles"));
    }
    let mut actions = row().w_full().gap(8.0).flex_wrap();
    if !self_user && blocked != Some(true) {
        actions = actions.child(
            el().key("profile-message").radius(6.0).fill(crate::azure()).px(14.0).py(8.0).center()
                .on_press(move |a: &mut App| {
                    let cmd = a.core.open_user_dm(&user_for_msg).or_else(|| a.core.open_friend_dm(uid));
                    if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                    a.drain(cmd);
                    if let Some(ch) = a.core.channels.iter().find(|c| c.guild.is_none() && c.kind == 1 && c.recipients.len() == 1 && c.recipients[0].id == uid).map(|c| c.id) {
                        a.open_channel(ch);
                    }
                    a.profile_pane = None;
                    a.core.revision += 1;
                })
                .child(body_text(t("profiles-show-message")).color(col_strong()).key("profile-message-label")),
        );
    }
    if !self_user {
        let friend_label = if is_friend { t("profiles-friend-action-remove") } else { t("profiles-friend-action-accept") };
        actions = actions.child(
            el().key("profile-friend").radius(6.0).fill(col_selected()).px(14.0).py(8.0).center()
                .on_press(move |a: &mut App| {
                    let cmd = if a.core.friend(uid).is_some() {
                        a.core.remove_friend(uid)
                    } else {
                        a.core.add_profile_friend(uid).or_else(|| {
                            let handle = user_for_friend.username.as_deref().unwrap_or(&user_for_friend.name).to_owned();
                            a.core.add_friend(&handle)
                        })
                    };
                    if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(body_text(friend_label).key("profile-friend-label")),
        );
        let block_label = if blocked == Some(true) { t("profiles-more-menu-unblock") } else { t("profiles-more-menu-block") };
        actions = actions.child(
            el().key("profile-block").radius(6.0).fill(if blocked == Some(true) { Color::srgb(0xef5561) } else { col_input() }).px(14.0).py(8.0).center()
                .on_press(move |a: &mut App| {
                    let blocked = a.core.user_blocked(uid) == Some(true);
                    let cmd = a.core.set_user_blocked(uid, !blocked);
                    if cmd.is_none() { a.notify(a.core.user_action_status().unwrap_or(a.core.status).to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(body_text(block_label).key("profile-block-label")),
        );
    }
    actions = actions.child(
        el().key("profile-close").radius(6.0).fill(col_input()).px(14.0).py(8.0).center()
            .on_press(|a: &mut App| { a.profile_pane = None; a.core.revision += 1; })
            .child(body_text(t("forwarding-show-cancel")).key("profile-close-label")),
    );
    card = card.child(actions);
    if let Some(status) = s.core.user_action_status() {
        card = card.child(muted_text(status.to_owned()).key("profile-status"));
    }
    pane = pane.child(card);
    pane
}

// ---------- DM profile pane ----------

pub fn dm_profile_pane(s: &App, user: &model::User) -> El {
    let profile = s.core.profile.as_ref().filter(|v| v.user == user.id).and_then(|v| v.data.clone());
    let bio = profile.as_ref().map(|p| p.bio.clone()).unwrap_or_default();
    let mut pane = col().key("dm-profile").w(340.0).h_full().fill(col_main()).px(16.0).py(16.0).gap(12.0);
    pane = pane.child(
        col().key("dm-profile-card").w_full().radius(12.0).fill(col_input()).px(16.0).py(16.0).gap(10.0)
            .child(el().key("dm-banner").w_full().h(72.0).radius(8.0).fill(crate::azure()).center())
            .child(row().w_full().gap(12.0).center_y()
                .child(avatar_tile("dm-avatar".into(), &guild_initials(&user.name), 80.0, col_sidebar()))
                .child(col().grow(1.0).child(text(user.name.clone()).font(TextStyle::new(18.0, 600.0)).color(col_strong()).key("dm-name")).child(muted_text(user.username.as_deref().unwrap_or("")).key("dm-username"))))
            .child(if bio.is_empty() { el().key("dm-bio-empty").w(0.0).h(0.0) } else { muted_text(bio).key("dm-bio") })
            .child(row().w_full().gap(8.0)
                .child(el().key("dm-message").radius(6.0).fill(crate::azure()).px(14.0).py(8.0).center().child(body_text("Message").color(col_strong()).key("dm-message-label")))),
    );
    pane
}

// ---------- Thread view ----------

pub fn thread_page(s: &App, cx: &mut Cx<App>, with_header: bool) -> El {
    // A thread channel renders through the normal conversation timeline;
    // this adds the starter header (Discord thread chrome) above it.
    let mut page = col().key("thread-page").w_full().grow(1.0).min_w(0.0).fill(col_main());
    if with_header {
        page = page.child(crate::channel_header(s));
    }
    let (title, starter) = match s.core.selected.and_then(|id| s.core.channel(id)) {
        Some(ch) => {
            let starter = ch.parent_id.and_then(|p| s.core.channel(p)).map(|p| p.name.clone()).unwrap_or_default();
            (ch.name.clone(), starter)
        }
        None => (String::new(), String::new()),
    };
    let mut head = col().key("thread-header").w_full().px(16.0).py(12.0).gap(4.0)
        .child(row().w_full().gap(8.0).center_y()
            .child(chrome_icon(&rune_kit_core::glyphs::INFO, 20.0).key("thread-icon"))
            .child(text(title).font(TextStyle::new(16.0, 600.0)).color(col_strong()).truncate().grow(1.0).key("thread-title")))
        .child(muted_text(format!("Started from #{starter}")).key("thread-starter"));
    // Create-thread affordance when a text channel is selected.
    if let Some(sel) = s.core.selected {
        if s.core.can_create_thread(sel) {
            head = head.child(
                row().key("thread-create-row").w_full().gap(8.0).center_y()
                    .child(rune::text_input(&s.thread_name_edit, TextStyle::new(14.0, 400.0)).key("thread-name-input").grow(1.0).placeholder("Thread name", col_faint()).on_edit(|a: &mut App| &mut a.thread_name_edit))
                    .child(el().key("thread-create-btn").radius(6.0).fill(crate::azure()).px(14.0).py(8.0).center()
                        .on_press(move |a: &mut App| {
                            let name = a.thread_name_edit.text.trim().to_owned();
                            if !name.is_empty() {
                                let cmd = a.core.request_channel_action(sel, client_core::channel_actions::Action::CreateThread { name, message: None });
                                a.drain(cmd);
                                a.thread_name_edit = rune::TextEdit::new("");
                            }
                            a.core.revision += 1;
                        })
                        .child(body_text("Create Thread").color(col_strong()).key("thread-create-label"))),
            );
        }
    }
    page = page.child(head).child(hairline_h()).child(crate::conversation_inner(s, cx, false));
    page
}

pub fn skeleton_rows(count: usize) -> El {
    // egui skeleton::rows parity: circle + two bars per row (muted alpha).
    let mut col_el = col().key("skeleton-rows").w_full().gap(10.0);
    for i in 0..count.min(12) {
        let w1 = match i % 4 { 0 => 0.85, 1 => 0.65, 2 => 0.95, _ => 0.55 };
        col_el = col_el.child(
            row().key(format!("skeleton-row-{i}")).w_full().gap(12.0).center_y()
                .child(el().key("skeleton-circle").w(32.0).h(32.0).radius(16.0).fill(crate::col_skeleton()))
                .child(col().grow(1.0).gap(6.0)
                    .child(el().key("skeleton-bar-name").w(160.0 * w1).h(12.0).radius(6.0).fill(crate::col_skeleton()))
                    .child(el().key("skeleton-bar-body").w(240.0 * w1).h(10.0).radius(5.0).fill(crate::col_skeleton()))),
        );
    }
    col_el
}
