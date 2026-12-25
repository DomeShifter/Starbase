//! Card 397 slice 1b: the ONE Settings window frame every app uses (mockups 1-2): title, search box
//! and close X on top; a grouped list of sections on the left (this app, every app, other apps),
//! the chosen section on the right with its grey "when does it apply" pill (its body scrolls when it
//! is too long); unsaved count, Cancel and Save at the bottom. 940 px wide, for browsers 1200 px and
//! up (no narrow layout). The rows are drawn by the caller's `body`; this file draws no setting.
//! Every measure is mockup 1's, from the window's top left corner.

use super::{DIALOG_RADIUS, Look, SettingsAct, close_button, primary_button, rgb, scrim, search_field_painted, text_button};
use crate::current::{size, space, text};
use crate::settings_catalogue::{self as cat, App, Apply, Body, Group, Where};
use egui::{Align, Align2, CornerRadius, FontId, Frame, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

pub const FRAME_WIDTH: f32 = 940.0;
/// The left list, up to the dividing line; the search box starts here too.
pub const LIST_WIDTH: f32 = 230.0;
/// The title row, down to the line under it.
const HEAD: f32 = 70.0;
/// Cancel and Save, up to the line above them.
const FOOT: f32 = 68.0;
/// From the dividing line to the section's title and rows, and how wide those are.
pub const PANE_INSET: f32 = 28.0;
pub const PANE_WIDTH: f32 = 646.0;
/// One section's line in the left list, and its fill when it is the chosen one.
const LIST_ROW: f32 = 36.0;
const LIST_FILL: f32 = 34.0;

/// What the frame lists: who is looking, where, and what waits for Save.
pub struct FrameCfg<'a> {
    pub here: App,
    pub owner: bool,
    pub on: Where,
    /// Sections the caller draws itself that the catalogue does not hold yet, in "Every app" and
    /// shown as "Applies at once".
    pub extras: &'a [Extra],
    /// Ids of settings with a choice waiting for Save (a dot beside their section).
    pub pending: &'a [&'static str],
}

