//! Overlays and dialogs beyond the always-mounted shell pages (composer/display
//! parity work): forward dialog, poll creator, composer pickers, interaction
//! modals, channel browser, quick switcher, archives and server settings.
//!
//! Everything is bounded by state caps and item counts; offline demo actions go
//! through client-core exactly like the main shell, and `App::drain` records
//! the resulting commands.

use rune::{Color, El, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text};
use crate::{App, body_text, chrome_icon, col_border, col_faint, col_input, col_muted, col_selected, col_sidebar, col_strong, hairline_h, muted_text};

fn t(key: &str) -> String {
    crate::i18n::translate(key)
}


/// Modal scrim + centered card. The child is mounted last at the root so it
/// covers the shell; `modal_trap` keeps focus inside while it is open.
pub fn modal_layer(key: &str, width: f32, content: El) -> El {
    col()
        .key(format!("{key}-scrim"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::srgb(0x000000).alpha(0.55))
        .items_center()
        .justify_center()
        .child(
            col()
                .key(key.to_owned())
                .w(width)
                .max_w(width)
                .max_h(620.0)
                .radius(12.0)
                .fill(col_sidebar())
                .px(20.0)
                .py(16.0)
                .gap(12.0)
                .modal_trap()
                .scroll(ScrollSpec { stick_bottom: false })
                .child(content),
        )
}

fn action_button(key: &str, label: String, primary: bool, on_press: impl Fn(&mut App) + 'static) -> El {
    el()
        .key(key.to_owned())
        .radius(6.0)
        .fill(if primary { crate::azure() } else { col_input() })
        .px(14.0)
        .py(8.0)
        .center()
        .on_press(move |a: &mut App| {
            on_press(a);
            a.core.revision += 1;
        })
        .child(body_text(label).color(col_strong()))
}

// ---------- Forward dialog ----------

pub struct ForwardDraft {
    pub message: model::Id,
    pub query: TextEdit,
    pub note: TextEdit,
    pub targets: Vec<model::Id>,
    pub results: Vec<model::Id>,
    pub sent: Vec<(model::Id, String)>,
    pub error: Option<String>,
}

impl ForwardDraft {
    pub fn new(s: &App, message: model::Id) -> Self {
        let mut draft = Self {
            message,
            query: TextEdit::new(""),
            note: TextEdit::new(""),
            targets: Vec::new(),
            results: Vec::new(),
            sent: Vec::new(),
            error: None,
        };
        draft.refresh(&s.core);
        draft
    }

    pub fn refresh(&mut self, core: &client_core::State) {
        let q = self.query.text.trim().to_lowercase();
        let mut out = Vec::new();
        for channel in &core.channels {
            if out.len() >= 16 {
                break;
            }
            if !core.can_compose(channel.id) {
                continue;
            }
            if channel.name.is_empty() {
                continue;
            }
            if !q.is_empty() && !channel.name.to_lowercase().contains(&q) {
                continue;
            }
            out.push(channel.id);
        }
        self.results = out;
    }
}

pub fn refresh_forward_query(a: &mut App) {
    let core = &a.core;
    if let Some(draft) = a.forward.as_mut() {
        draft.refresh(core);
    }
}

pub fn forward_dialog(s: &App) -> El {
    let Some(draft) = &s.forward else {
        return el().key("forward-missing").w(0.0).h(0.0);
    };
    let mut card = col().key("forward-dialog").w_full().gap(10.0)
        .child(row().w_full().center_y()
            .child(text(t("forwarding-show-forward-to")).font(TextStyle::new(18.0, 600.0)).color(col_strong()).grow(1.0).key("forward-title"))
            .child(el().key("forward-close").w(28.0).h(28.0).radius(14.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.forward = None; a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0))))
        .child(muted_text(t("forwarding-show-select-where-you-want-to-share-this-message")).key("forward-subtitle"))
        .child(
            row().w_full().h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                .child(rune::text_input(&draft.query, TextStyle::new(14.0, 400.0))
                    .key("forward-search")
                    .grow(1.0)
                    .placeholder(t("forwarding-show-search"), col_faint())
                    .on_edit(|a: &mut App| &mut a.forward.as_mut().expect("forward open").query)
                    .on_input_change(|a: &mut App, _tx: &mut Tx| refresh_forward_query(a))
                    .on_submit(|a: &mut App, _tx: &mut Tx| refresh_forward_query(a))),
        )
        .child(muted_text(format!("{} / 5 {}", draft.targets.len(), t("forwarding-show-destinations-selected"))).key("forward-count"));
    let mut rows = col().key("forward-destinations").w_full().gap(2.0);
    let mut listed = 0usize;
    let mut ordered = draft.results.clone();
    for id in &draft.targets {
        if !ordered.contains(id) {
            ordered.push(*id);
        }
    }
    for id in ordered {
        if listed >= 16 {
            break;
        }
        let Some(ch) = s.core.channel(id) else { continue };
        listed += 1;
        let selected = draft.targets.contains(&id);
        let context = ch.guild.and_then(|g| s.core.guild(g)).map(|g| g.name.clone())
            .unwrap_or_else(|| t("forwarding-show-direct-messages"));
        let name = ch.name.clone();
        rows = rows.child(
            row().key(format!("forward-dest-{}", id.0)).w_full().h(44.0).radius(6.0)
                .fill(if selected { col_selected() } else { col_sidebar() })
                .px(10.0).gap(8.0).center_y()
                .on_press(move |a: &mut App| {
                    if let Some(d) = a.forward.as_mut() {
                        if d.targets.contains(&id) {
                            d.targets.retain(|t| *t != id);
                        } else if d.targets.len() < 5 {
                            d.targets.push(id);
                        }
                    }
                    a.core.revision += 1;
                })
                .child(crate::avatar_tile(format!("forward-avatar-{}", id.0), &crate::guild_initials(&name), 28.0, col_input()))
                .child(col().grow(1.0).child(body_text(name).truncate().color(col_strong()).key("forward-dest-name")).child(muted_text(context).truncate().key("forward-dest-context")))
                .child(if selected { chrome_icon(&rune_kit_core::glyphs::CHECK, 16.0).color(crate::azure()) } else { el().w(16.0).h(16.0) }),
        );
    }
    if listed == 0 {
        rows = rows.child(muted_text(t("forwarding-show-no-matching-destinations")).key("forward-empty"));
    }
    card = card.child(rows);
    card = card.child(hairline_h());
    if let Some(source) = s.core.timeline.get(draft.message) {
        let preview: String = if source.content.contains("||") {
            "[Spoiler hidden]".into()
        } else {
            source.content.chars().take(240).map(|c| if c.is_whitespace() { ' ' } else { c }).collect()
        };
        if preview.is_empty() {
            card = card.child(muted_text(t("forwarding-show-attachment-or-embedded-content")).key("forward-preview-empty"));
        } else {
            card = card.child(muted_text(preview).key("forward-preview"));
        }
    } else {
        card = card.child(muted_text(t("forwarding-show-source-message-is-no-longer-available")).key("forward-preview-gone"));
    }
    card = card.child(
        row().w_full().h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
            .child(rune::text_input(&draft.note, TextStyle::new(14.0, 400.0))
                .key("forward-note")
                .grow(1.0)
                .placeholder(t("forwarding-show-add-an-optional-message"), col_faint())
                .on_edit(|a: &mut App| &mut a.forward.as_mut().expect("forward open").note)),
    );
    if let Some(error) = &draft.error {
        card = card.child(muted_text(error.clone()).color(Color::srgb(0xef5561)).key("forward-error"));
    }
    for (target, nonce) in &draft.sent {
        let status = s.core.pending.iter().find(|p| &p.nonce == nonce)
            .map(|p| match p.delivery {
                model::Delivery::Sending => t("forwarding-show-sending"),
                model::Delivery::Rejected => t("forwarding-show-a-message-failed-check-the-destination"),
                model::Delivery::Ambiguous => t("forwarding-show-outcome-unknown-check-the-destination-before-resending"),
                model::Delivery::Confirmed => t("forwarding-show-sent"),
            })
            .unwrap_or_else(|| t("forwarding-show-sent"));
        let name = s.core.channel(*target).map(|c| c.name.clone()).unwrap_or_else(|| t("forwarding-show-conversation"));
        card = card.child(muted_text(format!("{name}: {status}")).key("forward-status"));
    }
    card = card.child(
        row().w_full().justify_end().gap(8.0)
            .child(action_button("forward-cancel", if draft.sent.is_empty() { t("forwarding-show-cancel") } else { t("forwarding-show-done") }, false, |a: &mut App| { a.forward = None; }))
            .child(action_button("forward-send", t("forwarding-show-send"), true, |a: &mut App| {
                let Some(d) = a.forward.as_ref() else { return };
                let targets = d.targets.clone();
                let note = d.note.text.clone();
                let message = d.message;
                let outgoing = a.core.prepare_forward(message, &targets, &note);
                let error = outgoing.is_empty().then(|| a.core.status.to_owned());
                for cmd in &outgoing {
                    let nonce = match cmd {
                        client_core::Command::Forward { channel, nonce, .. }
                        | client_core::Command::Send { channel, nonce, .. } => Some((*channel, nonce.clone())),
                        _ => None,
                    };
                    if let Some((channel, nonce)) = nonce
                        && let Some(d) = a.forward.as_mut()
                    {
                        d.sent.push((channel, nonce));
                    }
                }
                for cmd in outgoing {
                    a.drain(Some(cmd));
                }
                if let Some(d) = a.forward.as_mut() {
                    d.error = error;
                }
            }))
    );
    modal_layer("forward-modal", 480.0, card)
}

