//! The whole-page states every app shares (shared parts F): a loading page, loading rows for a
//! list, an error page with "Try again", and the "This file is in the Bin" page. Each takes a
//! [`Look`], so light and dark come from the caller; each registers named rectangles
//! (`page:<name>:…`) for the test hook, returned in [`PageOut::targets`].

use super::{Look, Response, status_page};
use crate::current::{space, text};
use egui::{CornerRadius, RichText, Stroke, Ui, vec2};

/// What a page drew: its buttons' responses (in the order asked for) and named rectangles.
pub struct PageOut {
    pub buttons: Vec<Response>,
    pub targets: Vec<(String, egui::Rect)>,
}

/// A spinner with one dim line under it ("Opening Household budget 2027…"), centred,
/// [`space::XL`] from the top.
pub fn loading_page(ui: &mut Ui, look: &Look, line: &str) -> Vec<(String, egui::Rect)> {
    ui.add_space(space::XL);
    let mut at = egui::Rect::NOTHING;
    ui.vertical_centered(|ui| {
        let r = ui.add(egui::Spinner::new().size(40.0).color(look.accent));
        ui.add_space(space::L);
        let l = ui.label(RichText::new(line).size(text::BODY).color(look.dim));
        at = r.rect.union(l.rect);
    });
    vec![("page:loading".to_string(), at)]
}

/// A small spinner with a dim "Loading…" beside it: one value inside a panel or grid cell is
/// still coming.
pub fn loading_line(ui: &mut Ui, look: &Look) -> egui::Response {
    let line = "Loading…";
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(text::BODY).color(look.dim));
        ui.label(RichText::new(line).size(text::BODY).color(look.dim));
    })
    .response
}

/// Height of one [`loading_rows`] row.
const ROW: f32 = 48.0;
const ROW_BARS: [f32; 4] = [260.0, 180.0, 320.0, 220.0];

/// Grey placeholder rows (a square, a name bar, two short bars) with the dim `line` under them
/// ("Loading your files…"): the list is coming. `rows` of them, at the full width; the two short
/// bars drop out when the width is under 640.
pub fn loading_rows(ui: &mut Ui, look: &Look, rows: usize, line: &str) -> Vec<(String, egui::Rect)> {
    let width = ui.available_width();
    let wide = width >= 640.0;
    let start = ui.cursor().min;
    let fill = look.hover;
    for i in 0..rows {
        let (rect, _) = ui.allocate_exact_size(vec2(width, ROW), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let bar = |x: f32, w: f32, h: f32| {
            let r = egui::Rect::from_min_size(egui::pos2(rect.left() + x, rect.center().y - h / 2.0), vec2(w, h));
            p.rect_filled(r, CornerRadius::same((h / 2.0) as u8), fill);
        };
        let square = egui::Rect::from_center_size(egui::pos2(rect.left() + 10.0, rect.center().y), vec2(20.0, 20.0));
        p.rect_filled(square, CornerRadius::same(4), fill);
        bar(36.0, ROW_BARS[i % ROW_BARS.len()].min(width - 36.0), 12.0);
        if wide {
            bar(width * 0.587, 80.0, 12.0);
            bar(width * 0.765, 90.0, 12.0);
        }
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, look.edge.gamma_multiply(0.6)));
    }
    ui.add_space(space::M);
    ui.label(RichText::new(line).size(text::NOTE).color(look.dim));
    vec![("page:loading-rows".to_string(), egui::Rect::from_min_max(start, egui::pos2(start.x + width, ui.cursor().top())))]
}

/// The widths of one [`loading_tiles`] row, as parts of the row (card 170 mockup frame 9).
const TILE_PARTS: [f32; 5] = [1.0, 1.3, 1.0, 0.8, 1.2];
/// The gap between placeholder tiles and between their rows, px.
const TILE_GAP: f32 = 4.0;

/// The five tile widths of one [`loading_tiles`] row `width` wide, gaps taken out.
pub fn tile_widths(width: f32) -> [f32; 5] {
    let parts: f32 = TILE_PARTS.iter().sum();
    let room = (width - TILE_GAP * (TILE_PARTS.len() - 1) as f32).max(0.0);
    TILE_PARTS.map(|p| room * p / parts)
}

/// Grey placeholder tiles while a picture grid loads (Photos): `rows` rows `row_h` tall at the
/// full width, five tiles of differing width each, 4 px apart, no words. Target `page:loading-tiles`.
pub fn loading_tiles(ui: &mut Ui, look: &Look, rows: usize, row_h: f32) -> Vec<(String, egui::Rect)> {
    let width = ui.available_width();
    let start = ui.cursor().min;
    for _ in 0..rows {
        let (rect, _) = ui.allocate_exact_size(vec2(width, row_h + TILE_GAP), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let mut x = rect.left();
        for w in tile_widths(width) {
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w, row_h)), CornerRadius::same(2), look.hover);
            x += w + TILE_GAP;
        }
    }
    vec![("page:loading-tiles".to_string(), egui::Rect::from_min_max(start, egui::pos2(start.x + width, ui.cursor().top())))]
}

