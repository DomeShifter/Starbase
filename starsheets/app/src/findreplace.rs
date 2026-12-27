//! The Find bar of Sheets (card 645): the shared strip under the toolbar (`starbase_design::ui::FindBar`),
//! opened by Ctrl+F, F3, and with its Replace part by Ctrl+H and Edit › Find and replace. This file
//! says what is found, how many there are and what Replace does; the strip knows the keys and the looks.
//! A cell is found when `decide` has an answer for it, so the count and Replace all speak of the
//! same cells.
//!
//! Replace works on what a cell shows, which can be less than what it holds (card 645). So one
//! function, `decide`, judges every cell: it is changed only when nothing is lost that the person
//! can't see, else left alone and counted, with the reason in the window.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use egui::{Id, Key, Ui};
use gridcraft_engine::DocState;
use gridcraft_engine::core::{CellRef, RangeRef, Value, split_sheet};
use gridcraft_engine::model::{Cell, Visibility, Workbook};
use gridcraft_ui_egui::SheetApp;
use serde_json::json;
use starbase_design::ui::{FindBar, FindBarIcons, FindBarParts, FindKeys, find_bar};

use crate::house;
use crate::workbookmark::WorkbookMark;

const SCOPES: &[&str] = &["This sheet", "All sheets", "Range"];

#[derive(Default)]
pub struct FindReplace {
    /// The strip: the words, and which parts are open.
    strip: FindBar,
    scope: usize,
    range: String,
    match_case: bool,
    whole: bool,
    regex: bool,
    formulas: bool,
    /// What the last Replace did, when it wasn't Replace all.
    status: String,
    /// What the last Replace all did, while it is still so.
    done: Option<Done>,
    /// Whether Replace all would change more cells than Undo brings back, worked out once per wish.
    many: Option<Many>,
    /// Somebody else has the file open (`others_here`; only a browser knows, so tests say it here).
    #[cfg(not(target_arch = "wasm32"))]
    others: bool,
    /// What there is to step through; none until the first count.
    found: Option<Found>,
    /// The match the strip showed, with what it held then. Replace changes that one and no other.
    shown: Option<(usize, CellRef, Option<Cell>)>,
    /// The file the strip was opened in.
    doc: Option<u64>,
    /// The person's own last step, right after a Replace or its Undo in the strip.
    step: Option<OwnStep>,
}

/// The person's own steps as Undo and Redo know them: another one after an edit here, the same after
/// somebody else's.
struct OwnStep {
    undo: (usize, Weak<Workbook>),
    redo: usize,
}

impl OwnStep {
    fn of(d: &DocState) -> OwnStep {
        OwnStep { undo: (d.undo.len(), d.undo.last().map_or_else(Weak::new, |e| Arc::downgrade(&e.wb))), redo: d.redo.len() }
    }

    fn still(&self, d: &DocState) -> bool {
        let now = OwnStep::of(d);
        (self.undo.0, self.redo) == (now.undo.0, now.redo) && self.undo.1.ptr_eq(&now.undo.1)
    }
}

/// The cells that have the words, counted once for each wish and workbook.
struct Found {
    /// The words and the options.
    wish: String,
    /// The sheet they are for; none when it is all of them.
    sheet: Option<usize>,
    of: WorkbookMark,
    /// When the workbook was first seen changed since.
    stale: Option<f64>,
    /// In the order of the sheets, row by row; without those on hidden sheets.
    cells: Vec<(usize, CellRef)>,
    hidden: usize,
    /// "This sheet" has none: so many are on the others that aren't hidden.
    others: usize,
    /// ... but the other sheets aren't counted yet, since then: that can mean reading every cell.
    elsewhere: Option<f64>,
    /// The words or the range can't be read.
    error: Option<String>,
}

/// Where to go from the selected cell.
#[derive(Clone, Copy)]
enum Go {
    /// The selected cell when it is a match, else the next on its sheet, round; on another sheet only when
    /// this one has none.
    Typed,
    /// The selected cell when it is a match, else the next in the file.
    Here,
    /// So many matches on (minus: back).
    Step(i32),
}

