//! Smart Fill, as in Google Sheets: after you type a few entries in a column next to data
//! ("Ada" beside "Ada Lovelace", "Alan" beside "Alan Turing"), the rest of the column shows the
//! suggested values in grey and a small card beside the next cell offers to fill them. Accept (or Ctrl+Alt+Y) fills it as one
//! undo step; ✕ hides it for that column, and so does passing it by on two cells (card 493). With no card showing, Ctrl+Alt+Y
//! brings it up first, also where it does not come by itself (one example, a cell further down, a column that is quiet), and the
//! next press fills. Tools › Suggestion controls turns the card off.
//! The pattern is GridCraft's Flash Fill (`fill::flash_fill_preview`, StarSheets 0097).

use std::collections::HashMap;
use std::rc::Rc;

use egui::{Align2, Button, RichText, vec2};
use gridcraft_engine::core::{CellRef, Value};
use gridcraft_engine::display::cell_text;
use gridcraft_engine::model::{Sheet, Workbook};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;

use crate::workbookmark::WorkbookMark;
use crate::{house, theme};

/// Examples needed above the cell before a suggestion shows, as Sheets waits for a pattern.
const EXAMPLES: u32 = 2;
/// The cells of a column the card comes on by itself without being accepted, before the column goes quiet.
const PASSED_BY: usize = 2;
/// How many filled values the card shows.
const SHOWN: usize = 3;
/// How many suggested values are previewed in their cells (the rest fill on Accept).
const PREVIEW_CELLS: usize = 200;
/// Ctrl+Alt+Y with nothing to suggest: the words GridCraft uses for Tools › Smart Fill.
const NO_PATTERN: &str = "We looked at all the data next to your selection and didn't see a pattern for filling in values for you.";
/// The preview's grey (suggested text, as Google greys it).
const PREVIEW: egui::Color32 = theme::BOX;

/// What Smart Fill would write, for the active cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The cell the suggestion was made for (the active cell).
    pub at: CellRef,
    /// Each empty cell of the column and its new text, top to bottom.
    pub cells: Vec<(CellRef, String)>,
}

/// The suggestion for the active cell, if it is an empty cell under at least two typed entries
/// with data to their left, a pattern fits two entries that are not a heading, and it offers more
/// than the cell above once again.
pub fn suggestion(app: &SheetApp) -> Option<Suggestion> {
    let d = app.session.active()?;
    let sh = d.wb.active()?;
    let at = d.selection.active;
    if at.col == 0 || !d.selection.is_single_cell() || !sh.value(at).is_empty() || at.row < EXAMPLES {
        return None;
    }
    let left_full = |row: u32| !sh.value(CellRef::new(row, at.col - 1)).is_empty();
    if !left_full(at.row) || (1..=EXAMPLES).any(|k| sh.value(CellRef::new(at.row - k, at.col)).is_empty() || !left_full(at.row - k)) {
        return None;
    }
    let s = pattern(app)?;
    let above = cell_text(&d.wb, sh, CellRef::new(at.row - 1, at.col));
    (s.cells.iter().any(|(_, text)| *text != above) && two_entries_fit(&d.wb, sh, at)).then_some(s)
}

/// Whether the pattern for `at` has two entries behind it. GridCraft leaves the first row of the
/// data out when the others fit a pattern without it, as a heading: with a heading and one entry
/// that is always so. So with only two filled rows, the first of them at the top of the data, they
/// must fit a pattern together. (The two rows above `at` are filled, see [`suggestion`].)
fn two_entries_fit(wb: &Workbook, sh: &Sheet, at: CellRef) -> bool {
    let src = at.col - 1;
    let full = |row: u32, col: u32| !sh.value(CellRef::new(row, col)).is_empty();
    let first = at.row - 2;
    if first > 0 && full(first - 1, src) || (at.row + 1..).take_while(|row| full(*row, src)).any(|row| full(row, at.col)) {
        return true;
    }
    // The same two rows under a row with nothing filled in: there GridCraft leaves none out.
    let mut alone = Workbook::new();
    let Some(copy) = alone.sheet_mut(0) else { return false };
    for (row, from) in [at.row, first, first + 1].into_iter().enumerate() {
        for (col, from_col) in [src, at.col].into_iter().enumerate() {
            let text = cell_text(wb, sh, CellRef::new(from, from_col));
            if !text.is_empty() {
                copy.set_value(CellRef::new(row as u32, col as u32), Value::text(text.as_str()));
            }
        }
    }
    !gridcraft_engine::fill::flash_fill_preview(&alone, 0, CellRef::new(0, 1)).is_empty()
}

