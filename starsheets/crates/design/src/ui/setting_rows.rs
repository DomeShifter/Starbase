//! Card 397 slice 1c: the rows of the ONE Settings window, for every app. A section's rows are
//! drawn from the catalogue's [`Setting`] data: the label and the one plain sentence come from the
//! data, the app only supplies the control (what it reads and writes). Also the house switch, the
//! label-and-hint row it sits in, and the pill under a section's title.

use super::Look;
use crate::current::{space, text};
use crate::settings_catalogue::{Control, Section, Setting, Where};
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

/// One setting: its label on the left with a grey hint below, `control` on the right.
pub fn setting_row<R>(ui: &mut Ui, look: &Look, label: &str, hint: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out = None;
    egui::containers::Sides::new().shrink_left().show(
        ui,
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = space::XS;
                ui.label(RichText::new(label).size(text::LABEL).strong().color(look.text));
                if !hint.is_empty() {
                    ui.label(RichText::new(hint).size(text::NOTE).color(look.dim));
                }
            });
        },
        |ui| out = Some(control(ui)),
    );
    out.expect("the control was drawn")
}

/// The small outlined pill under a section's title ("Applies at once").
pub fn pill(ui: &mut Ui, look: &Look, words: &str) -> Response {
    Frame::NONE
        .stroke(Stroke::new(1.0, look.edge))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 1))
        .show(ui, |ui| ui.label(RichText::new(words).size(text::CAPS).color(look.dim)))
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
/// the catalogue, `control` for the control. Returns each row's id and rectangle (the app turns
/// them into `settings:row:<id>` test-hook targets).
pub fn section_rows(
    ui: &mut Ui,
    look: &Look,
    sec: &Section,
    owner: bool,
    on: Where,
    mut control: impl FnMut(&mut Ui, &Setting),
) -> Vec<(&'static str, Rect)> {
    let mut rows = Vec::new();
    if let Some(n) = sec.note {
        ui.label(RichText::new(n).size(text::NOTE).color(look.dim));
        ui.add_space(space::L);
    }
    for s in shown_settings(sec, owner, on) {
        let top = ui.cursor().min;
        if sits_beside(s.control) {
            setting_row(ui, look, s.label, s.sentence, |ui| control(ui, s));
        } else {
            ui.label(RichText::new(s.label).size(text::LABEL).strong().color(look.text));
            ui.add_space(space::XS);
            ui.label(RichText::new(s.sentence).size(text::NOTE).color(look.dim));
            ui.add_space(space::XS);
            control(ui, s);
        }
        rows.push((s.id, Rect::from_min_max(top, egui::pos2(top.x + ui.available_width(), ui.cursor().min.y))));
        ui.add_space(space::L);
    }
    rows
}

#[cfg(test)]
#[path = "setting_rows_tests.rs"]
mod tests;
