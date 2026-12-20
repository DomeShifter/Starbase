//! Card 397 slice 1b: the ONE Settings window frame every app uses (mockups 1-2): title, search box
//! and close X on top; a grouped list of sections on the left (this app, every app, other apps),
//! the chosen section on the right with its grey "when does it apply" pill; unsaved count, Cancel
//! and Save at the bottom. 940 px wide, for browsers 1200 px and up (no narrow layout). The rows
//! are drawn by the caller's `body`; this file draws no setting.

use super::{DIALOG_RADIUS, Look, SettingsAct, close_button, primary_button, scrim, search_field, text_button};
use crate::current::{size, space, text};
use crate::settings_catalogue::{self as cat, App, Apply, Body, Group, Where};
use egui::{CornerRadius, Frame, Margin, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

pub const FRAME_WIDTH: f32 = 940.0;
const LIST_WIDTH: f32 = 230.0;

/// What the frame lists: who is looking, where, and what waits for Save.
pub struct FrameCfg<'a> {
    pub here: App,
    pub owner: bool,
    pub on: Where,
    /// Sections the caller draws itself that the catalogue does not hold yet: (id, title), listed
    /// first in "Every app" and shown as "Applies at once".
    pub extras: &'a [(&'static str, &'static str)],
    /// Ids of settings with a choice waiting for Save (a dot beside their section).
    pub pending: &'a [&'static str],
}

/// One line of the left list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: &'static str,
    pub title: &'static str,
    pub group: Group,
    /// The pill under the title; none for sections still drawn by the account part's old code.
    pub apply: Option<Apply>,
    /// The account part's own tab label when it still draws this section.
    pub old: Option<&'static str>,
    pub dot: bool,
}

/// The left list for `cfg`: the catalogue's visible sections (owner and program filters live in
/// `settings_catalogue::visible`, not here) plus the caller's extras.
pub fn entries(cfg: &FrameCfg) -> Vec<Entry> {
    let mut v: Vec<Entry> =
        cfg.extras.iter().map(|(id, title)| Entry { id, title, group: Group::Every, apply: Some(Apply::Instant), old: None, dot: false }).collect();
    for s in cat::visible(cfg.here, cfg.owner, cfg.on) {
        let sec = s.section;
        let (apply, old) = match sec.body {
            Body::Rows => (Some(sec.apply), None),
            Body::Old(label) => (None, Some(label)),
        };
        let dot = sec.settings.iter().any(|x| cfg.pending.contains(&x.id));
        v.push(Entry { id: sec.id, title: sec.title, group: s.group, apply, old, dot });
    }
    v.sort_by_key(|e| e.group);
    v
}

/// What the frame drew this frame.
pub struct FrameOut<R> {
    /// The body's result (none while the search results show).
    pub inner: Option<R>,
    pub act: SettingsAct,
    /// A section clicked in the list or in the search results.
    pub picked: Option<&'static str>,
    pub rect: Rect,
    /// "settings:window|close|cancel|save|search|section:<id>|hit:<id>" and their rects.
    pub targets: Vec<(String, Rect)>,
}

/// The window's height in a browser `screen_h` px tall.
pub fn frame_height(screen_h: f32) -> f32 {
    (screen_h - 120.0).clamp(360.0, 660.0)
}

