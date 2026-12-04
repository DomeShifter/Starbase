//! The "New …" button at the top of every app home (card 248): a fully rounded pill holding the
//! app's logo and the label, on one centre line, with room around both. One part for Sheets, Docs,
//! Slides and Kanban, so the spacing is the same everywhere.

use egui::{Rect, Response, Sense, StrokeKind, Ui, pos2, vec2};

/// Pill height.
pub const NEW_BUTTON_HEIGHT: f32 = 40.0;
/// Logo size.
pub const NEW_BUTTON_LOGO: f32 = 20.0;
/// Space left of the logo.
pub const NEW_BUTTON_PAD_LEFT: f32 = 12.0;
/// Space between the logo and the label.
pub const NEW_BUTTON_GAP: f32 = 8.0;
/// Space right of the label.
pub const NEW_BUTTON_PAD_RIGHT: f32 = 20.0;

/// Where the logo and the label go inside a pill whose label is `text` big: (pill, logo, label).
/// Both are centred on the pill's middle line.
pub fn new_button_layout(origin: egui::Pos2, text: egui::Vec2) -> (Rect, Rect, Rect) {
    let width = NEW_BUTTON_PAD_LEFT + NEW_BUTTON_LOGO + NEW_BUTTON_GAP + text.x + NEW_BUTTON_PAD_RIGHT;
    let pill = Rect::from_min_size(origin, vec2(width, NEW_BUTTON_HEIGHT));
    let mid = pill.center().y;
    let logo = Rect::from_min_size(
        pos2(pill.left() + NEW_BUTTON_PAD_LEFT, mid - NEW_BUTTON_LOGO / 2.0),
        vec2(NEW_BUTTON_LOGO, NEW_BUTTON_LOGO),
    );
    let label = Rect::from_min_size(pos2(logo.right() + NEW_BUTTON_GAP, mid - text.y / 2.0), text);
    (pill, logo, label)
}

/// The pill: the app's logo (`slug`: sheets, docs, slides, kanban) and `label`. Disabled when the
/// `Ui` is (wrap it in `add_enabled_ui`). Name it for tests with `house::target` on the response.
pub fn new_button(ui: &mut Ui, slug: &str, label: &str, size: f32) -> Response {
    let font = egui::FontId::proportional(size);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, ui.visuals().text_color());
    let (pill, logo, text) = new_button_layout(ui.cursor().min, galley.size());
    let (_, response) = ui.allocate_exact_size(pill.size(), Sense::click());
    let shift = response.rect.min - pill.min;
    let (pill, logo, text) = (pill.translate(shift), logo.translate(shift), text.translate(shift));
    let enabled = ui.is_enabled();
    let v = if !enabled {
        &ui.visuals().widgets.noninteractive
    } else if response.is_pointer_button_down_on() {
        &ui.visuals().widgets.active
    } else if response.hovered() {
        &ui.visuals().widgets.hovered
    } else {
        &ui.visuals().widgets.inactive
    };
    let (fill, stroke, colour) = (v.weak_bg_fill, v.bg_stroke, if enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color() });
    if ui.is_rect_visible(pill) {
        let p = ui.painter();
        p.rect(pill, NEW_BUTTON_HEIGHT / 2.0, fill, stroke, StrokeKind::Inside);
        if let Some(img) = crate::topbar::app_logo(slug, NEW_BUTTON_LOGO) {
            let img = if enabled { img } else { img.tint(egui::Color32::from_white_alpha(110)) };
            img.paint_at(ui, logo);
        }
        p.galley(pos2(text.left(), text.top()), p.layout_no_wrap(label.to_string(), egui::FontId::proportional(size), colour), colour);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_and_label_share_a_centre_line_with_the_right_padding() {
        for (w, h) in [(90.0, 14.0), (120.0, 17.0), (60.0, 21.0)] {
            let (pill, logo, label) = new_button_layout(pos2(30.0, 50.0), vec2(w, h));
            assert!((logo.center().y - label.center().y).abs() < 0.5);
            assert!((pill.center().y - logo.center().y).abs() < 0.5);
            assert_eq!(pill.height(), 40.0);
            let left = logo.left() - pill.left();
            let right = pill.right() - label.right();
            assert!((left - (right - 8.0)).abs() < 0.5, "left {left}, right {right}");
            assert_eq!(label.left() - logo.right(), 8.0);
        }
    }
}
