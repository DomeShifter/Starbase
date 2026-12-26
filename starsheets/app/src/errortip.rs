//! Hovering over a cell that shows an error (#VALUE!, #DIV/0! …) explains it in plain words, as
//! Sheets does, beside the cell. When the formula uses a cell that already shows an error, it
//! says which: fixing that one usually fixes this one too.

use egui::{Align2, RichText, vec2};
use gridcraft_engine::core::{CellError, CellRef, Value};
use gridcraft_ui_egui::SheetApp;

use crate::house;
use crate::theme;

/// What an error means, without maths words.
pub fn explain(e: &CellError) -> &'static str {
    match e {
        CellError::Div0 => "This formula divides by zero, or by a cell that is empty or 0.",
        CellError::Value => {
            "Something in this formula is the wrong kind of value, such as text where a number is needed (for example =\"apple\"+1), or a date that can't be read."
        }
        CellError::Ref => "This formula points to a cell that isn't there any more: a row, column or sheet it used was deleted.",
        CellError::Name => {
            "This formula uses a word Starbase Sheets doesn't know: a function name may be misspelt, a named range may not exist, or text may be missing its quotation marks."
        }
        CellError::NA => "A value isn't available: a lookup (such as VLOOKUP, XLOOKUP or MATCH) didn't find what it was looking for.",
        CellError::Num => {
            "A number here is impossible or too big, such as the square root of a negative number, or a calculation that never settles."
        }
        CellError::Null => {
            "Two ranges in this formula were meant to overlap but don't. A space between two ranges means \"where they cross\"; use a comma to list them instead."
        }
        CellError::Spill => {
            "The result needs more cells than are free. Clear the cells it would spill into (below and to the right) and it will appear."
        }
        CellError::Calc => "The calculation couldn't give a result, for example FILTER found nothing to show, or a result was empty.",
        CellError::Circ => "This formula depends on its own result (a circular reference): it uses this cell, directly or through other cells.",
        CellError::GettingData => "Still working this out…",
        CellError::Python => "The Python code in this cell stopped with an error.",
        CellError::Busy => "This cell's code is waiting to run.",
        CellError::Timeout => "This cell's code took too long and was stopped.",
        CellError::Parse => "Starbase Sheets can't read this formula, so it is kept just as you typed it until you fix it.",
        CellError::Blocked => "This cell's code can't run here.",
    }
}

/// The same in a few words, for a formula still being typed ("Answer so far: can't divide by
/// zero"). None for a word that isn't known: it is usually a name only half typed.
pub fn in_short(e: &CellError) -> Option<&'static str> {
    Some(match e {
        CellError::Name => return None,
        CellError::Div0 => "can't divide by zero",
        CellError::Value => "a value of the wrong kind",
        CellError::Ref => "a cell that isn't there",
        CellError::NA => "not found",
        CellError::Num => "a number that isn't possible",
        CellError::Null => "the ranges don't cross",
        CellError::Spill => "not enough free cells",
        CellError::Calc => "nothing to show",
        CellError::Circ => "uses its own cell",
        CellError::GettingData | CellError::Busy => "still working",
        CellError::Parse => "can't be read yet",
        CellError::Python | CellError::Timeout | CellError::Blocked => "the code gave no answer",
    })
}

