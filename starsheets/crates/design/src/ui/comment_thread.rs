//! The one comment thread card (card 113) for Sheets, Docs and Slides: the line saying what the
//! thread is attached to, each entry's avatar, name, time and text (@names as chips), the Resolve
//! tick and the ⋮ menu (Edit, Delete) on the first entry, replies (the first [`REPLIES_SHOWN`],
//! then "N more replies"), and a resolved thread folded to one line with Re-open.
//!
//! Data in, actions out, like `version_history.rs`: the app hands in a [`ThreadView`] and the
//! person's role, and gets back what was clicked. Which buttons show is decided by
//! [`crate::comment_rule`] only. The reply box is the caller's (`slot`), drawn inside the card.

use super::{Look, menu_row, menu_style, more_button};
use crate::Role;
use crate::comment_rule::{Act, Change, Whose, act_for, may};
use crate::current::text;
use egui::text::LayoutJob;
use egui::{Align, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Rect, RichText, Sense, Stroke, TextFormat, Ui, vec2};

/// Replies shown before "N more replies".
pub const REPLIES_SHOWN: usize = 3;
const AVATAR: f32 = 28.0;
const SMALL_AVATAR: f32 = 20.0;
const TICK: f32 = 28.0;

/// What a thread is attached to (the icon on its top line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// A cell (Sheets).
    Cell,
    /// Quoted text (Docs).
    Text,
    /// A slide or a shape on it (Slides).
    Slide,
}

/// One entry of a thread: the first comment or a reply.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// "Name (username)" as stored; the name is shown, the username picks the colour.
    pub author: String,
    /// Already worded by the app ("Today, 09:12"); `None` when the file has no time.
    pub when: Option<String>,
    pub text: String,
    /// Whose it is for the signed-in person ([`crate::comment_rule::whose`], or the app's own check).
    pub whose: Whose,
}

/// A thread as the card shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadView {
    pub anchor: Anchor,
    /// "Cell B7 on Sheet1", the quoted text, "Slide 3, title box".
    pub anchor_label: String,
    /// The first comment, then the replies.
    pub entries: Vec<Entry>,
    pub resolved: bool,
    /// Who resolved it and when, worded by the app ("Priya · 14 Dec"); `None` when not known.
    pub resolved_by: Option<String>,
    /// Picked: the accent outline.
    pub selected: bool,
    /// The entry whose words are in the caller's box: its text is not drawn.
    pub editing: Option<usize>,
    /// Someone other than the signed-in person has replied (a commenter's Delete then goes).
    pub others_replied: bool,
}

/// What was clicked on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadAction {
    Resolve,
    Reopen,
    /// ⋮ › Edit on this entry.
    Edit(usize),
    /// ⋮ › Delete on this entry.
    Delete(usize),
}

