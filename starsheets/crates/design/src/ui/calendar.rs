//! The shared calendar (card 124, taken from Sheets' date picker): a month menu, a year menu, ‹ ›,
//! seven columns Monday first over six weeks, and "Today" (plus "Clear" when asked). It holds no
//! data: the app keeps a [`Calendar`] (the month on show), passes the chosen day and today, and
//! puts the calendar inside its own popup (Sheets under a cell, Kanban under the Due field). Days
//! are [`crate::days`] numbers.
//!
//! Test names (via the `target` callback): `date-picker:month`, `date-picker:month-<1-12>`,
//! `date-picker:year`, `date-picker:year-<y>`, `date-picker:previous`, `date-picker:next`,
//! `date-picker:day-<0-41>`, `date-picker:today`, `date-picker:clear`.

use super::{Look, quiet_button, rgb};
use crate::current::{radius, size, text};
use crate::days::{MONTHS, day, weekday, ymd};
use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Ui, vec2};

/// Day cell size; the calendar is 7 of these wide.
pub const CELL: f32 = 36.0;
pub const MIN_YEAR: i64 = 1900;
pub const MAX_YEAR: i64 = 9999;
const YEAR_ROW: f32 = 28.0;
const YEAR_MENU_HEIGHT: f32 = YEAR_ROW * 8.0;
const BLUE: Color32 = rgb(crate::current::sheets::BLUE);

/// The month on show, and whether the year menu was open last frame (so it scrolls to the year
/// only when it opens).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Calendar {
    pub year: i64,
    pub month: i64,
    pub year_menu_open: bool,
}

impl Calendar {
    /// Showing the month of `day` (a day number), year kept inside the calendar's range.
    pub fn at(n: i64) -> Self {
        let (y, m, _) = ymd(n);
        Calendar { year: y.clamp(MIN_YEAR, MAX_YEAR), month: m, year_menu_open: false }
    }
}

/// What the calendar did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CalendarOut {
    /// A day was clicked (or "Today").
    pub picked: Option<i64>,
    /// "Clear" was clicked.
    pub cleared: bool,
}

/// Draws the calendar into `ui` (the app's popup frame). `current` is the chosen day (filled blue),
/// `today` has blue numbers; `with_clear` adds "Clear" after "Today". `target` is told where
/// each control is, for the app's test hook.
pub fn calendar(
    ui: &mut Ui,
    look: &Look,
    cal: &mut Calendar,
    current: Option<i64>,
    today: i64,
    with_clear: bool,
    target: &mut dyn FnMut(&str, Rect),
) -> CalendarOut {
    let mut out = CalendarOut::default();
    ui.set_width(CELL * 7.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        month_menu(ui, &mut cal.month, target);
        cal.year_menu_open = year_menu(ui, look, &mut cal.year, cal.year_menu_open, target);
        if month_arrow(ui, look, "‹", "Previous month", "date-picker:previous", target) {
            (cal.year, cal.month) = shift_month(cal.year, cal.month, -1);
        }
        if month_arrow(ui, look, "›", "Next month", "date-picker:next", target) {
            (cal.year, cal.month) = shift_month(cal.year, cal.month, 1);
        }
    });
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(CELL * 7.0, CELL * 7.0), Sense::hover());
    let p = ui.painter().clone();
    for (i, d) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
        p.text(r.min + vec2(CELL * (i as f32 + 0.5), CELL * 0.5), Align2::CENTER_CENTER, *d, egui::FontId::proportional(13.0), look.text);
    }
    // Monday on or before the 1st, then six weeks.
    let first = day(cal.year, cal.month, 1);
    let start = first - weekday(first);
    for k in 0..42 {
        let n = start + k;
        let (y, m, d) = ymd(n);
        let c = r.min + vec2(CELL * ((k % 7) as f32 + 0.5), CELL * ((k / 7) as f32 + 1.5));
        let hit = Rect::from_center_size(c, vec2(CELL, CELL));
        let valid = (MIN_YEAR..=MAX_YEAR).contains(&y);
        let resp = ui.interact(hit, ui.scope_id().with(("day", k)), if valid { Sense::click() } else { Sense::hover() });
        target(&format!("date-picker:day-{k}"), hit);
        let chosen = current == Some(n);
        if chosen {
            p.circle_filled(c, 15.0, BLUE);
        } else if resp.hovered() {
            p.circle_filled(c, 15.0, look.hover);
        }
        let colour = if chosen {
            Color32::WHITE
        } else if m != cal.month {
            Color32::from_gray(0xA0)
        } else if n == today {
            BLUE
        } else {
            look.text
        };
        p.text(c, Align2::CENTER_CENTER, d.to_string(), egui::FontId::proportional(14.0), colour);
        if valid && resp.clicked() {
            out.picked = Some(n);
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let t = ui.add(text_button("Today"));
        target("date-picker:today", t.rect);
        if t.clicked() {
            out.picked = Some(today);
        }
        if with_clear {
            let c = ui.add(text_button("Clear"));
            target("date-picker:clear", c.rect);
            out.cleared = c.clicked();
        }
    });
    out
}

/// A blue text button (Sheets' "Today").
fn text_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_string()).size(text::BODY).strong().color(BLUE))
        .frame_when_inactive(false)
        .corner_radius(CornerRadius::same(radius::BUTTON))
        .min_size(vec2(size::ROW_HEIGHT, size::ROW_HEIGHT))
}

