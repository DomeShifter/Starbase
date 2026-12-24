//! A typed-suggestion list under (or above) a text box: Photos > People naming (card 182, frame
//! 5.1: face, name, "N pictures", an accent tag such as "Merge", then "New person …" last) and
//! the "@" mentions in comments. The caller owns the box, the rows and the highlighted row;
//! [`suggest_keys`] takes the arrow keys and Enter before the box sees them, [`suggest_list`]
//! draws the list and says which row was picked (on the press: the box loses its focus then).
//! [`match_order`] is the one order for "what matches what I typed": exact first, then names
//! that start with it, then names with a word that starts with it.

use super::{Look, shadow_of};
use crate::current::space;
use crate::deep_space;
use egui::{Area, CornerRadius, Frame, Key, Margin, Modifiers, Order, Rect, RichText, Sense, Stroke, Ui, vec2};

/// One row's height with and without a second line (mockup `.dd div`: 44 px).
pub const ROW: f32 = 44.0;
pub const ROW_PLAIN: f32 = 32.0;
/// The list's width when the box is narrower (mockup: 280 px).
pub const WIDTH: f32 = 280.0;
/// The space a row keeps at its left for the caller's face or icon (32 px face).
pub const LEAD: f32 = 32.0;
/// The list's corner and its top/bottom padding (mockup: 10 px, 6 px).
const RADIUS: u8 = 10;
const PAD_Y: f32 = 6.0;

/// One row: the name, an optional muted second line ("214 pictures"), an optional accent tag on
/// the right ("Merge") and whether it keeps [`LEAD`] room at its left for the caller to paint.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuggestRow {
    pub label: String,
    pub detail: Option<String>,
    /// Quiet words behind the name on the same line ("(ann2)" when two people are called Ann).
    pub quiet: Option<String>,
    /// What resting the pointer on the row says; it also names the row.
    pub hint: Option<String>,
    pub tag: Option<String>,
    pub lead: bool,
}

/// What [`suggest_list`] drew: the picked row (clicked or pressed), each row's rect, the list's
/// rect and whether it opened above the box (no room below).
#[derive(Clone, Debug)]
pub struct SuggestOut {
    pub picked: Option<usize>,
    pub rows: Vec<Rect>,
    pub area: Rect,
    pub above: bool,
}

/// Indexes of `names` that match `query` (any case), in order: the exact name first, then names
/// that start with it, then names with a later word that starts with it; within each, as given.
/// An empty query matches nothing.
pub fn match_order<'a>(names: impl IntoIterator<Item = &'a str>, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(u8, usize)> = names
        .into_iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let n = n.trim().to_lowercase();
            let rank = if n == q {
                0
            } else if n.starts_with(&q) {
                1
            } else if n.split_whitespace().skip(1).any(|w| w.starts_with(&q)) {
                2
            } else {
                return None;
            };
            Some((rank, i))
        })
        .collect();
    ranked.sort();
    ranked.into_iter().map(|(_, i)| i).collect()
}

/// Arrow keys move `highlight` round `n` rows; Enter (and Tab when `tab`) picks. The keys are
/// taken, so the box under them does not see them. Returns true when Enter (or Tab) was pressed.
pub fn suggest_keys(ui: &Ui, n: usize, highlight: &mut usize, tab: bool) -> bool {
    if n == 0 {
        return false;
    }
    let (down, up, enter) = ui.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::Enter) | (tab && i.consume_key(Modifiers::NONE, Key::Tab)),
        )
    });
    *highlight = (*highlight).min(n - 1);
    if down {
        *highlight = (*highlight + 1) % n;
    }
    if up {
        *highlight = (*highlight + n - 1) % n;
    }
    enter
}

/// The list's height for these rows.
pub fn list_height(rows: &[SuggestRow]) -> f32 {
    2.0 * PAD_Y + rows.iter().map(|r| if r.detail.is_some() || r.lead { ROW } else { ROW_PLAIN }).sum::<f32>()
}