// ---------- Poll creator ----------

pub struct PollDraft {
    pub question: TextEdit,
    pub answers: Vec<TextEdit>,
    pub duration_idx: usize,
    pub multiselect: bool,
}

pub const POLL_DURATIONS: [u16; 6] = [1, 4, 8, 24, 72, 168];

impl PollDraft {
    pub fn new() -> Self {
        Self {
            question: TextEdit::new(""),
            answers: vec![TextEdit::new(""), TextEdit::new("")],
            duration_idx: 3,
            multiselect: false,
        }
    }

    pub fn build(&self) -> model::polls::Create {
        model::polls::Create {
            question: self.question.text.trim().to_owned(),
            answers: self
                .answers
                .iter()
                .map(|a| model::polls::Media {
                    text: a.text.trim().to_owned(),
                    emoji: None,
                })
                .collect(),
            duration: POLL_DURATIONS[self.duration_idx.min(POLL_DURATIONS.len() - 1)],
            multiselect: self.multiselect,
        }
    }
}

fn duration_label(hours: u16) -> String {
    match hours {
        1 => t("polls-duration-1-hour"),
        4 => t("polls-duration-4-hours"),
        8 => t("polls-duration-8-hours"),
        24 => t("polls-duration-24-hours"),
        72 => t("polls-duration-3-days"),
        168 => t("polls-duration-1-week"),
        _ => crate::i18n::translate_args("polls-duration-hours", &[("hours", &hours.to_string())]),
    }
}

