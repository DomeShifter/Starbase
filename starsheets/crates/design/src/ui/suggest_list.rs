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
    /// The row's own name, for a list that stays open while its rows change (card 595): a click goes
    /// to the row it was made on, not to the one that took its place, and counts once, on the press.
    pub key: Option<String>,
    /// Room for a tick at the left, and whether it is there.
    pub tick: Option<bool>,
    /// The label drawn as this tag's chip.
    pub chip: Option<super::chip::Tag>,
    /// Dim words at the right ("9 cards").
    pub note: Option<String>,
    /// In the accent colour with a plus: makes something new.
    pub create: bool,
}

/// Room for the tick or the plus at the left of a row.
const TICK: f32 = 24.0;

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

/// The id of the layer a list is drawn on (`id` as given to [`suggest_list`]).
pub fn list_layer(id: &str) -> egui::Id {
    egui::Id::unique(("starbase_suggest_list", id))
}

/// The list's height for these rows.
pub fn list_height(rows: &[SuggestRow]) -> f32 {
    2.0 * PAD_Y + rows.iter().map(row_height).sum::<f32>()
}

/// The line above the row that stays, with the space around it.
const LINE: f32 = 9.0;

fn row_height(row: &SuggestRow) -> f32 {
    if row.detail.is_some() || row.lead { ROW } else { ROW_PLAIN }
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
    lead: impl FnMut(&Ui, usize, Rect),
) -> SuggestOut {
    suggest_list_with(ctx, look, id, field, rows, highlight, usize::MAX, false, lead)
}

/// [`suggest_list`] that shows `most` rows at a time and scrolls for the rest, with its last row kept
/// in sight under a line when `last_stays` (what to do when nothing fits: "Create ..."). A
/// `highlight` beyond the rows lights none.
#[allow(clippy::too_many_arguments)]
pub fn suggest_list_with(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    field: Rect,
    rows: &[SuggestRow],
    highlight: usize,
    most: usize,
    last_stays: bool,
    mut lead: impl FnMut(&Ui, usize, Rect),
) -> SuggestOut {
    let mut out = SuggestOut { picked: None, rows: Vec::new(), area: Rect::NOTHING, above: false };
    if rows.is_empty() {
        return out;
    }
    let width = field.width().max(WIDTH);
    let (listed, last) = rows.split_at(rows.len() - usize::from(last_stays));
    let room = listed.iter().take(most).map(row_height).sum::<f32>();
    let line = if listed.is_empty() || last.is_empty() { 0.0 } else { LINE };
    let height = 2.0 * PAD_Y + room + line + last.iter().map(row_height).sum::<f32>();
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
    let shown = Area::new(list_layer(id)).order(Order::Tooltip).fixed_pos(egui::pos2(left, top)).show(ctx, |ui| {
        frame.show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut draw = |ui: &mut Ui, i: usize| {
                let (rect, picked) = row_ui(ui, look, width, &rows[i], i == highlight, |ui, r| lead(ui, i, r));
                out.rows.push(rect);
                if picked {
                    out.picked = Some(i);
                }
                rect
            };
            if listed.len() > most {
                // The lit row comes into sight when the arrow keys move there, not on every frame:
                // the wheel must be able to leave it.
                let lit = ui.scope_id().with("lit");
                let moved = ui.data_mut(|d| *d.get_temp_mut_or(lit, usize::MAX) != highlight);
                ui.data_mut(|d| d.insert_temp(lit, highlight));
                let area = egui::ScrollArea::vertical().max_height(room).auto_shrink([false, false]).id_salt("rows");
                super::dialog_scroll(ui, area, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for i in 0..listed.len() {
                        let rect = draw(ui, i);
                        if moved && i == highlight {
                            ui.scroll_to_rect(rect, None);
                        }
                    }
                });
            } else {
                for i in 0..listed.len() {
                    draw(ui, i);
                }
            }
            if line > 0.0 {
                let (r, _) = ui.allocate_exact_size(vec2(width, line), Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, super::menu_line(ui.visuals().dark_mode)));
            }
            for i in listed.len()..rows.len() {
                draw(ui, i);
            }
        });
    });
    out.area = shown.response.rect;
    out
}

