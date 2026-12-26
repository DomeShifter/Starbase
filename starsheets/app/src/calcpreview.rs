//! What a formula gives so far, while it is being typed: of the whole formula, or of the selected
//! part of it. An unfinished formula is closed off first (open brackets and quotes closed, a
//! dangling operator dropped). The box that shows it is formulabox.rs.

use std::collections::HashSet;
use std::sync::Arc;

use egui::Context;
use gridcraft_engine::DocState;
use gridcraft_engine::calc::eval::{Area, precedents};
use gridcraft_engine::calc::{Calc, Key};
use gridcraft_engine::core::{CellError, CellRef, Value};
use gridcraft_engine::formula::{Expr, FormulaLocale};
use gridcraft_engine::model::{CalcMode, Cell, Formula};

use crate::formulabox::scan;
use crate::workbookmark::WorkbookMark;

/// What there is to say about a formula's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// The answer, as the cell would show it, or a mistake in a few words.
    Answer(String),
    /// A function in it still lacks a part.
    PartMissing,
    /// Nothing worth saying: nothing typed yet, only a number, a name half typed, a new random
    /// number each time.
    Nothing,
}

/// The selected text and the whole formula, as characters `from..to` of the edited text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub cell: CellRef,
    pub sheet: usize,
    pub text: String,
    /// The language the formula is typed in.
    pub locale: FormulaLocale,
    pub selected: Option<(usize, usize)>,
}

/// An answer takes at least this long (milliseconds) to be called slow: the rest of that edit waits
/// for a pause in the typing.
const SLOW_MS: f64 = 60.0;
/// That pause, in seconds.
const PAUSE: f64 = 0.5;

/// The answers for the formula being typed, worked out again only when something changed.
#[derive(Default)]
pub struct CalcPreview {
    done: Option<Done>,
    /// Working out was slow in this edit.
    slow: bool,
    /// What is asked now and since when, while a slow one waits.
    waiting: Option<(Asked, f64)>,
}

struct Done {
    mark: WorkbookMark,
    asked: Asked,
    whole: Found,
    part: Option<String>,
}

/// The answers for one state of the formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answers {
    pub whole: Found,
    /// The answer of the selected part, when it can be read by itself.
    pub part: Option<String>,
}

impl CalcPreview {
    /// The edit is over: the next one starts anew.
    pub fn clear(&mut self) {
        *self = CalcPreview::default();
    }

    #[cfg(test)]
    pub fn last_asked(&self) -> Option<&str> {
        self.done.as_ref().map(|x| x.asked.text.as_str())
    }

    /// The answers for `asked`; `None` while a slow one waits for a pause in the typing.
    pub fn answers(&mut self, ctx: &Context, d: &DocState, asked: Asked) -> Option<Answers> {
        if let Some(x) = self.done.as_ref().filter(|x| x.asked == asked && x.mark.matches(d)) {
            return Some(Answers { whole: x.whole.clone(), part: x.part.clone() });
        }
        if self.slow {
            let now = ctx.input(|i| i.time);
            let since = match &self.waiting {
                Some((a, since)) if *a == asked => *since,
                _ => {
                    self.waiting = Some((asked.clone(), now));
                    now
                }
            };
            let left = PAUSE - (now - since);
            if left > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                return None;
            }
        }
        let clock = || gridcraft_engine::core::date::unix_now_ms().unwrap_or(0.0);
        let start = clock();
        let whole = whole(d, &asked);
        let part = asked.selected.and_then(|(from, to)| part(d, &asked, from, to));
        self.slow |= clock() - start > SLOW_MS;
        self.waiting = None;
        self.done = Some(Done { mark: WorkbookMark::of(d), asked, whole: whole.clone(), part: part.clone() });
        Some(Answers { whole, part })
    }
}

/// The formula after its `=`, as the engine reads it.
fn body(text: &str) -> &str {
    text.strip_prefix('=').unwrap_or(text)
}