#[derive(Debug, Default)]
pub struct ThreadOut {
    pub action: Option<ThreadAction>,
    /// The card and its buttons, for the app's test targets: `comment:card`, `comment:resolve`,
    /// `comment:reopen`, `comment:more`, `comment:more-replies`.
    pub targets: Vec<(&'static str, Rect)>,
}

/// The ⋮ menu rows `role` may use on `view`'s first entry (none: no ⋮).
pub fn menu_rows(view: &ThreadView, role: Role) -> Vec<(&'static str, ThreadAction)> {
    let Some(first) = view.entries.first() else { return Vec::new() };
    let mut rows = Vec::new();
    if may(role, act_for(Change::Edit, first.whose, view.others_replied)).is_ok() {
        rows.push(("Edit", ThreadAction::Edit(0)));
    }
    if may(role, act_for(Change::Delete, first.whose, view.others_replied)).is_ok() {
        rows.push(("Delete", ThreadAction::Delete(0)));
    }
    rows
}

/// The card's frame: the dialog colour, the accent outline when picked.
pub fn card_frame(look: &Look, selected: bool) -> Frame {
    let stroke = if selected { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    Frame::NONE.fill(look.dialog).stroke(stroke).inner_margin(Margin::same(12)).corner_radius(CornerRadius::same(8)).shadow(egui::epaint::Shadow {
        offset: [0, 2],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(45),
    })
}

/// Draws the card `width` wide; `slot` (the reply or edit box) goes under the entries of an open
/// thread. `id` keeps the "more replies" choice per thread.
pub fn thread_card(ui: &mut Ui, look: &Look, id: Id, view: &ThreadView, role: Role, width: f32, slot: impl FnOnce(&mut Ui)) -> ThreadOut {
    let mut out = ThreadOut::default();
    // Top to bottom whatever the caller's layout is (a row of cards, a panel).
    let shown = card_frame(look, view.selected).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            anchor_line(ui, look, view);
            if view.resolved {
                folded(ui, look, view, role, &mut out);
                return;
            }
            for (i, e) in view.entries.iter().enumerate() {
                if i == 1 {
                    ui.separator();
                }
                if i > REPLIES_SHOWN && !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
                    let more = view.entries.len() - 1 - REPLIES_SHOWN;
                    let r = link(ui, look, &format!("{more} more {}", if more == 1 { "reply" } else { "replies" }));
                    if r.clicked() {
                        ui.data_mut(|d| d.insert_temp(id, true));
                    }
                    out.targets.push(("comment:more-replies", r.rect));
                    break;
                }
                let controls = i == 0;
                ui.horizontal(|ui| {
                    entry_head(ui, look, &e.author, e.when.as_deref());
                    if controls {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| first_controls(ui, look, view, role, &mut out));
                    }
                });
                if view.editing != Some(i) {
                    body(ui, look, &e.text);
                }
            }
            slot(ui);
        })
    });
    out.targets.push(("comment:card", shown.response.rect));
    out
}

/// Avatar, name and time: one entry's top line. Public so a new comment's box can show its writer.
pub fn entry_head(ui: &mut Ui, look: &Look, author: &str, when: Option<&str>) {
    let name = shown_name(author);
    super::avatar(ui, name, &super::account_css(author), AVATAR);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(name).size(text::BODY).strong().color(look.text));
        if let Some(w) = when {
            ui.label(RichText::new(w).size(text::NOTE).color(look.dim));
        }
    });
}

/// The name a card shows for `author` ("Unknown" when there is none).
pub fn shown_name(author: &str) -> &str {
    let (name, _) = crate::people::author_parts(author);
    if name.is_empty() { "Unknown" } else { name }
}

fn anchor_line(ui: &mut Ui, look: &Look, view: &ThreadView) {
    if view.anchor_label.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        let p = ui.painter();
        let s = Stroke::new(1.2, look.dim);
        match view.anchor {
            Anchor::Cell => {
                p.rect_stroke(rect.shrink(1.0), 2.0, s, egui::StrokeKind::Inside);
                p.line_segment([rect.left_center(), rect.right_center()], s);
                p.line_segment([rect.center_top(), rect.center_bottom()], s);
            }
            Anchor::Slide => {
                p.rect_stroke(rect.shrink2(vec2(1.0, 3.0)), 2.0, s, egui::StrokeKind::Inside);
            }
            Anchor::Text => {
                p.line_segment([rect.center_top(), rect.center_bottom()], Stroke::new(3.0, look.accent));
            }
        }
        let t = RichText::new(&view.anchor_label).size(text::NOTE).color(look.dim);
        ui.add(egui::Label::new(if view.anchor == Anchor::Text { t.italics() } else { t }).truncate());
    });
}

/// The Resolve tick and the ⋮ menu, right to left.
fn first_controls(ui: &mut Ui, look: &Look, view: &ThreadView, role: Role, out: &mut ThreadOut) {
    more_menu(ui, look, menu_rows(view, role), out);
    if may(role, Act::Resolve).is_ok() {
        let (rect, r) = ui.allocate_exact_size(vec2(TICK, TICK), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Resolve"));
        if r.hovered() {
            ui.painter().circle_filled(rect.center(), TICK / 2.0, look.hover);
        }
        let c = rect.center();
        ui.painter().line(vec![c + vec2(-6.0, 0.0), c + vec2(-2.0, 4.0), c + vec2(6.0, -4.0)], Stroke::new(2.0, look.accent));
        out.targets.push(("comment:resolve", rect));
        if r.on_hover_text("Mark as resolved and hide discussion").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out.action = Some(ThreadAction::Resolve);
        }
    }
}