/// One row: its place and whether it was picked.
fn row_ui(ui: &mut Ui, look: &Look, width: f32, row: &SuggestRow, lit: bool, lead: impl FnOnce(&Ui, Rect)) -> (Rect, bool) {
    let (r, own) = ui.allocate_exact_size(vec2(width.min(ui.available_width()), row_height(row)), Sense::hover());
    let id = row.key.as_ref().map_or(own.id, |key| ui.scope_id().with(("row", key)));
    let resp = ui.interact(r, id, Sense::click());
    let p = ui.painter_at(r);
    if lit {
        p.rect_filled(r, 0.0, look.selected);
    } else if resp.hovered() {
        p.rect_filled(r, 0.0, look.hover);
    }
    let mut x = r.left() + space::M;
    if row.lead {
        lead(ui, Rect::from_center_size(egui::pos2(x + LEAD / 2.0, r.center().y), vec2(LEAD, LEAD)));
        x += LEAD + 10.0;
    }
    if row.tick.is_some() || row.create {
        let c = egui::pos2(x + 8.0, r.center().y);
        if row.create {
            let s = Stroke::new(1.5, look.accent);
            p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], s);
            p.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], s);
        } else if row.tick == Some(true) {
            let points = vec![c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0), c + vec2(5.0, -3.5)];
            p.add(egui::Shape::line(points, Stroke::new(2.0, look.text)));
        }
        x += TICK;
    }
    let right = r.right() - space::M;
    let words_right = |words: &Option<String>, colour| {
        words.as_ref().map_or(0.0, |t| {
            let g = p.layout_no_wrap(t.clone(), egui::FontId::proportional(crate::current::text::NOTE), colour);
            let w = g.size().x;
            p.galley(egui::pos2(right - w, r.center().y - g.size().y / 2.0), g, colour);
            w + space::S
        })
    };
    let tag_w = words_right(&row.tag, look.accent) + words_right(&row.note, look.dim);
    let quiet = row.quiet.as_ref().map(|q| p.layout_no_wrap(q.clone(), egui::FontId::proportional(crate::current::text::BODY), look.dim));
    let quiet_w = quiet.as_ref().map_or(0.0, |g| g.size().x + space::XS);
    let max = (right - tag_w - quiet_w - x).max(0.0);
    if let Some(tag) = &row.chip {
        super::chip::paint_tag(ui, look, egui::pos2(x, r.center().y), tag, max);
    } else {
        let colour = if row.create { look.accent } else { look.text };
        let name = RichText::new(&row.label).size(crate::current::text::BODY).color(colour);
        let g = egui::WidgetText::from(name).into_galley(ui, Some(egui::TextWrapMode::Truncate), max, egui::TextStyle::Body);
        let lines = if row.detail.is_some() { g.size().y + 16.0 } else { g.size().y };
        let y = r.center().y - lines / 2.0;
        if let Some(q) = quiet {
            p.galley(egui::pos2(x + g.size().x + space::XS, y), q, look.dim);
        }
        p.galley(egui::pos2(x, y), g, colour);
        if let Some(d) = &row.detail {
            let d = RichText::new(d).size(crate::current::text::NOTE).color(look.dim);
            let g = egui::WidgetText::from(d).into_galley(ui, Some(egui::TextWrapMode::Truncate), max, egui::TextStyle::Body);
            p.galley(egui::pos2(x, y + lines - g.size().y), g, look.dim);
        }
    }
    let pressed = resp.hovered() && ui.input(|i| i.pointer.primary_pressed());
    let picked = pressed || (row.key.is_none() && resp.clicked());
    if let Some(h) = &row.hint {
        let named = row.quiet.as_ref().map_or_else(|| row.label.clone(), |q| format!("{} {q}", row.label));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &named));
        resp.on_hover_text(h);
    }
    (r, picked)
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

    type Seen = std::rc::Rc<std::cell::RefCell<(Vec<SuggestRow>, Vec<String>, Option<SuggestOut>)>>;

    /// A list that stays open; what was picked, by key.
    fn open_list(names: &[&str], most: usize) -> (egui_kittest::Harness<'static>, Seen) {
        let row = |n: &&str| SuggestRow { label: (*n).into(), key: Some((*n).into()), ..Default::default() };
        let seen: Seen = std::rc::Rc::new(std::cell::RefCell::new((names.iter().map(row).collect(), Vec::new(), None)));
        let s = seen.clone();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 500.0)).build_ui(move |ui| {
            let mut s = s.borrow_mut();
            let field = Rect::from_min_size(egui::pos2(20.0, 20.0), vec2(280.0, 36.0));
            let out = suggest_list_with(ui.ctx(), &Look::LIGHT, "t", field, &s.0, usize::MAX, most, true, |_, _, _| {});
            if let Some(i) = out.picked {
                let key = s.0[i].key.clone().unwrap();
                s.1.push(key);
            }
            s.2 = Some(out);
        });
        h.run();
        (h, seen)
    }

    fn button(h: &mut egui_kittest::Harness<'static>, pos: egui::Pos2, pressed: bool) {
        h.input_mut().events.push(egui::Event::PointerMoved(pos));
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run();
    }

    /// Card 595: one click on a list that stays open is one pick, of the row it was made on, also
    /// when the rows change between the press and the release.
    #[test]
    fn a_click_counts_once_and_for_the_row_it_was_made_on() {
        let (mut h, seen) = open_list(&["a", "b", "c", "last"], 6);
        let at = seen.borrow().2.as_ref().unwrap().rows[1].center();
        button(&mut h, at, true);
        assert_eq!(seen.borrow().1, ["b"]);
        seen.borrow_mut().0.remove(0);
        h.run();
        button(&mut h, at, false);
        assert_eq!(seen.borrow().1, ["b"], "the release picks nothing more");
        let at = seen.borrow().2.as_ref().unwrap().rows[1].center();
        button(&mut h, at, true);
        button(&mut h, at, false);
        assert_eq!(seen.borrow().1, ["b", "c"], "also when nothing moved");
    }

    /// Card 595: more rows than fit scroll; the last one stays in sight.
    #[test]
    fn a_long_list_scrolls_and_keeps_its_last_row() {
        let names: Vec<String> = (0..20).map(|i| format!("row {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (mut h, seen) = open_list(&names, 6);
        let (area, first, last) = {
            let s = seen.borrow();
            let out = s.2.as_ref().unwrap();
            (out.area, out.rows[0], out.rows[19])
        };
        assert!((area.height() - (2.0 * PAD_Y + 7.0 * ROW_PLAIN + LINE)).abs() < 3.0, "{}", area.height());
        assert!(area.contains_rect(last.shrink(1.0)), "{area} {last}");
        h.input_mut().events.push(egui::Event::PointerMoved(first.center()));
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -100.0),
            phase: egui::TouchPhase::Move,
            modifiers: Default::default(),
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(30);
        let s = seen.borrow();
        let out = s.2.as_ref().unwrap();
        assert!(out.rows[0].top() < first.top() - 20.0 && out.rows[19] == last, "{} {}", out.rows[0], out.rows[19]);
    }
}
