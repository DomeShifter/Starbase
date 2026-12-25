//! What a formula gives so far, while it is being typed: of the whole formula, or of the selected
//! part of it. An unfinished formula is closed off first (open brackets and quotes closed, a
//! dangling operator dropped). The box that shows it is formulabox.rs.

use egui::Context;
use gridcraft_engine::DocState;
use gridcraft_engine::core::{CellError, CellRef, Value};
use gridcraft_engine::formula::{Expr, FormulaLocale};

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

/// The number format the cell's answer will show in: the cell's own, or for a plain cell the one
/// the engine gives a date or a time when the formula is entered (engine `input_to_cell`).
fn format_code(d: &DocState, asked: &Asked, formula: &str) -> Option<String> {
    let sh = d.wb.sheet(asked.sheet)?;
    let code = d.wb.styles.get(sh.style_id(asked.cell)).num_fmt.as_str().to_string();
    if code != "General" {
        return Some(code);
    }
    let f = formula.trim_start().to_ascii_uppercase();
    let begins = |names: &[&str]| names.iter().any(|n| f.strip_prefix(n).is_some_and(|r| r.starts_with('(')));
    Some(
        if begins(&["TODAY", "DATE", "EDATE", "EOMONTH", "WORKDAY"]) {
            "m/d/yyyy"
        } else if begins(&["NOW"]) {
            "m/d/yyyy h:mm"
        } else if begins(&["TIME"]) {
            "h:mm AM/PM"
        } else {
            "General"
        }
        .to_string(),
    )
}

fn whole(d: &DocState, asked: &Asked) -> Found {
    let Some(formula) = complete(body(&asked.text)) else { return Found::Nothing };
    match format_code(d, asked, &formula) {
        // A text cell keeps the formula as the text it is.
        Some(code) if code != "@" => work_out(d, asked, &formula, &code),
        _ => Found::Nothing,
    }
}

fn part(d: &DocState, asked: &Asked, from: usize, to: usize) -> Option<String> {
    let text: String = asked.text.chars().skip(from).take(to - from).collect();
    if !scan::stands_alone(&text, asked.locale.list_separator()) {
        return None;
    }
    match work_out(d, asked, &complete(&text)?, "General") {
        Found::Answer(a) => Some(a),
        _ => None,
    }
}

fn work_out(d: &DocState, asked: &Asked, formula: &str, code: &str) -> Found {
    let Ok(expr) = gridcraft_engine::formula::parse_input(formula, asked.locale, |n| known(d, asked.sheet, n)) else { return Found::Nothing };
    if only_a_value(&expr) || calls(&expr, |n, _| matches!(n, "RAND" | "RANDBETWEEN" | "RANDARRAY")) {
        return Found::Nothing;
    }
    if calls(&expr, |n, given| parts_wanted(n).is_some_and(|(least, _)| given < least)) {
        return Found::PartMissing;
    }
    if calls(&expr, |n, given| parts_wanted(n).is_some_and(|(_, most)| given > most)) {
        return Found::Answer("too many parts".into());
    }
    let v = gridcraft_engine::calc::evaluate_expr(&d.wb, asked.sheet, asked.cell, &expr);
    // Another file's cells are only there once they have been fetched, after Enter.
    if v == Value::Error(CellError::Ref) && calls(&expr, |n, _| n == "IMPORTRANGE") {
        return Found::Answer("not loaded yet".into());
    }
    in_words(&v, code, d).map_or(Found::Nothing, Found::Answer)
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
