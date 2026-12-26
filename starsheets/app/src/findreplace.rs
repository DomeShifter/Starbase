//! Edit › Find and replace (Ctrl+H), after Google Sheets: Find, Replace with, Search (all sheets,
//! this sheet or a range), Match case, Match entire cell contents, Search using regular
//! expressions, Also search within formulas; Find, Replace, Replace all and Done. Takes over
//! GridCraft's Find dialog. Ctrl+F opens Sheets' small find bar instead (top right): this sheet
//! only, "n of N", ↑ ↓ (or Enter / Shift+Enter) through the matches, ⋮ for the full Find and
//! replace, ✕ (or Esc) to close.
//!
//! Replace works on what a cell shows, which can be less than what it holds (card 645). So one
//! function, `decide`, judges every cell: it is changed only when nothing is lost that the person
//! can't see, else left alone and counted, with the reason in the window.

use std::collections::BTreeMap;

use egui::{RichText, vec2};
use gridcraft_engine::core::{CellRef, RangeRef, Value, split_sheet};
use gridcraft_engine::model::{Cell, Visibility, Workbook};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;

use crate::house;
use crate::workbookmark::WorkbookMark;

const SCOPES: &[&str] = &["All sheets", "This sheet", "Specific range"];

#[derive(Default)]
pub struct FindReplace {
    open: bool,
    find: String,
    with: String,
    scope: usize,
    range: String,
    match_case: bool,
    whole: bool,
    regex: bool,
    formulas: bool,
    /// What happened last ("Result 2 of 5", "No results for …"), when it wasn't Replace all.
    status: String,
    /// What the last Replace all did, while it is still so.
    done: Option<Done>,
    /// Whether Replace all would change more cells than Undo brings back, worked out once per wish.
    many: Option<Many>,
    /// Somebody else has the file open (`others_here`; only a browser knows, so tests say it here).
    #[cfg(not(target_arch = "wasm32"))]
    others: bool,
    focus: bool,
    /// The Ctrl+F bar: open, its text, focus wanted, the match shown and how many there are.
    bar: bool,
    bar_text: String,
    bar_focus: bool,
    bar_at: Option<usize>,
    bar_count: usize,
}

/// How many changed cells Undo brings back for certain: each is one step, and a file that isn't
/// edited live keeps 100 of them (the engine's `UNDO_LIMIT`; the server keeps more).
const UNDO_KEPT: usize = 100;
/// Typing pauses this long before `Many` is worked out: it can mean reading every cell.
const PAUSE: f64 = 0.4;

/// Why a cell that shows the words is left alone, in the order the reasons are named.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    HiddenSheet,
    HiddenLine,
    Merged,
    Protected,
    Refused,
    Formula,
    BadFormula,
    Python,
    Picture,
    Rounded,
    Date,
    NoNumber,
    ShownOtherwise,
    Format,
    TextFormat,
    TurnsFormula,
    Logical,
    Error,
    /// Last: it can say what to do instead.
    Mark,
}

impl Why {
    /// For one cell, and for several after their number.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Why::HiddenSheet => ("on a hidden sheet", "on hidden sheets"),
            Why::HiddenLine => ("in a hidden row or column", "in hidden rows or columns"),
            Why::Merged => ("under a merged cell", "under merged cells"),
            Why::Protected => ("protected", "protected"),
            Why::Refused => ("that can't be changed here", "that can't be changed here"),
            Why::Formula => ("a formula", "formulas"),
            Why::BadFormula => ("a formula that would stop working", "formulas that would stop working"),
            Why::Python => ("a Python cell", "Python cells"),
            Why::Picture => ("a picture", "pictures"),
            Why::Rounded => ("a rounded number", "rounded numbers"),
            Why::Date => ("a date or time", "dates or times"),
            Why::NoNumber => ("a number that would become text", "numbers that would become text"),
            Why::ShownOtherwise => ("a number its format would show differently", "numbers their format would show differently"),
            Why::Format => ("a number in a special format", "numbers in a special format"),
            Why::TextFormat => ("text its format adds words to", "texts their format adds words to"),
            Why::TurnsFormula => ("text that would become a formula", "texts that would become formulas"),
            Why::Logical => ("a TRUE or FALSE", "TRUE or FALSE"),
            Why::Error => ("an error", "errors"),
            Why::Mark => ("a number with a currency sign, % or thousands mark", "numbers with a currency sign, % or thousands mark"),
        }
    }

    /// What the person can do instead, for `n` cells.
    fn instead(self, n: usize) -> &'static str {
        match self {
            Why::Mark if n == 1 => ": change it by typing",
            Why::Mark => ": change those by typing",
            _ => "",
        }
    }

    fn counted(self, n: usize) -> String {
        let (one, many) = self.words();
        if n == 1 { format!("1 {}", one.trim_start_matches("an ").trim_start_matches("a ")) } else { format!("{n} {many}") }
    }
}

/// What Replace writes in a cell. Text and numbers are stored as they are, not read as typed.
#[derive(Clone, Debug, PartialEq)]
enum New {
    Text(String),
    Number(f64),
    Formula(String),
}

