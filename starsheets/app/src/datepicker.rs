//! Sheets' date picker opens when editing a date-validation cell or double-clicking a cell
//! formatted as a date. Choosing a day writes that date to the cell.

use egui::{Align2, Ui, vec2};
use gridcraft_engine::core::{CellRef, Value, date::datetime_from_serial};
use gridcraft_engine::model::ValidationKind;
use gridcraft_engine::numfmt::{FormatKind, NumberFormat};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;
use starbase_design::days;
use starbase_design::ui::{Calendar, calendar};

use crate::cfpanel::date_number;

#[cfg(target_arch = "wasm32")]
const TEST_STATE: &str = "starsheets_date_picker_test_state";

type EditedCell = (u64, usize, CellRef);

#[derive(Default)]
pub struct DatePicker {
    /// The cell being edited and the month on show (year, month 1-12).
    shown: Option<(EditedCell, i64, i64)>,
    year_menu_open: bool,
}

impl DatePicker {
    /// Call after GridCraft's UI ran.
    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        let previously_shown = self.shown.take();
        let year_menu_open = std::mem::take(&mut self.year_menu_open);
        let Some(ed) = app.editor.as_ref() else { return };
        if app.view_key() != Some((ed.doc, ed.sheet)) {
            return;
        }
        // Card 533: a cell that lost its place (opencell.rs) has none to write the day to.
        if app.session.active().is_none_or(|d| ed.sheet_in(&d.wb).is_none()) {
            return;
        }
        let cell = ed.cell;
        let target = (ed.doc, ed.sheet, cell);
        let already_open = previously_shown.filter(|(key, ..)| *key == target);
        let Some(rect) = crate::linkcard::cell_rect(app, cell) else { return };
        if already_open.is_none() && !has_date_rule(app, cell) {
            let double_clicked = ui.input(|i| {
                i.pointer.button_double_clicked(egui::PointerButton::Primary) && i.pointer.interact_pos().is_some_and(|p| rect.contains(p))
            });
            if ed.from_formula_bar || !double_clicked || !has_date_format(app, cell) {
                return;
            }
        }
        let pos = rect.left_bottom();
        if app.grid.cells_rect.is_some_and(|r| !r.contains(pos - vec2(0.0, 6.0))) {
            return;
        }
        let today = today_serial();
        // The date in the cell (or being typed), else today.
        let current = cell_serial(app, cell);
        let (_, mut year, mut month) = already_open.unwrap_or_else(|| {
            let (year, month, _) = ymd(current.unwrap_or(today));
            (target, year.clamp(starbase_design::ui::calendar::MIN_YEAR, starbase_design::ui::calendar::MAX_YEAR), month)
        });
        let mut picked = None;
        egui::Area::new(egui::Id::unique("starsheets_date_picker"))
            .fixed_pos(pos + vec2(0.0, 4.0))
            .pivot(Align2::LEFT_TOP)
            .order(egui::Order::Foreground)
            .movable(false)
            .show(ui.ctx(), |ui| {
                crate::house::card_frame().show(ui, |ui| {
                    let mut cal = Calendar { year, month, year_menu_open };
                    let ctx = ui.ctx().clone();
                    let out =
                        calendar(ui, crate::theme::look(), &mut cal, current, today, false, &mut |name, rect| crate::house::target(&ctx, name, rect));
                    (year, month, self.year_menu_open) = (cal.year, cal.month, cal.year_menu_open);
                    picked = out.picked;
                });
            });
        if let Some(day) = picked {
            let (y, m, d) = ymd(day);
            app.cancel_edit();
            app.run_or_alert("cell.set", json!({ "cell": cell.a1(), "input": format!("{y:04}-{m:02}-{d:02}") }));
        } else {
            self.shown = Some((target, year, month));
            #[cfg(target_arch = "wasm32")]
            {
                let frame = ui.ctx().cumulative_frame_nr();
                ui.ctx().data_mut(|data| data.insert_temp(egui::Id::unique(TEST_STATE), (frame, year, month)));
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn test_state(ctx: &egui::Context) -> Option<serde_json::Value> {
    let (frame, year, month) = ctx.data(|data| data.get_temp::<(u64, i64, i64)>(egui::Id::unique(TEST_STATE)))?;
    // A snapshot can be taken before the picker paints in the same frame.
    (frame + 1 >= ctx.cumulative_frame_nr()).then(|| json!({ "year": year, "month": month }))
}

/// Whether the cell's validation rule is about dates.
fn has_date_rule(app: &SheetApp, cell: CellRef) -> bool {
    app.session
        .active()
        .and_then(|d| d.wb.active())
        .and_then(|sh| sh.validations.iter().find(|v| v.ranges.iter().any(|r| r.contains(cell))))
        .is_some_and(|v| v.kind == ValidationKind::Date)
}

fn has_date_format(app: &SheetApp, cell: CellRef) -> bool {
    app.session
        .active()
        .and_then(|doc| {
            let style = doc.wb.active()?.style_id(cell);
            Some(NumberFormat::parse(doc.wb.styles.get(style).num_fmt.as_str()).kind() == FormatKind::Date)
        })
        .unwrap_or(false)
}

/// The date in the editor's text, else the cell's stored date.
fn cell_serial(app: &SheetApp, cell: CellRef) -> Option<i64> {
    let d = app.session.active()?;
    let calendar_day = |n| {
        let date = datetime_from_serial(d.wb.date_system, n)?;
        date_number(&format!("{}/{}/{}", date.day, date.month, date.year))
    };
    if let Some(ed) = &app.editor {
        let v = gridcraft_engine::core::parse::parse_input(&ed.text, d.wb.date_system).value;
        if let Some(day) = v.as_f64().and_then(calendar_day) {
            return Some(day);
        }
    }
    match d.wb.active()?.value(cell) {
        Value::Number(n) => calendar_day(n),
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn today_serial() -> i64 {
    // Local date: the browser's clock minus its time-zone offset.
    let ms = js_sys::Date::now() - js_sys::Date::new_0().get_timezone_offset() * 60_000.0;
    (ms / 86_400_000.0).floor() as i64 + 25_569
}

/// Card 148 2h review low: today's date in UTC, the basis of the server's Bin stamps and its
/// 30-day purge, so a Bin never shows more days than are really kept.
#[cfg(target_arch = "wasm32")]
pub(crate) fn today_utc_serial() -> i64 {
    (js_sys::Date::now() / 86_400_000.0).floor() as i64 + 25_569
}

/// Native has no time zone here: the same as `today_serial` (UTC). Only the browser's Bins call it.
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(crate) fn today_utc_serial() -> i64 {
    today_serial()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn today_serial() -> i64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (s / 86_400) as i64 + 25_569
}

#[cfg(test)]
fn serial(y: i64, m: i64, d: i64) -> i64 {
    days::day(y, m, d)
}

/// A spreadsheet date number as (year, month, day).
pub(crate) fn ymd(n: i64) -> (i64, i64, i64) {
    days::ymd(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_maths_match_the_sheet() {
        let n = serial(2020, 10, 20);
        assert_eq!(n, crate::cfpanel::date_number("20/10/2020").unwrap());
        assert_eq!(ymd(n), (2020, 10, 20));
        assert_eq!(ymd(serial(2024, 2, 29)), (2024, 2, 29));
    }
}
