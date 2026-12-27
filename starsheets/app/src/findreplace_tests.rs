//! Card 645, slice 0: Replace changes nothing the person can't see. One row per kind of cell, each
//! through Replace and through Replace all, pressed in the window: what the cell holds after
//! (kind, value and number format) and what the window says.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::core::{CellRef, Value};
use gridcraft_ui_egui::{Services, SheetApp};
use serde_json::{Value as Json, json};

use super::FindReplace;

type Window = Harness<'static, (SheetApp, FindReplace)>;

/// What a cell holds.
#[derive(Clone, Debug, PartialEq)]
enum Holds {
    Text(&'static str),
    Number(f64),
    Formula(&'static str),
    Bool(bool),
    Error,
    Empty,
}
use Holds::{Bool, Empty, Error, Formula, Number, Text};

fn window(find: &str, with: &str, commands: &[(&str, Json)]) -> Window {
    crate::fonts::install();
    let mut session = gridcraft_engine::Session::new();
    session.new_workbook();
    for (id, p) in commands {
        session.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
    }
    let app = SheetApp::new(session, Services::default());
    let f = FindReplace { open: true, find: find.into(), with: with.into(), ..Default::default() };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .allow_missing_glyphs()
        .with_accessibility_check(false)
        .build_ui_state(|ui, (app, f): &mut (SheetApp, FindReplace)| f.ui(app, ui.ctx()), (app, f));
    h.run_steps(3);
    h
}

fn press(h: &mut Window, button: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, button).click();
    h.run_steps(3);
}

fn run(h: &mut Window, id: &str, p: Json) {
    h.state_mut().0.session.execute(id, p).unwrap();
    h.run_steps(2);
}

fn holds(h: &Window, sheet: usize, at: &str, want: &Holds) -> bool {
    let d = h.state().0.session.active().unwrap();
    let Some(cell) = d.wb.sheets[sheet].cell(CellRef::parse(at).unwrap()) else { return *want == Empty };
    if let Some(f) = &cell.formula {
        return matches!(want, Formula(w) if f.text == *w);
    }
    match (&cell.value, want) {
        (Value::Text(t), Text(w)) => &**t == *w,
        (Value::Number(n), Number(w)) => n == w,
        (Value::Bool(b), Bool(w)) => b == w,
        (Value::Error(_), Error) | (Value::Empty, Empty) => true,
        _ => false,
    }
}

fn cell(h: &Window, sheet: usize, at: &str) -> String {
    h.state().0.session.active().unwrap().wb.sheets[sheet]
        .cell(CellRef::parse(at).unwrap())
        .map_or("nothing".into(), |c| format!("{:?} (formula {:?})", c.value, c.formula.as_ref().map(|f| &f.text)))
}

fn format_of(h: &Window, sheet: usize, at: &str) -> String {
    let wb = &h.state().0.session.active().unwrap().wb;
    wb.styles.get(wb.sheets[sheet].style_id(CellRef::parse(at).unwrap())).num_fmt.as_str().to_string()
}

#[track_caller]
fn says(h: &Window, what: &str, text: &str) {
    assert!(h.query_by_label(text).is_some(), "{what}: the window should say {text:?}");
}

#[track_caller]
fn silent(h: &Window, part: &str) {
    assert!(h.query_all_by_label_contains(part).next().is_none(), "the window should not say {part:?}");
}

fn formatted(mut set: Vec<(&'static str, Json)>, code: &str) -> Vec<(&'static str, Json)> {
    if !code.is_empty() {
        set.push(("home.numberFormat", json!({"range": "A1", "code": code})));
    }
    set
}

/// A cell with this input, typed; then this number format.
fn typed(input: &str, code: &str) -> Vec<(&'static str, Json)> {
    formatted(vec![("cell.set", json!({"cell": "A1", "input": input}))], code)
}

/// This text as text, whatever it looks like; then this number format.
fn text(t: &str, code: &str) -> Vec<(&'static str, Json)> {
    formatted(vec![("range.setValues", json!({"range": "A1", "values": [[t]], "parse": false}))], code)
}

struct Row {
    what: &'static str,
    set: Vec<(&'static str, Json)>,
    find: &'static str,
    with: &'static str,
    formulas: bool,
    want: Holds,
    /// Why it is left alone: for one cell ("a formula") and counted ("1 formula"). None: changed.
    left: Option<(&'static str, &'static str)>,
}

fn row(what: &'static str, set: Vec<(&'static str, Json)>, find: &'static str, with: &'static str, want: Holds) -> Row {
    Row { what, set, find, with, formulas: false, want, left: None }
}

impl Row {
    fn left(mut self, one: &'static str, counted: &'static str) -> Row {
        self.left = Some((one, counted));
        self
    }
    fn in_formulas(mut self) -> Row {
        self.formulas = true;
        self
    }
}

const MARK: (&str, &str) = (
    "a number with a currency sign, % or thousands mark: change it by typing",
    "1 number with a currency sign, % or thousands mark: change it by typing",
);

/// Every row, through both buttons.
#[track_caller]
fn check(rows: Vec<Row>) {
    let mut wrong = vec![];
    for r in rows {
        for button in ["Replace", "Replace all"] {
            let what = format!("{} ({button})", r.what);
            let mut h = window(r.find, r.with, &r.set);
            h.state_mut().1.formulas = r.formulas;
            let code = format_of(&h, 0, "A1");
            press(&mut h, button);
            if !holds(&h, 0, "A1", &r.want) {
                wrong.push(format!("{what}: should hold {:?}, holds {}", r.want, cell(&h, 0, "A1")));
            }
            if format_of(&h, 0, "A1") != code {
                wrong.push(format!("{what}: the format {code} became {}", format_of(&h, 0, "A1")));
            }
            let said = match (&r.left, button) {
                (None, "Replace") => continue,
                (None, _) => "1 cell changed.".to_string(),
                (Some((one, _)), "Replace") => format!("Left alone: {one}."),
                (Some((_, counted)), _) => format!("Nothing changed. 1 left alone: {counted}."),
            };
            if h.query_all_by_label_contains(&said).next().is_none() {
                wrong.push(format!("{what}: should say {said:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn replace_keeps_text_text_and_its_format() {
    check(vec![
        row("words", text("a cat", ""), "cat", "dog", Text("a dog")),
        row("text that looks like a number keeps its zeros", text("0012", ""), "2", "3", Text("0013")),
        row("text that becomes a number", text("12.50 pcs", ""), " pcs", "", Number(12.5)),
        row("text that becomes a whole number", text("12 pcs", ""), " pcs", "", Number(12.0)),
        row("a minus stays", text("-12 pcs", ""), " pcs", "", Number(-12.0)),
        row("text that would look like a date", text("1-2x", ""), "x", "", Text("1-2")),
        row("text that would look like a date with slashes", text("1/2/2026x", ""), "x", "", Text("1/2/2026")),
        row("text that would look like money", text("£12 pcs", ""), " pcs", "", Text("£12")),
        row("text that would look like a percentage", text("12% x", ""), " x", "", Text("12%")),
        row("text that would look like a large number", text("1,200 x", ""), " x", "", Text("1,200")),
        row("text that would look like TRUE", text("TRUEx", ""), "x", "", Text("TRUE")),
        row("text that would look like 1E5", text("1E5x", ""), "x", "", Text("1E5")),
        row("inf is a word", text("infx", ""), "x", "", Text("inf")),
        row("16 digits, more than a number holds", text("1234567890123456x", ""), "x", "", Text("1234567890123456")),
        row("15 digits", text("123456789012345x", ""), "x", "", Number(123_456_789_012_345.0)),
        row("0.5", text("0.5x", ""), "x", "", Number(0.5)),
        row("00.5", text("00.5x", ""), "x", "", Text("00.5")),
        row("text left empty", text("cat", ""), "cat", "", Empty),
        row("text that would start with +", text("a+b", ""), "a", "", Text("+b")),
        row("text that would start with -", text("a-b", ""), "a", "", Text("-b")),
        row("text that would start with an apostrophe", text("a'b", ""), "a", "", Text("'b")),
        row("text that would become a formula", text("x=1", ""), "x", "", Text("x=1"))
            .left("text that would become a formula", "1 text that would become a formula"),
        row("Text format, words", text("a cat", "@"), "cat", "dog", Text("a dog")),
        row("Text format, digits stay text", text("12", "@"), "2", "3", Text("13")),
        row("Text format, words that go and leave digits", text("12 pcs", "@"), " pcs", "", Text("12")),
        row("Text format, = is only a letter", text("x=1", "@"), "x", "", Text("=1")),
        row("text in a percentage cell", text("12 pcs", "0%"), " pcs", "", Text("12")),
        row("text in a date cell", text("12 pcs", "d mmm yyyy"), " pcs", "", Text("12")),
        row("a format that adds words", text("Smith", "\"Mr \"@"), "Smith", "Jones", Text("Smith"))
            .left("text its format adds words to", "1 text its format adds words to"),
    ]);
}

#[test]
fn replace_changes_a_number_only_when_it_is_shown_whole() {
    let mark = |what, set, find, with, want| row(what, set, find, with, want).left(MARK.0, MARK.1);
    let rounded = |what, set, find, with, want| row(what, set, find, with, want).left("a rounded number", "1 rounded number");
    let word =
        |what, set, find, with, want| row(what, set, find, with, want).left("a number that would become text", "1 number that would become text");
    let special = |what, set, find, with, want| row(what, set, find, with, want).left("a number in a special format", "1 number in a special format");
    let date = |what, set, find, with, want| row(what, set, find, with, want).left("a date or time", "1 date or time");
    check(vec![
        row("a whole number", typed("12", ""), "2", "3", Number(13.0)),
        row("a number with its zeros shown", typed("2.5", "0.00"), "2", "3", Number(3.5)),
        row("a negative number", typed("-12", ""), "2", "3", Number(-13.0)),
        row("a number left empty", typed("12", ""), "12", "", Empty),
        rounded("a rounded number", typed("3.14159", "0.00"), "3", "4", Number(3.14159)),
        rounded("a rounded number is not emptied either", typed("3.14159", "0"), "3", "", Number(3.14159)),
        word("a number that would become a word", typed("12", ""), "12", "twelve", Number(12.0)),
        word("a number that would get a leading zero", typed("12", ""), "1", "0", Number(12.0)),
        row("a number its format would round", typed("1.5", "0.0"), "5", "55", Number(1.5))
            .left("a number its format would show differently", "1 number its format would show differently"),
        mark("pounds", typed("5", "£0"), "5", "6", Number(5.0)),
        mark("euros", typed("5", "[$€]0"), "5", "6", Number(5.0)),
        mark("a percentage", typed("0.5", "0%"), "5", "6", Number(0.5)),
        mark("a thousands mark", typed("1200", "#,##0"), "2", "3", Number(1200.0)),
        special("words from the format", typed("5", "0\" pcs\""), "5", "6", Number(5.0)),
        special("powers of ten", typed("12000", "0.0E+00"), "2", "3", Number(12000.0)),
        date("a date", typed("46083", "d mmm yyyy"), "2", "3", Number(46083.0)),
        date("a date shown as a number", typed("46083", "yyyy"), "2026", "2027", Number(46083.0)),
        row("TRUE", typed("TRUE", ""), "TRUE", "FALSE", Bool(true)).left("a TRUE or FALSE", "1 TRUE or FALSE"),
        row("an error", typed("#N/A", ""), "N", "M", Error).left("an error", "1 error"),
    ]);
}

#[test]
fn replace_changes_a_formula_only_when_asked_to_look_in_it() {
    let formula = |r: Row| r.left("a formula", "1 formula");
    let array = vec![("cell.set", json!({"cell": "A1", "input": "=6+6", "array": true}))];
    check(vec![
        row("asked, words in it", typed("=B1+1", ""), "1", "2", Formula("B2+2")).in_formulas(),
        formula(row("asked, only the result has them", typed("=6+6", ""), "12", "13", Formula("6+6")).in_formulas()),
        formula(row("not asked", typed("=6+6", ""), "12", "13", Formula("6+6"))),
        formula(row("a formula in a Text cell", typed("=B1+1", "@"), "1", "2", Formula("B1+1")).in_formulas()),
        formula(row("an array formula", array, "6", "7", Formula("6+6")).in_formulas()),
        row("one that would stop working", typed("=SUM(1,2)", ""), "2)", "*/", Formula("SUM(1,2)"))
            .in_formulas()
            .left("a formula that would stop working", "1 formula that would stop working"),
    ]);
}

#[test]
fn replace_leaves_hidden_lines_and_protected_cells() {
    let cat = |id: &'static str, p: Json| text("cat", "").into_iter().chain([(id, p)]).collect::<Vec<_>>();
    let line = |r: Row| r.left("in a hidden row or column", "1 in a hidden row or column");
    check(vec![
        line(row("a hidden row", cat("home.hideRows", json!({"rows": "1:1"})), "cat", "dog", Text("cat"))),
        line(row("a hidden column", cat("home.hideColumns", json!({"cols": "A:A"})), "cat", "dog", Text("cat"))),
        row("a protected sheet", cat("review.protectSheet", json!({})), "cat", "dog", Text("cat")).left("protected", "1 protected"),
    ]);
}

/// "cat" in sight, as a formula's result, and on a hidden sheet.
#[test]
fn replace_all_counts_the_cells_it_changed_and_names_the_others() {
    let set = [
        ("range.setValues", json!({"range": "A1", "values": [["head"], ["cat"], ["cat"], ["bird"], ["a cat"]]})),
        ("range.setValues", json!({"range": "C1", "values": [["=\"cat\""], ["=\"cat\"&1"]]})),
        ("home.insertSheet", json!({})),
        ("cell.set", json!({"cell": "A1", "input": "cat"})),
        ("cell.set", json!({"cell": "B7", "input": "cat"})),
        ("sheet.hide", json!({"sheet": 1})),
    ];
    let mut h = window("cat", "dog", &set);
    press(&mut h, "Replace all");
    for (sheet, at, want) in [
        (0, "A2", Text("dog")),
        (0, "A3", Text("dog")),
        (0, "A5", Text("a dog")),
        (0, "C1", Formula("\"cat\"")),
        (1, "A1", Text("cat")),
        (1, "B7", Text("cat")),
    ] {
        assert!(holds(&h, sheet, at, &want), "sheet {sheet} {at}: {}", cell(&h, sheet, at));
    }
    says(&h, "all", "3 cells changed. 4 left alone: 2 on hidden sheets, 2 formulas.");
    // The number said is the number of Undo steps: each changed cell is one.
    for _ in 0..3 {
        run(&mut h, "edit.undo", json!({}));
    }
    for at in ["A2", "A3"] {
        assert!(holds(&h, 0, at, &Text("cat")), "{at} after three times Undo: {}", cell(&h, 0, at));
    }
    silent(&h, "changed");
}

#[test]
fn replace_leaves_what_stands_under_a_merged_cell() {
    let mut h = window("cat", "dog", &[("range.setValues", json!({"range": "A1", "values": [["cat", "cat"]]}))]);
    // As a file can hold it: a value under a merged cell.
    let d = h.state_mut().0.session.doc_mut().unwrap();
    let sh = std::sync::Arc::make_mut(&mut d.wb).sheet_mut(0).unwrap();
    sh.merges.push(gridcraft_engine::core::RangeRef::parse("A1:B1").unwrap());
    press(&mut h, "Replace all");
    assert!(holds(&h, 0, "A1", &Text("dog")), "in sight: {}", cell(&h, 0, "A1"));
    assert!(holds(&h, 0, "B1", &Text("cat")), "under the merge: {}", cell(&h, 0, "B1"));
    says(&h, "all", "1 cell changed. 1 left alone: 1 under a merged cell.");
}

/// Searches "Specific range", this one; its box moves the buttons down.
fn within(h: &mut Window, range: &str) {
    h.state_mut().1.scope = 2;
    h.state_mut().1.range = range.into();
    h.run_steps(3);
}

/// A range that can't be read, or on a sheet that isn't there, is said: never another sheet instead.
#[test]
fn a_range_that_is_not_there_changes_nothing() {
    for range in ["Shet2!A1:A9", "Nowhere!A1", "", "A1:", "cats"] {
        for button in ["Find", "Replace", "Replace all"] {
            let mut h = window("cat", "dog", &[("cell.set", json!({"cell": "A1", "input": "cat"}))]);
            within(&mut h, range);
            press(&mut h, button);
            assert!(holds(&h, 0, "A1", &Text("cat")), "{range:?} ({button}): {}", cell(&h, 0, "A1"));
            says(&h, &format!("{range:?} ({button})"), "Not a valid range");
        }
    }
}

/// A range on another sheet, by name, still means that sheet; without a name, the one on screen.
#[test]
fn a_range_names_its_sheet() {
    let set = [
        ("cell.set", json!({"cell": "A1", "input": "cat"})),
        ("home.insertSheet", json!({})),
        ("sheet.rename", json!({"sheet": 1, "name": "Bob's list"})),
        ("cell.set", json!({"cell": "A1", "input": "cat"})),
        ("sheet.activate", json!({"sheet": 0})),
    ];
    for (range, first, second) in [("'Bob''s list'!$A$1:$B$2", "cat", "dog"), (" A1:B2 ", "dog", "cat")] {
        let mut h = window("cat", "dog", &set);
        within(&mut h, range);
        press(&mut h, "Replace all");
        assert!(holds(&h, 0, "A1", &Text(first)), "{range}, first sheet: {}", cell(&h, 0, "A1"));
        assert!(holds(&h, 1, "A1", &Text(second)), "{range}, second sheet: {}", cell(&h, 1, "A1"));
    }
}

/// One press leaves the cell alone, says why and steps on.
#[test]
fn replace_says_why_and_goes_on_to_the_next() {
    let set = [
        ("range.setValues", json!({"range": "A1", "values": [[3.14159], ["3 cats"]]})),
        ("home.numberFormat", json!({"range": "A1", "code": "0.00"})),
        ("selection.set", json!({"range": "A1"})),
    ];
    let mut h = window("3", "4", &set);
    press(&mut h, "Replace");
    says(&h, "one", "Left alone: a rounded number. Result 2 of 2.");
    press(&mut h, "Replace");
    assert!(holds(&h, 0, "A2", &Text("4 cats")), "{}", cell(&h, 0, "A2"));
    silent(&h, "alone");
}

fn cats(n: usize) -> Vec<(&'static str, Json)> {
    vec![("range.setValues", json!({"range": "A1", "values": vec![["cat"]; n]}))]
}

/// "3 cells changed" goes when it isn't so any more: the server refused them, or somebody undid it.
#[test]
fn the_sentence_goes_when_a_change_is_taken_back() {
    let mut h = window("cat", "dog", &cats(3));
    let before = h.state().0.session.active().unwrap().wb.clone();
    press(&mut h, "Replace all");
    says(&h, "all", "3 cells changed.");
    // Something else changes: the sentence is still true.
    run(&mut h, "cell.set", json!({"cell": "D9", "input": "other"}));
    says(&h, "after another change", "3 cells changed.");
    // As the live queue does with a refused change: the workbook from before is put back.
    h.state_mut().0.session.doc_mut().unwrap().wb = before;
    h.run_steps(2);
    silent(&h, "changed");
}

const UNDO: &str = "Undo brings back the last 100 cells.";

/// The quiet line is there before the press and after it, for more than 100 cells only.
#[test]
fn the_window_says_what_undo_brings_back() {
    let mut h = window("cat", "dog", &cats(101));
    h.run_steps(60);
    says(&h, "101 cells, before", UNDO);
    press(&mut h, "Replace all");
    says(&h, "101 cells", "101 cells changed.");
    says(&h, "101 cells, after", UNDO);

    let mut h = window("cat", "dog", &cats(100));
    run(&mut h, "cell.set", json!({"cell": "B1", "input": "=\"cat\""}));
    h.run_steps(60);
    silent(&h, "Undo");
    press(&mut h, "Replace all");
    h.run_steps(60);
    says(&h, "100 cells", "100 cells changed. 1 left alone: 1 formula.");
    silent(&h, "Undo");
}

#[test]
fn the_window_says_that_others_are_here() {
    let mut h = window("cat", "dog", &cats(2));
    silent(&h, "Others");
    h.state_mut().1.others = true;
    h.run_steps(2);
    says(&h, "others", "Others are in this file too.");
    press(&mut h, "Replace all");
    says(&h, "the first press does it", "2 cells changed.");
    says(&h, "others, after", "Others are in this file too.");
}

/// Many reasons at once: two lines at most, the largest one is named, and the pointer shows them all.
#[test]
fn the_longest_sentence_takes_two_lines() {
    use super::{Done, Why};
    let all = [
        Why::HiddenSheet,
        Why::HiddenLine,
        Why::Merged,
        Why::Protected,
        Why::Formula,
        Why::Rounded,
        Why::Date,
        Why::NoNumber,
        Why::ShownOtherwise,
        Why::Format,
        Why::TextFormat,
        Why::Logical,
        Why::Error,
        Why::Mark,
    ];
    let mut h = window("cat", "dog", &cats(1));
    let left = all.iter().enumerate().map(|(i, w)| (*w, 1200 + i)).collect();
    h.state_mut().1.done = Some(Done { changed: 12_345, left, wrote: vec![], seen: None });
    h.run_steps(2);
    let height = h.get_by_label_contains("12345 cells changed.").rect().height();
    assert!(height < 2.5 * crate::house::BODY * 1.4, "{height} points high is more than two lines");
    assert!(h.query_by_label_contains("1212 errors").is_some(), "the largest of the others is named");
    assert!(h.query_by_label_contains("for other reasons").is_some());
    silent(&h, "1200 on hidden sheets");
    h.get_by_label_contains("12345 cells changed.").hover();
    h.run_steps(90);
    assert!(h.query_by_label_contains("1200 on hidden sheets").is_some(), "the pointer shows every reason");
    assert!(h.query_by_label_contains("thousands mark: change those by typing.").is_some());
}
