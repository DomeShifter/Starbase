//! The house scroll bars: solid, and drawn whenever something doesn't fit. egui's own thin ones
//! only show while the pointer is over them, so a long list didn't look scrollable. A solid bar
//! takes its own strip beside the content, and there is none when everything fits.

use egui::style::ScrollStyle;
use egui::{Color32, Style, Visuals};

use crate::current::house;
use crate::ui::rgb;

/// The one definition of the bar's shape.
pub fn scroll_style() -> ScrollStyle {
    ScrollStyle { bar_width: 10.0, handle_min_length: 24.0, ..ScrollStyle::solid() }
}

/// The handle, and with it egui's resting widget fill (tick boxes, slider rails): light grey, or
/// dark grey in the dark look.
pub fn scroll_handle(v: &Visuals) -> Color32 {
    rgb(if v.dark_mode { house::SCROLL_HANDLE_DARK } else { house::SCROLL_HANDLE })
}

/// Gives `s` the house bars. egui fills a solid handle with the resting widget fill.
pub fn set_scroll_bars(s: &mut Style) {
    s.spacing.scroll = scroll_style();
    s.visuals.widgets.inactive.bg_fill = scroll_handle(&s.visuals);
}

/// Whether `s` still has them.
pub fn has_scroll_bars(s: &Style) -> bool {
    s.spacing.scroll == scroll_style() && s.visuals.widgets.inactive.bg_fill == scroll_handle(&s.visuals)
}

/// For the apps over another editor's look (Docs, Slides), once per frame: puts the house bars back
/// when that look was applied again. The handle also gets clearer under the pointer and while it is
/// dragged, where those looks have fills that fade into the track.
pub fn keep_scroll_bars(ctx: &egui::Context) {
    if has_scroll_bars(&ctx.global_style()) {
        return;
    }
    ctx.all_styles_mut(|s| {
        set_scroll_bars(s);
        let rest = s.visuals.widgets.inactive.bg_fill;
        let clearer = if s.visuals.dark_mode { Color32::WHITE } else { Color32::BLACK };
        s.visuals.widgets.hovered.bg_fill = rest.lerp_to_gamma(clearer, 0.15);
        s.visuals.widgets.active.bg_fill = rest.lerp_to_gamma(clearer, 0.3);
    });
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The handles drawn with the pointer nowhere near, for a list `rows` high in a 200 px window.
    fn handles(rows: usize, dark: bool, house: bool) -> usize {
        let ctx = egui::Context::default();
        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        let input =
            || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 200.0))), ..Default::default() };
        let mut drawn = 0;
        // Enough frames for egui to slide the bar in.
        for _ in 0..40 {
            if house {
                keep_scroll_bars(&ctx);
            }
            let mut out = ctx.run_ui(input(), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    (0..rows).for_each(|i| {
                        ui.label(format!("Row {i}"));
                    });
                });
            });
            out.textures_delta.clear();
            let handle = scroll_handle(&ctx.global_style().visuals);
            drawn = out
                .shapes
                .iter()
                .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == handle && (r.rect.width() - 10.0).abs() < 0.1))
                .count();
        }
        drawn
    }

    #[test]
    fn a_bar_shows_when_the_list_does_not_fit_and_only_then() {
        for dark in [false, true] {
            assert_eq!(handles(60, dark, true), 1, "too long, dark={dark}");
            assert_eq!(handles(3, dark, true), 0, "it fits, dark={dark}");
            assert_eq!(handles(60, dark, false), 0, "egui's own bar waits for the pointer, dark={dark}");
        }
    }

    #[test]
    fn a_look_applied_again_gets_the_bars_back_and_the_handle_stands_out() {
        let ctx = egui::Context::default();
        for v in [Visuals::light(), Visuals::dark()] {
            let theme = if v.dark_mode { egui::Theme::Dark } else { egui::Theme::Light };
            ctx.set_theme(theme);
            keep_scroll_bars(&ctx);
            ctx.set_visuals_of(theme, v);
            assert!(!has_scroll_bars(&ctx.global_style()));
            keep_scroll_bars(&ctx);
            let s = ctx.global_style();
            assert!(has_scroll_bars(&s));
            let w = &s.visuals.widgets;
            let sum = |c: Color32| i32::from(c.r()) + i32::from(c.g()) + i32::from(c.b());
            let track = sum(s.visuals.extreme_bg_color);
            let far = [w.inactive.bg_fill, w.hovered.bg_fill, w.active.bg_fill].map(|c| (sum(c) - track).abs());
            assert!(far[0] > 60 && far[0] < far[1] && far[1] < far[2], "clearer at rest, under the pointer, dragged: {far:?}");
        }
    }
}