/// What Smart Fill can fill for the active cell, with one example or more anywhere in its column:
/// what [`accept`] would write.
fn pattern(app: &SheetApp) -> Option<Suggestion> {
    let d = app.session.active()?;
    let at = d.selection.active;
    let cells = gridcraft_engine::fill::flash_fill_preview(&d.wb, d.wb.active_sheet(), at);
    (!cells.is_empty()).then_some(Suggestion { at, cells })
}

/// Fills the column as the suggestion (or Flash Fill) says, for the active cell.
pub fn accept(app: &mut SheetApp) {
    let Some(at) = app.session.active().map(|d| d.selection.active) else { return };
    app.run_or_alert("data.flashFill", json!({ "range": at.a1() }));
}

/// Whether the suggestion card is turned off: Tools › Suggestion controls and the tick box in
/// File › Settings are this one switch. It follows the account (card 392), else this browser's key.
pub fn off() -> bool {
    match starbase_design::settings_view::smart_off_read() {
        Some(account) => account.as_deref() == Some("1"),
        None => local_off(),
    }
}

/// Turns the suggestion card on or off: on the account when it answers, else in this browser.
pub fn set_off(off: bool) {
    starbase_design::settings_view::smart_off_save(off);
}

/// This browser's own answer, before the account answers (and with no account at all).
fn local_off() -> bool {
    starbase_design::scheme::stored(starbase_design::settings_view::SMART_OFF_KEY).is_some_and(|v| v == "1")
}

/// Whether completing a typed value from the column is off (File › Settings › Suggestions, card
/// 392 slice 2): the account's answer, else this browser's key.
pub fn value_off() -> bool {
    starbase_design::settings_view::is_off(starbase_design::settings_view::VALUE_OFF_KEY)
}

/// Whether the function and name list under a formula is off (card 392 slice 2), as [`value_off`].
pub fn formula_off() -> bool {
    starbase_design::settings_view::is_off(starbase_design::settings_view::FORMULA_OFF_KEY)
}

/// Whether the answer so far under a formula being typed is off (card 642), as [`value_off`].
pub fn answer_off() -> bool {
    starbase_design::settings_view::is_off(starbase_design::settings_view::ANSWER_OFF_KEY)
}

/// Turns the answer so far on or off: kept as [`set_off`].
pub fn set_answer_off(off: bool) {
    starbase_design::settings_view::off_save(starbase_design::settings_view::ANSWER_OFF_KEY, off);
}

/// Whether the formula help box is opened to its details: as the person left it.
pub fn help_open() -> bool {
    starbase_design::settings_view::is_off(starbase_design::settings_view::HELP_OPEN_KEY)
}

/// Keeps the formula help box opened or folded, as [`set_off`].
pub fn set_help_open(open: bool) {
    starbase_design::settings_view::off_save(starbase_design::settings_view::HELP_OPEN_KEY, open);
}

/// Turns completing values from the column on or off: kept as [`set_off`], and the engine's
/// switch follows at once.
pub fn set_value_off(app: &mut SheetApp, off: bool) {
    starbase_design::settings_view::off_save(starbase_design::settings_view::VALUE_OFF_KEY, off);
    apply(app);
}

/// Turns the function and name list in formulas on or off, as [`set_value_off`].
pub fn set_formula_off(app: &mut SheetApp, off: bool) {
    starbase_design::settings_view::off_save(starbase_design::settings_view::FORMULA_OFF_KEY, off);
    apply(app);
}

/// Puts the two kept switches into the engine (`options.autoComplete` and
/// `options.formulaSuggest`), every frame: the account may answer, or change, at any time.
pub fn apply(app: &mut SheetApp) {
    app.ui.autocomplete = !value_off();
    app.ui.formula_suggest = !formula_off();
    // Our own box shows the function's parts (formulabox.rs, card 642).
    app.ui.function_hint = false;
}

