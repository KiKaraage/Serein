//! Message-row interactions beyond static rendering: the action menu, hover
//! toolbar, reply bar, inline editor, reaction chips, poll cards, component
//! trees, stickers, forwarded origin, and author display options (#1487).
//!
//! State lives in `App`; every mutation goes through `client-core` prepare_*
//! entry points and drains through `App::drain`.

use rune::{Color, El, TextStyle, Tx, col, el, row, text};
use crate::{avatar_tile, App, body_text, chrome_icon, col_border, col_faint, col_input, col_muted, col_selected, col_sidebar, col_strong, hairline_h, muted_text};

fn t(key: &str) -> String {
    crate::i18n::translate(key)
}

fn action_row(key: &str, label: String, enabled: bool, on_press: impl Fn(&mut App) + 'static) -> El {
    let mut r = row()
        .key(key.to_owned())
        .w_full()
        .h(32.0)
        .radius(6.0)
        .px(10.0)
        .center_y()
        .child(body_text(label).truncate().color(if enabled { col_strong() } else { col_faint() }));
    if enabled {
        r = r.on_press(move |a: &mut App| {
            on_press(a);
            a.core.revision += 1;
        });
    }
    r
}

fn copy_row(key: &str, label: String, payload: String) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .h(32.0)
        .radius(6.0)
        .px(10.0)
        .center_y()
        .on_press(move |a: &mut App, tx: &mut Tx| {
            tx.copy(payload.clone());
            a.menu_for = None;
            a.notify(t("message-menu-copy"));
            a.core.revision += 1;
        })
        .child(body_text(label).truncate().color(col_strong()))
}

/// Message action menu anchored to the hovered/right-clicked row.
pub fn message_menu(s: &App) -> Option<El> {
    let target = s.menu_for?;
    let message = s.core.timeline.get(target)?.clone();
    let channel = message.channel;
    let own = s.core.user.as_ref().is_some_and(|u| u.id == message.author.id);
    let can_reply = !message.ephemeral;
    let can_edit = s.core.can_edit(channel, target);
    let can_delete = s.core.can_delete(channel, target);
    let can_pin = s.core.can_pin(channel, target);
    let pinned = s.core.is_pinned(channel, target);
    let can_forward = s.core.can_forward(target);
    let can_thread = s.core.can_create_thread(channel);
    let can_clear_embeds = s.core.can_clear_embeds(channel, target)
        && !message.embeds.is_empty()
        && !message.embeds_suppressed;
    let link = s.core.channel(channel).and_then(|ch| {
        let scope = ch.guild.map_or_else(|| "@me".into(), |g| g.to_string());
        Some(format!("https://discord.com/channels/{scope}/{}/{}", channel, target))
    });
    let mut menu = col()
        .key("message-menu")
        .w(210.0)
        .radius(8.0)
        .fill(col_sidebar())
        .border(1.0, col_border())
        .px(6.0)
        .py(6.0)
        .gap(2.0)
        .anchored(format!("msg-{}", target.0), rune::Side::Bottom, rune::Align::End, 4.0)
        .child(copy_row("menu-copy", t("message-menu-copy"), message.content.clone()))
        .child(copy_row("menu-copy-id", t("timeline-message-actions-copy-message-id"), target.to_string()));
    if let Some(link) = link {
        menu = menu.child(copy_row("menu-copy-link", t("timeline-message-actions-copy-message-link"), link));
    }
    menu = menu.child(action_row("menu-reply", t("timeline-message-actions-reply"), can_reply, move |a: &mut App| a.set_reply(target)));
    menu = menu.child(action_row("menu-forward", t("timeline-message-actions-forward"), can_forward, move |a: &mut App| a.open_forward(target)));
    if can_thread {
        menu = menu.child(action_row("menu-thread", t("timeline-message-actions-create-thread"), true, move |a: &mut App| {
            a.page = crate::Page::Thread;
            a.thread_for = Some(target);
        }));
    }
    menu = menu.child(action_row(
        "menu-pin",
        t(if pinned { "timeline-message-actions-unpin-message" } else { "timeline-message-actions-pin-message" }),
        can_pin,
        move |a: &mut App| a.toggle_pin(target),
    ));
    if own || can_delete {
        menu = menu.child(hairline_h());
    }
    if own {
        menu = menu.child(action_row("menu-edit", t("timeline-message-actions-edit-message"), can_edit, move |a: &mut App| a.start_edit(target)));
    }
    if can_clear_embeds {
        menu = menu.child(action_row("menu-clear-embeds", t("timeline-message-actions-remove-all-embeds"), true, move |a: &mut App| {
            let cmd = a.core.prepare_clear_embeds(channel, target);
            a.drain(cmd);
            a.menu_for = None;
        }));
    }
    if own || can_delete {
        menu = menu.child(action_row("menu-delete", t("timeline-message-actions-delete-message"), can_delete, move |a: &mut App| a.request_delete(target)));
    }
    Some(menu)
}