fn month_menu(ui: &mut Ui, month: &mut i64, target: &mut dyn FnMut(&str, Rect)) {
    let response = egui::ComboBox::from_id_salt("date_picker_month")
        .selected_text(MONTHS[(*month - 1) as usize])
        .width(99.0)
        .show_ui(ui, |ui| {
            for (i, name) in MONTHS.iter().enumerate() {
                let value = i as i64 + 1;
                let row = ui.selectable_value(month, value, *name);
                target(&format!("date-picker:month-{value}"), row.rect);
            }
        })
        .response;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Month"));
    target("date-picker:month", response.rect);
}

fn year_menu(ui: &mut Ui, look: &Look, year: &mut i64, was_open: bool, target: &mut dyn FnMut(&str, Rect)) -> bool {
    let response = ui.add_sized(vec2(58.0, ui.spacing().interact_size.y), quiet_button(look, None, &format!("{year}   "), false));
    // The arrow is painted, not a "▾" glyph: an app's fonts may not have it (kittest's default fonts do not).
    let c = egui::pos2(response.rect.right() - 12.0, response.rect.center().y);
    ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 2.5)], look.text, egui::Stroke::NONE));
    target("date-picker:year", response.rect);
    egui::Popup::menu(&response)
        .id(egui::Id::unique("date_picker_year"))
        .show(|ui| {
            ui.set_min_width(response.rect.width());
            let mut scroll = egui::ScrollArea::vertical().max_height(YEAR_MENU_HEIGHT);
            if !was_open {
                let stride = YEAR_ROW + ui.spacing().item_spacing.y;
                scroll = scroll.vertical_scroll_offset(((*year - MIN_YEAR) as f32 * stride - YEAR_MENU_HEIGHT / 2.0).max(0.0));
            }
            scroll.show_rows(ui, YEAR_ROW, (MAX_YEAR - MIN_YEAR + 1) as usize, |ui, rows| {
                for index in rows {
                    let value = MIN_YEAR + index as i64;
                    let row = ui.add_sized(vec2(ui.available_width(), YEAR_ROW), egui::Button::selectable(*year == value, value.to_string()));
                    if row.rect.intersects(ui.clip_rect()) {
                        target(&format!("date-picker:year-{value}"), row.rect);
                    }
                    if row.clicked() {
                        *year = value;
                        ui.close();
                    }
                }
            });
        })
        .is_some()
}

fn month_arrow(ui: &mut Ui, look: &Look, glyph: &str, label: &str, name: &str, target: &mut dyn FnMut(&str, Rect)) -> bool {
    let response = ui.add_sized(vec2(32.0, 32.0), quiet_button(look, None, glyph, false)).on_hover_text(label);
    target(name, response.rect);
    response.clicked()
}

/// `delta` months on, kept inside the calendar's years.
pub fn shift_month(year: i64, month: i64, delta: i64) -> (i64, i64) {
    let index = (year * 12 + month - 1 + delta).clamp(MIN_YEAR * 12, MAX_YEAR * 12 + 11);
    (index / 12, index % 12 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_navigation_carries_the_year_and_respects_calendar_limits() {
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2027, 1, -1), (2026, 12));
        assert_eq!(shift_month(MIN_YEAR, 1, -1), (MIN_YEAR, 1));
        assert_eq!(shift_month(MAX_YEAR, 12, 1), (MAX_YEAR, 12));
        assert_eq!(Calendar::at(day(2026, 12, 5)), Calendar { year: 2026, month: 12, year_menu_open: false });
    }

    /// Clicks a named calendar control in a kittest harness and returns what the calendar did.
    fn click(name: &str, with_clear: bool) -> (CalendarOut, Calendar) {
        use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
        let today = day(2026, 12, 1);
        let state = Rc::new(RefCell::new((Calendar::at(today), CalendarOut::default(), BTreeMap::<String, Rect>::new())));
        let s = state.clone();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 360.0)).build_ui(move |ui| {
            let mut st = s.borrow_mut();
            let (cal, out, names) = &mut *st;
            let got = calendar(ui, &Look::LIGHT, cal, Some(day(2026, 12, 5)), today, with_clear, &mut |n, r| {
                names.insert(n.to_string(), r);
            });
            if got != CalendarOut::default() {
                *out = got;
            }
        });
        // House fonts before the calendar's first real frame (a font added inside a frame panics in kittest).
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run();
        let at = state.borrow().2.get(name).unwrap_or_else(|| panic!("{name} drawn")).center();
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.run();
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.run();
        }
        let st = state.borrow();
        (st.1, st.0)
    }

    #[test]
    fn clicking_a_day_today_clear_and_next_month() {
        // December 2026 starts on a Tuesday: cell 0 is Monday 30 Nov, cell 5 is Saturday 5 Dec.
        assert_eq!(click("date-picker:day-5", false).0.picked, Some(day(2026, 12, 5)));
        assert_eq!(click("date-picker:day-0", false).0.picked, Some(day(2026, 11, 30)));
        assert_eq!(click("date-picker:today", true).0.picked, Some(day(2026, 12, 1)));
        assert!(click("date-picker:clear", true).0.cleared);
        let (out, cal) = click("date-picker:next", false);
        assert_eq!(out, CalendarOut::default());
        assert_eq!((cal.year, cal.month), (2027, 1));
    }
}