/// The cell's own number format.
fn format_code(d: &DocState, asked: &Asked) -> Option<String> {
    let sh = d.wb.sheet(asked.sheet)?;
    Some(d.wb.styles.get(sh.style_id(asked.cell)).num_fmt.as_str().to_string())
}

/// The number format a plain cell gets when `expr` is entered in it: the engine gives a date or a
/// time its own (engine `input_to_cell`). By the English names, whatever language it is typed in.
fn format_on_entry(expr: &Expr) -> &'static str {
    let f = gridcraft_engine::formula::print(expr).to_ascii_uppercase();
    let begins = |names: &[&str]| names.iter().any(|n| f.strip_prefix(n).is_some_and(|r| r.starts_with('(')));
    if begins(&["TODAY", "DATE", "EDATE", "EOMONTH", "WORKDAY"]) {
        "m/d/yyyy"
    } else if begins(&["NOW"]) {
        "m/d/yyyy h:mm"
    } else if begins(&["TIME"]) {
        "h:mm AM/PM"
    } else {
        "General"
    }
}

fn whole(d: &DocState, asked: &Asked) -> Found {
    let Some(formula) = complete(body(&asked.text)) else { return Found::Nothing };
    match format_code(d, asked) {
        // A text cell keeps the formula as the text it is.
        Some(code) if code != "@" => work_out(d, asked, &formula, &code, true),
        _ => Found::Nothing,
    }
}

fn part(d: &DocState, asked: &Asked, from: usize, to: usize) -> Option<String> {
    let text: String = asked.text.chars().skip(from).take(to - from).collect();
    if !scan::stands_alone(&text, asked.locale.list_separator()) {
        return None;
    }
    match work_out(d, asked, &complete(&text)?, "General", false) {
        Found::Answer(a) => Some(a),
        _ => None,
    }
}

/// Works out `formula`: the `whole` of what the cell will hold, or a part of it.
fn work_out(d: &DocState, asked: &Asked, formula: &str, code: &str, whole: bool) -> Found {
    let Ok(expr) = gridcraft_engine::formula::parse_input(formula, asked.locale, |n| known(d, asked.sheet, n)) else { return Found::Nothing };
    if only_a_value(&expr) {
        return Found::Nothing;
    }
    let reads = Reads::of(d, asked, &expr);
    if reads.random {
        return Found::Nothing;
    }
    if calls(&expr, |n, given| parts_wanted(n).is_some_and(|(least, _)| given < least)) {
        return Found::PartMissing;
    }
    if calls(&expr, |n, given| parts_wanted(n).is_some_and(|(_, most)| given > most)) {
        return Found::Answer("too many parts".into());
    }
    let v = answer(d, asked, &expr, &reads, whole);
    // Another file's cells are only there once they have been fetched, after Enter.
    if v == Value::Error(CellError::Ref) && calls(&expr, |n, _| n == "IMPORTRANGE") {
        return Found::Answer("not loaded yet".into());
    }
    let code = if whole && code == "General" { format_on_entry(&expr) } else { code };
    in_words(&v, code, d).map_or(Found::Nothing, Found::Answer)
}

/// An answer of more cells than this is shown without looking whether there is room for it.
const ROOM_FOR: usize = 2_000;

/// What `expr` gives in the cell. Laying a long answer out in a copy of the workbook takes several
/// times as long as working it out, so that is only done where it can make a difference: when the
/// formula may read its own cell (`enter`), and to see whether a shorter answer has room.
fn answer(d: &DocState, asked: &Asked, expr: &Expr, reads: &Reads, whole: bool) -> Value {
    // The cells its old answer fills go away on Enter.
    let fills = d.wb.sheet(asked.sheet).is_some_and(|sh| sh.spill_ranges.contains_key(&asked.cell));
    if reads.itself || reads.unknown || fills {
        return enter(d, asked, expr, reads, whole);
    }
    let v = gridcraft_engine::calc::evaluate_expr(&d.wb, asked.sheet, asked.cell, expr);
    if let Value::Array(a) = &v
        && whole
        && a.data.len() <= ROOM_FOR
    {
        // As many cells, without working out the formula again.
        let as_many = Expr::Array(vec![vec![Expr::Number(0.0); a.cols]; a.rows]);
        let no_room = Value::Error(CellError::Spill);
        if enter(d, asked, &as_many, reads, true) == no_room {
            return no_room;
        }
    }
    v
}