/// What Replace does with one cell.
#[derive(Clone, Debug, PartialEq)]
enum Judged {
    /// The words aren't in it.
    Nothing,
    /// They are, and putting the new ones in changes nothing.
    Same,
    Leave(Why),
    Write(New),
}

/// What a Replace all did.
struct Done {
    changed: usize,
    left: BTreeMap<Why, usize>,
    /// The cells it wrote, by sheet name, with what they held right after.
    wrote: Vec<(String, CellRef, Option<Cell>)>,
    /// The spreadsheet when `wrote` was last found in it.
    seen: Option<WorkbookMark>,
}

impl Done {
    /// The sentence, with the first `named` reasons by name and the others as a number; with what
    /// to do `instead`, or without.
    fn says(&self, named: usize, instead: bool) -> String {
        let mut out = match self.changed {
            0 => "Nothing changed.".to_string(),
            1 => "1 cell changed.".to_string(),
            n => format!("{n} cells changed."),
        };
        let total: usize = self.left.values().sum();
        if total == 0 {
            return out;
        }
        // The one that can say what to do is always named, at the end.
        let (last, mut rest): (Vec<_>, Vec<_>) = self.left.iter().map(|(w, n)| (*w, *n)).partition(|(w, _)| *w == Why::Mark);
        rest.sort_by_key(|(w, n)| (std::cmp::Reverse(*n), *w));
        let others: usize = rest.iter().skip(named).map(|(_, n)| n).sum();
        let mut parts: Vec<String> = rest.iter().take(named).map(|(w, n)| w.counted(*n)).collect();
        if others > 0 {
            parts.push(format!("{others} for {}", if parts.is_empty() && last.is_empty() { "several reasons" } else { "other reasons" }));
        }
        parts.extend(last.iter().map(|(w, n)| w.counted(*n) + if instead { w.instead(*n) } else { "" }));
        out += &format!(" {total} left alone: {}.", parts.join(", "));
        out
    }

    /// Shows the sentence that names most in no more than two lines; the whole of it on hover.
    fn show(&self, ui: &mut egui::Ui) {
        let font = egui::FontId::proportional(house::BODY);
        let width = ui.available_width();
        let fits = |text: &String| ui.painter().layout(text.clone(), font.clone(), egui::Color32::PLACEHOLDER, width).rows.len() <= 2;
        let whole = self.says(self.left.len(), true);
        let shorter = (0..=self.left.len()).rev().flat_map(|n| [(n, true), (n, false)]).map(|(n, instead)| self.says(n, instead));
        let text = shorter.into_iter().find(fits).unwrap_or_else(|| self.says(0, false));
        let folded = text != whole;
        let r = ui.label(RichText::new(text).size(house::BODY));
        if folded {
            r.on_hover_text(whole);
        }
    }

    /// Whether every cell it wrote still holds that. Not when the server refused the change (it is
    /// undone here then, with its own message), when it was undone, or when somebody changed it.
    fn stands(&mut self, app: &SheetApp) -> bool {
        let Some(d) = app.session.active() else { return false };
        if self.seen.as_ref().is_some_and(|m| m.matches(d)) {
            return true;
        }
        let holds = |(sheet, at, was): &(String, CellRef, Option<Cell>)| {
            let now = d.wb.sheets.iter().find(|s| s.name == *sheet).and_then(|s| s.cell(*at));
            holds_same(was.as_ref(), now)
        };
        let all = self.wrote.iter().all(holds);
        self.seen = all.then(|| WorkbookMark::of(d));
        all
    }
}

/// The same formula, or the same value where there is none (a formula's result may change).
fn holds_same(a: Option<&Cell>, b: Option<&Cell>) -> bool {
    let formula = |c: Option<&Cell>| c.and_then(|c| c.formula.as_ref()).map(|f| f.text.clone());
    let value = |c: Option<&Cell>| c.map_or(Value::Empty, |c| c.value.clone());
    let (fa, fb) = (formula(a), formula(b));
    fa == fb && (fa.is_some() || value(a) == value(b))
}

/// Whether Replace all would change more than Undo brings back, for this wish and workbook.
struct Many {
    wish: String,
    of: WorkbookMark,
    since: f64,
    /// False while it waits for a pause: `more` is then what it was before the workbook changed.
    known: bool,
    more: bool,
}

/// A number written plainly: an optional minus, digits without leading zeros, an optional decimal
/// part, at most 15 digits (a number holds no more exactly). Anything else is text.
fn plain_number(t: &str) -> Option<f64> {
    let digits = t.strip_prefix('-').unwrap_or(t);
    let (whole, part) = digits.split_once('.').map_or((digits, None), |(w, p)| (w, Some(p)));
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || part.is_some_and(|p| !all_digits(p)) || (whole.len() > 1 && whole.starts_with('0')) {
        return None;
    }
    if whole.len() + part.map_or(0, str::len) > 15 {
        return None;
    }
    let v = t.parse::<f64>().ok().filter(|v| v.is_finite())?;
    // "-0" is no number anybody means.
    (v != 0.0 || !t.starts_with('-')).then_some(v)
}

/// One search, compiled once.
struct Matcher {
    re: regex::Regex,
}