/// How many changed cells Undo brings back for certain: each is one step, and a file that isn't
/// edited live keeps 100 of them (the engine's `UNDO_LIMIT`; the server keeps more).
const UNDO_KEPT: usize = 100;
/// What the strip says instead of entering a formula that is being typed.
const FORMULA_FIRST: &str = "Finish the formula first.";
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
    /// The sentence, every reason named.
    fn says(&self) -> String {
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
        let mut parts: Vec<String> = rest.iter().map(|(w, n)| w.counted(*n)).collect();
        parts.extend(last.iter().map(|(w, n)| w.counted(*n) + w.instead(*n)));
        out += &format!(" {total} left alone: {}.", parts.join(", "));
        out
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
        let body = if f.regex { f.strip.find.clone() } else { regex::escape(&f.strip.find) };
        let body = if f.whole { format!("^(?:{body})$") } else { body };
        regex::RegexBuilder::new(&body)
            .case_insensitive(!f.match_case)
            .build()
            .map(|re| Matcher { re })
            .map_err(|_| "Not a valid pattern".to_string())
    }
}

impl FindReplace {
    /// Edit › Find and replace, and GridCraft's own Find dialog.
    pub fn intercept(&mut self, app: &mut SheetApp) {
        if app.dialog.as_ref().is_some_and(|d| matches!(d.name.as_str(), "find" | "replace")) {
            app.dialog = None;
            self.strip.open(!app.session.read_only);
            self.opened(app, true);
        }
    }

    /// Closes the strip (another file, version history); the words stay for the next time.
    pub fn close(&mut self, ctx: &egui::Context) {
        if self.strip.open {
            self.strip.close(ctx);
        }
        self.forget();
    }

    fn forget(&mut self) {
        self.found = None;
        self.say_nothing();
    }

    fn say_nothing(&mut self) {
        self.status.clear();
        self.done = None;
    }

    /// The strip just opened: `words` = start with the selected words. Those of the last search stay
    /// when the match it showed is still the selected cell.
    fn opened(&mut self, app: &SheetApp, words: bool) {
        self.forget();
        let last = self.shown.as_ref().is_some_and(|(s, c, _)| Some((*s, *c)) == here(app)) && !self.strip.find.is_empty();
        if words
            && !(last && app.editor.is_none())
            && let Some(t) = selected_words(app)
        {
            self.strip.find = t;
        }
    }