/// What the cell shows once `expr` is entered in it: the engine itself enters it, in a copy of the
/// workbook, so that a formula that uses its own cell and one without room for its answer say what
/// they will say after Enter. Only this cell is worked out again, and what stands between the
/// cell and itself when the formula comes back to it through other cells.
fn enter(d: &DocState, asked: &Asked, expr: &Expr, reads: &Reads, whole: bool) -> Value {
    let (own, mut wb) = ((asked.sheet, asked.cell), (*d.wb).clone());
    let Some(sh) = wb.sheet_mut(asked.sheet) else { return Value::Empty };
    let style = sh.style_id(asked.cell);
    sh.cells.set(asked.cell, Cell { style, ..Cell::formula(Formula::from_expr(expr.clone())) });
    let mut changed = vec![own];
    // With manual calculation Enter leaves the other cells as they are.
    if reads.itself && wb.calc.mode != CalcMode::Manual {
        changed.extend(&reads.formulas);
    }
    let mut calc = Calc::new();
    calc.cells_changed(&mut wb, &changed);
    let Some(sh) = wb.sheet(asked.sheet) else { return Value::Empty };
    let v = sh.value(asked.cell);
    let no_room = v == Value::Error(CellError::Spill);
    if !no_room && !sh.spill_ranges.contains_key(&asked.cell) {
        return v;
    }
    // Several cells: the loop may show in another one than the first.
    if !calc.circular.is_empty() {
        return Value::Error(CellError::Circ);
    }
    // A part of a formula needs no free cells.
    if no_room && whole { v } else { gridcraft_engine::calc::evaluate_expr(&d.wb, asked.sheet, asked.cell, expr) }
}

/// What a formula reads, directly and through the formulas and names it uses.
#[derive(Default)]
struct Reads {
    /// The formula cells, without the cell being typed in.
    formulas: Vec<Key>,
    /// It comes back to the cell being typed in.
    itself: bool,
    /// What it reads only shows when it is worked out: INDIRECT, OFFSET, a name, a table.
    unknown: bool,
    /// A new random number each time is among it.
    random: bool,
}

/// So many cells are looked at, nearest first: in a larger web a loop through other cells or a
/// random number far away isn't noticed. The cell's own direct use always is.
const LOOK_AT: usize = 20_000;

impl Reads {
    fn of(d: &DocState, asked: &Asked, expr: &Expr) -> Reads {
        let (wb, own) = (&d.wb, (asked.sheet, asked.cell));
        let at_own = |a: &Area| a.sheet == own.0 && a.range.contains(own.1);
        // The formula's own ranges, all of them: the look at the cells below may stop halfway.
        let (areas, unknown) = precedents(wb, asked.sheet, expr);
        let mut out = Reads { itself: areas.iter().any(at_own), unknown, ..Default::default() };
        let (mut cells, mut names) = (HashSet::new(), HashSet::new());
        let mut looked = 0;
        let mut queue = std::collections::VecDeque::from([(asked.sheet, Arc::new(expr.clone()))]);
        while let Some((sheet, e)) = queue.pop_front() {
            out.random |= calls(&e, |n, _| matches!(n, "RAND" | "RANDBETWEEN" | "RANDARRAY"));
            e.walk(&mut |x| {
                if let Expr::Name(n) | Expr::Call(n, _) = x
                    && let Some(name) = wb.name(n, sheet)
                    && names.insert((sheet, n.to_ascii_uppercase()))
                    && let Ok(meant) = gridcraft_engine::formula::parse(&name.formula)
                {
                    queue.push_back((sheet, Arc::new(meant)));
                }
            });
            for area in precedents(wb, sheet, &e).0 {
                out.itself |= at_own(&area);
                let Some(sh) = wb.sheet(area.sheet) else { continue };
                for (c, cell) in sh.cells.iter_range(area.range) {
                    looked += 1;
                    if looked > LOOK_AT {
                        return out;
                    }
                    let key = (area.sheet, c);
                    if let Some(f) = cell.formula.as_ref().and_then(|f| f.expr_arc())
                        && key != own
                        && cells.insert(key)
                    {
                        out.formulas.push(key);
                        queue.push_back((area.sheet, f));
                    }
                }
            }
        }
        out
    }
}