/// Hover toolbar mounted at the root (escapes the scroll clip, overlaps row).
pub fn hover_toolbar(s: &App) -> Option<El> {
    let target = s.hovered?;
    let message = s.core.timeline.get(target)?;
    let can_react = s.core.can_react(target, None, true);
    let mut bar = row()
        .key("hover-toolbar")
        .anchored(format!("msg-{}", target.0), rune::Side::Top, rune::Align::End, 0.0)
        .h(32.0)
        .radius(8.0)
        .fill(col_sidebar())
        .border(1.0, col_border())
        .gap(2.0)
        .px(4.0)
        .center_y()
        .on_hover_change(move |a: &mut App, inside: bool, _tx: &mut Tx| {
            if inside {
                a.hovered = Some(target);
            } else if a.hovered == Some(target) {
                a.hovered = None;
            }
        });
    if can_react {
        bar = bar.child(
            el().key("tb-react").w(32.0).h(28.0).radius(6.0).center()
                .on_press(move |a: &mut App| {
                    a.reaction_picker = if a.reaction_picker == Some(target) { None } else { Some(target) };
                    a.reaction_query = rune::TextEdit::new("");
                    a.core.revision += 1;
                })
                .child(chrome_icon(&rune_kit_core::glyphs::STAR_FILLED, 16.0)),
        );
    }
    bar = bar.child(
        el().key("tb-reply").w(32.0).h(28.0).radius(6.0).center()
            .on_press(move |a: &mut App| a.set_reply(target))
            .child(chrome_icon(&rune_kit_core::glyphs::ARROW_RIGHT, 16.0)),
    );
    bar = bar.child(
        el().key("tb-more").w(32.0).h(28.0).radius(6.0).center()
            .on_press(move |a: &mut App| {
                a.menu_for = Some(target);
                a.reaction_picker = None;
                a.core.revision += 1;
            })
            .child(muted_text("⋯").key("tb-more-label")),
    );
    let _ = message;
    Some(bar)
}