pub fn poll_creator_dialog(s: &App) -> El {
    let Some(draft) = &s.poll_creator else {
        return el().key("poll-missing").w(0.0).h(0.0);
    };
    let mut card = col().key("poll-creator-dialog").w_full().gap(10.0)
        .child(row().w_full().center_y()
            .child(text(t("polls-creator-title")).font(TextStyle::new(18.0, 600.0)).color(col_strong()).grow(1.0).key("poll-title"))
            .child(el().key("poll-close").w(28.0).h(28.0).radius(14.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.poll_creator = None; a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0))))
        .child(muted_text(t("polls-creator-question")).key("poll-question-label"));
    card = card.child(
        row().w_full().h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
            .child(rune::text_input(&draft.question, TextStyle::new(15.0, 400.0))
                .key("poll-question")
                .grow(1.0)
                .max_len(300)
                .placeholder(t("polls-creator-question-hint"), col_faint())
                .on_edit(|a: &mut App| &mut a.poll_creator.as_mut().expect("poll open").question)),
    );
    card = card.child(muted_text(t("polls-creator-answers")).key("poll-answers-label"));
    for (i, answer) in draft.answers.iter().enumerate().take(model::polls::MAX_ANSWERS) {
        card = card.child(
            row().key(format!("poll-answer-row-{i}")).w_full().gap(6.0).center_y()
                .child(
                    row().grow(1.0).h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                        .child(rune::text_input(answer, TextStyle::new(15.0, 400.0))
                            .key(format!("poll-answer-{i}"))
                            .grow(1.0)
                            .max_len(55)
                            .placeholder(crate::i18n::translate_args("polls-creator-answer-hint", &[("number", &(i + 1).to_string())]), col_faint())
                            .on_edit(move |a: &mut App| &mut a.poll_creator.as_mut().expect("poll open").answers[i])),
                )
                .child(
                    el().key(format!("poll-answer-remove-{i}")).w(32.0).h(32.0).radius(6.0).fill(col_input()).center()
                        .on_press(move |a: &mut App| {
                            if let Some(d) = a.poll_creator.as_mut() && d.answers.len() > 2 {
                                d.answers.remove(i);
                            }
                            a.core.revision += 1;
                        })
                        .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0)),
                ),
        );
    }
    if draft.answers.len() < model::polls::MAX_ANSWERS {
        card = card.child(
            el().key("poll-add-answer").w_full().h(36.0).radius(6.0).fill(col_input()).center()
                .on_press(|a: &mut App| {
                    if let Some(d) = a.poll_creator.as_mut() && d.answers.len() < model::polls::MAX_ANSWERS {
                        d.answers.push(TextEdit::new(""));
                    }
                    a.core.revision += 1;
                })
                .child(body_text(format!("+ {}", t("polls-creator-add-answer")))),
        );
    }
    card = card.child(muted_text(t("polls-creator-duration")).key("poll-duration-label"));
    let mut durations = row().w_full().gap(6.0);
    for (idx, hours) in POLL_DURATIONS.iter().enumerate() {
        let selected = draft.duration_idx == idx;
        durations = durations.child(
            el().key(format!("poll-duration-{idx}")).radius(6.0).px(10.0).py(6.0)
                .fill(if selected { col_selected() } else { col_input() })
                .on_press(move |a: &mut App| {
                    if let Some(d) = a.poll_creator.as_mut() { d.duration_idx = idx; }
                    a.core.revision += 1;
                })
                .child(muted_text(duration_label(*hours)).color(if selected { col_strong() } else { col_muted() })),
        );
    }
    card = card.child(durations);
    let multi = draft.multiselect;
    card = card.child(
        crate::pages::switch_row("poll-multiselect", t("polls-creator-multiple-answers"), None, multi, |a: &mut App| {
            if let Some(d) = a.poll_creator.as_mut() { d.multiselect = !d.multiselect; }
        }),
    );
    let valid = draft.build().valid() && s.core.can_create_poll(s.core.selected.unwrap_or(model::Id(0)));
    card = card.child(
        row().w_full().justify_end().gap(8.0)
            .child(action_button("poll-cancel", t("forwarding-show-cancel"), false, |a: &mut App| { a.poll_creator = None; }))
            .child(action_button("poll-post", t("polls-creator-post"), true, move |a: &mut App| {
                if !valid { return; }
                let Some(d) = a.poll_creator.as_ref() else { return };
                let create = Box::new(d.build());
                let cmd = a.core.prepare_poll(None, client_core::polls::Action::Create(create));
                if cmd.is_some() {
                    a.drain(cmd);
                    a.poll_creator = None;
                } else {
                    a.notify(a.core.status.to_owned());
                }
            }))
    );
    if !valid {
        card = card.child(muted_text(t("polls-creator-question-hint")).color(col_faint()).key("poll-invalid-hint"));
    }
    modal_layer("poll-modal", 480.0, card)
}