impl Matcher {
    fn new(f: &FindReplace) -> Result<Matcher, String> {
        let body = if f.regex { f.find.clone() } else { regex::escape(&f.find) };
        let body = if f.whole { format!("^(?:{body})$") } else { body };
        regex::RegexBuilder::new(&body)
            .case_insensitive(!f.match_case)
            .build()
            .map(|re| Matcher { re })
            .map_err(|_| "That isn't a valid regular expression.".to_string())
    }
}

impl FindReplace {
    /// Opens on Ctrl+H, Edit › Find and replace, and GridCraft's own Find dialog.
    pub fn intercept(&mut self, app: &mut SheetApp) {
        if app.dialog.as_ref().is_some_and(|d| matches!(d.name.as_str(), "find" | "replace")) {
            app.dialog = None;
            self.open_window();
        }
    }

    fn open_window(&mut self) {
        self.open = true;
        self.focus = true;
        self.status.clear();
        self.done = None;
    }

    /// Ctrl+F and Ctrl+H (before the grid or the cell editor sees them, editing or not): the find
    /// bar and Find and replace. egui's text box would read Ctrl+H as Backspace, so the app takes it.
    /// Ctrl+W (delete the word before) is dropped too: no app uses it and a browser closes the tab.
    pub fn keys(&mut self, app: &SheetApp, ctx: &egui::Context) {
        let was = self.bar;
        self.take_keys(ctx);
        if self.bar && !was {
            // A bar opened on its old text counts again, so the arrows are not greyed by a stale 0.
            self.bar_count = self.bar_matches(app).len();
        }
    }