/// Quick reaction picker anchored above the row; picks call prepare_reaction.
pub fn reaction_picker(s: &App) -> Option<El> {
    let target = s.reaction_picker?;
    let message = s.core.timeline.get(target)?;
    let query = s.reaction_query.text.trim().to_lowercase();
    let existing: Vec<model::ReactionEmoji> = message
        .reactions
        .as_ref()
        .map(|rs| rs.iter().map(|r| r.emoji.clone()).collect())
        .unwrap_or_default();
    let mut list = col()
        .key("reaction-picker")
        .w(240.0)
        .radius(8.0)
        .fill(col_sidebar())
        .border(1.0, col_border())
        .px(8.0)
        .py(8.0)
        .gap(6.0)
        .anchored(format!("msg-{}", target.0), rune::Side::Top, rune::Align::End, 36.0);
    let mut chips = row().w_full().gap(4.0).flex_wrap();
    for (i, emoji) in existing.iter().take(16).enumerate() {
        let emoji = emoji.clone();
        let label = emoji.label();
        let chosen = emoji.name.as_deref() == Some(query.as_str());
        chips = chips.child(
            el().key(format!("rp-existing-{i}")).h(28.0).radius(6.0).px(8.0).center_y()
                .fill(if chosen { col_selected() } else { col_input() })
                .on_press(move |a: &mut App| a.toggle_reaction(target, emoji.clone()))
                .child(muted_text(label).truncate()),
        );
    }
    list = list.child(chips);
    // Search by Unicode name/shortcode: a bounded slice of the bundled palette.
    const QUICK: &[&str] = &["👍", "👎", "❤️", "😂", "🎉", "🔥", "👀", "✅", "❌", "😮", "😢", "🙏", "💯", "✨", "🤔", "👏"];
    let mut quick = row().w_full().gap(4.0).flex_wrap();
    let mut matched = 0usize;
    for emoji in QUICK {
        if matched >= 16 { break; }
        matched += 1;
        let e = (*emoji).to_owned();
        quick = quick.child(
            el().key(format!("rp-quick-{matched}")).w(30.0).h(30.0).radius(6.0).center()
                .on_press(move |a: &mut App| {
                    a.toggle_reaction(target, model::ReactionEmoji { id: None, name: Some(e.clone()) });
                })
                .child(text((*emoji).to_owned())),
        );
    }
    list = list.child(quick);
    list = list.child(
        row().w_full().h(32.0).radius(6.0).fill(col_input()).px(8.0).center_y()
            .child(rune::text_input(&s.reaction_query, TextStyle::new(14.0, 400.0))
                .key("reaction-search")
                .grow(1.0)
                .placeholder(t("emoji-picker-search-emoji"), col_faint())
                .on_edit(|a: &mut App| &mut a.reaction_query)),
    );
    Some(list)
}

/// Reply bar above the composer, with author name and cancel.
pub fn reply_bar(s: &App) -> Option<El> {
    let reply = s.core.reply?;
    let target = reply.target();
    let author = s
        .core
        .timeline
        .get(target)
        .map(|m| s.core.message_author_name(m).to_owned())
        .unwrap_or_else(|| "an earlier message".to_owned());
    let mut bar = row()
        .key("reply-bar")
        .w_full()
        .h(34.0)
        .fill(col_sidebar())
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(chrome_icon(&rune_kit_core::glyphs::ARROW_RIGHT, 14.0))
        .child(muted_text(format!("Replying to {author}")).truncate().grow(1.0).key("reply-author"))
        .child(
            el().key("reply-cancel").w(24.0).h(24.0).radius(12.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.core.reply = None; a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 12.0)),
        );
    if !reply.mention {
        bar = bar.child(muted_text("@").key("reply-no-mention"));
    }
    Some(bar)
}

/// Inline editor replacing the composer while a message is being edited.
pub fn edit_bar(s: &App) -> Option<El> {
    let edit = s.edit.as_ref()?;
    let mut bar = col()
        .key("edit-bar")
        .w_full()
        .radius(8.0)
        .fill(col_sidebar())
        .border(1.0, col_border())
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .child(muted_text(format!("Editing message {}", edit.message.0)).key("edit-title"))
        .child(
            row().w_full().gap(8.0).center_y()
                .child(rune::text_input(&edit.draft, TextStyle::new(15.0, 400.0))
                    .key("edit-input")
                    .grow(1.0)
                    .h(40.0)
                    .align_y(rune::Align::Center)
                    .on_edit(|a: &mut App| &mut a.edit.as_mut().expect("editing").draft)
                    .on_submit(|a: &mut App, _tx: &mut Tx| a.submit_edit()))
                .child(
                    el().key("edit-save").radius(6.0).fill(crate::azure()).px(12.0).py(8.0).center()
                        .on_press(|a: &mut App| a.submit_edit())
                        .child(body_text(t("contact-editor-show-save")).color(col_strong())),
                )
                .child(
                    el().key("edit-cancel").radius(6.0).fill(col_input()).px(12.0).py(8.0).center()
                        .on_press(|a: &mut App| a.cancel_edit())
                        .child(body_text(t("forwarding-show-cancel"))),
                ),
        );
    if s.delete_prompt == Some((edit.channel, edit.message)) {
        bar = bar.child(
            row().w_full().gap(8.0).center_y()
                .child(muted_text(t("timeline-message-actions-delete-message")).color(Color::srgb(0xef5561)).grow(1.0).key("delete-prompt-text"))
                .child(
                    el().key("delete-confirm").radius(6.0).fill(Color::srgb(0xef5561)).px(12.0).py(6.0).center()
                        .on_press(|a: &mut App| a.confirm_delete_prompt())
                        .child(body_text(t("timeline-message-actions-delete-message")).color(col_strong()).key("delete-confirm-label")),
                ),
        );
    }
    Some(bar)
}