// ---------- Emoji / GIF / sticker composer picker ----------

const EMOJI_LIST: &str = include_str!("../../../assets/twemoji/names.tsv");

pub fn picker_panel(s: &App) -> El {
    let Some(kind) = s.picker else {
        return el().key("picker-missing").w(0.0).h(0.0);
    };
    let query = s.picker_query.text.trim().to_lowercase();
    let mut panel = col().key("composer-picker").w_full().max_h(240.0).radius(8.0).fill(col_sidebar()).px(12.0).py(10.0).gap(8.0)
        .child(
            row().w_full().gap(8.0).center_y()
                .child(body_text(match kind {
                    crate::PickerKind::Emoji => t("emoji-picker-popup-emoji"),
                    crate::PickerKind::Gif => t("emoji-picker-show-send-a-gif"),
                    crate::PickerKind::Sticker => t("emoji-picker-show-send-a-sticker"),
                }).color(col_strong()).grow(1.0).key("picker-title"))
                .child(el().key("picker-close").w(26.0).h(26.0).radius(13.0).fill(col_input()).center()
                    .on_press(|a: &mut App| { a.picker = None; a.core.revision += 1; })
                    .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0))),
        )
        .child(
            row().w_full().h(34.0).radius(6.0).fill(col_input()).px(8.0).center_y()
                .child(rune::text_input(&s.picker_query, TextStyle::new(14.0, 400.0))
                    .key("picker-search")
                    .grow(1.0)
                    .placeholder(match kind {
                        crate::PickerKind::Emoji => t("emoji-picker-search-emoji"),
                        crate::PickerKind::Gif => t("emoji-picker-search-gifs-label"),
                        crate::PickerKind::Sticker => t("emoji-picker-search-stickers"),
                    }, col_faint())
                    .on_edit(|a: &mut App| &mut a.picker_query)),
        );
    match kind {
        crate::PickerKind::Emoji => {
            let mut grid = col().key("emoji-grid").w_full().gap(2.0).scroll(ScrollSpec { stick_bottom: false });
            let mut rows = row().w_full().gap(4.0).flex_wrap();
            let mut shown = 0usize;
            for line in EMOJI_LIST.lines().take(1200) {
                let Some((emoji, name)) = line.split_once('\t') else { continue };
                if !query.is_empty() && !name.to_lowercase().contains(&query) && emoji != query {
                    continue;
                }
                if shown >= 96 { break; }
                shown += 1;
                let insert = emoji.to_owned();
                rows = rows.child(
                    el().key(format!("emoji-item-{shown}")).w(32.0).h(32.0).radius(6.0).center()
                        .on_press(move |a: &mut App| {
                            let at_end = a.draft.text.len();
                            a.draft.set_caret(at_end);
                            a.draft.insert(&insert);
                            a.picker = None;
                            a.picker_query = rune::TextEdit::new("");
                            a.core.revision += 1;
                        })
                        .child(text(emoji.to_owned())),
                );
            }
            if shown == 0 {
                grid = grid.child(muted_text(t("emoji-picker-popup-no-matching-emoji")).key("emoji-empty"));
            }
            grid = grid.child(rows);
            panel = panel.child(grid);
        }
        crate::PickerKind::Gif => {
            if let Some(problem) = s.core.gifs.view.as_ref().and_then(|v| v.error) {
                panel = panel.child(muted_text(problem.to_owned()).key("gif-error"));
            } else if let Some(page) = s.core.gifs.view.as_ref().and_then(|v| v.page.as_ref()) {
                let mut list = col().key("gif-list").w_full().gap(4.0);
                for gif in page.gifs.iter().take(32) {
                    let url = gif.url.clone();
                    let title = gif.title.clone();
                    list = list.child(
                        el().key(format!("gif-{}", gif.id)).w_full().h(36.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                            .on_press(move |a: &mut App| {
                                let at_end = a.draft.text.len();
                                a.draft.set_caret(at_end);
                                a.draft.insert(&url);
                                a.picker = None;
                                a.core.revision += 1;
                            })
                            .child(body_text(title).truncate()),
                    );
                }
                if page.gifs.is_empty() {
                    list = list.child(muted_text(t("emoji-picker-gif-body-no-gifs-found")).key("gif-empty"));
                }
                panel = panel.child(list);
            } else {
                let mut hint = muted_text(t("emoji-picker-gif-body-no-gifs-found")).key("gif-offline");
                if !s.picker_query.text.trim().is_empty() {
                    let q = s.picker_query.text.trim().to_owned();
                    hint = hint.on_press(move |a: &mut App| {
                        let cmd = a.core.request_gifs(Some(&q));
                        a.drain(cmd);
                        a.core.revision += 1;
                    });
                }
                panel = panel.child(hint);
            }
        }
        crate::PickerKind::Sticker => {
            let mut list = col().key("sticker-list").w_full().gap(4.0);
            let mut shown = 0usize;
            let mut sticker_ids: Vec<(model::Id, String)> = Vec::new();
            for pack in s.core.stickers.packs.iter().take(16) {
                for sticker in pack.stickers.iter().take(16) {
                    if shown >= 32 { break; }
                    shown += 1;
                    sticker_ids.push((sticker.id, sticker.name.clone()));
                }
            }
            for sticker in s.core.stickers.recent.iter().take(16) {
                if sticker_ids.iter().any(|(id, _)| *id == sticker.id) { continue; }
                if sticker_ids.len() >= 48 { break; }
                sticker_ids.push((sticker.id, sticker.name.clone()));
            }
            for (id, name) in sticker_ids {
                list = list.child(
                    el().key(format!("sticker-{}", id.0)).w_full().h(36.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                        .on_press(move |a: &mut App| {
                            if let Some(sticker) = a.core.stickers.packs.iter().flat_map(|p| p.stickers.iter()).find(|s| s.id == id).cloned()
                                .or_else(|| a.core.stickers.recent.iter().find(|s| s.id == id).cloned())
                            {
                                let cmd = a.core.prepare_sticker_send(&sticker);
                                if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                                a.drain(cmd);
                                a.picker = None;
                            }
                            a.core.revision += 1;
                        })
                        .child(body_text(name).truncate()),
                );
            }
            if shown == 0 {
                let cmd_hint = s.core.stickers.error.map(str::to_owned)
                    .unwrap_or_else(|| t("emoji-picker-popup-retry-sticker-packs"));
                list = list.child(
                    muted_text(cmd_hint).key("sticker-empty").on_press(|a: &mut App| {
                        let cmd = a.core.request_sticker_packs();
                        a.drain(cmd);
                        a.core.revision += 1;
                    }),
                );
            }
            panel = panel.child(list);
        }
    }
    panel
}

// ---------- Component modal ----------

pub struct ComponentModalDraft {
    pub modal: client_core::interactions::Modal,
    pub fields: Vec<model::Component>,
}

pub fn sync_component_modal(a: &mut App) {
    let Some(modal) = a.core.interactions.modal.as_ref() else {
        if a.component_modal.is_some() {
            a.component_modal = None;
        }
        return;
    };
    let stale = a.component_modal.as_ref().is_none_or(|d| d.modal.id != modal.id);
    if stale {
        a.component_modal = Some(ComponentModalDraft {
            modal: modal.clone(),
            fields: modal.components.clone(),
        });
    }
}

fn bind_field(component: &model::Component, key: String, idx: usize, path: Vec<usize>) -> El {
    let kind = component.kind;
    let label = component.label.clone().or_else(|| component.placeholder.clone()).unwrap_or_default();
    match kind {
        4 => {
            // Text input in a modal; the draft lives in `component_modal.fields`.
            // TextEdit is rebuilt from the component's value each frame except
            // when focused; a simple immutable text box keeps the shell bounded.
            col().key(key).w_full().gap(4.0)
                .child(muted_text(label).key("modal-field-label"))
                .child(el().w_full().h(36.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                    .child(body_text(component.value.clone().unwrap_or_default()).key("modal-field-value")))
        }
        23 => col().key(key).w_full().gap(4.0)
            .child(muted_text(label).key("modal-field-label"))
            .child(body_text(if component.checked.unwrap_or(false) { "☑" } else { "☐" }).key("modal-checkbox")),
        3 | 5..=8 | 22 => {
            let mut opts = col().key(key.clone()).w_full().gap(2.0)
                .child(muted_text(if label.is_empty() { t("components-select-choose-options") } else { label }).key("modal-select-label"));
            for (oi, opt) in component.options.iter().take(25).enumerate() {
                let value = opt.value.clone();
                let chosen = component.values.contains(&value);
                let custom_id = component.custom_id.clone().unwrap_or_default();
                opts = opts.child(
                    row().key(format!("{key}-opt-{oi}")).w_full().h(30.0).radius(4.0).px(8.0).center_y()
                        .fill(if chosen { col_selected() } else { col_sidebar() })
                        .on_press(move |a: &mut App| {
                            // Modal selects update local drafts; submit posts them.
                            if let Some(d) = a.component_modal.as_mut() {
                                if let Some(f) = d.fields.iter_mut().find(|f| f.custom_id.as_deref() == Some(custom_id.as_str())) {
                                    if f.values.contains(&value) {
                                        f.values.retain(|v| v != &value);
                                    } else if f.kind == 22 || f.max_values.unwrap_or(1) > 1 {
                                        if f.values.len() < 25 { f.values.push(value.clone()); }
                                    } else {
                                        f.values.clear();
                                        f.values.push(value.clone());
                                    }
                                }
                            }
                            a.core.revision += 1;
                        })
                        .child(body_text(opt.label.clone()).truncate()),
                );
            }
            let _ = idx;
            opts
        }
        _ => col().key(key).w_full()
            .child(muted_text(if label.is_empty() { t("components-show-component-unsupported-component-type") } else { label }).key("modal-unsupported")),
    }
}

pub fn component_modal_dialog(s: &App) -> El {
    let Some(draft) = &s.component_modal else {
        return el().key("modal-missing").w(0.0).h(0.0);
    };
    let mut card = col().key("component-modal-dialog").w_full().gap(10.0)
        .child(row().w_full().center_y()
            .child(text(draft.modal.title.clone()).font(TextStyle::new(18.0, 600.0)).color(col_strong()).grow(1.0).key("component-modal-title"))
            .child(el().key("component-modal-close").w(28.0).h(28.0).radius(14.0).fill(col_input()).center()
                .on_press(|a: &mut App| {
                    a.core.dismiss_interaction_modal();
                    a.component_modal = None;
                    a.core.revision += 1;
                })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 16.0))));
    for (i, field) in draft.fields.iter().enumerate() {
        let path = vec![i];
        card = card.child(bind_field(field, format!("modal-field-{i}"), i, path));
    }
    if let Some(err) = s.core.interactions.error {
        card = card.child(muted_text(err.to_owned()).color(Color::srgb(0xef5561)).key("component-modal-error"));
    }
    card = card.child(
        row().w_full().justify_end().gap(8.0)
            .child(action_button("component-modal-cancel", t("forwarding-show-cancel"), false, |a: &mut App| {
                a.core.dismiss_interaction_modal();
                a.component_modal = None;
                a.component_modal = None;
            }))
            .child(action_button("component-modal-submit", t("components-dialogs-submit"), true, |a: &mut App| {
                let Some(d) = a.component_modal.as_ref() else { return };
                let fields = d.fields.clone();
                let cmd = a.core.submit_interaction_modal(fields);
                if cmd.is_some() { a.drain(cmd); a.component_modal = None; }
                else { a.notify(a.core.interactions.error.unwrap_or(a.core.status).to_owned()); }
            })),
    );
    modal_layer("component-modal", 480.0, card)
}