/// Draws the frame. `current` is the section shown, `search` the box's text (edited in place),
/// `unsaved` the number of choices waiting for Save. `body` draws the current section's rows.
pub fn settings_frame<R>(
    ctx: &egui::Context,
    look: &Look,
    cfg: &FrameCfg,
    current: &str,
    search: &mut String,
    unsaved: usize,
    body: impl FnOnce(&mut Ui, &Entry) -> R,
) -> FrameOut<R> {
    let list = entries(cfg);
    let height = frame_height(ctx.content_rect().height());
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(super::shadow_of(crate::deep_space::shadow::DIALOG));
    let (mut act, mut targets, mut picked, mut inner) = (SettingsAct::default(), Vec::new(), None, None);
    let shown = egui::Modal::new(egui::Id::unique(("starbase_settings", "frame"))).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        let inner_w = FRAME_WIDTH - 2.0 * space::XL;
        ui.set_width(inner_w);
        let top = ui.min_rect().top();
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(LIST_WIDTH + space::XL, size::BUTTON_HEIGHT), |ui| {
                ui.label(RichText::new("Settings").size(text::TITLE).color(look.text));
            });
            let r = ui.allocate_ui(vec2(320.0, size::BUTTON_HEIGHT), |ui| search_field(ui, look, "settings", search, "Search settings")).inner;
            targets.push(("settings:search".to_string(), r.rect));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let x = close_button(ui, look, "Close settings");
                targets.push(("settings:close".to_string(), x.rect));
                act.close |= x.clicked();
            });
        });
        ui.add_space(space::M);
        let footer_h = space::XL + size::BUTTON_HEIGHT;
        let body_h = (height - 2.0 * space::XL - footer_h - (ui.min_rect().bottom() - top)).max(0.0);
        let origin = ui.cursor().min;
        let list_rect = Rect::from_min_size(origin, vec2(LIST_WIDTH, body_h));
        let pane_rect = Rect::from_min_max(pos2(origin.x + LIST_WIDTH + space::XL, origin.y), pos2(origin.x + inner_w, origin.y + body_h));
        ui.painter().vline(origin.x + LIST_WIDTH + space::M, origin.y..=origin.y + body_h, Stroke::new(1.0, look.edge));
        // The left list.
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
        lui.set_clip_rect(list_rect.intersect(ui.clip_rect()));
        let mut last = None;
        for e in &list {
            if last != Some(e.group) {
                let name = match e.group {
                    Group::This => cfg.here_name(),
                    Group::Every => "EVERY APP",
                    Group::Other => "OTHER APPS",
                };
                lui.add_space(space::S);
                lui.label(RichText::new(name).size(text::CAPS).color(look.dim));
                last = Some(e.group);
            }
            let (rect, r) = lui.allocate_exact_size(vec2(LIST_WIDTH - space::S, size::BUTTON_HEIGHT), Sense::click());
            let on = e.id == current && search.trim().is_empty();
            if on {
                lui.painter().rect_filled(rect, 18.0, look.selected);
            } else if r.hovered() {
                lui.painter().rect_filled(rect, 18.0, look.hover);
            }
            let colour = if on { look.accent } else { look.text };
            lui.painter().text(
                rect.left_center() + vec2(space::L, 0.0),
                egui::Align2::LEFT_CENTER,
                e.title,
                egui::FontId::proportional(text::BODY),
                colour,
            );
            if e.dot {
                lui.painter().circle_filled(rect.right_center() - vec2(space::L, 0.0), 4.0, look.accent);
            }
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, e.title));
            targets.push((format!("settings:section:{}", e.id), rect));
            if r.clicked() {
                picked = Some(e.id);
            }
        }
        // The right pane: the search results, or the chosen section.
        let mut pui = ui.new_child(egui::UiBuilder::new().max_rect(pane_rect));
        pui.set_clip_rect(pane_rect.intersect(ui.clip_rect()));
        let q = search.trim().to_string();
        if !q.is_empty() {
            let hits = cat::search(cfg.here, cfg.owner, cfg.on, &q);
            if hits.is_empty() {
                pui.label(RichText::new(format!("Nothing in Settings matches \"{q}\".")).size(text::BODY).color(look.dim));
            }
            for (sec, s) in hits {
                let (rect, r) = pui.allocate_exact_size(vec2(pane_rect.width(), 2.0 * size::BUTTON_HEIGHT - space::S), Sense::click());
                if r.hovered() {
                    pui.painter().rect_filled(rect, 8.0, look.hover);
                }
                pui.painter().text(
                    rect.left_top() + vec2(space::S, space::XS),
                    egui::Align2::LEFT_TOP,
                    s.label,
                    egui::FontId::proportional(text::BODY),
                    look.text,
                );
                pui.painter().text(
                    rect.left_bottom() + vec2(space::S, -space::XS),
                    egui::Align2::LEFT_BOTTOM,
                    sec.title,
                    egui::FontId::proportional(text::NOTE),
                    look.dim,
                );
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, s.label));
                targets.push((format!("settings:hit:{}", s.id), rect));
                if r.clicked() {
                    picked = Some(sec.id);
                }
            }
        } else if let Some(e) = list.iter().find(|e| e.id == current) {
            pui.label(RichText::new(e.title).size(text::TITLE - 2.0).color(look.text));
            if let Some(a) = e.apply {
                pui.add_space(space::XS);
                pui.label(RichText::new(format!(" {} ", a.pill())).size(text::CAPS).color(look.dim).background_color(look.card));
            }
            pui.add_space(space::M);
            inner = Some(body(&mut pui, e));
        }
        ui.advance_cursor_after_rect(Rect::from_min_size(origin, vec2(inner_w, body_h)));
        let line_y = ui.min_rect().bottom() + space::S;
        let r = ui.min_rect();
        ui.painter().hline((r.left() - space::XL)..=(r.right() + space::XL), line_y, Stroke::new(1.0, look.edge));
        ui.add_space(space::XL - space::S);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let save = ui.add(primary_button(look, "Save"));
            let cancel = ui.add(text_button(look, "Cancel"));
            targets.push(("settings:cancel".to_string(), cancel.rect));
            targets.push(("settings:save".to_string(), save.rect));
            act.cancel = cancel.clicked();
            act.save = save.clicked();
            if unsaved > 0 {
                let n = if unsaved == 1 { "1 change waiting for Save".to_string() } else { format!("{unsaved} changes waiting for Save") };
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(n).size(text::BODY).color(look.dim));
                });
            }
        });
    });
    if shown.should_close() {
        act.close = true;
    }
    let rect = shown.response.rect;
    targets.push(("settings:window".to_string(), rect));
    FrameOut { inner, act, picked, rect, targets }
}

impl FrameCfg<'_> {
    fn here_name(&self) -> &'static str {
        match self.here {
            App::Sheets => "SHEETS",
            App::Docs => "DOCS",
            App::Slides => "SLIDES",
            App::Photos => "PHOTOS",
            App::Drive => "DRIVE",
        }
    }
}

#[cfg(test)]
#[path = "settings_frame_tests.rs"]
mod tests;