/// A section the catalogue does not hold yet ([`FrameCfg::extras`]).
#[derive(Clone, Copy, Debug)]
pub struct Extra {
    pub id: &'static str,
    pub title: &'static str,
    /// The section it is listed under; first in "Every app" when that one is not shown.
    pub after: &'static str,
    /// What the search box finds it by (any case).
    pub words: &'static [&'static str],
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
    let mut v: Vec<Entry> = Vec::new();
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
    for x in cfg.extras {
        let first = v.partition_point(|e| e.group < Group::Every);
        let at = v.iter().position(|e| e.id == x.after).map_or(first, |i| i + 1);
        v.insert(at, Entry { id: x.id, title: x.title, group: Group::Every, apply: Some(Apply::Instant), old: None, dot: false });
    }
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
    /// The setting clicked in the search results (`picked` is its section): hand it to
    /// `SettingsState::scroll_to`.
    pub hit: Option<&'static str>,
    /// "settings:window|scroll|close|cancel|save|search|section:<id>|hit:<id>" and their rects.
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
    let ds = if look.dialog == Look::DARK.dialog { crate::deep_space::DARK } else { crate::deep_space::LIGHT };
    let line = Stroke::new(1.0, rgb(ds.line));
    let frame =
        Frame::new().fill(look.dialog).corner_radius(CornerRadius::same(DIALOG_RADIUS)).shadow(super::shadow_of(crate::deep_space::shadow::DIALOG));
    let (mut act, mut targets, mut picked, mut hit, mut inner) = (SettingsAct::default(), Vec::new(), None, None, None);
    let shown = egui::Modal::new(egui::Id::unique(("starbase_settings", "frame"))).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        let (win, _) = ui.allocate_exact_size(vec2(FRAME_WIDTH, height), Sense::hover());
        let part = |ui: &mut Ui, name: &str, r: Rect, layout: Layout| ui.new_child(UiBuilder::new().id_salt(name).max_rect(r).layout(layout));
        let (left, top) = (win.left(), win.top());
        let (body_top, body_end, split) = (top + HEAD, win.bottom() - FOOT, left + LIST_WIDTH);
        ui.painter().hline(win.x_range(), body_top, line);
        ui.painter().hline(win.x_range(), body_end, line);
        ui.painter().vline(split, body_top..=body_end, line);

        // The title row.
        let title = Rect::from_min_size(pos2(left + space::XL, top + 15.0), vec2(LIST_WIDTH - space::XL, size::BUTTON_HEIGHT));
        part(ui, "title", title, Layout::left_to_right(Align::Center)).label(RichText::new("Settings").size(text::TITLE).color(look.text));
        // The house field draws its 1 px outline outside its height.
        let search_box = Rect::from_center_size(pos2(split + 160.0, top + 36.0), vec2(320.0, size::FIELD_HEIGHT + 2.0));
        let mut sui = part(ui, "search", search_box, Layout::top_down(Align::Min));
        // The icon and the words are centred in the whole height of the box.
        sui.spacing_mut().interact_size.y = size::FIELD_HEIGHT - 2.0 * space::XS;
        search_field_painted(&mut sui, look, "settings", search, "Search settings", super::view_bar::search_icon);
        targets.push(("settings:search".to_string(), sui.min_rect()));
        let corner = Rect::from_center_size(pos2(win.right() - 32.0, top + 36.0), vec2(super::ROUND_BUTTON, super::ROUND_BUTTON));
        let x = close_button(&mut part(ui, "close", corner, Layout::top_down(Align::Min)), look, "Close settings");
        targets.push(("settings:close".to_string(), x.rect));
        act.close |= x.clicked();

        // The left list.
        let list_rect = Rect::from_min_max(pos2(left, body_top), pos2(split, body_end));
        let mut lui = part(ui, "list", list_rect, Layout::top_down(Align::Min));
        lui.set_clip_rect(list_rect.intersect(ui.clip_rect()));
        let medium = |size: f32| crate::header::bold(ctx, size);
        let mut last = None;
        let mut y = body_top + space::M;
        for e in &list {
            if last != Some(e.group) {
                let name = match e.group {
                    Group::This => cfg.here_name(),
                    Group::Every => "EVERY APP",
                    Group::Other => "OTHER APPS",
                };
                if last.is_some() {
                    y += space::S;
                }
                let r = Rect::from_min_size(pos2(left + space::L, y + space::XS), vec2(LIST_WIDTH - 2.0 * space::L, space::L));
                lui.put(r, |ui: &mut Ui| {
                    ui.with_layout(Layout::left_to_right(Align::Min), |ui| ui.label(RichText::new(name).font(medium(text::CAPS)).color(look.dim)))
                        .inner
                });
                y += space::XL;
                last = Some(e.group);
            }
            let rect = Rect::from_min_size(pos2(left + space::S, y), vec2(LIST_WIDTH - 2.0 * space::S, LIST_FILL));
            y += LIST_ROW;
            let r = lui.allocate_rect(rect, Sense::click());
            let on = e.id == current && search.trim().is_empty();
            if on {
                lui.painter().rect_filled(rect, LIST_FILL / 2.0, rgb(ds.sel));
            } else if r.hovered() {
                lui.painter().rect_filled(rect, LIST_FILL / 2.0, look.hover);
            }
            let (font, colour) = if on { (medium(text::BODY), rgb(ds.sel_text)) } else { (FontId::proportional(text::BODY), look.text) };
            // Another app's section says so with a small arrow.
            let words = if e.group == Group::Other { format!("{} \u{203a}", e.title) } else { e.title.to_string() };
            lui.painter().text(rect.left_center() + vec2(space::L, 0.0), Align2::LEFT_CENTER, words, font, colour);
            if e.dot {
                lui.painter().circle_filled(rect.right_center() - vec2(18.0, 0.0), 4.0, look.accent);
            }
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, e.title));
            targets.push((format!("settings:section:{}", e.id), rect));
            if r.clicked() {
                picked = Some(e.id);
            }
        }

        // The right pane: the search results, or the chosen section. The scroll bar, when there is
        // one, stands in the room right of the rows, so they are the same width with and without it.
        let pane = Rect::from_min_max(pos2(split + PANE_INSET, body_top), pos2(split + PANE_INSET + PANE_WIDTH + space::XL, body_end));
        let mut pui = part(ui, "pane", pane, Layout::top_down(Align::Min));
        pui.set_clip_rect(pane.expand2(vec2(space::XS, 0.0)).intersect(ui.clip_rect()));
        pui.spacing_mut().item_spacing.y = 0.0;
        let q = search.trim().to_string();
        let entry = list.iter().find(|e| e.id == current).filter(|_| q.is_empty());
        pui.add_space(21.0);
        if let Some(e) = entry {
            pui.label(RichText::new(e.title).size(text::FOLDER_TITLE).color(look.text));
            if let Some(a) = e.apply {
                pui.add_space(10.0);
                super::pill(&mut pui, look, a.pill());
            }
            pui.add_space(10.0);
        }
        let area = egui::ScrollArea::vertical()
            .id_salt(("settings-pane", current, q.is_empty()))
            .max_height(pui.available_height())
            .auto_shrink([false, true]);
        let scrolled = super::dialog_scroll(&mut pui, area, |ui| {
            ui.set_width(PANE_WIDTH);
            if let Some(e) = entry {
                ui.spacing_mut().item_spacing.y = space::S;
                inner = Some(body(ui, e));
                return;
            }
            if q.is_empty() {
                return;
            }
            let hits = cat::search(cfg.here, cfg.owner, cfg.on, &q);
            // (section, setting if one, its words, the line under them)
            let small = q.to_lowercase();
            let extras = cfg.extras.iter().filter(|x| x.words.iter().any(|w| w.contains(&small)));
            let rows: Vec<(&'static str, Option<&'static str>, &str, &str)> = extras
                .map(|x| (x.id, None, x.title, "Every app"))
                .chain(hits.iter().map(|(sec, s)| (sec.id, Some(s.id), s.label, sec.title)))
                .collect();
            if rows.is_empty() {
                ui.label(RichText::new(format!("Nothing in Settings matches \"{q}\".")).size(text::BODY).color(look.dim));
            }
            for (section, setting, name, under) in rows {
                let (rect, r) = ui.allocate_exact_size(vec2(PANE_WIDTH, 2.0 * size::BUTTON_HEIGHT - space::S), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect, 8.0, look.hover);
                }
                let at = |c: egui::Pos2, dy: f32| c + vec2(space::S, dy);
                ui.painter().text(at(rect.left_top(), space::S), Align2::LEFT_TOP, name, medium(text::LABEL), look.text);
                ui.painter().text(at(rect.left_bottom(), -space::S), Align2::LEFT_BOTTOM, under, FontId::proportional(text::NOTE), look.dim);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                targets.push((format!("settings:hit:{}", setting.unwrap_or(section)), rect));
                if r.clicked() {
                    (picked, hit) = (Some(section), setting);
                }
            }
        });
        targets.push(("settings:scroll".to_string(), scrolled.inner_rect));

        // Cancel and Save.
        let foot = Rect::from_min_max(pos2(left + space::XL, body_end), pos2(win.right() - space::XL, win.bottom()));
        let mut fui = part(ui, "foot", foot, Layout::right_to_left(Align::Center));
        fui.spacing_mut().item_spacing.x = space::S;
        let save = fui.add(primary_button(look, "Save"));
        let cancel = fui.add(text_button(look, "Cancel"));
        targets.push(("settings:cancel".to_string(), cancel.rect));
        targets.push(("settings:save".to_string(), save.rect));
        act.cancel = cancel.clicked();
        act.save = save.clicked();
        if unsaved > 0 {
            let n = if unsaved == 1 { "1 change waiting for Save".to_string() } else { format!("{unsaved} changes waiting for Save") };
            fui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new(n).size(text::BODY).color(look.dim));
            });
        }
    });
    if shown.should_close() {
        act.close = true;
    }
    let rect = shown.response.rect;
    targets.push(("settings:window".to_string(), rect));
    FrameOut { inner, act, picked, hit, rect, targets }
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