// ---------- Quick switcher / channel browser / archives ----------

pub fn switcher_dialog(s: &App) -> El {
    let q = s.switcher_query.text.trim().to_lowercase();
    let mut card = col().key("switcher-dialog").w_full().gap(8.0)
        .child(row().w_full().center_y()
            .child(text(t("search-conversation")).font(TextStyle::new(16.0, 600.0)).color(col_strong()).grow(1.0).key("switcher-title"))
            .child(el().key("switcher-close").w(26.0).h(26.0).radius(13.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.switcher_open = false; a.switcher_query = rune::TextEdit::new(""); a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0))))
        .child(
            row().w_full().h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                .child(rune::text_input(&s.switcher_query, TextStyle::new(15.0, 400.0))
                    .key("switcher-input")
                    .grow(1.0)
                    .placeholder(t("search"), col_faint())
                    .on_edit(|a: &mut App| &mut a.switcher_query)),
        );
    let mut list = col().key("switcher-results").w_full().gap(2.0);
    let mut shown = 0usize;
    for channel in &s.core.channels {
        if shown >= 32 { break; }
        if !model::Channel::supports_text(channel) && channel.kind != 1 && channel.kind != 3 { continue; }
        if !q.is_empty() && !channel.name.to_lowercase().contains(&q) { continue; }
        shown += 1;
        let id = channel.id;
        let name = channel.name.clone();
        list = list.child(
            row().key(format!("switcher-row-{}", id.0)).w_full().h(36.0).radius(6.0).fill(col_sidebar()).px(10.0).center_y().gap(8.0)
                .on_press(move |a: &mut App| {
                    a.open_channel(id);
                    a.switcher_open = false;
                    a.switcher_query = rune::TextEdit::new("");
                })
                .child(muted_text(if channel.kind == 1 { "@" } else { "#" }).key("switcher-glyph"))
                .child(body_text(name).truncate().grow(1.0)),
        );
    }
    if shown == 0 {
        list = list.child(muted_text(t("search-suggestion")).key("switcher-empty"));
    }
    card = card.child(list);
    modal_layer("switcher-modal", 460.0, card)
}

