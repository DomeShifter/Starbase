//! The folder picker dialog (shared parts F), as in the approved mockup: "Move "Name"" with ✕, a
//! "Now in: …" line, a search box, a back arrow with the name of the folder being looked at, its
//! folders (the one the item sits in greyed, marked "Current location"; the others with a ›),
//! then "+ New folder" at the left and Cancel / the main button ("Move here") at the right.
//! It draws what it is given and reports clicks as [`PickAction`]s: the caller does the browsing.

use super::{DIALOG_RADIUS, Look, primary_button, secondary_button};
use crate::current::{space, text};
use egui::{Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Ui, vec2};

/// One row of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct PickRow {
    pub name: String,
    /// The place the item is in now: greyed, "Current location", no ›.
    pub current: bool,
    /// Why it can't be used ("You can only view this folder"): greyed with the reason at the right
    /// (card 310). You can still go inside it.
    pub blocked: Option<String>,
    /// The folder just made with "+ New folder": picked (filled like a chosen row), Move here goes into it.
    pub picked: bool,
}

/// What to show.
pub struct PickView<'a> {
    /// `Move "Household budget 2027"`.
    pub title: &'a str,
    /// "My Drive › Budgets" (shown after "Now in: ").
    pub now_in: &'a str,
    /// The folder being looked at, with the way to it ("My files › Holiday › 2025"). Too long for the
    /// window, it is cut at the front ([`way_that_fits`]).
    pub here: &'a str,
    /// Show the back arrow.
    pub can_back: bool,
    pub rows: &'a [PickRow],
    pub loading: bool,
    /// The main button's words ("Move here") and whether it works (not in the current location).
    pub main: &'a str,
    pub main_on: bool,
    /// Offer "+ New folder".
    pub new_folder: bool,
    /// The folders could not be loaded: the list says so with "Try again" (never an empty list).
    pub error: Option<&'a str>,
    /// What to know about the folder the main button would use, above the buttons (card 586).
    pub note: Option<&'a str>,
}

/// What was done this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum PickAction {
    Back,
    /// Go inside the row with this index (in `PickView::rows`, whatever the search shows).
    Enter(usize),
    Main,
    NewFolder,
    Cancel,
    /// "Try again" after the folders could not be loaded.
    Retry,
}

pub struct PickOut {
    pub actions: Vec<PickAction>,
    /// The names showing after the search.
    pub shown: Vec<String>,
    pub targets: Vec<(String, egui::Rect)>,
}

const WIDTH: f32 = 480.0;
const ROW: f32 = 48.0;

/// The rows whose names contain `search` (any case), with their index in `rows`.
pub fn filter_rows<'a>(rows: &'a [PickRow], search: &str) -> Vec<(usize, &'a PickRow)> {
    let q = search.trim().to_lowercase();
    rows.iter().enumerate().filter(|(_, r)| q.is_empty() || r.name.to_lowercase().contains(&q)).collect()
}

/// As much of the way `here` as fits: the folders at the front go first, so the folder being looked at (the last
/// name) always shows; too long by itself, that name is cut in the middle.
pub fn way_that_fits(here: &str, fits: impl Fn(&str) -> bool) -> String {
    const STEP: &str = " \u{203a} ";
    if fits(here) {
        return here.to_string();
    }
    let parts: Vec<&str> = here.split(STEP).collect();
    let shorter = (1..parts.len()).map(|n| format!("\u{2026}{STEP}{}", parts[n..].join(STEP))).find(|w| fits(w));
    shorter.unwrap_or_else(|| crate::headerfit::middle_truncate(parts.last().copied().unwrap_or(here), fits))
}

