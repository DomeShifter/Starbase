//! Small list parts shared by pages that list things in groups (Photos People, Drive): the
//! counted word ([`plural`]), the folded row at the bottom of a list ([`fold_row`]) and the
//! tinted card that holds a question ([`question_card`]).

use super::Look;
use crate::current::{space, text};
use egui::{CornerRadius, Frame, Margin, Response, RichText, Sense, Stroke, Ui, vec2};

/// A count with its word: `plural(1, "picture", "pictures")` = "1 picture", 5 → "5 pictures",
/// 18730 → "18,730 pictures" (thousands grouped, like every other count).
pub fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// 10482 → "10,482".
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The height of a [`fold_row`].
pub const FOLD_ROW_H: f32 = 40.0;

/// A folded row at the bottom of a list ("▸ Hidden people 3"): a line above, the arrow (▸, ▾ open), the
/// title and its count, all muted, the full width. Clicking it flips `open` (▾ when open).
pub fn fold_row(ui: &mut Ui, look: &Look, title: &str, note: &str, open: &mut bool) -> Response {
    ui.add_space(space::M);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), FOLD_ROW_H), Sense::click());
    let p = ui.painter_at(rect.expand(1.0));
    p.hline(rect.x_range(), rect.top(), Stroke::new(1.0, look.edge));
    if r.hovered() {
        p.rect_filled(rect.shrink2(vec2(0.0, 1.0)), 4.0, look.hover);
    }
    // The arrow is drawn, not a glyph: the house fonts have no "▸" (kittest panics on it).
    let c = egui::pos2(rect.left() + space::XS + 5.0, rect.center().y);
    let pts = if *open {
        vec![c + vec2(-5.0, -3.0), c + vec2(5.0, -3.0), c + vec2(0.0, 3.0)]
    } else {
        vec![c + vec2(-3.0, -5.0), c + vec2(3.0, 0.0), c + vec2(-3.0, 5.0)]
    };
    p.add(egui::Shape::convex_polygon(pts, look.dim, Stroke::NONE));
    let mut x = rect.left() + space::XS + 10.0 + space::S;
    for (words, size) in [(title, text::BODY), (note, text::NOTE)] {
        if words.is_empty() {
            continue;
        }
        let g = p.layout_no_wrap(words.to_string(), egui::FontId::proportional(size), look.dim);
        p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), look.dim);
        x += g.size().x + space::S;
    }
    if r.clicked() {
        *open = !*open;
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    r
}

/// The tinted, rounded card that holds one question in a list ("Is this Sam?" with Yes / No).
pub fn question_card(look: &Look) -> Frame {
    Frame::new().fill(look.hover).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(14, space::M as i8))
}

/// A question card's title and muted line under it ("Is this Sam?", "14 pictures").
pub fn question_words(ui: &mut Ui, look: &Look, title: &str, line: &str) {
    ui.label(RichText::new(title).size(text::BODY).strong().color(look.text));
    ui.label(RichText::new(line).size(text::NOTE).color(look.dim));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_groups_thousands() {
        assert_eq!(super::thousands(999), "999");
        assert_eq!(super::thousands(18730), "18,730");
        assert_eq!(super::plural(1_234_567, "picture", "pictures"), "1,234,567 pictures");
    }

    #[test]
    fn plural_uses_the_single_word_only_for_one() {
        assert_eq!(plural(1, "picture", "pictures"), "1 picture");
        assert_eq!(plural(0, "picture", "pictures"), "0 pictures");
        assert_eq!(plural(6, "person", "people"), "6 people");
        assert_eq!(plural(1, "person", "people"), "1 person");
    }

    #[test]
    fn fold_row_flips_open_when_clicked() {
        use egui_kittest::kittest::Queryable;
        let mut open = false;
        let mut h = egui_kittest::Harness::new_ui_state(
            |ui, open: &mut bool| {
                fold_row(ui, &Look::DARK, "Hidden people", "3", open);
            },
            open,
        );
        // Fonts before the first real frame (a font added inside a frame panics in kittest).
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run();
        h.get_by_label("Hidden people").click();
        h.run();
        open = *h.state();
        assert!(open);
    }
}