pub fn channel_browser_dialog(s: &App) -> El {
    let q = s.channel_browser_query.text.trim().to_lowercase();
    let mut card = col().key("channel-browser-dialog").w_full().gap(8.0)
        .child(row().w_full().center_y()
            .child(text(t("search")).font(TextStyle::new(16.0, 600.0)).color(col_strong()).grow(1.0).key("channel-browser-title"))
            .child(el().key("channel-browser-close").w(26.0).h(26.0).radius(13.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.channel_browser_open = false; a.channel_browser_query = rune::TextEdit::new(""); a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0))))
        .child(
            row().w_full().h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                .child(rune::text_input(&s.channel_browser_query, TextStyle::new(15.0, 400.0))
                    .key("channel-browser-input")
                    .grow(1.0)
                    .placeholder(t("search"), col_faint())
                    .on_edit(|a: &mut App| &mut a.channel_browser_query)),
        );
    let mut list = col().key("channel-browser-list").w_full().gap(2.0);
    for channel in s.core.channels.iter().take(200) {
        if !q.is_empty() && !channel.name.to_lowercase().contains(&q) { continue; }
        if channel.kind == 4 { continue; }
        let id = channel.id;
        let name = channel.name.clone();
        let label = if let Some(g) = channel.guild.and_then(|g| s.core.guild(g)) {
            format!("# {name} — {}", g.name)
        } else {
            format!("@ {name}")
        };
        list = list.child(
            row().key(format!("channel-browser-row-{}", id.0)).w_full().h(34.0).radius(6.0).fill(col_sidebar()).px(10.0).center_y()
                .on_press(move |a: &mut App| {
                    if let Some(ch) = a.core.channel(id) {
                        if ch.supports_text() || ch.is_guild_voice() {
                            if ch.kind == 15 || ch.kind == 16 {
                                let cmd = a.core.select(id);
                                a.drain(cmd);
                                a.page = crate::Page::Forum;
                                a.channel_browser_open = false;
                                a.core.revision += 1;
                                return;
                            }
                            if ch.is_guild_voice() {
                                let cmd = a.core.select(id);
                                a.drain(cmd);
                                a.page = crate::Page::Voice;
                                a.channel_browser_open = false;
                                a.core.revision += 1;
                                return;
                            }
                        }
                    }
                    a.open_channel(id);
                    a.channel_browser_open = false;
                    a.channel_browser_query = rune::TextEdit::new("");
                })
                .child(body_text(label).truncate()),
        );
    }
    card = card.child(list);
    modal_layer("channel-browser-modal", 460.0, card)
}

