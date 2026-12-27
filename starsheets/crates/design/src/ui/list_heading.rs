//! The heading above a group of a list or grid (card 616): the words, how many there are and a thin line
//! to the edge. It only says where a group starts: a click on it is a click on empty space.

use super::Look;
use crate::current::{space, text};
use egui::{FontId, Rect, Sense, Stroke, Ui, pos2, vec2};

/// The height of a [`list_heading`].
pub const LIST_HEADING_H: f32 = 40.0;

/// Draws the heading over the width there is, and says where it stands. Of one fixed height, so that a
/// list can be laid out without drawing it ([`crate::virt::Blocks`]); a heading in a page or picker that
/// takes the height of its words is [`super::group_heading`]. `count`: None leaves it out.
pub fn list_heading(ui: &mut Ui, look: &Look, words: &str, count: Option<usize>) -> Rect {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_HEADING_H), Sense::hover());
    let count = count.map(|n| super::thousands(n as u64));
    r.widget_info(|| {
        let said = count.as_ref().map_or_else(|| words.to_string(), |n| format!("{words} {n}"));
        egui::WidgetInfo::labeled(egui::Role::Label, true, said)
    });
    let p = ui.painter();
    let mid = rect.center().y;
    // A long name ends in "…" and leaves room for the count and a piece of the line.
    let font = crate::header::bold(ui.ctx(), text::BODY);
    let mut job = egui::text::LayoutJob::simple_singleline(words.to_string(), font, look.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 120.0).max(40.0));
    let g = p.layout_job(job);
    let mut x = rect.left() + g.size().x;
    p.galley(pos2(rect.left(), mid - g.size().y / 2.0), g, look.text);
    if let Some(n) = count {
        let g = p.layout_no_wrap(n, FontId::proportional(text::LIST_META), look.dim);
        x += space::S;
        let w = g.size().x;
        p.galley(pos2(x, mid - g.size().y / 2.0), g, look.dim);
        x += w;
    }
    p.hline(x + space::M..=rect.right(), mid, Stroke::new(1.0, look.edge.gamma_multiply(0.4)));
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_heading_is_40_high_and_takes_no_click() {
        let mut h = Harness::new_ui_state(
            |ui, out: &mut (f32, bool)| {
                let bg = ui.interact(ui.max_rect(), egui::Id::unique("bg"), Sense::click());
                out.0 = list_heading(ui, &Look::LIGHT, "Spreadsheets", Some(1234)).height();
                out.1 |= bg.clicked();
            },
            (0.0, false),
        );
        h.run();
        let node = h.get_by_label("Spreadsheets 1,234");
        let at = node.rect().center();
        assert_eq!(h.state().0, LIST_HEADING_H);
        for pressed in [true, false] {
            h.event(egui::Event::PointerMoved(at));
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.step();
        }
        h.run();
        assert!(h.state().1, "the page behind it got the click");
    }
}