/// The card's state between frames.
#[derive(Default)]
pub struct SmartFill {
    /// What the suggestion was worked out from (workbook, sheet, cell, asked for), so it is worked
    /// out again only when one of them changes.
    from: Option<(WorkbookMark, usize, CellRef, bool)>,
    pub(crate) shown: Option<Rc<Suggestion>>,
    /// The file and the sheet's name the card is for. (A sheet's place moves when others add sheets, and
    /// its `uid` is a new one after each change from someone else.)
    place: Option<(u64, String)>,
    /// Counts the cards: another suggestion, sheet or file is another card. Its buttons are new
    /// ones then, so a click begun on the old card never fills what the new one shows.
    turn: u64,
    /// The card (its `turn`) the last frame drew; `None` when it had none.
    on_screen: Option<u64>,
    /// The cell Ctrl+Alt+Y asked for a card for: it shows there with any pattern, also after ✕.
    asked: Option<CellRef>,
    /// What became of the cards that came by themselves, by file, sheet name and column, while
    /// the page is open.
    offers: HashMap<(u64, String, u32), Offers>,
    /// The cell such a card is for now: it stays there until the person goes to another cell.
    staying: Option<CellRef>,
}

/// The cards of one column that came by themselves since the last Accept (card 493).
#[derive(Default)]
struct Offers {
    /// The cells they came on.
    cells: Vec<CellRef>,
    /// One was closed with ✕ or Escape.
    closed: bool,
}

impl SmartFill {
    /// The offers of column `col` on the sheet the card is for.
    fn column(&mut self, col: u32) -> &mut Offers {
        let (file, sheet) = self.place.clone().unwrap_or_default();
        self.offers.entry((file, sheet, col)).or_default()
    }

    /// Whether the card comes on `at` by itself: not in a column where one was closed, or passed
    /// by on [`PASSED_BY`] cells. Counts the cell.
    fn comes(&mut self, at: CellRef) -> bool {
        if self.staying == Some(at) {
            return true;
        }
        let offers = self.column(at.col);
        if offers.closed || offers.cells.len() >= PASSED_BY {
            return false;
        }
        if !offers.cells.contains(&at) {
            offers.cells.push(at);
        }
        self.staying = Some(at);
        true
    }

    /// Accepted: the column starts anew.
    fn accepted(&mut self, col: u32) {
        *self.column(col) = Offers::default();
    }

    /// Ctrl+Alt+Y was pressed: whether it fills now. It fills only what the card had on the screen
    /// when the key was pressed: someone else's change can arrive in the same frame, or have closed
    /// the card just before. With no such card this press shows it (and the cell, if that was
    /// scrolled away), or says that there is no pattern. With the suggestions turned off there is
    /// no card, and the key does what the menu's Smart Fill does.
    pub fn key(&mut self, app: &mut SheetApp, ctx: &egui::Context) -> bool {
        if off() {
            return true;
        }
        if app.dialog.is_some() {
            return false;
        }
        self.refresh(app);
        if let Some(s) = self.shown.clone().filter(|_| self.on_screen == Some(self.turn)) {
            self.asked = None;
            self.accepted(s.at.col);
            return true;
        }
        self.asked = app.session.active().map(|d| d.selection.active);
        self.refresh(app);
        if self.shown.is_some() {
            app.grid.ensure_visible = true;
            ctx.request_repaint();
        } else {
            house::toast(ctx, NO_PATTERN);
        }
        false
    }

    /// Works the suggestion out again if the workbook, the sheet or the cell is another one.
    fn refresh(&mut self, app: &SheetApp) {
        let Some(d) = app.session.active() else { return };
        let name = d.wb.active().map_or("", |sh| sh.name.as_str());
        if self.place.as_ref().is_none_or(|(file, sheet)| *file != d.uid || sheet != name) {
            self.place = Some((d.uid, name.to_string()));
            self.turn += 1;
            self.asked = None;
            self.staying = None;
        }
        if off() {
            // Turned off (here or in File > Settings): the card goes at once, and works the
            // suggestion out again when it is turned back on.
            self.shown = None;
            self.from = None;
            self.asked = None;
            return;
        }
        let (sheet, at) = (d.wb.active_sheet(), d.selection.active);
        self.asked = self.asked.filter(|c| *c == at);
        self.staying = self.staying.filter(|c| *c == at);
        let asked = self.asked.is_some();
        if self.from.as_ref().is_some_and(|(m, s, c, a)| *s == sheet && *c == at && *a == asked && m.matches(d)) {
            return;
        }
        self.from = Some((WorkbookMark::of(d), sheet, at, asked));
        let new = if asked { pattern(app) } else { suggestion(app) }.map(Rc::new);
        if new != self.shown {
            self.turn += 1;
            self.shown = new;
        }
        if self.shown.is_none() {
            self.asked = None;
        }
    }

