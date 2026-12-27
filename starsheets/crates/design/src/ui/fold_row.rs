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
        let g = p.layout_no_wrap(words.to_string(), crate::header::font(ui.ctx(), size), look.dim);
        p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), look.dim);
        x += g.size().x + space::S;
    }
    if r.clicked() {
        *open = !*open;
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    r
}

/// The fill and text colours of a [`fold_button`]: the accent over the card (about one fifth), the
/// accent itself for the words, so the button reads as a button on the card, not as grey text.
pub fn fold_button_colours(look: &Look) -> (egui::Color32, egui::Color32) {
    let mix = |a: u8, b: u8| (f32::from(a) * 0.8 + f32::from(b) * 0.2).round() as u8;
    let (c, a) = (look.card, look.accent);
    (egui::Color32::from_rgb(mix(c.r(), a.r()), mix(c.g(), a.g()), mix(c.b(), a.b())), a)
}

/// The button that opens or closes a list's fold ("Show all 12 versions", card 319 S7b): a
/// coloured pill (accent outline and words on a tint of the accent) so nobody misses it.
pub fn fold_button(look: &Look, label: &str) -> super::Pill {
    let (fill, text) = fold_button_colours(look);
    super::Pill { fill, text, stroke: Stroke::new(1.5, look.accent), ..super::secondary_button(look, label) }
}

/// The tinted, rounded card that holds one question in a list ("Is this Sam?" with Yes / No).
pub fn question_card(look: &Look) -> Frame {
    Frame::new().fill(look.hover).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(QUESTION_PAD_X as i8, space::M as i8))
}

/// A question card's side padding (each side), so a caller can size the inside.
const QUESTION_PAD_X: f32 = 14.0;

/// How `n` equal cards fit `avail` wide with `gap` between them: how many go on one row (at least
/// one, at most `n`) and how wide each card is. The width depends only on how many fit, so one
/// card is as wide as three; never under `min` unless the row itself is narrower. The rest wrap
/// onto the next rows, same width.
pub fn card_row(avail: f32, gap: f32, min: f32, n: usize) -> (usize, f32) {
    let fit = ((avail + gap) / (min + gap)).floor().max(1.0);
    let w = ((avail - gap * (fit - 1.0)) / fit).min(avail);
    ((fit as usize).min(n.max(1)), w)
}

/// `n` question cards in tidy rows (People "Same person?"): every card the same width, at least
/// `min` wide so its words never wrap a letter at a time, as many on a row as fit, the rest on
/// the next rows, tops aligned. `body` fills card `k`; the cards' responses come back in order.
pub fn question_cards(ui: &mut Ui, look: &Look, n: usize, min: f32, mut body: impl FnMut(&mut Ui, usize)) -> Vec<Response> {
    let (per, w) = card_row(ui.available_width(), space::M, min, n);
    let mut out = Vec::with_capacity(n);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = space::M;
        for start in (0..n).step_by(per) {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                for k in start..(start + per).min(n) {
                    let r = question_card(look).show(ui, |ui| {
                        ui.set_width(w - 2.0 * QUESTION_PAD_X);
                        body(ui, k);
                    });
                    out.push(r.response);
                }
            });
        }
    });
    out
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
    fn question_cards_fit_the_width_and_wrap_the_rest() {
        // Wide: all three on one row, equal and wider than the minimum.
        let (per, w) = card_row(1000.0, 12.0, 300.0, 3);
        assert_eq!(per, 3);
        assert!(w >= 300.0 && (3.0 * w + 24.0 - 1000.0).abs() < 0.01);
        // Narrower: two fit, the third wraps; never under the minimum (no letter-per-line text).
        assert_eq!(card_row(700.0, 12.0, 300.0, 3).0, 2);
        assert!(card_row(700.0, 12.0, 300.0, 3).1 >= 300.0);
        // Narrower than one card: one per row, the row's width.
        assert_eq!(card_row(250.0, 12.0, 300.0, 3), (1, 250.0));
        // Fewer cards than fit: same width as when the row is full (no stretched lone card).
        assert_eq!(card_row(1000.0, 12.0, 300.0, 1).0, 1);
        assert_eq!(card_row(1000.0, 12.0, 300.0, 1).1, card_row(1000.0, 12.0, 300.0, 3).1);
    }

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

    /// Its words have the letters of everything around it, not egui's own.
    #[test]
    fn fold_row_has_the_house_letters() {
        let mut h = egui_kittest::Harness::new_ui(|ui| {
            fold_row(ui, &Look::DARK, "More", "3", &mut false);
        });
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run_steps(4);
        let mut seen = Vec::new();
        for s in &h.output().shapes {
            if let egui::Shape::Text(t) = &s.shape {
                seen.extend(t.galley.job.sections.iter().map(|s| s.format.font_id.family.clone()));
            }
        }
        assert_eq!(seen, vec![egui::FontFamily::Name(crate::header::FAMILY.into()); 2]);
    }
}
