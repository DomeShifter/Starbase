//! The Custom colour window: a colour mixed freely, over the window that asked for it. One for every
//! app (Docs' Borders and shading, and the page colour in Settings).

use super::{Look, dialog_footer, pick_dialog, shared_style};
use egui::{Color32, Rect};

pub struct CustomColourOut {
    /// `Some(true)`: Choose (or Enter); `Some(false)`: Cancel, the X, Escape or a click beside it.
    pub done: Option<bool>,
    pub cancel: Rect,
    pub choose: Rect,
}

/// Draws the window for the colour `c`, which follows what is picked in it.
pub fn custom_colour(ctx: &egui::Context, look: &Look, id: &str, c: &mut Color32) -> CustomColourOut {
    let out = pick_dialog(ctx, look, id, 280.0, "Custom colour", "", |ui| {
        // egui's own control, in egui's own letters: ours have no sign for its Copy button.
        ui.scope(|ui| {
            ui.reset_style();
            egui::widgets::color_picker::color_picker_color32(ui, c, egui::widgets::color_picker::Alpha::Opaque);
        });
        shared_style(ui);
        dialog_footer(ui, look, &["Cancel", "Choose"], true)
    });
    let (cancel, choose) = (&out.inner[0], &out.inner[1]);
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter)) && ctx.memory(|m| m.focused()).is_none();
    let done = if choose.clicked() || enter { Some(true) } else { (cancel.clicked() || out.dismiss).then_some(false) };
    CustomColourOut { done, cancel: cancel.rect, choose: choose.rect }
}