/// The ⋮ button and its menu of `rows` (nothing when there are none).
fn more_menu(ui: &mut Ui, look: &Look, rows: Vec<(&'static str, ThreadAction)>, out: &mut ThreadOut) {
    if !rows.is_empty() {
        let more = more_button(ui, look, "More options");
        out.targets.push(("comment:more", more.rect));
        egui::Popup::menu(&more).id(more.id.with("menu")).show(|ui| {
            menu_style(ui, look, 160.0);
            for (label, act) in rows {
                if menu_row(ui, look, None, label, "", true).clicked() {
                    out.action = Some(act);
                    ui.close();
                }
            }
        });
    }
}

/// A resolved thread on three short lines: who resolved it (and the ⋮ with Delete for whoever may
/// delete it, so it goes without being re-opened; no Edit while folded), the first comment,
/// replies + Re-open.
fn folded(ui: &mut Ui, look: &Look, view: &ThreadView, role: Role, out: &mut ThreadOut) {
    let green = if ui.visuals().dark_mode { crate::current::house::GREEN_ON_DARK } else { crate::current::house::GREEN };
    let who = view.resolved_by.as_deref().map_or_else(|| "Resolved".to_string(), |b| format!("Resolved by {b}"));
    // The tick is painted: not every font in every app has a ✔ glyph.
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        let c = rect.center();
        ui.painter().line(vec![c + vec2(-5.0, 0.0), c + vec2(-2.0, 3.0), c + vec2(5.0, -4.0)], Stroke::new(1.6, super::rgb(green)));
        ui.label(RichText::new(who).size(text::NOTE).color(super::rgb(green)));
        let rows = menu_rows(view, role).into_iter().filter(|r| matches!(r.1, ThreadAction::Delete(_))).collect();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| more_menu(ui, look, rows, out));
    });
    if let Some(first) = view.entries.first() {
        ui.horizontal(|ui| {
            let name = shown_name(&first.author);
            super::avatar(ui, name, &super::account_css(&first.author), SMALL_AVATAR);
            ui.add(egui::Label::new(RichText::new(&first.text).size(text::NOTE).color(look.dim)).truncate());
        });
    }
    ui.horizontal(|ui| {
        let n = view.entries.len().saturating_sub(1);
        if n > 0 {
            ui.label(RichText::new(format!("{n} {}", if n == 1 { "reply" } else { "replies" })).size(text::NOTE).color(look.dim));
        }
        if may(role, Act::Reopen).is_ok() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = link(ui, look, "Re-open");
                out.targets.push(("comment:reopen", r.rect));
                if r.clicked() {
                    out.action = Some(ThreadAction::Reopen);
                }
            });
        }
    });
}

/// A text button in the accent colour ("Re-open", "2 more replies").
fn link(ui: &mut Ui, look: &Look, label: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(label).size(text::NOTE).color(look.accent)).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An entry's text, each "@Name" word as a chip.
fn body(ui: &mut Ui, look: &Look, text_: &str) {
    let mut job = LayoutJob::default();
    let plain = TextFormat { font_id: FontId::proportional(text::BODY), color: look.text, ..Default::default() };
    let chip = TextFormat { background: look.selected, ..plain.clone() };
    for (part, is_chip) in chips(text_) {
        job.append(part, 0.0, if is_chip { chip.clone() } else { plain.clone() });
    }
    ui.add(egui::Label::new(job).wrap().selectable(true));
}

/// `text` cut into runs, each marked whether it is an "@word" chip (an @ at the start or after a space).
pub fn chips(text: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while let Some(at) = text[i..].find('@').map(|a| a + i) {
        let after_space = text[..at].chars().next_back().is_none_or(char::is_whitespace);
        let end = text[at + 1..].find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).map_or(text.len(), |e| at + 1 + e);
        if after_space && end > at + 1 {
            if at > start {
                out.push((&text[start..at], false));
            }
            out.push((&text[at..end], true));
            start = end;
        }
        i = end.max(at + 1);
    }
    if start < text.len() {
        out.push((&text[start..], false));
    }
    out
}