/// Cells (on the same sheet) named in a formula's text, in order, without repeats.
fn cells_in(formula: &str) -> Vec<CellRef> {
    let mut out = Vec::new();
    let b = formula.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < b.len() {
        let ch = b[i];
        if ch == b'"' {
            in_string = !in_string;
        }
        // A reference starts at a letter (or $) not preceded by a letter, digit, '!' or '.'.
        let starts = !in_string
            && (ch.is_ascii_alphabetic() || ch == b'$')
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || matches!(b[i - 1], b'!' | b'.' | b'_')));
        if starts {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'$') {
                j += 1;
            }
            let word = &formula[i..j];
            // Not a function name (followed by "(") nor a sheet name (followed by "!").
            if b.get(j) != Some(&b'(')
                && b.get(j) != Some(&b'!')
                && let Some(c) = CellRef::parse(&word.replace('$', ""))
                && !out.contains(&c)
            {
                out.push(c);
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

thread_local! {
    /// The text of the tip drawn last (for the `&test` hook; cleared when no tip shows).
    static SHOWN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The error tip showing now, if any (for the `&test` hook).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // the test hook is web-only
pub fn shown() -> Option<String> {
    SHOWN.with_borrow(Clone::clone)
}

#[derive(Default)]
pub struct ErrorTip;

impl ErrorTip {
    pub fn ui(&mut self, app: &SheetApp, ctx: &egui::Context) {
        SHOWN.with_borrow_mut(|s| *s = None);
        if app.editor.is_some() || ctx.dragged_id().is_some() {
            return;
        }
        let Some(cell) = app.grid.hover_cell else { return };
        let Some(d) = app.session.active() else { return };
        let Some(sh) = d.wb.active() else { return };
        // A note shows on hover itself, beside the cell: the error then shows above the cell, so
        // both can be read (to-do 2 row 21).
        let has_note = sh.comments.contains_key(&cell);
        let Value::Error(e) = sh.value(cell) else { return };
        // A picture in a cell keeps #VALUE! only as a fallback for formulas: not an error.
        if sh.cell_pictures.contains_key(&cell) {
            return;
        }
        let mut text = explain(&e).to_string();
        let mut title = "Error";
        // A #REF! that IMPORTRANGE shows: why (needs Allow, not found, loading …), importbar.rs.
        let import = if e == CellError::Ref { crate::importbar::cell_state(&format!("{}!{}", sh.name, cell.a1())) } else { None };
        if let Some(st) = &import {
            text = crate::importbar::explain(st).to_string();
            if st == "waiting" {
                title = "Loading";
            }
        }
        if e == CellError::Parse
            && let Some(f) = sh.cell(cell).and_then(|c| c.formula.as_ref())
        {
            // The reason, in plain words, beside what the engine reports.
            let why = gridcraft_engine::cmd::edit::formula_problem(&f.text).unwrap_or_default();
            text = format!("{text}\n\n{}\n{why}", crate::messages::formula_hint(&f.text));
        }
        if let Some(f) = sh.cell(cell).and_then(|c| c.formula.as_ref())
            && import.is_none()
        {
            let broken: Vec<String> =
                cells_in(&f.text).into_iter().filter(|c| *c != cell && matches!(sh.value(*c), Value::Error(_))).map(|c| c.a1()).take(3).collect();
            if !broken.is_empty() {
                text = format!(
                    "This formula uses {} {}, which already {} an error. Fix that first and this cell may sort itself out.\n\n{}",
                    if broken.len() == 1 { "cell" } else { "cells" },
                    broken.join(", "),
                    if broken.len() == 1 { "shows" } else { "show" },
                    text
                );
            }
        }
        let Some(rect) = crate::linkcard::cell_rect(app, cell) else { return };
        if app.grid.cells_rect.is_some_and(|r| !r.contains(rect.center())) {
            return;
        }
        let (at, pivot) =
            if has_note { (rect.left_top() - vec2(0.0, 6.0), Align2::LEFT_BOTTOM) } else { (rect.right_top() + vec2(6.0, 0.0), Align2::LEFT_TOP) };
        SHOWN.with_borrow_mut(|s| *s = Some(format!("{title}: {text}")));
        egui::Area::new(egui::Id::unique("starsheets_error_tip")).fixed_pos(at).pivot(pivot).order(egui::Order::Tooltip).interactable(false).show(
            ctx,
            |ui| {
                house::card_frame().inner_margin(egui::Margin::same(house::M as i8)).show(ui, |ui| {
                    ui.set_max_width(300.0);
                    ui.add(starbase_design::ui::copyable(RichText::new(title).size(house::BODY).strong().color(house::ERROR)));
                    ui.add_space(house::XS);
                    ui.add(starbase_design::ui::copyable(RichText::new(text).size(house::BODY).color(theme::text())).wrap());
                });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_cells_a_formula_uses() {
        let got: Vec<String> = cells_in("=SUM(A1,B$2)+C3*Sheet2!D4+\"E5\"+LOG10(F6)+a1").iter().map(|c| c.a1()).collect();
        assert_eq!(got, ["A1", "B2", "C3", "F6"]);
    }

    #[test]
    fn every_error_has_words() {
        for e in
            [CellError::Div0, CellError::Value, CellError::Ref, CellError::Name, CellError::NA, CellError::Num, CellError::Null, CellError::Spill]
        {
            assert!(explain(&e).len() > 20);
        }
    }

    fn shell_started() -> crate::shell::Shell {
        let mut s = crate::shell::Shell::default();
        s.started = true;
        s
    }

    /// Card 308: a formula that can't be read is typed in, Enter keeps it (no warning box), the
    /// cell shows #ERROR!, and hovering it gives the reason.
    #[test]
    fn a_broken_formula_is_kept_and_the_hover_says_why() {
        use gridcraft_engine::Session;
        use gridcraft_ui_egui::Services;
        let mut app = SheetApp::new(Session::new(), Services::default());
        app.session.execute("file.new", serde_json::json!({})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 600.0)).allow_missing_glyphs().build_ui_state(
            |ui, (app, shell, msgs, tip): &mut (SheetApp, crate::shell::Shell, crate::messages::Messages, ErrorTip)| {
                shell.ui(app, ui);
                msgs.ui(app, ui.ctx());
                if app.grid.cells_rect.is_none() {
                    app.grid.cells_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 80.0), vec2(1200.0, 500.0)));
                }
                if app.editor.is_none() {
                    app.grid.hover_cell = Some(CellRef::parse("B2").unwrap());
                }
                tip.ui(app, ui.ctx());
            },
            (app, shell_started(), Default::default(), ErrorTip),
        );
        h.run();
        let a1 = CellRef::parse("B2").unwrap();
        h.state_mut().0.session.execute("selection.set", serde_json::json!({"range": "B2"})).unwrap();
        h.state_mut().0.begin_edit(Some("=IF(A1".to_string()), false);
        h.run_steps(2);
        assert!(h.state().0.editor.is_some(), "the edit box is open");
        // What Enter does in the edit box.
        h.state_mut().0.commit_edit(1, 0, false, false);
        h.run_steps(4);
        let (app, ..) = h.state();
        assert!(app.editor.is_none(), "Enter finished the edit");
        let sh = app.session.active().unwrap().wb.active().unwrap();
        assert_eq!(sh.cell(a1).map(|c| c.input_text()).as_deref(), Some("=IF(A1"), "the text is kept as typed");
        assert!(matches!(sh.value(a1), Value::Error(CellError::Parse)), "the cell shows #ERROR!");
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label("There's a problem with this formula").is_none(), "no warning box");
        h.run_steps(3);
        let tip = shown().expect("hovering gives a tip");
        assert!(tip.contains("can't read this formula") && tip.contains("too few"), "{tip}");
    }
}