/// A thin progress line (scan progress, card 182 frame 7.5): `width` wide, 4 px tall, rounded,
/// the track in the hover grey and the done part (`done`, 0..1) in the accent. Returns its rect.
pub fn progress_line(ui: &mut Ui, look: &Look, width: f32, done: f32) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(width, PROGRESS_H), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(2), look.hover);
    let mut part = rect;
    part.set_width(width * done.clamp(0.0, 1.0));
    if part.width() > 0.0 {
        p.rect_filled(part, CornerRadius::same(2), look.accent);
    }
    rect
}

/// The height of a [`progress_line`].
pub const PROGRESS_H: f32 = 4.0;

/// Grey placeholder cards while a list of round-faced cards loads (Photos People, card 182
/// frame 7.5): `rows` rows of as many `card` sized cells as fit, each a grey circle `face`
/// across with two short grey bars under it (name, count), no words. Returns the area drawn.
pub fn loading_cards(ui: &mut Ui, look: &Look, rows: usize, card: egui::Vec2, face: f32) -> egui::Rect {
    let width = ui.available_width();
    let gap = space::S;
    let per_row = (((width + gap) / (card.x + gap)).floor() as usize).max(1);
    let start = ui.cursor().min;
    for _ in 0..rows {
        let (rect, _) = ui.allocate_exact_size(vec2(width, card.y + gap), egui::Sense::hover());
        let p = ui.painter_at(rect);
        for i in 0..per_row {
            let left = rect.left() + i as f32 * (card.x + gap);
            let centre = egui::pos2(left + card.x / 2.0, rect.top() + space::M + face / 2.0);
            p.circle_filled(centre, face / 2.0, look.hover);
            let bar = |top: f32, w: f32, h: f32| egui::Rect::from_center_size(egui::pos2(centre.x, top + h / 2.0), vec2(w, h));
            let top = centre.y + face / 2.0 + space::S;
            p.rect_filled(bar(top, 70.0, 12.0), CornerRadius::same(2), look.hover);
            p.rect_filled(bar(top + 12.0 + space::XS + 2.0, 50.0, 10.0), CornerRadius::same(2), look.hover);
        }
    }
    egui::Rect::from_min_max(start, egui::pos2(start.x + width, ui.cursor().top()))
}

/// "Couldn't open this spreadsheet": a dim icon (a crossed-out cloud), `heading`, one `line` of
/// what went wrong, a filled Try again and, when `second` is given, an outlined second action
/// ("Go to Drive"). Targets: `page:error:retry`, `page:error:second`.
pub fn error_page(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, heading: &str, line: &str, second: Option<&str>) -> PageOut {
    let mut labels = vec![("Try again", true)];
    labels.extend(second.map(|s| (s, false)));
    // What went wrong can be copied.
    let was = std::mem::replace(&mut ui.style_mut().interaction.selectable_labels, true);
    let buttons = status_page(ui, look, icon, heading, line, &labels);
    ui.style_mut().interaction.selectable_labels = was;
    let names = ["page:error:retry", "page:error:second"];
    let targets = buttons.iter().zip(names).map(|(b, n)| (n.to_string(), b.rect)).collect();
    PageOut { buttons, targets }
}

/// "This file is in the Bin": a dim bin icon, the title, `line` ("Aurélie moved it to the Bin on
/// 28 Nov."), then two outlined buttons, Open Bin and Starbase home. Targets: `page:binned:open-bin`,
/// `page:binned:home`.
pub fn binned_page(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, line: &str) -> PageOut {
    let buttons = status_page(ui, look, icon, "This file is in the Bin", line, &[("Open Bin", false), ("Starbase home", false)]);
    let names = ["page:binned:open-bin", "page:binned:home"];
    let targets = buttons.iter().zip(names).map(|(b, n)| (n.to_string(), b.rect)).collect();
    PageOut { buttons, targets }
}

#[cfg(test)]
mod tile_tests {
    use super::tile_widths;

    /// Five tiles fill the row exactly (gaps included), the 1.3 part the widest.
    #[test]
    fn tiles_fill_the_row() {
        let w = tile_widths(904.0);
        assert!((w.iter().sum::<f32>() + 16.0 - 904.0).abs() < 0.01);
        assert!(w[1] > w[4] && w[4] > w[0] && w[0] > w[3]);
        assert_eq!(tile_widths(0.0), [0.0; 5]);
    }
}