pub fn archives_dialog(s: &App) -> El {
    let parent = s.core.selected;
    let mut card = col().key("archives-dialog").w_full().gap(8.0)
        .child(row().w_full().center_y()
            .child(text(t("forum-settings-tags-delete-tag").replace("Delete tag", &t("page-themes"))).font(TextStyle::new(16.0, 600.0)).color(col_strong()).grow(1.0).key("archives-title"))
            .child(el().key("archives-close").w(26.0).h(26.0).radius(13.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.archives_open = false; a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0))));
    let mut rows = 0usize;
    if let Some(view) = &s.core.archives
        && let Some(page) = &view.page
    {
        let mut list = col().key("archives-list").w_full().gap(2.0);
        for thread in page.threads.iter().take(64) {
            rows += 1;
            let id = thread.id;
            let name = thread.name.clone();
            list = list.child(
                row().key(format!("archive-thread-{}", id.0)).w_full().h(36.0).radius(6.0).fill(col_sidebar()).px(10.0).center_y()
                    .on_press(move |a: &mut App| {
                        let cmd = a.core.open_archived_thread(id);
                        a.drain(cmd);
                        a.archives_open = false;
                        a.core.revision += 1;
                    })
                    .child(body_text(name).truncate()),
            );
        }
        card = card.child(list);
    }
    if rows == 0 {
        card = card.child(muted_text(t("forum-show-no-posts-loaded")).key("archives-empty"));
    }
    if let Some(parent) = parent
        && s.core.can_archive(parent, model::archives::Kind::Public)
    {
        card = card.child(action_button("archives-load", t("forum-show-no-posts-loaded"), false, move |a: &mut App| {
            let cmd = a.core.request_archives(parent, model::archives::Kind::Public, None);
            a.drain(cmd);
        }));
    }
    modal_layer("archives-modal", 460.0, card)
}

pub fn notice_toast(s: &App) -> El {
    match &s.notice {
        Some(message) => el()
            .key("notice-toast")
            .pin(None, None, Some(16.0), Some(16.0))
            .radius(8.0)
            .fill(col_selected())
            .px(14.0)
            .py(8.0)
            .on_press(|a: &mut App| { a.notice = None; a.core.revision += 1; })
            .child(body_text(message.clone()).color(col_strong()).key("notice-text")),
        None => el().key("notice-empty").w(0.0).h(0.0),
    }
}