    /// The keys of the frame and the strip, right under the toolbar: before anything else reads the
    /// keys. `focus` is which widget had the keyboard as the frame began; the answer is that for the
    /// grid's rules (`input.rs`).
    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui, focus: Option<Id>) -> Option<Id> {
        let ctx = ui.ctx().clone();
        let doc = app.session.active().map(|d| d.uid);
        if self.doc != doc {
            if self.doc.is_some() {
                self.close(&ctx);
            }
            (self.doc, self.shown) = (doc, None);
        }
        // Delete the word before: no app uses it, and a browser closes the tab.
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::W) | i.consume_key(egui::Modifiers::CTRL, Key::W));
        let can_replace = !app.session.read_only;
        // Something was done on the page since the Replace: Ctrl+Z in a box is the box's own again.
        let same = app.session.active().zip(self.step.as_ref()).is_some_and(|(d, s)| s.still(d));
        self.strip.page_undo &= same && app.editor.is_none();
        let asked = self.strip.keys(
            ui,
            FindKeys {
                covered: crate::input::modal_showing(&ctx),
                can_replace,
                page_f3: formula_open(app),
                ctrl_h: crate::emacs_keys::take_at(&ctx, Key::H),
            },
        );
        if let Some(words) = asked.opened {
            self.opened(app, words);
        }
        if can_replace {
            for id in std::iter::repeat_n("edit.undo", asked.undo).chain(std::iter::repeat_n("edit.redo", asked.redo)) {
                app.run_or_alert(id, json!({}));
            }
            if asked.undo + asked.redo > 0 {
                self.note_step(app);
            }
        }
        if !self.strip.open {
            self.forget();
            if asked.handed_over {
                give_back(app);
            }
            return if asked.handed_over { None } else { focus };
        }
        if self.shown.as_ref().is_some_and(|(s, c, _)| Some((*s, *c)) != here(app)) {
            self.shown = None;
        }
        self.count(app, &ctx, asked.step != 0);
        self.count_elsewhere(app, &ctx);
        if self.done.as_mut().is_some_and(|d| !d.stands(app)) {
            self.done = None;
        }
        if self.status == FORMULA_FIRST && !formula_open(app) {
            self.status.clear();
        }
        let count = self.count_words();
        let said = self.done.as_ref().map_or_else(|| self.status.clone(), Done::says);
        let note = self.quiet_line(app, &ctx, can_replace && self.strip.replace);
        let icon = crate::icons::icon;
        let parts = FindBarParts {
            look: crate::theme::look(),
            icons: FindBarIcons {
                up: icon("keyboard_arrow_up"),
                down: icon("keyboard_arrow_down"),
                replace: icon("find_replace"),
                options: icon("tune"),
                close: icon("close"),
            },
            count: &count,
            can_step: self.found.as_ref().is_some_and(|f| !f.cells.is_empty()),
            can_replace,
            option_on: self.scope != 0 || self.match_case || self.whole || self.regex || self.formulas,
            said: &said,
            note: &note,
        };
        let mut strip = std::mem::take(&mut self.strip);
        let out = strip.show(ui, parts, |ui, boxes| {
            house::form_style(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = house::S;
                ui.label(egui::RichText::new("Search in").size(house::BODY));
                house::select(ui, "find_scope", 140.0, &mut self.scope, SCOPES, &[]);
                if self.scope == 2 {
                    let r = boxes.text(ui, crate::theme::look(), find_bar::OWN, 180.0, &mut self.range, "e.g. Sheet1!A1:D20");
                    house::target(ui.ctx(), "find:range", r.rect);
                }
            });
            ui.checkbox(&mut self.match_case, "Match case");
            ui.checkbox(&mut self.whole, "Whole cell");
            ui.checkbox(&mut self.regex, "Regular expressions");
            ui.checkbox(&mut self.formulas, "Search in formulas");
        });
        self.strip = strip;
        for (name, rect) in &out.parts {
            house::target(&ctx, name, *rect);
        }
        if !self.strip.open {
            self.forget();
            give_back(app);
            return focus;
        }
        if out.words {
            self.say_nothing();
            self.go(app, &ctx, Go::Typed);
        }
        let step = asked.step + out.step;
        if step != 0 {
            self.say_nothing();
            self.go(app, &ctx, Go::Step(step));
        }
        // The rights can go while the strip is open.
        if (out.replace || out.replace_all) && !app.session.read_only {
            self.say_nothing();
            if self.strip.find.is_empty() {
                self.status = "Type something to find.".into();
            } else if out.replace_all {
                self.replace_all(app);
                self.count(app, &ctx, true);
            } else {
                self.replace_one(app, &ctx);
            }
        }
        if out.words || step != 0 || out.replace || out.replace_all {
            // The count was drawn before.
            ctx.request_repaint();
        }
        focus
    }

    /// After the grid had its keys.
    pub fn after_page(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        self.strip.after_page(ctx);
        if self.strip.has_keyboard()
            && let Some(ed) = &mut app.editor
        {
            // An open cell waits; it doesn't take the keyboard back.
            ed.request_focus = false;
        }
    }

    /// "2 of 6, all sheets"; what can't be read, in its place.
    pub(crate) fn count_words(&self) -> String {
        let Some(f) = &self.found else { return "0 of 0".into() };
        if let Some(e) = &f.error {
            return e.clone();
        }
        let at = self.shown.as_ref().and_then(|(s, c, _)| f.cells.iter().position(|m| *m == (*s, *c)));
        let n = f.cells.len();
        let within = ["", ", all sheets", ", range"][self.scope.min(2)];
        match at {
            Some(i) => format!("{} of {n}{within}", i + 1),
            None if f.others > 0 => format!("None on this sheet, {} on others", f.others),
            None if n == 0 => format!("0 of 0{within}"),
            None => format!("{n} found{within}"),
        }
    }

    /// Counts the matches, when the wish or the workbook is another one: at once for another wish,
    /// after a pause for an edit, or `now`.
    fn count(&mut self, app: &SheetApp, ctx: &egui::Context, now: bool) {
        let Some(d) = app.session.active() else { return };
        let active = d.wb.active_sheet();
        let wish = format!("{:?}", (&self.strip.find, self.scope, &self.range, self.match_case, self.whole, self.regex, self.formulas));
        // A range can name another sheet: that is the one it is for, whichever is open.
        let sheet = match self.scope {
            1 => None,
            2 => Some(self.places(app).ok().and_then(|p| p.first().map(|p| p.0)).unwrap_or(active)),
            _ => Some(active),
        };
        let before = self.found.as_ref().map(|f| (f.wish == wish, f.sheet == sheet));
        if before == Some((true, true))
            && let Some(f) = &mut self.found
        {
            if f.of.matches(d) {
                return;
            }
            let time = ctx.input(|i| i.time);
            let since = *f.stale.get_or_insert(time);
            if !now && time - since < PAUSE {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(PAUSE - (time - since)));
                return;
            }
        }
        let (mut cells, mut error) = (vec![], None);
        // What was counted elsewhere stands until it is counted again.
        let was = self.found.as_ref().filter(|_| before == Some((true, true)) && self.scope == 0);
        let (mut hidden, mut others) = was.map_or((0, 0), |f| (f.hidden, f.others));
        match Matcher::new(self).and_then(|m| Ok((m, self.cells(app)?))) {
            Ok((m, all)) if !self.strip.find.is_empty() => {
                for (s, c) in all {
                    if self.decide(&d.wb, s, c, &m) == Judged::Nothing {
                        continue;
                    }
                    if d.wb.sheets[s].visibility == Visibility::Visible { cells.push((s, c)) } else { hidden += 1 }
                }
            }
            Ok(_) => {}
            Err(e) => error = Some(e),
        }
        cells.sort_by_key(|(s, c)| (*s, c.row, c.col));
        // None on this sheet: are there any elsewhere?
        let ask = self.scope == 0 && cells.is_empty() && error.is_none() && !self.strip.find.is_empty();
        if self.scope == 0 && !ask {
            (hidden, others) = (0, 0);
        }
        let elsewhere = ask.then(|| ctx.input(|i| i.time));
        self.found = Some(Found { wish, sheet, of: WorkbookMark::of(d), stale: None, cells, hidden, others, elsewhere, error });
        match before {
            // An edit: the match is still shown while it holds the same.
            Some((true, true)) => {
                if !self.still_shown(app) {
                    self.shown = None;
                }
            }
            // Another sheet.
            Some((true, false)) => self.shown = None,
            // Just opened, or other options: the selected cell when it is a match.
            _ => {
                self.shown = None;
                if let Some(at) = here(app).filter(|at| self.found.as_ref().is_some_and(|f| f.cells.contains(at))) {
                    self.show(app, at);
                }
            }
        }
    }

    /// Counts the other sheets when this one has none, once the typing pauses.
    fn count_elsewhere(&mut self, app: &SheetApp, ctx: &egui::Context) {
        let Some(since) = self.found.as_ref().and_then(|f| f.elsewhere) else { return };
        let left = PAUSE - (ctx.input(|i| i.time) - since);
        if left > 0.0 {
            return ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        let (Some(d), Ok(m)) = (app.session.active(), Matcher::new(self)) else { return };
        let (mut hidden, mut others) = (0, 0);
        for (s, sh) in d.wb.sheets.iter().enumerate().filter(|(s, _)| *s != d.wb.active_sheet()) {
            let n = sh.cells.iter().filter(|(c, _)| self.decide(&d.wb, s, *c, &m) != Judged::Nothing).count();
            if sh.visibility == Visibility::Visible { others += n } else { hidden += n }
        }
        if let Some(f) = &mut self.found {
            (f.hidden, f.others, f.elsewhere) = (hidden, others, None);
        }
    }

    fn show(&mut self, app: &SheetApp, (s, c): (usize, CellRef)) {
        self.shown = Some((s, c, cell_at(app, s, c)));
    }

    /// The match the strip shows is the selected cell and holds what it held.
    fn still_shown(&self, app: &SheetApp) -> bool {
        self.shown.as_ref().is_some_and(|(s, c, was)| {
            let now = cell_at(app, *s, *c);
            here(app) == Some((*s, *c)) && holds_same(was.as_ref(), now.as_ref())
        })
    }

    /// Selects a match and shows it. Typing in the box never enters an open cell: then it only counts.
    fn go(&mut self, app: &mut SheetApp, ctx: &egui::Context, to: Go) {
        self.count(app, ctx, true);
        if matches!(to, Go::Typed) && app.editor.is_some() {
            return;
        }
        // Words that aren't there close no open cell.
        if self.formula_waits(app) || self.found.as_ref().is_none_or(|f| f.cells.is_empty()) || !enter_open_cell(app) {
            return;
        }
        self.count(app, ctx, true);
        let (Some(f), Some((sheet, at))) = (&self.found, here(app)) else { return };
        let before = |m: &(usize, CellRef)| (m.0, m.1.row, m.1.col) < (sheet, at.row, at.col);
        let from = f.cells.iter().take_while(|m| before(m)).count() as i64;
        let on_one = f.cells.get(from as usize) == Some(&(sheet, at));
        let i = match to {
            Go::Typed => {
                let of_sheet = f.cells.partition_point(|m| m.0 < sheet)..f.cells.partition_point(|m| m.0 <= sheet);
                // None here: `from` is then the first of the next sheet that has one.
                if from < of_sheet.end as i64 || of_sheet.is_empty() { from } else { of_sheet.start as i64 }
            }
            Go::Here => from,
            Go::Step(by) if by > 0 => from + i64::from(on_one) + i64::from(by) - 1,
            Go::Step(by) => from + i64::from(by),
        };
        let Some(&(s, c)) = f.cells.get(i.rem_euclid(f.cells.len().max(1) as i64) as usize) else { return };
        Self::select(app, s, c);
        self.show(app, (s, c));
    }

    /// A formula that is being typed is never entered from here, finished or not: a broken one would
    /// stand in the cell as an error, for everybody. The strip says what to do.
    fn formula_waits(&mut self, app: &SheetApp) -> bool {
        let waits = formula_open(app);
        if waits {
            self.status = FORMULA_FIRST.into();
        }
        waits
    }

    /// Something was replaced, undone or redone from the strip: Ctrl+Z there is the page's Undo.
    fn note_step(&mut self, app: &SheetApp) {
        self.strip.page_undo = true;
        self.step = app.session.active().map(OwnStep::of);
    }

    /// The (sheet, range) pairs to search, in order, starting with the active sheet; what to say
    /// when the range can't be read or names a sheet that isn't there (never another sheet instead).
    fn places(&self, app: &SheetApp) -> Result<Vec<(usize, Option<RangeRef>)>, String> {
        let Some(d) = app.session.active() else { return Ok(vec![]) };
        let active = d.wb.active_sheet();
        Ok(match self.scope {
            0 => vec![(active, None)],
            2 => {
                let (name, body) = split_sheet(self.range.trim());
                let sheet = name.map_or(Some(active), |n| d.wb.sheet_index(&n));
                let range = RangeRef::parse(&body.replace('$', ""));
                vec![sheet.zip(range).map(|(s, r)| (s, Some(r))).ok_or("Not a valid range")?]
            }
            _ => (0..d.wb.sheets.len()).map(|i| ((active + i) % d.wb.sheets.len(), None)).collect(),
        })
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

    /// Replaces in the match that is shown and shows the next. When it isn't shown any more (somebody
    /// changed it, or another cell was clicked) this only shows one.
    fn replace_one(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        if self.formula_waits(app) || !enter_open_cell(app) {
            return;
        }
        self.count(app, ctx, true);
        let Some((s, c)) = here(app).filter(|_| self.still_shown(app)) else {
            self.go(app, ctx, Go::Here);
            return;
        };
        let Ok(m) = self.places(app).and_then(|_| Matcher::new(self)) else { return };
        let left = match app.session.active().map(|d| self.decide(&d.wb, s, c, &m)) {
            Some(Judged::Leave(why)) => Some(why),
            Some(Judged::Write(new)) => {
                self.strip.page_undo = false;
                let refused = write(app, s, c, &new).err();
                if refused.is_none() {
                    self.note_step(app);
                }
                refused
            }
            _ => None,
        };
        self.go(app, ctx, Go::Step(1));
        if let Some(why) = left {
            self.status = format!("Left alone: {}{}.", why.words().0, why.instead(1));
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
        let with = self.strip.with.as_str();
        if self.regex { m.re.replace_all(t, with).into_owned() } else { m.re.replace_all(t, regex::NoExpand(with)).into_owned() }
    }

    /// Replaces every match in the search area. All cells are judged before the first is written.
    fn replace_all(&mut self, app: &mut SheetApp) {
        if self.formula_waits(app) || !enter_open_cell(app) {
            return;
        }
        // What can't be read stands in the count's place.
        let Ok((m, cells)) = Matcher::new(self).and_then(|m| Ok((m, self.cells(app)?))) else { return };
        let Some(wb) = app.session.active().map(|d| d.wb.clone()) else { return };
        let judged: Vec<_> = cells.into_iter().map(|(s, c)| (s, c, self.decide(&wb, s, c, &m))).filter(|j| j.2 != Judged::Nothing).collect();
        drop(wb);
        if judged.is_empty() {
            self.status = format!("No results for \"{}\".", self.strip.find);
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
        self.strip.page_undo = false;
        if done.changed > 0 {
            self.note_step(app);
        }
        self.done = Some(done);
    }

    /// The quiet sentences: what isn't stepped to; and for Replace what Undo can't do here, and who
    /// else would see it.
    fn quiet_line(&mut self, app: &SheetApp, ctx: &egui::Context, replaces: bool) -> String {
        let mut out = vec![];
        if let Some(n) = self.found.as_ref().map(|f| f.hidden).filter(|n| *n > 0) {
            let more = if self.found.as_ref().is_some_and(|f| f.cells.len() + f.others > 0) { "more " } else { "" };
            out.push(format!("{n} {more}on hidden sheets."));
        }
        if !replaces {
            return out.join(" ");
        }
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
        if self.strip.find.is_empty() || d.wb.sheets.iter().map(|s| s.cells.iter().take(UNDO_KEPT + 1).count()).sum::<usize>() <= UNDO_KEPT {
            return false;
        }
        let options = (self.scope, &self.range, self.match_case, self.whole, self.regex, self.formulas);
        let wish = format!("{:?}", (&self.strip.find, &self.strip.with, options, d.wb.active_sheet()));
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

/// The selected cell and its sheet.
fn here(app: &SheetApp) -> Option<(usize, CellRef)> {
    app.session.active().map(|d| (d.wb.active_sheet(), d.selection.active))
}

fn cell_at(app: &SheetApp, sheet: usize, c: CellRef) -> Option<Cell> {
    app.session.active()?.wb.sheets.get(sheet)?.cell(c).cloned()
}

/// The strip closed: the keyboard is the open cell's again.
fn give_back(app: &mut SheetApp) {
    if let Some(ed) = &mut app.editor {
        ed.request_focus = true;
    }
}

/// A formula or code is being typed (the rule of `bottom::switch_to`).
fn formula_open(app: &SheetApp) -> bool {
    app.editor.as_ref().is_some_and(|e| e.python || e.text.trim_start().starts_with('='))
}

/// Enters the cell that is being typed in, as Enter would. False: it was refused (GridCraft says why)
/// or it stands on another sheet, which is on screen now.
fn enter_open_cell(app: &mut SheetApp) -> bool {
    if app.editor.is_none() {
        return true;
    }
    let sheet = here(app).map(|h| h.0);
    let said = app.message.is_some();
    app.commit_edit(0, 0, false, false) && (said || app.message.is_none()) && here(app).map(|h| h.0) == sheet
}

/// What a search starts with: the words selected in the open cell, or what the one selected cell
/// shows. One line, not a formula, not longer than anybody searches for.
fn selected_words(app: &SheetApp) -> Option<String> {
    let words: String = if let Some(ed) = &app.editor {
        let (a, b) = (ed.anchor.min(ed.caret), ed.anchor.max(ed.caret));
        ed.text.chars().skip(a).take(b - a).collect()
    } else {
        let d = app.session.active()?;
        if !d.selection.is_single_cell() {
            return None;
        }
        let cell = d.wb.active()?.cell(d.selection.active).filter(|c| c.formula.is_none() && c.py.is_none())?;
        gridcraft_engine::display::format(&cell.value, d.wb.styles.get(cell.style).num_fmt.as_str(), &d.wb).text
    };
    (!words.trim().is_empty() && !words.contains(['\n', '\r']) && words.chars().count() <= 255).then_some(words)
}

#[cfg(test)]
#[path = "findreplace_tests.rs"]
mod replace_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_follows_the_options() {
        let with = |find: &str| {
            let mut f = FindReplace::default();
            f.strip.find = find.into();
            f
        };
        let mut f = with("cat");
        assert!(Matcher::new(&f).unwrap().re.is_match("Concatenate"));
        f.match_case = true;
        assert!(!Matcher::new(&f).unwrap().re.is_match("CAT"));
        f.whole = true;
        assert!(!Matcher::new(&f).unwrap().re.is_match("cats"));
        f = with("a.c");
        assert!(!Matcher::new(&f).unwrap().re.is_match("abc"), "without regex a dot is a dot");
        f.regex = true;
        assert!(Matcher::new(&f).unwrap().re.is_match("abc"));
        f.strip.with = "[$0]".into();
        assert_eq!(f.replaced(&Matcher::new(&f).unwrap(), "xabcx"), "x[abc]x");
        f.regex = false;
        f.strip.find = "x".into();
        assert_eq!(f.replaced(&Matcher::new(&f).unwrap(), "xx"), "[$0][$0]", "without regex $ is literal");
    }
}