    pub fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        // The other two suggestion switches (card 392 slice 2) follow what is kept.
        apply(app);
        self.refresh(app);
        self.on_screen = None;
        let Some(s) = self.shown.clone() else { return };
        if app.session.active().is_none() || app.editor.is_some() || app.dialog.is_some() {
            return;
        }
        let Some(rect) = crate::linkcard::cell_rect(app, s.at) else { return };
        if app.grid.cells_rect.is_some_and(|r| !r.contains(rect.left_top() + vec2(1.0, 1.0))) {
            return;
        }
        if self.asked.is_none() && !self.comes(s.at) {
            return;
        }
        // Google's grey preview: each suggested value in its own cell, until accepted or hidden.
        if let Some(clip) = app.grid.cells_rect {
            let painter = ctx.layer_painter(crate::linkcard::over_cells()).with_clip_rect(clip);
            for (cell, text) in s.cells.iter().take(PREVIEW_CELLS) {
                let Some(r) = crate::linkcard::cell_rect(app, *cell) else { continue };
                if !clip.intersects(r) {
                    continue;
                }
                let font = egui::FontId::proportional((r.height() * 0.55).clamp(house::NOTE, house::BODY + 2.0));
                painter.with_clip_rect(r.intersect(clip)).text(r.left_center() + vec2(house::XS, 0.0), Align2::LEFT_CENTER, text, font, PREVIEW);
            }
        }
        let mut close = false;
        let mut fill = false;
        egui::Area::new(egui::Id::unique("starsheets_smart_fill"))
            .fixed_pos(rect.right_top() + vec2(house::S, 0.0))
            .pivot(Align2::LEFT_TOP)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                house::card_frame().show(ui, |ui| ui.push_id(self.turn, |ui| card_body(ui, &s, &mut close, &mut fill)));
            });
        if close || starbase_design::typing::escape_pressed(ctx) {
            self.asked = None;
            // Only a card that would come back by itself is kept away: closing one that was asked
            // for leaves the column as it was.
            if suggestion(app).is_some() {
                self.column(s.at.col).closed = true;
                self.staying = None;
            }
        } else {
            self.on_screen = Some(self.turn);
        }
        if fill {
            accept(app);
            self.accepted(s.at.col);
            self.shown = None;
            self.asked = None;
        }
    }
}