/// Draw the list for the box at `field`: below it, or above when the window has no room below
/// (frame 5.3). `lead(ui, i, rect)` paints row `i`'s face or icon in `rect` (rows with `lead`).
pub fn suggest_list(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    field: Rect,
    rows: &[SuggestRow],
    highlight: usize,
    mut lead: impl FnMut(&Ui, usize, Rect),
) -> SuggestOut {
    let mut out = SuggestOut { picked: None, rows: Vec::new(), area: Rect::NOTHING, above: false };
    if rows.is_empty() {
        return out;
    }
    let width = field.width().max(WIDTH);
    let height = list_height(rows);
    let screen = ctx.content_rect();
    out.above = field.bottom() + 2.0 + height > screen.bottom() && field.top() - 2.0 - height >= screen.top();
    let top = if out.above { field.top() - 2.0 - height } else { field.bottom() + 2.0 };
    let left = field.left().min(screen.right() - width).max(screen.left());
    let frame = Frame::new()
        .fill(look.card)
        .stroke(Stroke::new(1.0, look.edge))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(0, PAD_Y as i8))
        .shadow(shadow_of(deep_space::shadow::MENU));
    let shown = Area::new(egui::Id::unique(("starbase_suggest_list", id))).order(Order::Tooltip).fixed_pos(egui::pos2(left, top)).show(ctx, |ui| {
        frame.show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, row) in rows.iter().enumerate() {
                let h = if row.detail.is_some() || row.lead { ROW } else { ROW_PLAIN };
                let (r, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click());
                let p = ui.painter_at(r);
                if i == highlight {
                    p.rect_filled(r, 0.0, look.selected);
                } else if resp.hovered() {
                    p.rect_filled(r, 0.0, look.hover);
                }
                let mut x = r.left() + space::M;
                if row.lead {
                    lead(ui, i, Rect::from_center_size(egui::pos2(x + LEAD / 2.0, r.center().y), vec2(LEAD, LEAD)));
                    x += LEAD + 10.0;
                }
                let right = r.right() - space::M;
                let tag_w = row.tag.as_ref().map_or(0.0, |t| {
                    let g = p.layout_no_wrap(t.clone(), egui::FontId::proportional(crate::current::text::NOTE), look.accent);
                    let w = g.size().x;
                    p.galley(egui::pos2(right - w, r.center().y - g.size().y / 2.0), g, look.accent);
                    w + space::S
                });
                let quiet = row.quiet.as_ref().map(|q| p.layout_no_wrap(q.clone(), egui::FontId::proportional(crate::current::text::BODY), look.dim));
                let quiet_w = quiet.as_ref().map_or(0.0, |g| g.size().x + space::XS);
                let max = (right - tag_w - quiet_w - x).max(0.0);
                let name = RichText::new(&row.label).size(crate::current::text::BODY).color(look.text);
                let g = egui::WidgetText::from(name).into_galley(ui, Some(egui::TextWrapMode::Truncate), max, egui::TextStyle::Body);
                let lines = if row.detail.is_some() { g.size().y + 16.0 } else { g.size().y };
                let y = r.center().y - lines / 2.0;
                if let Some(q) = quiet {
                    p.galley(egui::pos2(x + g.size().x + space::XS, y), q, look.dim);
                }
                p.galley(egui::pos2(x, y), g, look.text);
                if let Some(d) = &row.detail {
                    let d = RichText::new(d).size(crate::current::text::NOTE).color(look.dim);
                    let g = egui::WidgetText::from(d).into_galley(ui, Some(egui::TextWrapMode::Truncate), max, egui::TextStyle::Body);
                    p.galley(egui::pos2(x, y + lines - g.size().y), g, look.dim);
                }
                if resp.clicked() || (resp.hovered() && ui.input(|i| i.pointer.primary_pressed())) {
                    out.picked = Some(i);
                }
                out.rows.push(r);
                if let Some(h) = &row.hint {
                    let named = row.quiet.as_ref().map_or_else(|| row.label.clone(), |q| format!("{} {q}", row.label));
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &named));
                    resp.on_hover_text(h);
                }
            }
        });
    });
    out.area = shown.response.rect;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_first_then_prefix_then_word() {
        let names = ["Sarah", "Ann Sam", "Sam", "Samuel", "Bob"];
        assert_eq!(match_order(names, "sam"), vec![2, 3, 1]);
        assert_eq!(match_order(names, "Sa"), vec![0, 2, 3, 1]);
        assert!(match_order(names, "  ").is_empty());
        assert!(match_order(names, "zed").is_empty());
    }

    #[test]
    fn plain_rows_are_shorter() {
        let rows = [
            SuggestRow { label: "a".into(), ..Default::default() },
            SuggestRow { label: "b".into(), detail: Some("2".into()), ..Default::default() },
        ];
        assert_eq!(list_height(&rows), 2.0 * PAD_Y + ROW_PLAIN + ROW);
    }
}
