//! Card 397 slice 1c: the rows of the ONE Settings window, for every app. A section's rows are
//! drawn from the catalogue's [`Setting`] data: the label and the one plain sentence come from the
//! data, the app only supplies the control (what it reads and writes). Also the house switch, the
//! label-and-hint row it sits in, and the pill under a section's title.

use super::Look;
use crate::current::size::BUTTON_HEIGHT;
use crate::current::{space, text};
use crate::settings_catalogue::{Control, Section, Setting, Where, with_state};
use egui::{CornerRadius, Frame, Margin, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

/// An on/off switch (a pill with a knob); `name` is what a screen reader says. `on` flips on a
/// click and the response reports `changed`.
pub fn switch(ui: &mut Ui, look: &Look, on: &mut bool, name: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let enabled = ui.is_enabled();
    let how = if *on { 1.0 } else { 0.0 };
    let off_fill = if ui.visuals().dark_mode { egui::Color32::from_gray(70) } else { egui::Color32::from_gray(190) };
    let fill = off_fill.lerp_to_gamma(look.accent, how);
    let fill = if enabled { fill } else { fill.gamma_multiply(0.5) };
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, radius, fill);
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), radius - 3.0, egui::Color32::WHITE);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, name));
    r
}

/// Between a setting's label and its sentence.
const LINE_GAP: f32 = 5.0;
/// Between one setting's row and the next.
const ROW_GAP: f32 = 30.0;

/// One setting: its label on the left with a grey hint below, `control` on the right.
pub fn setting_row<R>(ui: &mut Ui, look: &Look, label: &str, hint: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out = None;
    egui::containers::Sides::new().shrink_left().show(
        ui,
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = LINE_GAP;
                let font = crate::header::bold(ui.ctx(), text::LABEL);
                ui.label(RichText::new(label).font(font).color(look.text));
                if !hint.is_empty() {
                    ui.label(RichText::new(hint).size(text::NOTE).color(look.dim));
                }
            });
        },
        |ui| out = Some(control(ui)),
    );
    out.expect("the control was drawn")
}

/// One line without a hint: its label on the left, level with the middle of the `control` on the right.
pub fn setting_line<R>(ui: &mut Ui, look: &Look, label: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out = None;
    let bold = RichText::new(label).font(crate::header::bold(ui.ctx(), text::LABEL)).color(look.text);
    let sides = egui::containers::Sides::new().shrink_left().height(BUTTON_HEIGHT);
    sides.show(ui, |ui| ui.label(bold), |ui| out = Some(control(ui)));
    out.expect("the control was drawn")
}

/// The small outlined pill under a section's title ("Applies at once").
pub fn pill(ui: &mut Ui, look: &Look, words: &str) -> Response {
    Frame::NONE
        .stroke(Stroke::new(1.0, look.edge))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(words).font(crate::header::bold(ui.ctx(), text::CAPS)).color(look.dim)))
        .response
}

/// Whether a control sits at the right of its label (switches, buttons) or under it, full width
/// (lists, colours).
pub fn sits_beside(c: Control) -> bool {
    matches!(c, Control::Tick | Control::TickOff | Control::Button)
}

/// The settings of `sec` this person sees in program `on` (the same filter as the left list).
pub fn shown_settings(sec: &Section, owner: bool, on: Where) -> impl Iterator<Item = &Setting> {
    sec.settings.iter().filter(move |s| s.on.shows_on(on)).filter(move |s| owner || !s.owner_only)
}

/// Draws the section's note and then every setting's row from the data: label and sentence from
/// the catalogue, `control` for the control. Neighbours that name the same
/// [`SharedRow`](crate::settings_catalogue::SharedRow) sit side by side in equal columns under its
/// label and sentence. A setting picked in the search results is scrolled into view. Returns each
/// setting's id and rectangle (the app turns them into `settings:row:<id>` test-hook targets).
pub fn section_rows(
    ui: &mut Ui,
    look: &Look,
    sec: &Section,
    owner: bool,
    on: Where,
    mut control: impl FnMut(&mut Ui, &Setting),
) -> Vec<(&'static str, Rect)> {
    let mut rows = Vec::new();
    let usual = ui.spacing().item_spacing;
    // The rows are spaced here, by the mockup's measures; a control keeps the caller's spacing.
    let mut control = |ui: &mut Ui, s: &Setting| {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = usual;
            control(ui, s);
        });
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if let Some(n) = sec.note {
            ui.label(RichText::new(n).size(text::NOTE).color(look.dim));
            ui.add_space(space::L + space::XS);
        } else {
            ui.add_space(space::L);
        }
        let shown: Vec<&Setting> = shown_settings(sec, owner, on).collect();
        for line in shown.chunk_by(|a, b| a.row.is_some() && a.row == b.row) {
            let s = line[0];
            let top = ui.cursor().min;
            if let Some(shared) = s.row {
                setting_row(ui, look, shared.label, shared.sentence, |_| ());
                ui.add_space(space::S);
                columns(ui, look, line, &mut control, &mut rows);
                ui.add_space(space::XS);
            } else {
                if s.control == Control::Group {
                    control(ui, s);
                } else if sits_beside(s.control) {
                    setting_row(ui, look, s.label, s.sentence, |ui| control(ui, s));
                } else {
                    // The same gap between label and sentence as in a row with its control beside it.
                    setting_row(ui, look, s.label, s.sentence, |_| ());
                    ui.add_space(space::S);
                    control(ui, s);
                }
                rows.push((s.id, Rect::from_min_max(top, egui::pos2(top.x + ui.available_width(), ui.cursor().min.y))));
            }
            ui.add_space(ROW_GAP);
        }
    });
    let wanted = with_state(ui.ctx(), |s| s.scroll_to);
    if let Some((_, r)) = rows.iter().find(|(id, _)| Some(*id) == wanted) {
        // A row higher than what is shown would have its label above the edge.
        let fits = r.height() < ui.clip_rect().height();
        ui.scroll_to_rect(*r, Some(if fits { egui::Align::Center } else { egui::Align::Min }));
        with_state(ui.ctx(), |s| s.scroll_to = None);
    }
    rows
}

/// The settings of one shared row, side by side in equal columns: each one's label above its control.
fn columns(ui: &mut Ui, look: &Look, line: &[&Setting], control: &mut impl FnMut(&mut Ui, &Setting), rows: &mut Vec<(&'static str, Rect)>) {
    let n = line.len() as f32;
    let (top, room) = (ui.cursor().min, ui.available_width());
    let w = (room - space::S * (n - 1.0)) / n;
    let mut bottom = top.y;
    for (i, s) in line.iter().enumerate() {
        let x = top.x + i as f32 * (w + space::S);
        let place = Rect::from_min_max(egui::pos2(x, top.y), egui::pos2(x + w, ui.max_rect().bottom().max(top.y)));
        let mut col = ui.new_child(egui::UiBuilder::new().id_salt(s.id).max_rect(place).layout(egui::Layout::top_down(egui::Align::Min)));
        let font = crate::header::bold(col.ctx(), text::NOTE);
        col.label(RichText::new(s.label).font(font).color(look.text));
        col.add_space(LINE_GAP);
        control(&mut col, s);
        bottom = bottom.max(col.min_rect().bottom());
        rows.push((s.id, Rect::from_min_max(place.min, egui::pos2(x + w, col.min_rect().bottom()))));
    }
    ui.advance_cursor_after_rect(Rect::from_min_max(top, egui::pos2(top.x + room, bottom)));
}

#[cfg(test)]
#[path = "setting_rows_tests.rs"]
mod tests;