// ---------- Channel context menu + join server ----------

pub fn channel_menu(s: &App) -> El {
    let Some(id) = s.channel_menu_for else {
        return el().key("channel-menu-missing").w(0.0).h(0.0);
    };
    let Some(channel) = s.core.channel(id) else {
        return el().key("channel-menu-missing").w(0.0).h(0.0);
    };
    let name = channel.name.clone();
    let link = format!(
        "https://discord.com/channels/{}/{}",
        channel.guild.map_or_else(|| "@me".into(), |g| g.to_string()),
        id
    );
    let mut menu = col()
        .key("channel-menu")
        .w(220.0)
        .radius(8.0)
        .fill(col_sidebar())
        .border(1.0, col_border())
        .px(6.0)
        .py(6.0)
        .gap(2.0)
        .anchored(format!("channel-{}", id.0), rune::Side::Bottom, rune::Align::Start, 4.0)
        .child(text(name.clone()).font(TextStyle::new(13.0, 600.0)).color(col_muted()).key("channel-menu-title"));
    let copy_link = link.clone();
    menu = menu
        .child(
            row().key("channel-menu-copy-link").w_full().h(32.0).radius(6.0).px(10.0).center_y()
                .on_press(move |a: &mut App, tx: &mut Tx| {
                    tx.copy(copy_link.clone());
                    a.channel_menu_for = None;
                    a.notify(t("timeline-message-actions-copy-message-link"));
                    a.core.revision += 1;
                })
                .child(body_text(t("timeline-message-actions-copy-message-link"))),
        )
        .child(
            row().key("channel-menu-archive").w_full().h(32.0).radius(6.0).px(10.0).center_y()
                .on_press(move |a: &mut App| {
                    a.channel_menu_for = None;
                    a.archives_open = true;
                    let cmd = a.core.request_archives(id, model::archives::Kind::Public, None);
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(body_text(t("forum-show-no-posts-loaded"))),
        )
        .child(
            row().key("channel-menu-mute").w_full().h(32.0).radius(6.0).px(10.0).center_y()
                .on_press(move |a: &mut App| {
                    a.channel_menu_for = None;
                    let cmd = a.core.request_channel_action(id, client_core::channel_actions::Action::Mute(client_core::channel_actions::Mute::For(3600)));
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.core.revision += 1;
                })
                .child(body_text(t("profiles-more-menu-mute"))),
        )
        .child(
            row().key("channel-menu-close").w_full().h(32.0).radius(6.0).px(10.0).center_y()
                .on_press(|a: &mut App| { a.channel_menu_for = None; a.core.revision += 1; })
                .child(body_text(t("forwarding-show-cancel"))),
        );
    menu
}

pub fn join_server_dialog(s: &App) -> El {
    let mut card = col().key("join-server-dialog").w_full().gap(10.0)
        .child(row().w_full().center_y()
            .child(text(t("invites-show-join-voice")).font(TextStyle::new(17.0, 600.0)).color(col_strong()).grow(1.0).key("join-server-title"))
            .child(el().key("join-server-close").w(26.0).h(26.0).radius(13.0).fill(col_input()).center()
                .on_press(|a: &mut App| { a.join_server_open = false; a.core.revision += 1; })
                .child(chrome_icon(&rune_kit_core::glyphs::CLOSE, 14.0))))
        .child(muted_text(t("join-server-body-invite-link")).key("join-server-hint"))
        .child(
            row().w_full().h(38.0).radius(6.0).fill(col_input()).px(10.0).center_y()
                .child(rune::text_input(&s.join_invite_edit, TextStyle::new(15.0, 400.0))
                    .key("join-server-input")
                    .grow(1.0)
                    .placeholder(t("join-server-body-invite-link"), col_faint())
                    .on_edit(|a: &mut App| &mut a.join_invite_edit)),
        );
    if let Some(status) = s.core.status.strip_prefix("") {
        if !status.is_empty() {
            card = card.child(muted_text(status.to_owned()).key("join-server-status"));
        }
    }
    card = card.child(
        row().w_full().justify_end().gap(8.0)
            .child(action_button("join-server-cancel", t("forwarding-show-cancel"), false, |a: &mut App| { a.join_server_open = false; }))
            .child(action_button("join-server-submit", t("join-server-choose-join-a-server"), true, |a: &mut App| {
                let code = a.join_invite_edit.text.trim().to_owned();
                if !code.is_empty() {
                    let cmd = a.core.request_join_preview(code.clone()).or_else(|| a.core.request_invite(code));
                    if cmd.is_none() { a.notify(a.core.status.to_owned()); }
                    a.drain(cmd);
                    a.notify(a.core.status.to_owned());
                    a.core.revision += 1;
                }
            })),
    );
    modal_layer("join-server-modal", 480.0, card)
}