/// Draws the picker. `search` is the box's text (kept by the caller). `icon(name, colour)` gives
/// "folder", "chevron_right", "arrow_back", "close" and "search".
pub fn folder_picker(
    ctx: &egui::Context,
    look: &Look,
    search: &mut String,
    view: &PickView<'_>,
    icon: &dyn Fn(&str, Color32) -> Option<egui::Image<'static>>,
) -> PickOut {
    let mut out = PickOut { actions: Vec::new(), shown: Vec::new(), targets: Vec::new() };
    let width = (ctx.content_rect().width() - 32.0).min(WIDTH);
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
    let shown = egui::Modal::new(egui::Id::unique("starbase_folder_picker")).frame(frame).backdrop_color(super::scrim()).show(ctx, |ui| {
        ui.set_width(width - 2.0 * space::XL);
        let note_id = egui::Id::unique("starbase_folder_picker_note");
        let top = ui.cursor().min;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let (rect, r) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                if let Some(img) = icon("close", look.dim) {
                    img.paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0)));
                }
                out.targets.push(("picker:close-x".into(), rect));
                if r.clicked() {
                    out.actions.push(PickAction::Cancel);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.add(egui::Label::new(RichText::new(view.title).size(text::TITLE).color(look.text)).truncate());
                });
            });
        });
        ui.label(RichText::new(format!("Now in: {}", view.now_in)).size(text::BODY).color(look.dim));
        ui.add_space(space::M);
        let s = super::search_field_icon_filled(ui, look, "picker", search, "Search folders", icon("search", look.dim));
        out.targets.push(("picker:search".into(), s.rect));
        ui.add_space(space::M);
        // The back arrow and where we are.
        ui.horizontal(|ui| {
            let (rect, r) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::click());
            if view.can_back {
                if let Some(img) = icon("arrow_back", look.text) {
                    img.paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0)));
                }
                out.targets.push(("picker:back".into(), rect));
                if r.clicked() {
                    out.actions.push(PickAction::Back);
                }
            }
            let room = ui.available_width() - 1.0;
            let wide = |w: &str| ui.painter().layout_no_wrap(w.to_string(), FontId::proportional(text::BODY), look.text).size().x;
            let way = way_that_fits(view.here, |w| wide(w) <= room);
            let cut = way != view.here;
            let r = ui.add(egui::Label::new(RichText::new(way).size(text::BODY).strong().color(look.text)).truncate());
            out.targets.push(("picker:here".into(), r.rect));
            if cut {
                r.on_hover_text(view.here);
            }
        });
        ui.add_space(space::XS);
        // The note takes its room from the list, so the window keeps its size when it comes and goes.
        let note_h = if view.note.is_some() { ui.data(|d| d.get_temp(note_id)).unwrap_or(ROW) + space::S } else { 0.0 };
        let height = (ctx.content_rect().height() - 360.0).clamp(96.0, ROW * 6.0) - note_h;
        let list_top = ui.cursor().min;
        super::window_scroll("picker_list", height).auto_shrink([false, false]).show(ui, |ui| {
            if let Some(err) = view.error {
                ui.add_space(space::L);
                ui.vertical_centered(|ui| {
                    super::sentence(ui, look, err);
                    let again = ui.add(secondary_button(look, "Try again"));
                    out.targets.push(("picker:retry".into(), again.rect));
                    if again.clicked() {
                        out.actions.push(PickAction::Retry);
                    }
                });
                return;
            }
            if view.loading {
                ui.add_space(space::L);
                ui.vertical_centered(|ui| ui.label(RichText::new("Loading folders…").size(text::BODY).color(look.dim)));
                return;
            }
            let rows = filter_rows(view.rows, search);
            out.shown = rows.iter().map(|(_, r)| r.name.clone()).collect();
            if rows.is_empty() {
                ui.add_space(space::L);
                let msg = if view.rows.is_empty() { "No folders in here." } else { "No folder matches." };
                ui.vertical_centered(|ui| ui.label(RichText::new(msg).size(text::BODY).color(look.dim)));
            }
            for (i, row) in rows {
                row_ui(ui, look, icon, i, row, &mut out);
            }
        });
        out.targets.push(("picker:list".into(), egui::Rect::from_min_size(list_top, vec2(ui.available_width(), height))));
        if let Some(r) = view.note.and_then(|n| {
            ui.add_space(space::S);
            super::inline_message(ui, look, super::MessageTone::Warning, n)
        }) {
            ui.data_mut(|d| d.insert_temp(note_id, r.rect.height()));
            out.targets.push(("picker:note".into(), r.rect));
        }
        ui.add_space(space::S);
        ui.separator();
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            if view.new_folder {
                let b = ui.add(egui::Button::new(RichText::new("+ New folder").size(text::BODY).color(look.accent)).frame(false));
                out.targets.push(("picker:new-folder".into(), b.rect));
                if b.clicked() {
                    out.actions.push(PickAction::NewFolder);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                let main = ui.add_enabled(view.main_on && !view.loading && view.error.is_none(), primary_button(look, view.main));
                out.targets.push(("picker:main".into(), main.rect));
                if main.clicked() {
                    out.actions.push(PickAction::Main);
                }
                let cancel = ui.add(secondary_button(look, "Cancel"));
                out.targets.push(("picker:cancel".into(), cancel.rect));
                if cancel.clicked() {
                    out.actions.push(PickAction::Cancel);
                }
            });
        });
        out.targets.push(("picker:dialog".into(), egui::Rect::from_min_max(top, ui.min_rect().max)));
    });
    if shown.should_close() {
        out.actions.push(PickAction::Cancel);
    }
    out
}

fn row_ui(ui: &mut Ui, look: &Look, icon: &dyn Fn(&str, Color32) -> Option<egui::Image<'static>>, i: usize, row: &PickRow, out: &mut PickOut) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let p = ui.painter_at(rect);
    if r.hovered() || row.picked {
        p.rect_filled(rect, CornerRadius::same(8), look.selected);
    }
    let grey = row.current || row.blocked.is_some();
    let ink = if grey { look.dim.gamma_multiply(0.8) } else { look.text };
    if let Some(img) = icon("folder", if grey { ink } else { look.dim }) {
        img.paint_at(ui, egui::Rect::from_center_size(rect.left_center() + vec2(space::L + 10.0, 0.0), vec2(22.0, 22.0)));
    }
    p.text(rect.left_center() + vec2(space::L + 22.0 + space::M, 0.0), Align2::LEFT_CENTER, &row.name, FontId::proportional(text::BODY), ink);
    // The row reads as its name (tests and screen readers find it by label).
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &row.name));
    let note = if row.current { Some("Current location") } else { row.blocked.as_deref() };
    if let Some(note) = note {
        // A real label (not paint) so the reason can be found by its words; it takes no clicks.
        let at = egui::Rect::from_min_max(rect.center_top(), rect.right_bottom() - vec2(space::L, 0.0));
        let words = egui::Label::new(RichText::new(note).size(text::NOTE).color(look.dim)).selectable(false).truncate();
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.scope_builder(egui::UiBuilder::new().max_rect(at).layout(layout), |ui| ui.add(words));
    }
    if !row.current
        && let Some(img) = icon("chevron_right", look.dim)
    {
        let at = if row.blocked.is_some() { rect.right_center() - vec2(4.0, 0.0) } else { rect.right_center() - vec2(space::L + 8.0, 0.0) };
        img.paint_at(ui, egui::Rect::from_center_size(at, vec2(20.0, 20.0)));
    }
    out.targets.push((format!("picker:row:{}", row.name), rect));
    if r.clicked() {
        out.actions.push(PickAction::Enter(i));
    }
}