/// What the card shows: title, note, the suggested values, Accept. Every colour comes from the same theme
/// source as the card's fill (`theme::card()`), so it reads in the light and the dark look (card 306).
fn card_body(ui: &mut egui::Ui, s: &Suggestion, close: &mut bool, fill: &mut bool) {
    ui.set_max_width(300.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Smart Fill").size(house::LABEL).strong().color(theme::text()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            *close = ui.add(Button::new(RichText::new("×").size(14.0)).frame(false)).on_hover_text("Dismiss").clicked();
        });
    });
    let n = s.cells.len();
    house::note(ui, &format!("Fill {n} {} following the pattern:", if n == 1 { "cell" } else { "cells" }));
    ui.add_space(house::XS);
    for (_, text) in s.cells.iter().take(SHOWN) {
        ui.label(RichText::new(text).size(house::BODY).color(theme::text()));
    }
    if n > SHOWN {
        house::note(ui, "…");
    }
    ui.add_space(house::S);
    ui.horizontal(|ui| {
        *fill = ui.add(house::primary("Accept")).on_hover_text("Ctrl+Alt+Y").clicked();
        house::note(ui, "Ctrl+Alt+Y");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn app(cells: &[(&str, &str)], at: &str) -> SheetApp {
        let mut app = SheetApp::new(gridcraft_engine::Session::new(), gridcraft_ui_egui::Services::default());
        app.session.execute("file.new", json!({})).unwrap();
        for (cell, v) in cells {
            app.session.execute("cell.set", json!({"cell": cell, "input": v})).unwrap();
        }
        app.session.execute("selection.set", json!({"range": at})).unwrap();
        app
    }

    #[test]
    fn suggests_after_two_examples_and_fills_the_rest() {
        let names = [("A1", "Ada Lovelace"), ("A2", "Alan Turing"), ("A3", "Grace Hopper"), ("A4", "Edsger Dijkstra")];
        let mut cells = names.to_vec();
        cells.extend([("B1", "Ada"), ("B2", "Alan")]);
        let mut a = app(&cells, "B3");
        let s = suggestion(&a).expect("a suggestion");
        assert_eq!(s.cells.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["Grace", "Edsger"]);
        accept(&mut a);
        let sh = a.session.active().unwrap().wb.active().unwrap();
        assert_eq!(sh.input_text(CellRef::parse("B4").unwrap()), "Edsger");

        let one = app(&[names[0], names[1], ("B1", "Ada")], "B2");
        assert!(suggestion(&one).is_none(), "one example is not a pattern yet");
        let typed = app(&cells, "B2");
        assert!(suggestion(&typed).is_none(), "the active cell isn't empty");
        let no_left = app(&[("B1", "x"), ("B2", "y")], "B3");
        assert!(suggestion(&no_left).is_none(), "nothing to the left");
    }

    /// Every text colour in the shapes the card painted, with the card's own fill (first opaque rectangle).
    fn painted(ctx: &egui::Context, layer: egui::LayerId) -> (egui::Color32, Vec<(String, egui::Color32)>) {
        fn walk(shape: &egui::Shape, fill: &mut Option<egui::Color32>, texts: &mut Vec<(String, egui::Color32)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, fill, texts)),
                egui::Shape::Rect(r) if fill.is_none() && r.fill.a() == 255 => *fill = Some(r.fill),
                egui::Shape::Text(t) => {
                    let colour = t.override_text_color.unwrap_or_else(|| t.galley.job.sections[0].format.color);
                    texts.push((t.galley.text().to_string(), colour));
                }
                _ => {}
            }
        }
        let (mut fill, mut texts) = (None, Vec::new());
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            list.all_entries().for_each(|c| walk(&c.shape, &mut fill, &mut texts));
        });
        (fill.expect("the card's fill"), texts)
    }

    /// Card 306: the title, the note and the suggested values read against the card's fill (4.5:1) in the
    /// light and the dark look (the card went dark with the system scheme while its text stayed light-theme).
    /// Real input: kittest (colours checked against the box fill).
    #[test]
    fn the_box_text_reads_against_its_fill_in_light_and_dark() {
        let s = Suggestion {
            at: CellRef::parse("B3").unwrap(),
            cells: vec![(CellRef::parse("B3").unwrap(), "South Leicester".into()), (CellRef::parse("B4").unwrap(), "North Leicester".into())],
        };
        for dark in [false, true] {
            crate::theme::set_photo_dark(dark);
            let seen = std::cell::RefCell::new(None);
            let mut harness = egui_kittest::Harness::new_ui(|ui| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                house::card_frame().show(ui, |ui| card_body(ui, &s, &mut false, &mut false));
                // The frame's shapes are still in this pass's paint list (they are drained when the pass ends).
                *seen.borrow_mut() = Some(painted(ui.ctx(), ui.layer_id()));
            });
            harness.run();
            drop(harness.get_by_label("Smart Fill"));
            let (fill, texts) = seen.borrow_mut().take().expect("the card was painted");
            let hex = |c: egui::Color32| u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
            for want in ["Smart Fill", "Fill 2 cells following the pattern:", "South Leicester", "North Leicester"] {
                let (_, colour) = texts.iter().find(|(t, _)| t == want).unwrap_or_else(|| panic!("{want:?} not painted (dark={dark})"));
                let r = starbase_design::contrast(hex(*colour), hex(fill));
                assert!(r >= 4.5, "{want:?} is {r:.2}:1 on the card (dark={dark})");
            }
            let (_, value) = texts.iter().find(|(t, _)| t == "South Leicester").unwrap();
            assert_eq!(*value, crate::theme::text(), "values use the body text colour (dark={dark})");
        }
        crate::theme::set_photo_dark(false);
    }
}
