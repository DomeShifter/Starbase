//! A dialog's one scroll area (card 205): the Settings dialog had a scroll area inside a scroll
//! area, so two bars showed as two broken pieces, and its handle was near-invisible in the dark
//! look. Every scrolling dialog body uses this instead of its own `ScrollArea`.

use egui::{Color32, Ui};

use crate::current::house;
use crate::ui::rgb;

/// The handle colour for a dialog in this look: 3:1 or more against the dialog card.
pub fn dialog_scroll_handle(dark: bool) -> Color32 {
    rgb(if dark { house::DIALOG_SCROLL_HANDLE_DARK } else { house::DIALOG_SCROLL_HANDLE })
}

/// The scrolling part of a centred window that has buttons under it: as tall as what is in it, `room`
/// at most. egui offers a scroll area only what was left of the window's height one frame ago, less than it
/// needs by the height of the buttons, so without `min_scrolled_height` the window grew and moved for
/// several frames after it was seen, and a quick click missed.
pub fn window_scroll(id: impl egui::AsIdSalt, room: f32) -> egui::ScrollArea {
    egui::ScrollArea::vertical().id_salt(id).max_height(room).min_scrolled_height(room).auto_shrink([false, true])
}

/// Shows `area` (one vertical scroll area, set up by the caller) with one plain bar: the track is the
/// dialog's own card colour (no second-coloured strip) and the handle the house dialog handle.
/// The content inside keeps the dialog's own look (fields, tick boxes).
pub fn dialog_scroll<R>(ui: &mut Ui, area: egui::ScrollArea, body: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    let inner = ui.visuals().clone();
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        let handle = dialog_scroll_handle(v.dark_mode);
        v.extreme_bg_color = v.window_fill;
        v.widgets.inactive.bg_fill = handle;
        v.widgets.hovered.bg_fill = handle.gamma_multiply(1.2);
        v.widgets.active.bg_fill = handle.gamma_multiply(1.35);
        area.show(ui, |ui| {
            *ui.visuals_mut() = inner;
            body(ui)
        })
    })
    .inner
}

#[cfg(test)]
mod tests {
    use crate::contrast;
    use crate::current::{house, sheets};

    /// Card 205: the dialog handle stands out from the dialog card in both looks (3:1, WCAG non-text).
    #[test]
    fn dialog_handle_contrast_is_at_least_3_to_1() {
        let light = contrast(house::DIALOG_SCROLL_HANDLE, sheets::CARD);
        let dark = contrast(house::DIALOG_SCROLL_HANDLE_DARK, sheets::dark::CARD);
        assert!(light >= 3.0, "light handle {light:.2}:1");
        assert!(dark >= 3.0, "dark handle {dark:.2}:1");
        // The old dark handle on the dark card was under 3:1: the reason for a separate dialog colour.
        assert!(contrast(house::SCROLL_HANDLE_DARK, sheets::dark::CARD) < 3.0);
    }
}