/// Reaction chips for one message; clicking a chip toggles the reaction.
pub fn reaction_row(s: &App, message: &model::Message) -> Option<El> {
    let reactions = message.reactions.as_ref()?;
    if reactions.is_empty() {
        return None;
    }
    let mut row_el = row().key("reactions").gap(4.0).py(2.0);
    for (i, r) in reactions.iter().take(20).enumerate() {
        let label = r.emoji.label();
        let emoji = r.emoji.clone();
        let target = message.id;
        row_el = row_el.child(
            el().key(format!("reaction-{i}"))
                .h(24.0)
                .radius(6.0)
                .px(8.0)
                .center_y()
                .fill(if r.me { Color::srgb(0x3d4a7a) } else { col_sidebar() })
                .on_press(move |a: &mut App| a.toggle_reaction(target, emoji.clone()))
                .child(muted_text(format!("{label} {}", r.count)).truncate()),
        );
    }
    Some(row_el)
}

/// Poll card with voting, results preview, refresh and end-poll controls.
pub fn poll_card(s: &App, message: &model::Message) -> Option<El> {
    let poll = message.poll.as_ref()?;
    let now = client_core::polls::now_ms();
    let ended = poll.ended(now);
    let voted = poll.answers.iter().any(|a| a.me);
    let local = s.poll_vote.as_ref().filter(|v| v.message == message.id);
    let preview = local.is_some_and(|v| v.preview);
    let results = ended || voted || preview;
    let total = poll.votes();
    let msg_id = message.id;
    let multi = poll.multiselect;
    let mut card = col()
        .key(format!("poll-{}", message.id.0))
        .w_full()
        .max_w(440.0)
        .radius(8.0)
        .fill(col_sidebar())
        .border(1.0, col_border())
        .px(16.0)
        .py(12.0)
        .gap(6.0)
        .child(text(poll.question.clone()).font(TextStyle::new(18.0, 600.0)).color(col_strong()).key("poll-question-text"))
        .child(muted_text(t(if ended {
            "polls-card-ended"
        } else if poll.multiselect {
            "polls-card-select-many"
        } else {
            "polls-card-select-one"
        })).key("poll-kind"));
    for (i, answer) in poll.answers.iter().enumerate().take(model::polls::MAX_ANSWERS) {
        let id = answer.id;
        let checked = if results {
            answer.me
        } else {
            local.is_some_and(|v| v.selected.contains(&id))
        };
        let fraction = if total == 0 { 0.0 } else { answer.votes as f32 / total as f32 };
        let tally = if results && poll.results_known {
            format!("{} ({:.0}%)", answer.votes, fraction * 100.0)
        } else {
            String::new()
        };
        let label = answer.media.emoji.as_ref().map_or_else(
            || answer.media.text.clone(),
            |emoji| format!("{} {}", emoji.label(), answer.media.text),
        );
        let mut row_el = row()
            .key(format!("poll-answer-{i}"))
            .w_full()
            .h(44.0)
            .radius(8.0)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .fill(if checked { Color::srgb(0x263b5e) } else { col_input() })
            .child(
                el().key("poll-marker").w(18.0).h(18.0).radius(9.0)
                    .fill(if checked { crate::azure() } else { col_border() })
                    .center()
                    .child(if checked { chrome_icon(&rune_kit_core::glyphs::CHECK, 12.0).color(col_strong()) } else { el().w(0.0).h(0.0) }),
            )
            .child(body_text(label).truncate().grow(1.0).key("poll-answer-label"))
            .child(muted_text(tally).key("poll-answer-tally"));
        if !results && s.core.can_vote_poll(message) {
            row_el = row_el.on_press(move |a: &mut App| {
                if let Some(v) = a.poll_vote.as_mut().filter(|v| v.message == msg_id) {
                    if v.selected.contains(&id) {
                        v.selected.retain(|x| *x != id);
                    } else {
                        if !multi {
                            v.selected.clear();
                        }
                        v.selected.push(id);
                    }
                } else {
                    a.poll_vote = Some(crate::PollVote {
                        message: msg_id,
                        selected: vec![id],
                        preview: false,
                    });
                }
                a.core.revision += 1;
            });
        }
        card = card.child(row_el);
    }
    let footer = if poll.results_known {
        format!("{} • {}", crate::i18n::translate_args("polls-card-vote-count-many", &[("count", &total.to_string())]), if ended {
            t(if poll.finalized { "polls-card-final-results" } else { "polls-card-awaiting-results" })
        } else {
            t("polls-card-in-progress")
        })
    } else {
        format!("{} • {}", t("polls-card-results-not-loaded"), if ended {
            t(if poll.finalized { "polls-card-final-results" } else { "polls-card-awaiting-results" })
        } else {
            t("polls-card-in-progress")
        })
    };
    card = card.child(muted_text(footer).key("poll-footer"));
    let mut controls = row().w_full().gap(8.0).center_y();
    let selected = local.map(|v| v.selected.clone()).unwrap_or_default();
    if !ended && !results {
        let enabled = s.core.can_vote_poll(message) && !selected.is_empty();
        let mut vote = el().key("poll-vote-btn").radius(6.0).fill(if enabled { crate::azure() } else { col_selected() }).px(12.0).py(6.0).center()
            .child(body_text(t("polls-card-vote")).color(if enabled { col_strong() } else { col_faint() }));
        if enabled {
            vote = vote.on_press(move |a: &mut App| {
                let selected = a.poll_vote.as_ref().filter(|v| v.message == msg_id).map(|v| v.selected.clone()).unwrap_or_default();
                let cmd = a.core.prepare_poll(Some(msg_id), client_core::polls::Action::Vote(selected));
                if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                a.drain(cmd);
                a.poll_vote = None;
                a.core.revision += 1;
            });
        }
        controls = controls.child(vote);
    }
    if voted && !ended {
        controls = controls.child(
            el().key("poll-remove-vote").radius(6.0).fill(col_input()).px(12.0).py(6.0).center()
                .on_press(move |a: &mut App| {
                    let cmd = a.core.prepare_poll(Some(msg_id), client_core::polls::Action::Vote(Vec::new()));
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.poll_vote = None;
                    a.core.revision += 1;
                })
                .child(body_text(t("polls-card-remove-vote"))),
        );
    }
    let read_label = if preview && !voted && !ended {
        t("polls-card-back-to-voting")
    } else if results {
        t("polls-card-refresh-results")
    } else {
        t("polls-card-show-results")
    };
    controls = controls.child(
        el().key("poll-read-btn").radius(6.0).fill(col_input()).px(12.0).py(6.0).center()
            .on_press(move |a: &mut App| {
                let preview = a.poll_vote.as_ref().filter(|v| v.message == msg_id).is_some_and(|v| v.preview);
                if let Some(v) = a.poll_vote.as_mut().filter(|v| v.message == msg_id) {
                    v.preview = !preview;
                } else {
                    a.poll_vote = Some(crate::PollVote { message: msg_id, selected: Vec::new(), preview: true });
                }
                if !preview || voted || ended {
                    let cmd = a.core.prepare_poll(Some(msg_id), client_core::polls::Action::Read);
                    a.drain(cmd);
                }
                a.core.revision += 1;
            })
            .child(body_text(read_label)),
    );
    if !ended && s.core.user.as_ref().is_some_and(|u| u.id == message.author.id) {
        controls = controls.child(
            el().key("poll-end-btn").radius(6.0).fill(Color::srgb(0xef5561)).px(12.0).py(6.0).center()
                .on_press(move |a: &mut App| {
                    let cmd = a.core.prepare_poll(Some(msg_id), client_core::polls::Action::End);
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(body_text(t("polls-card-end-now")).color(col_strong())),
        );
    }
    card = card.child(controls);
    Some(card)
}

/// Recursive component tree for one message (bounded depth via model caps).
pub fn component_tree(s: &App, message: &model::Message) -> El {
    let mut root = col().key(format!("components-{}", message.id.0)).w_full().gap(6.0);
    for (i, component) in message.components.iter().take(model::MAX_COMPONENTS).enumerate() {
        root = root.child(component_node(s, message, component, format!("component-{i}"), 0));
    }
    root
}

fn component_node(s: &App, message: &model::Message, c: &model::Component, key: String, depth: usize) -> El {
    if depth > model::MAX_COMPONENT_DEPTH {
        return el().key(format!("{key}-too-deep")).w(0.0).h(0.0);
    }
    let reveal_key = (message.id, c.id);
    let enabled = !message.forwarded
        && !s.core.interactions.busy()
        && s.core.gateway_connected
        && s.core.freshness == model::Freshness::Fresh
        && s.core.selected.is_some_and(|id| s.core.can_view(id));
    if c.spoiler && !s.component_revealed.contains(&reveal_key) {
        return el()
            .key(format!("{key}-spoiler"))
            .radius(6.0)
            .fill(col_input())
            .px(10.0)
            .py(6.0)
            .on_press(move |a: &mut App| {
                if a.component_revealed.len() >= 256 {
                    a.component_revealed.clear();
                }
                a.component_revealed.push(reveal_key);
                a.core.revision += 1;
            })
            .child(muted_text(t("components-show-component-reveal-spoiler-component")).key("component-spoiler-label"));
    }
    let msg_id = message.id;
    let component_id = c.id;
    match c.kind {
        1 | 9 | 17 => {
            let mut container = col()
                .key(key.clone())
                .w_full()
                .gap(8.0)
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .fill(col_sidebar())
                .border(1.0, c.accent_color.map(|rgb| Color::srgb(rgb & 0xFFFFFF)).unwrap_or(col_border()));
            if c.kind == 1 {
                let mut row_el = row().w_full().gap(6.0).flex_wrap();
                for (i, child) in c.components.iter().take(model::MAX_COMPONENTS).enumerate() {
                    row_el = row_el.child(component_node(s, message, child, format!("{key}-child-{i}"), depth + 1));
                }
                container = container.child(row_el);
            } else {
                for (i, child) in c.components.iter().take(model::MAX_COMPONENTS).enumerate() {
                    container = container.child(component_node(s, message, child, format!("{key}-child-{i}"), depth + 1));
                }
                if let Some(accessory) = &c.accessory {
                    container = container.child(component_node(s, message, accessory, format!("{key}-accessory"), depth + 1));
                }
            }
            container
        }
        2 => {
            let style = c.style.unwrap_or(2);
            let label = c.label.clone().unwrap_or_default();
            let disabled = c.disabled || !enabled;
            let custom_id = c.custom_id.clone().unwrap_or_default();
            let fill = match style {
                1 => crate::azure(),
                3 => Color::srgb(0x23a55a),
                4 => Color::srgb(0xef5561),
                _ => col_input(),
            };
            let mut button = el()
                .key(key)
                .radius(6.0)
                .fill(if disabled { col_selected() } else { fill })
                .px(14.0)
                .py(8.0)
                .center()
                .child(body_text(label).color(if disabled { col_faint() } else { col_strong() }));
            if !disabled && !custom_id.is_empty() {
                button = button.on_press(move |a: &mut App| {
                    let cmd = a.core.prepare_component(msg_id, &custom_id, Vec::new());
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                });
            }
            button
        }
        3 | 5..=8 | 22 => {
            let custom_id = c.custom_id.clone().unwrap_or_default();
            let selected = s
                .component_select
                .get(&(message.id, c.id))
                .copied()
                .unwrap_or_else(|| c.options.iter().position(|o| c.values.contains(&o.value)).unwrap_or(0));
            let current = c.options.get(selected).map(|o| o.label.clone()).unwrap_or_default();
            let mut select = col().key(key.clone()).w_full().gap(4.0)
                .child(muted_text(c.placeholder.clone().unwrap_or_default()).key("component-select-label"));
            let mut options = row().w_full().gap(4.0).flex_wrap();
            for (i, opt) in c.options.iter().take(25).enumerate() {
                let value = opt.value.clone();
                let custom_id = custom_id.clone();
                let chosen = i == selected;
                let kind = c.kind;
                let option_key = format!("{}-opt-{i}", key);
                options = options.child(
                    el().key(option_key).radius(6.0).px(10.0).py(6.0).center()
                        .fill(if chosen { crate::azure() } else { col_input() })
                        .on_press(move |a: &mut App| {
                            a.component_select.insert((msg_id, component_id), i);
                            if kind == 3 || kind == 22 {
                                let values = vec![value.clone()];
                                let cmd = a.core.prepare_component(msg_id, &custom_id, values);
                                if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                                a.drain(cmd);
                            }
                            a.core.revision += 1;
                        })
                        .child(body_text(opt.label.clone()).color(if chosen { col_strong() } else { col_muted() })),
                );
            }
            select = select.child(options);
            if !current.is_empty() {
                select = select.child(muted_text(current).key("component-select-current"));
            }
            select
        }
        10 => el().key(key).w_full().h(1.0).fill(col_border()).child(el().w(0.0).h(0.0)),
        12 | 13 | 14 | 18 => {
            let label = c.label.clone().or_else(|| c.content.clone()).unwrap_or_default();
            muted_text(label).key(key)
        }
        11 => {
            // Media gallery: bounded placeholder thumbnails.
            let mut gallery = row().key(key.clone()).w_full().gap(6.0).flex_wrap();
            for (i, item) in c.items.iter().take(10).enumerate() {
                let description = item.description.clone().unwrap_or_default();
                gallery = gallery.child(
                    el().key(format!("{key}-item-{i}")).w(160.0).h(90.0).radius(6.0).fill(col_input()).center()
                        .child(muted_text(description).truncate()),
                );
            }
            gallery
        }
        _ => {
            let label = c.label.clone().or_else(|| c.content.clone()).unwrap_or_default();
            if label.is_empty() {
                el().key(format!("{key}-unsupported")).w(0.0).h(0.0)
            } else {
                muted_text(label).key(key)
            }
        }
    }
}

/// Author row pieces shared by grouped/normal timeline rows: display name
/// (respecting UsernameDisplay), handle, device badges and timestamp.
pub fn author_name(s: &App, message: &model::Message) -> String {
    let display = s.core.message_author_name(message).to_owned();
    let handle = message
        .author
        .username
        .as_deref()
        .filter(|h| !message.author.webhook && !h.is_empty());
    match (s.username_display, handle) {
        (model::UsernameDisplay::Replace, Some(h)) => format!("@{h}"),
        _ => display,
    }
}

pub fn author_handle(s: &App, message: &model::Message) -> Option<String> {
    if s.username_display != model::UsernameDisplay::Beside || message.author.webhook {
        return None;
    }
    let handle = message.author.username.as_deref().filter(|h| !h.is_empty())?;
    if s.core.message_author_name(message) == handle {
        return None;
    }
    Some(format!("@{handle}"))
}

pub fn device_badges(s: &App, message: &model::Message) -> Vec<String> {
    if !s.show_device_indicator || message.author.webhook {
        return Vec::new();
    }
    let guild = s.core.channel(message.channel).and_then(|c| c.guild);
    let presence = s.core.presence_for(message.author.id).cloned().or_else(|| {
        s.core.members.as_ref().and_then(|list| {
            if guild.is_some() && list.guild != guild {
                return None;
            }
            list.slots.iter().flatten().find_map(|slot| match slot {
                model::MemberSlot::Person(m) if m.user.id == message.author.id => {
                    Some(model::MemberPresence {
                        user: m.user.id,
                        status: m.status.clone(),
                        custom_status: m.custom_status.clone(),
                        activities: m.activities.clone(),
                        clients: m.clients,
                    })
                }
                _ => None,
            })
        })
    });
    let Some(p) = presence else { return Vec::new() };
    if !matches!(p.status.as_deref(), Some("online" | "idle" | "dnd")) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if p.clients.desktop { out.push(t("platform-desktop")); }
    if p.clients.mobile { out.push(t("platform-mobile")); }
    if p.clients.web { out.push(t("platform-web")); }
    if p.clients.vr { out.push(t("platform-vr")); }
    out
}

pub fn author_line(s: &App, message: &model::Message, time_label: String) -> El {
    let name = author_name(s, message);
    let colors = s.core.message_author_color(message);
    let color = colors
        .map(|rgb| Color::srgb(rgb & 0xFFFFFF))
        .unwrap_or_else(col_strong);
    let author_id = message.author.id;
    let mut line = row()
        .key("author-line")
        .gap(8.0)
        .center_y()
        .on_press(move |a: &mut App| a.open_profile(author_id))
        .child(text(name).font(TextStyle::new(15.0, 600.0)).color(color).truncate().key("author"));
    if let Some(handle) = author_handle(s, message) {
        line = line.child(muted_text(handle).key("author-handle"));
    }
    for (i, badge) in device_badges(s, message).into_iter().enumerate() {
        line = line.child(muted_text(badge).key(format!("author-device-{i}")));
    }
    line.child(muted_text(time_label).color(col_faint()).key("timestamp"))
}

/// Reply preview line above the replying message's author row.
pub fn reply_preview(s: &App, message: &model::Message) -> Option<El> {
    let target = message.reply_to?;
    let (author, excerpt, deleted) = match s.core.timeline.get(target) {
        Some(orig) => {
            let parsed = crate::markdown::Formatted::parse(&orig.content);
            let mut text = String::new();
            for (span_text, style) in &parsed.spans {
                if style.timestamp.is_some() {
                    if let Some((secs, kind)) = style.timestamp {
                        text.push_str(&crate::markdown::format_timestamp(secs, kind));
                    }
                } else if style.mention.is_some()
                    || style.channel.is_some()
                    || style.role.is_some()
                    || style.game.is_some()
                    || style.mass_mention
                    || style.custom_emoji.is_some()
                {
                    if let Some(label) = crate::resolve_token(&s.core, orig, style) {
                        text.push_str(&label);
                    } else {
                        text.push_str(span_text);
                    }
                } else {
                    text.push_str(span_text);
                }
            }
            let excerpt: String = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(80)
                .collect();
            (s.core.message_author_name(orig).to_owned(), excerpt, false)
        }
        None => ("Original message was deleted".to_owned(), String::new(), true),
    };
    let mut row_el = row()
        .key("reply-preview")
        .w_full()
        .gap(6.0)
        .center_y()
        .py(2.0)
        .child(text("↰").font(TextStyle::new(13.0, 400.0)).color(col_faint()).key("reply-arrow"));
    if deleted {
        row_el = row_el.child(muted_text(author).truncate().key("reply-deleted"));
    } else {
        row_el = row_el
            .child(avatar_tile(format!("reply-avatar-{}", target.0), &crate::guild_initials(&author), 18.0, col_input()))
            .child(text(author).font(TextStyle::new(12.5, 600.0)).color(col_muted()).truncate().key("reply-author"))
            .child(muted_text(excerpt).truncate().grow(1.0).key("reply-excerpt"));
    }
    Some(row_el)
}

/// Forwarded-origin line above a forwarded message body.
pub fn forwarded_origin(s: &App, message: &model::Message) -> Option<El> {
    if !message.forwarded {
        return None;
    }
    let mut text = t("timeline-show-with-scroll-forwarded");
    if let Some(origin) = message.forward_origin {
        let place = match origin.guild {
            Some(g) => s.core.guild(g).map(|g| g.name.clone()),
            None => s.core.channel(origin.channel).filter(|c| c.guild.is_none()).map(|c| c.name.clone()),
        };
        if let Some(place) = place {
            text = format!("{text} — {place}");
        }
    }
    Some(muted_text(text).key("forwarded-origin"))
}

/// Sticker items rendered as bounded cards.
pub fn stickers(message: &model::Message) -> Option<El> {
    if message.sticker_items.is_empty() {
        return None;
    }
    let mut row_el = row().key("stickers").gap(8.0).flex_wrap();
    for (i, sticker) in message.sticker_items.iter().take(4).enumerate() {
        row_el = row_el.child(
            col().key(format!("sticker-card-{i}")).w(120.0).h(120.0).radius(8.0).fill(col_sidebar()).center()
                .child(muted_text(sticker.name.clone()).truncate().key("sticker-name")),
        );
    }
    Some(row_el)
}