    fn take_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let take = |ctx: &egui::Context, key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key) | i.consume_key(Modifiers::CTRL, key));
        if take(ctx, Key::F) {
            self.bar = true;
            self.bar_focus = true;
        }
        // While a cell is edited the shared filter (emacs_keys) has already taken Ctrl+H out of the input.
        if take(ctx, Key::H) | crate::emacs_keys::take(ctx, Key::H) {
            self.open_window();
        }
        take(ctx, Key::W);
        // Ctrl+K (link) and Ctrl+U (underline) while typing in a cell have no app feature there: they do nothing.
    }

    /// This sheet's cells that show `bar_text` (any case), row by row.
    fn bar_matches(&self, app: &SheetApp) -> Vec<CellRef> {
        let Some(d) = app.session.active() else { return vec![] };
        let needle = self.bar_text.trim().to_lowercase();
        if needle.is_empty() {
            return vec![];
        }
        let sheet = d.wb.active_sheet();
        let Some(sh) = d.wb.sheets.get(sheet) else { return vec![] };
        let mut cells: Vec<CellRef> = sh
            .cells
            .iter()
            .filter(|(_, c)| !matches!(c.value, Value::Empty))
            .map(|(at, c)| (at, gridcraft_engine::display::format(&c.value, d.wb.styles.get(c.style).num_fmt.as_str(), &d.wb).text))
            .filter(|(_, t)| t.to_lowercase().contains(&needle))
            .map(|(at, _)| at)
            .collect();
        cells.sort_by_key(|c| (c.row, c.col));
        cells
    }

    /// The Ctrl+F bar, top right of the sheet.
    pub fn bar_ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        if !self.bar {
            return;
        }
        let (mut go, mut close, mut full) = (None::<i32>, false, false);
        egui::Area::new(egui::Id::unique("starsheets_find_bar"))
            .anchor(egui::Align2::RIGHT_TOP, vec2(-24.0, 136.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let card = house::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let r = ui
                            .allocate_ui(vec2(200.0, house::FIELD_HEIGHT), |ui| {
                                house::text_box(ui, "findbar:text", &mut self.bar_text, "Find in sheet")
                            })
                            .inner;
                        if self.bar_focus {
                            r.request_focus();
                            self.bar_focus = false;
                        }
                        if r.changed() {
                            self.bar_at = None;
                            go = Some(0);
                        }
                        let (enter, shift, esc) =
                            ui.input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift, i.key_pressed(egui::Key::Escape)));
                        if r.lost_focus() && enter {
                            go = Some(if shift { -1 } else { 1 });
                            self.bar_focus = true;
                        }
                        if esc && (r.has_focus() || r.lost_focus()) {
                            close = true;
                        }
                        let shown = match (self.bar_at, self.bar_count) {
                            (_, 0) => "0 of 0".to_string(),
                            (Some(i), n) => format!("{} of {n}", i + 1),
                            (None, n) => format!("{n} found"),
                        };
                        // The count and the arrows are the shared find row (also Docs' Find pane).
                        let style = starbase_design::ui::FindStepLook {
                            button: vec2(house::BUTTON_HEIGHT, house::BUTTON_HEIGHT),
                            icon: house::ICON,
                            radius: house::BUTTON_RADIUS,
                            text_size: house::BODY,
                            spread: false,
                        };
                        let icons = [crate::icons::icon("keyboard_arrow_up"), crate::icons::icon("keyboard_arrow_down")];
                        let out = starbase_design::ui::find_step_row(
                            ui,
                            crate::theme::look(),
                            style,
                            &shown,
                            self.bar_count > 0,
                            icons,
                            starbase_design::ui::MATCH_TIPS,
                        );
                        house::target(ui.ctx(), "findbar:prev", out.prev.rect);
                        house::target(ui.ctx(), "findbar:next", out.next.rect);
                        go = out.step.map(|d| d as i32).or(go);
                        let icon = |ui: &mut egui::Ui, name: &str, tag: &str, tip: &str| {
                            let r = house::icon_button(ui, name, tip, false);
                            house::target(ui.ctx(), tag, r.rect);
                            r.clicked()
                        };
                        if icon(ui, "more_vert", "findbar:more", "Find and replace (Ctrl+H)") {
                            full = true;
                        }
                        if icon(ui, "close", "findbar:close", "Close (Esc)") {
                            close = true;
                        }
                    });
                });
                // A click on the arrows or the count is not a click away from the box: the keyboard
                // stays in it, so Enter and Shift+Enter keep stepping (card 353 D; in Docs the page
                // got the keyboard and the next Enter replaced the match).
                if ctx.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| card.response.rect.contains(p))) {
                    self.bar_focus = true;
                }
            });
        if let Some(step) = go {
            let all = self.bar_matches(app);
            self.bar_count = all.len();
            if all.is_empty() {
                self.bar_at = None;
            } else {
                let n = all.len();
                let i = match (self.bar_at, step) {
                    (Some(i), 1) => (i + 1) % n,
                    (Some(i), -1) => (i + n - 1) % n,
                    (Some(i), _) => i.min(n - 1),
                    (None, -1) => n - 1,
                    (None, _) => 0,
                };
                self.bar_at = Some(i);
                let sheet = app.session.active().map_or(0, |d| d.wb.active_sheet());
                Self::select(app, sheet, all[i]);
            }
        }
        if full {
            self.find = self.bar_text.clone();
            self.open_window();
            close = true;
        }
        if close {
            self.bar = false;
            self.bar_at = None;
        }
    }

    pub fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut closed = false;
        let mut action = None;
        if self.done.as_mut().is_some_and(|d| !d.stands(app)) {
            self.done = None;
        }
        let quiet = self.quiet_line(app, ctx);
        house::dialog(ctx, "starsheets_find_replace", 460.0, "Find and replace", Some(&mut closed), |ui| {
            let field = |ui: &mut egui::Ui, label: &str, salt: &str, text: &mut String, hint: &str| {
                ui.horizontal(|ui| {
                    label_cell(ui, label);
                    house::text_box(ui, salt, text, hint)
                })
                .inner
            };
            let r = field(ui, "Find", "find:find", &mut self.find, "");
            if self.focus {
                r.request_focus();
                self.focus = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                action = Some("find");
            }
            field(ui, "Replace with", "find:with", &mut self.with, "");
            ui.horizontal(|ui| {
                label_cell(ui, "Search");
                house::select(ui, "find_scope", 460.0 - 110.0 - house::S, &mut self.scope, SCOPES, &[]);
            });
            if self.scope == 2 {
                field(ui, "", "find:range", &mut self.range, "e.g. Sheet1!A1:D20");
            }
            ui.add_space(house::XS);
            ui.checkbox(&mut self.match_case, "Match case");
            ui.checkbox(&mut self.whole, "Match entire cell contents");
            ui.checkbox(&mut self.regex, "Search using regular expressions");
            ui.checkbox(&mut self.formulas, "Also search within formulas");
            if let Some(done) = &self.done {
                done.show(ui);
            } else if !self.status.is_empty() {
                ui.label(RichText::new(&self.status).size(house::BODY));
            }
            if !quiet.is_empty() {
                house::note(ui, &quiet);
            }
            ui.add_space(house::XL - house::S);
            ui.horizontal(|ui| {
                for (label, what) in [("Find", "find"), ("Replace", "replace"), ("Replace all", "all")] {
                    let b = ui.add(house::secondary(label).min_size(vec2(0.0, house::BUTTON_HEIGHT)));
                    house::target(ui.ctx(), &format!("find:{what}"), b.rect);
                    if b.clicked() {
                        action = Some(what);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = ui.add(house::primary("Done"));
                    house::target(ui.ctx(), "find:done", b.rect);
                    if b.clicked() {
                        action = Some("done");
                    }
                });
            });
            if starbase_design::typing::escape_pressed(ui.ctx()) {
                action = Some("done");
            }
        });
        if closed {
            action = Some("done");
        }
        if action.is_some() {
            self.done = None;
            self.status.clear();
        }
        match action {
            Some("done") => self.open = false,
            Some(a) if self.find.is_empty() => {
                let _ = a;
                self.status = "Type something to find.".into();
            }
            Some("find") => self.find_next(app),
            Some("replace") => self.replace_one(app),
            Some("all") => self.replace_all(app),
            _ => {}
        }
    }

    /// The (sheet, range) pairs to search, in order, starting with the active sheet; what to say
    /// when the range can't be read or names a sheet that isn't there (never another sheet instead).
    fn places(&self, app: &SheetApp) -> Result<Vec<(usize, Option<RangeRef>)>, String> {
        let Some(d) = app.session.active() else { return Ok(vec![]) };
        let active = d.wb.active_sheet();
        Ok(match self.scope {
            1 => vec![(active, None)],
            2 => {
                let (name, body) = split_sheet(self.range.trim());
                let sheet = name.map_or(Some(active), |n| d.wb.sheet_index(&n));
                let range = RangeRef::parse(&body.replace('$', ""));
                vec![sheet.zip(range).map(|(s, r)| (s, Some(r))).ok_or("Not a valid range")?]
            }
            _ => (0..d.wb.sheets.len()).map(|i| ((active + i) % d.wb.sheets.len(), None)).collect(),
        })
    }

    /// The text a cell is searched in: what it shows, or its formula when that's asked for.
    fn text_of(&self, app: &SheetApp, sheet: usize, c: CellRef) -> Option<(String, bool)> {
        let d = app.session.active()?;
        let sh = d.wb.sheets.get(sheet)?;
        let cell = sh.cell(c)?;
        if cell.formula.is_some() {
            return self.formulas.then(|| (sh.input_text(c), true));
        }
        if matches!(cell.value, Value::Empty) {
            return None;
        }
        let code = d.wb.styles.get(cell.style).num_fmt.as_str().to_string();
        Some((gridcraft_engine::display::format(&cell.value, &code, &d.wb).text, false))
    }

    /// Every cell of the search area, in search order (row by row).
    fn cells(&self, app: &SheetApp) -> Result<Vec<(usize, CellRef)>, String> {
        let Some(d) = app.session.active() else { return Ok(vec![]) };
        let mut out = vec![];
        for (sheet, within) in self.places(app)? {
            let Some(sh) = d.wb.sheets.get(sheet) else { continue };
            let mut cells: Vec<CellRef> = sh.cells.iter().map(|(c, _)| c).filter(|c| within.is_none_or(|r| r.contains(*c))).collect();
            cells.sort_by_key(|c| (c.row, c.col));
            out.extend(cells.into_iter().map(|c| (sheet, c)));
        }
        Ok(out)
    }

    /// Every matching cell, in search order; what to say when the words or the range can't be read.
    fn matches(&self, app: &SheetApp) -> Result<Vec<(usize, CellRef)>, String> {
        let m = Matcher::new(self)?;
        let mut all = self.cells(app)?;
        all.retain(|(sheet, c)| self.text_of(app, *sheet, *c).is_some_and(|(t, _)| m.re.is_match(&t)));
        Ok(all)
    }

    fn select(app: &mut SheetApp, sheet: usize, c: CellRef) {
        let name = app.session.active().and_then(|d| d.wb.sheets.get(sheet).map(|s| s.name.clone())).unwrap_or_default();
        if app.session.active().is_some_and(|d| d.wb.active_sheet() != sheet) {
            app.run_or_alert("sheet.activate", json!({ "sheet": sheet }));
        }
        if app.run("edit.goTo", json!({ "reference": format!("'{}'!{}", name.replace('\'', "''"), c.a1()) })).is_ok() {
            // Scroll the match into view, as the Name Box and Go To do (to-do 2 row 31).
            app.grid.ensure_visible = true;
        }
    }

    /// Moves to the next match after the active cell (wrapping round).
    fn find_next(&mut self, app: &mut SheetApp) {
        let all = match self.matches(app) {
            Ok(all) if all.is_empty() => {
                self.status = format!("No results for \"{}\".", self.find);
                return;
            }
            Ok(all) => all,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let here = app.session.active().map(|d| (d.wb.active_sheet(), d.selection.active));
        // The next match below/right of the active cell on this sheet, else the first on the
        // following sheets, else back to the first.
        let next = here
            .and_then(|(s, c)| all.iter().position(|(ms, mc)| *ms == s && (mc.row, mc.col) > (c.row, c.col)))
            .or_else(|| here.and_then(|(s, _)| all.iter().position(|(ms, _)| *ms != s)))
            .unwrap_or(0);
        let (s, c) = all[next];
        self.status = format!("Result {} of {}", next + 1, all.len());
        Self::select(app, s, c);
    }

    /// Replaces in the active cell when it matches, then moves to the next match.
    fn replace_one(&mut self, app: &mut SheetApp) {
        let m = match self.places(app).and_then(|_| Matcher::new(self)) {
            Ok(m) => m,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let mut left = None;
        if let Some((s, c)) = app.session.active().map(|d| (d.wb.active_sheet(), d.selection.active)) {
            left = match app.session.active().map(|d| self.decide(&d.wb, s, c, &m)) {
                Some(Judged::Leave(why)) => Some(why),
                Some(Judged::Write(new)) => write(app, s, c, &new).err(),
                _ => None,
            };
        }
        self.find_next(app);
        if let Some(why) = left {
            // "No results" would deny the one just named.
            let next = if self.status.starts_with("Result") { format!(" {}.", self.status) } else { String::new() };
            self.status = format!("Left alone: {}{}.{next}", why.words().0, why.instead(1));
        }
    }

    /// What Replace does with cell `c`: the only place that judges it. In doubt it is left alone.
    fn decide(&self, wb: &Workbook, sheet: usize, c: CellRef, m: &Matcher) -> Judged {
        let Some(sh) = wb.sheets.get(sheet) else { return Judged::Nothing };
        let Some(cell) = sh.cell(c) else { return Judged::Nothing };
        let code = wb.styles.get(cell.style).num_fmt.as_str();
        let shown = gridcraft_engine::display::format(&cell.value, code, wb).text;
        // A formula is searched as it is written when that's asked for. One that only shows the
        // words is named, not changed.
        let written = (self.formulas && cell.formula.is_some()).then(|| sh.input_text(c)).filter(|t| m.re.is_match(t));
        if written.is_none() && (matches!(cell.value, Value::Empty) || !m.re.is_match(&shown)) {
            return Judged::Nothing;
        }
        let old = written.as_ref().unwrap_or(&shown);
        let new = self.replaced(m, old);
        if new == *old {
            return Judged::Same;
        }
        if sh.visibility != Visibility::Visible {
            return Judged::Leave(Why::HiddenSheet);
        }
        if sh.is_row_hidden(c.row) || sh.is_col_hidden(c.col) {
            return Judged::Leave(Why::HiddenLine);
        }
        if sh.merge_at(c).is_some_and(|r| r.start != c) {
            return Judged::Leave(Why::Merged);
        }
        if sh.cell_pictures.contains_key(&c) {
            return Judged::Leave(Why::Picture);
        }
        if cell.py.is_some() {
            return Judged::Leave(Why::Python);
        }
        if let Some(f) = &cell.formula {
            // In a cell with the Text format it would be written back as text.
            if written.is_none() || f.array.is_some() || code == "@" {
                return Judged::Leave(Why::Formula);
            }
            return Judged::Write(New::Formula(if new.starts_with('=') { new } else { format!("={new}") }));
        }
        match &cell.value {
            Value::Text(t) if **t != *shown => Judged::Leave(Why::TextFormat),
            Value::Text(_) if code == "@" => Judged::Write(New::Text(new)),
            Value::Text(_) if new.starts_with('=') => Judged::Leave(Why::TurnsFormula),
            Value::Text(_) => Judged::Write(match plain_number(&new) {
                // A percentage or a date would show something else altogether.
                Some(x) if !code.contains('%') && !gridcraft_engine::display::number_format(code).is_date() => New::Number(x),
                _ => New::Text(new),
            }),
            Value::Number(v) => judge_number(*v, code, &shown, new, wb),
            Value::Bool(_) => Judged::Leave(Why::Logical),
            _ => Judged::Leave(Why::Error),
        }
    }

    fn replaced(&self, m: &Matcher, t: &str) -> String {
        if self.regex { m.re.replace_all(t, self.with.as_str()).into_owned() } else { m.re.replace_all(t, regex::NoExpand(&self.with)).into_owned() }
    }

    /// Replaces every match in the search area. All cells are judged before the first is written.
    fn replace_all(&mut self, app: &mut SheetApp) {
        let (m, cells) = match Matcher::new(self).and_then(|m| Ok((m, self.cells(app)?))) {
            Ok(found) => found,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let Some(wb) = app.session.active().map(|d| d.wb.clone()) else { return };
        let judged: Vec<_> = cells.into_iter().map(|(s, c)| (s, c, self.decide(&wb, s, c, &m))).filter(|j| j.2 != Judged::Nothing).collect();
        drop(wb);
        if judged.is_empty() {
            self.status = format!("No results for \"{}\".", self.find);
            return;
        }
        let back = app.session.active().map(|d| d.wb.active_sheet());
        let mut done = Done { changed: 0, left: BTreeMap::new(), wrote: vec![], seen: None };
        for (s, c, judged) in judged {
            let result = match judged {
                Judged::Write(new) => write(app, s, c, &new),
                Judged::Leave(why) => Err(why),
                Judged::Nothing | Judged::Same => continue,
            };
            match result {
                Ok(()) => {
                    done.changed += 1;
                    done.wrote.extend(app.session.active().and_then(|d| d.wb.sheets.get(s)).map(|sh| (sh.name.clone(), c, sh.cell(c).cloned())));
                }
                Err(why) => *done.left.entry(why).or_default() += 1,
            }
        }
        if let Some(b) = back
            && app.session.active().is_some_and(|d| d.wb.active_sheet() != b)
        {
            app.run_or_alert("sheet.activate", json!({ "sheet": b }));
        }
        self.done = Some(done);
    }

    /// The quiet line under the options: what Undo can't do here, and who else would see it.
    fn quiet_line(&mut self, app: &SheetApp, ctx: &egui::Context) -> String {
        let mut out = vec![];
        if self.done.as_ref().is_some_and(|d| d.changed > UNDO_KEPT) || self.would_be_many(app, ctx) {
            out.push(format!("Undo brings back the last {UNDO_KEPT} cells."));
        }
        if self.others_here() {
            out.push("Others are in this file too.".to_string());
        }
        out.join(" ")
    }

    #[cfg(target_arch = "wasm32")]
    fn others_here(&self) -> bool {
        !crate::live::others().is_empty()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn others_here(&self) -> bool {
        self.others
    }

    /// Whether Replace all would change more than [`UNDO_KEPT`] cells. Worked out once for each
    /// wish and workbook, after a pause in the typing; until then the answer is no.
    fn would_be_many(&mut self, app: &SheetApp, ctx: &egui::Context) -> bool {
        let Some(d) = app.session.active() else { return false };
        // Fewer cells than that can't be too many. This also spares most files the reading.
        if self.find.is_empty() || d.wb.sheets.iter().map(|s| s.cells.iter().take(UNDO_KEPT + 1).count()).sum::<usize>() <= UNDO_KEPT {
            return false;
        }
        let options = (self.scope, &self.range, self.match_case, self.whole, self.regex, self.formulas);
        let wish = format!("{:?}", (&self.find, &self.with, options, d.wb.active_sheet()));
        let now = ctx.input(|i| i.time);
        if !self.many.as_ref().is_some_and(|m| m.wish == wish && m.of.matches(d)) {
            let more = self.many.as_ref().is_some_and(|m| m.wish == wish && m.more);
            self.many = Some(Many { wish, of: WorkbookMark::of(d), since: now, known: false, more });
        }
        let Some(m) = &self.many else { return false };
        if m.known {
            return m.more;
        }
        if now - m.since < PAUSE {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(PAUSE - (now - m.since)));
            return m.more;
        }
        let writes = |m: &Matcher, (s, c): &(usize, CellRef)| matches!(self.decide(&d.wb, *s, *c, m), Judged::Write(_));
        let more = Matcher::new(self).and_then(|m| Ok(self.cells(app)?.iter().filter(|at| writes(&m, at)).nth(UNDO_KEPT).is_some())).unwrap_or(false);
        if let Some(m) = &mut self.many {
            (m.known, m.more) = (true, more);
        }
        more
    }
}

/// A number changes only when it is shown whole, the result is a number too, and its format shows
/// that whole as well.
fn judge_number(v: f64, code: &str, shown: &str, new: String, wb: &Workbook) -> Judged {
    let format = gridcraft_engine::display::number_format(code);
    match plain_number(shown) {
        _ if format.is_date() => return Judged::Leave(Why::Date),
        None if shown.contains([',', '%', '¢', '£', '¤', '¥', '$']) || shown.contains(|c| (0x20a0..=0x20cf).contains(&u32::from(c))) => {
            return Judged::Leave(Why::Mark);
        }
        None => return Judged::Leave(Why::Format),
        Some(t) if t != v => return Judged::Leave(Why::Rounded),
        Some(_) => {}
    }
    if new.is_empty() || code == "@" {
        return Judged::Write(New::Text(new));
    }
    let Some(x) = plain_number(&new) else { return Judged::Leave(Why::NoNumber) };
    if gridcraft_engine::display::format(&Value::Number(x), code, wb).text != new {
        return Judged::Leave(Why::ShownOtherwise);
    }
    Judged::Write(New::Number(x))
}

/// Writes one cell; the reason when it is refused. Text and numbers go in as they are: "0013" stays
/// text, "1-2" doesn't become a date.
fn write(app: &mut SheetApp, sheet: usize, c: CellRef, new: &New) -> Result<(), Why> {
    let Some((name, protected)) = app.session.active().and_then(|d| d.wb.sheets.get(sheet)).map(|s| (s.name.clone(), s.is_protected())) else {
        return Err(Why::Refused);
    };
    let put = |value: serde_json::Value| ("range.setValues", json!({ "range": c.a1(), "values": [[value]], "parse": false, "sheet": name }));
    let (id, params) = match new {
        New::Text(t) => put(json!(t)),
        New::Number(x) => put(json!(x)),
        New::Formula(f) => ("cell.set", json!({ "cell": c.a1(), "input": f, "sheet": name })),
    };
    let why = match new {
        _ if protected => Why::Protected,
        New::Formula(_) => Why::BadFormula,
        _ => Why::Refused,
    };
    app.run(id, params).map(|_| ()).map_err(|_| why)
}

/// A field's label, left-aligned in a fixed 110 px column.
fn label_cell(ui: &mut egui::Ui, label: &str) {
    ui.allocate_ui_with_layout(vec2(110.0, house::FIELD_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(110.0);
        ui.label(RichText::new(label).size(house::BODY));
    });
}

#[cfg(test)]
#[path = "findreplace_tests.rs"]
mod replace_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// Ctrl+H/Ctrl+F/Ctrl+W are taken by the app, whether or not a cell is being edited; the text
    /// box never sees them (it would delete a character or a word).
    #[test]
    fn find_keys_are_consumed_before_the_text_box() {
        use egui::{Event, Key, Modifiers};
        let press = |key| {
            let ctx = egui::Context::default();
            let mut f = FindReplace::default();
            let mut left = true;
            let mut raw = egui::RawInput::default();
            raw.events.push(Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: Modifiers::CTRL });
            ctx.begin_pass(raw);
            f.take_keys(&ctx);
            left = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: k, .. } if *k == key)));
            (f.open, f.bar, left)
        };
        assert_eq!(press(Key::H), (true, false, false));
        assert_eq!(press(Key::F), (false, true, false));
        assert_eq!(press(Key::W), (false, false, false));
        assert_eq!(press(Key::K), (false, false, true), "Ctrl+K is left alone");
    }

    #[test]
    fn matching_follows_the_options() {
        let mut f = FindReplace { find: "cat".into(), ..Default::default() };
        assert!(Matcher::new(&f).unwrap().re.is_match("Concatenate"));
        f.match_case = true;
        assert!(!Matcher::new(&f).unwrap().re.is_match("CAT"));
        f.whole = true;
        assert!(!Matcher::new(&f).unwrap().re.is_match("cats"));
        f = FindReplace { find: "a.c".into(), ..Default::default() };
        assert!(!Matcher::new(&f).unwrap().re.is_match("abc"), "without regex a dot is a dot");
        f.regex = true;
        assert!(Matcher::new(&f).unwrap().re.is_match("abc"));
        f.with = "[$0]".into();
        assert_eq!(f.replaced(&Matcher::new(&f).unwrap(), "xabcx"), "x[abc]x");
        f.regex = false;
        f.find = "x".into();
        assert_eq!(f.replaced(&Matcher::new(&f).unwrap(), "xx"), "[$0][$0]", "without regex $ is literal");
    }

    /// A Ctrl+F bar over a sheet whose A1 says "cat", with `text` typed and `count` already counted.
    fn bar(text: &str, count: usize) -> egui_kittest::Harness<'static, (SheetApp, FindReplace)> {
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        let mut app = SheetApp::new(Session::new(), Services::default());
        app.session.execute("file.new", serde_json::json!({})).unwrap();
        app.session.execute("range.setValues", serde_json::json!({"range": "A1", "values": [["cat"]]})).unwrap();
        let f = FindReplace { bar: true, bar_text: text.into(), bar_count: count, ..Default::default() };
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 500.0))
            .allow_missing_glyphs()
            .build_ui_state(|ui, (app, f): &mut (SheetApp, FindReplace)| f.bar_ui(app, ui.ctx()), (app, f));
        h.run();
        h
    }

    /// Card 353 C: with no match both arrows are greyed and do nothing; with a match they step.
    #[test]
    fn the_find_bar_arrows_are_disabled_with_no_matches() {
        use egui_kittest::kittest::{NodeT, Queryable};
        let mut h = bar("zzz", 0);
        assert!(h.get_by_label("Previous match").accesskit_node().is_disabled() && h.get_by_label("Next match").accesskit_node().is_disabled());
        assert!(h.query_by_label("0 of 0").is_some());
        h.get_by_label("Next match").click();
        h.run();
        assert_eq!(h.state().1.bar_at, None, "a greyed arrow steps nothing");
        let mut h = bar("cat", 1);
        assert!(!h.get_by_label("Next match").accesskit_node().is_disabled());
        h.get_by_label("Next match").click();
        h.run_steps(3);
        assert_eq!(h.state().1.bar_at, Some(0));
        assert!(h.query_by_label("1 of 1").is_some());
    }

    /// Card 353 D: after a click on an arrow the keyboard is still in the find box (the same
    /// shared row as Docs, where a click on an arrow gave the page the keyboard and the next Enter
    /// replaced the match): Enter steps again, and a greyed arrow moves nothing and takes nothing.
    #[test]
    fn an_arrow_click_keeps_the_keyboard_in_the_find_box() {
        use egui_kittest::kittest::{NodeT, Queryable};
        let box_has_keyboard = |h: &egui_kittest::Harness<'static, (SheetApp, FindReplace)>| {
            h.get_by_role(egui::accesskit::Role::TextInput).accesskit_node().is_focused()
        };
        let mut h = bar("cat", 2);
        h.state_mut().0.session.execute("range.setValues", serde_json::json!({"range": "A2", "values": [["cat"]]})).unwrap();
        h.get_by_role(egui::accesskit::Role::TextInput).click();
        h.run_steps(3);
        assert!(box_has_keyboard(&h), "the box starts with the keyboard");
        h.get_by_label("Next match").click();
        h.run_steps(4);
        assert_eq!(h.state().1.bar_at, Some(0));
        assert!(box_has_keyboard(&h), "after the arrow the box still has the keyboard");
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(h.state().1.bar_at, Some(1), "Enter steps on from the arrow");
        h.get_by_label("Previous match").click();
        h.run_steps(4);
        assert_eq!(h.state().1.bar_at, Some(0));
        assert!(box_has_keyboard(&h));
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
        h.run_steps(4);
        assert_eq!(h.state().1.bar_at, Some(1), "Shift+Enter steps back (wraps) from the arrow");
    }

    /// Card 353 D: a click on a greyed arrow moves nothing: the cell chosen stays as it was.
    #[test]
    fn a_greyed_arrow_click_changes_nothing() {
        use egui_kittest::kittest::Queryable;
        let mut h = bar("zzz", 0);
        let before = h.state().0.session.active().map(|d| d.selection.active);
        h.get_by_label("Previous match").click();
        h.get_by_label("Next match").click();
        h.run_steps(4);
        assert_eq!(h.state().1.bar_at, None);
        assert_eq!(h.state().0.session.active().map(|d| d.selection.active), before, "the selected cell did not move");
    }
}