/// Whether the workbook has a name of its own that is spelled like a function.
fn known(d: &DocState, sheet: usize, name: &str) -> bool {
    d.wb.name(name, sheet).is_some() || d.wb.table(name).is_some()
}

/// Whether any call in `expr` answers yes to `test` (its name in capitals, how many arguments).
fn calls(expr: &Expr, test: impl Fn(&str, usize) -> bool) -> bool {
    let mut found = false;
    expr.walk(&mut |e| {
        if let Expr::Call(name, args) = e {
            found |= test(name, args.len());
        }
    });
    found
}

/// How many parts a function takes, at least and at most. The engine knows most; the few it
/// works out itself (IF, TEXT, LET …) are counted from their signature.
fn parts_wanted(name: &str) -> Option<(usize, usize)> {
    if let Some(f) = gridcraft_functions::lookup(name) {
        return Some((f.min_args, f.max_args));
    }
    let s = scan::Signature::parse(&gridcraft_ui_egui::formula_bar::function_signature(name)?)?;
    Some((s.required(), usize::MAX))
}

/// A formula that is only one number or one text says nothing new.
fn only_a_value(e: &Expr) -> bool {
    match e {
        Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Missing => true,
        Expr::Paren(e) | Expr::Unary(_, e) => only_a_value(e),
        _ => false,
    }
}

/// An answer as the cell would show it: the first value of an array with how many more there are,
/// a mistake in a few words, a long text cut.
fn in_words(v: &Value, code: &str, d: &DocState) -> Option<String> {
    let v = match v {
        Value::Array(a) => {
            let first = in_words(a.data.first()?, code, d)?;
            let more = a.data.len() as u64 - 1;
            let more = (more > 0).then(|| format!(" and {}", starbase_design::ui::plural(more, "more cell", "more cells")));
            return Some(first + &more.unwrap_or_default());
        }
        Value::Error(e) => return crate::errortip::in_short(e).map(str::to_string),
        Value::Empty => &Value::Number(0.0),
        v => v,
    };
    let text = gridcraft_engine::display::format(v, code, &d.wb).text;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(match text.char_indices().nth(LONGEST) {
        _ if text.is_empty() => "empty".into(),
        Some((cut, _)) => format!("{}…", text.get(..cut).unwrap_or("").trim_end()),
        None => text,
    })
}

/// The most characters of an answer that are shown.
const LONGEST: usize = 48;

/// An unfinished formula made whole enough to work out: a dangling operator or comma dropped,
/// an open quote and open brackets closed. None when there's nothing to work out yet.
pub fn complete(part: &str) -> Option<String> {
    let mut s = part.trim_end();
    // Inside an open quote the last character is text, not an operator.
    if scan::closers(s).is_none_or(|c| !c.starts_with('"')) {
        s = s.trim_end_matches(|c: char| c.is_whitespace() || "+-*/^&=<>,;(".contains(c));
    }
    if s.trim().is_empty() {
        return None;
    }
    Some(format!("{s}{}", scan::closers(s)?))
}

#[cfg(test)]
#[path = "calcpreview_tests.rs"]
mod tests;
