use gridcraft_engine::Session;
use gridcraft_engine::core::CellRef;
use serde_json::json;

use super::*;

/// A1:A3 = 40, 62, 46; A4 = 0; B1 a text.
fn sheet() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (cell, input) in [("A1", "40"), ("A2", "62"), ("A3", "46"), ("A4", "0"), ("B1", "Belt")] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s
}

fn asked(text: &str) -> Asked {
    Asked { cell: CellRef::parse("D5").unwrap(), sheet: 0, text: text.into(), locale: FormulaLocale::En, selected: None }
}

fn said(s: &Session, text: &str) -> Found {
    whole(s.active().unwrap(), &asked(text))
}

fn answer(text: &str) -> Found {
    Found::Answer(text.into())
}

#[test]
fn unfinished_formulas_are_closed_off() {
    assert_eq!(complete("SUM(A1:A6)+(22+22)*").as_deref(), Some("SUM(A1:A6)+(22+22)"));
    assert_eq!(complete("(SUM(A1:A6").as_deref(), Some("(SUM(A1:A6))"));
    assert_eq!(complete("CONCAT(\"ab").as_deref(), Some("CONCAT(\"ab\")"));
    assert_eq!(complete("CONCAT(\"a+").as_deref(), Some("CONCAT(\"a+\")"), "a sign in an open text is text");
    assert_eq!(complete("SUM({1,2").as_deref(), Some("SUM({1,2})"));
    assert_eq!(complete("SUM(").as_deref(), Some("SUM"));
    assert_eq!(complete("SUM('Old (20").as_deref(), None, "a sheet's name half typed");
    assert_eq!(complete("A1)"), None);
    assert_eq!(complete("  "), None);
}

#[test]
fn a_function_that_lacks_a_part_has_no_answer_yet() {
    let s = sheet();
    for f in ["=VLOOKUP(A1", "=VLOOKUP(A1, A1:B3", "=IF(A1>5", "=TEXT(A1", "=SUM(A1, ROUND(A2", "=1+ROUND(A1)"] {
        assert_eq!(said(&s, f), Found::PartMissing, "{f}");
    }
    assert_eq!(said(&s, "=VLOOKUP(40, A1:B3, 2"), answer("Belt"));
    assert_eq!(said(&s, "=SUM(A1:A3"), answer("148"));
    assert_eq!(said(&s, "=TODAY(1"), answer("too many parts"));
}

#[test]
fn an_answer_looks_as_it_will_in_the_cell() {
    let mut s = sheet();
    assert_eq!(said(&s, "=DATE(2026,1,3"), answer("1/3/2026"), "a date, not its number");
    assert_eq!(said(&s, "=TIME(13,5,0"), answer("1:05 PM"));
    s.execute("home.numberFormat", json!({"range": "D5", "code": "$#,##0.00"})).unwrap();
    assert_eq!(said(&s, "=A1*100"), answer("$4,000.00"), "the cell's own format");
    s.execute("home.numberFormat", json!({"range": "D5", "code": "@"})).unwrap();
    assert_eq!(said(&s, "=A1*100"), Found::Nothing, "a text cell keeps the formula as text");
}

#[test]
fn mistakes_and_long_answers_in_a_few_words() {
    let s = sheet();
    assert_eq!(said(&s, "=A1/A4"), answer("can't divide by zero"));
    assert_eq!(said(&s, "=B1*2"), answer("a value of the wrong kind"));
    assert_eq!(said(&s, "=MATCH(5, A1:A3, 0"), answer("not found"));
    assert_eq!(said(&s, "=SU"), Found::Nothing, "a name half typed");
    assert_eq!(said(&s, "=A1:A3*2"), answer("80 and 2 more cells"));
    assert_eq!(said(&s, "=C1&\"\""), answer("empty"));
    assert_eq!(said(&s, "=C1"), answer("0"));
    let Found::Answer(long) = said(&s, "=REPT(\"abc \", 60)") else { panic!() };
    assert!(long.ends_with('…') && long.chars().count() <= LONGEST + 1, "{long}");
}

#[test]
fn nothing_is_said_where_there_is_nothing_to_say() {
    let s = sheet();
    for f in ["=", "=5", "=-5", "=(5)", "=\"text\"", "=TRUE", "=SUM(", "=RAND()", "=A1+RANDBETWEEN(1,6)"] {
        assert_eq!(said(&s, f), Found::Nothing, "{f}");
    }
    assert_eq!(said(&s, "=IMPORTRANGE(\"abc\", \"A1\")"), answer("not loaded yet"));
    assert_eq!(said(&s, "+A1*2"), answer("80"), "a formula that begins with a plus");
}

#[test]
fn a_selected_part_has_its_own_answer() {
    let s = sheet();
    let d = s.active().unwrap();
    let of = |from, to| part(d, &asked("=SUM(A1, A2*2)+1"), from, to);
    assert_eq!(of(9, 13).as_deref(), Some("124"), "A2*2");
    assert_eq!(of(1, 14).as_deref(), Some("164"), "the whole SUM");
    assert_eq!(of(5, 13), None, "two parts together");
    assert_eq!(of(15, 16), None, "only a number");
}

/// The answer follows the cells, also when somebody else changes them, and rests otherwise.
#[test]
fn the_answer_follows_a_changed_cell() {
    let mut s = sheet();
    let ctx = Context::default();
    let mut c = CalcPreview::default();
    assert_eq!(c.answers(&ctx, s.active().unwrap(), asked("=SUM(A1:A3")).unwrap().whole, answer("148"));
    s.execute("cell.set", json!({"cell": "A1", "input": "41"})).unwrap();
    assert_eq!(c.answers(&ctx, s.active().unwrap(), asked("=SUM(A1:A3")).unwrap().whole, answer("149"));
}

#[test]
fn after_a_slow_answer_the_next_waits_for_a_pause() {
    let s = sheet();
    let ctx = Context::default();
    let mut c = CalcPreview { slow: true, ..Default::default() };
    let d = s.active().unwrap();
    let at = |time: f64| {
        let mut out = ctx.run_ui(egui::RawInput { time: Some(time), ..Default::default() }, |_| {});
        out.textures_delta.clear();
    };
    at(1.0);
    assert_eq!(c.answers(&ctx, d, asked("=SUM(A1:A3")), None);
    at(1.0 + PAUSE + 0.1);
    assert_eq!(c.answers(&ctx, d, asked("=SUM(A1:A3")).unwrap().whole, answer("148"));
    c.clear();
    assert!(c.answers(&ctx, d, asked("=SUM(A1:A2")).is_some(), "the next edit starts anew");
}

/// A1:A3 of `sheet`, and A4 = the total typed in A4 with its old value 148 in it.
fn in_a4(s: &Session, text: &str) -> Found {
    whole(s.active().unwrap(), &Asked { cell: CellRef::parse("A4").unwrap(), ..asked(text) })
}

/// What the cell shows after Enter, asked of the session itself.
fn entered(s: &mut Session, cell: &str, text: &str) -> Value {
    s.execute("cell.set", json!({"cell": cell, "input": text})).unwrap();
    s.active().unwrap().wb.sheet(0).unwrap().value(CellRef::parse(cell).unwrap())
}

const OWN: &str = "uses its own cell";

#[test]
fn a_formula_that_uses_its_own_cell_says_so() {
    let mut s = sheet();
    s.execute("cell.set", json!({"cell": "A4", "input": "148"})).unwrap();
    s.execute("formulas.defineName", json!({"name": "Column_total", "refersTo": "=Sheet1!$A$1:$A$4"})).unwrap();
    s.execute("home.insertSheet", json!({})).unwrap();
    s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    for f in ["=A4", "=A4+1", "=SUM(A1:A4", "=SUM(A:A", "=SUM(4:4", "=SUM(Column_total", "=Sheet1!A4*2", "=SUM(INDIRECT(\"A4\"", "=A1:A4"] {
        assert_eq!(in_a4(&s, f), answer(OWN), "{f}");
    }
    assert_eq!(in_a4(&s, "=SUM(A1:A3"), answer("148"));
    assert_eq!(in_a4(&s, "=SUM(Sheet2!A1:A4"), answer("0"), "the same address on another sheet");
    assert_eq!(in_a4(&s, "=IF(A1>5, 7, A4"), answer("7"), "it isn't read");
    assert_eq!(in_a4(&s, "=IFERROR(A4, 3"), answer("3"), "as after Enter, not the old 148");
    // The engine says the same after Enter.
    assert_eq!(entered(&mut s, "A4", "=IFERROR(A4, 3)"), Value::Number(3.0));
    assert_eq!(entered(&mut s, "A4", "=SUM(A1:A4)"), Value::Error(CellError::Circ));
}

#[test]
fn a_selected_part_that_uses_its_own_cell_says_so() {
    let mut s = sheet();
    s.execute("cell.set", json!({"cell": "A4", "input": "148"})).unwrap();
    let d = s.active().unwrap();
    let of = |from, to| part(d, &Asked { cell: CellRef::parse("A4").unwrap(), ..asked("=SUM(A1:A4)+A2*2") }, from, to);
    assert_eq!(of(1, 11).as_deref(), Some(OWN), "SUM(A1:A4)");
    assert_eq!(of(5, 10).as_deref(), Some(OWN), "A1:A4");
    assert_eq!(of(12, 16).as_deref(), Some("124"), "A2*2");
}

#[test]
fn a_loop_through_other_cells_is_noticed() {
    let mut s = sheet();
    for (cell, input) in [("C1", "=D5*2"), ("C2", "=C1+1"), ("D5", "3")] {
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s.execute("formulas.defineName", json!({"name": "Far", "refersTo": "=Sheet1!$C$2"})).unwrap();
    for f in ["=C2", "=SUM(C1:C2", "=Far+1"] {
        assert_eq!(said(&s, f), answer(OWN), "{f}");
    }
    s.execute("formulas.calculationOptions", json!({"mode": "manual"})).unwrap();
    assert_eq!(said(&s, "=C2"), answer("7"), "Enter doesn't work out the others then");
    assert_eq!(said(&s, "=D5+1"), answer(OWN));
    s.execute("formulas.calculationOptions", json!({"mode": "automatic"})).unwrap();
    assert_eq!(entered(&mut s, "D5", "=C2"), Value::Error(CellError::Circ), "as after Enter");
}

#[test]
fn with_iterative_calculation_there_is_an_answer() {
    let mut s = sheet();
    Arc::make_mut(&mut s.active_mut().unwrap().wb).calc.iterative = true;
    assert_eq!(said(&s, "=D5/2+1"), answer("1.999023438"));
    let Value::Number(n) = entered(&mut s, "D5", "=D5/2+1") else { panic!() };
    assert!((n - 1.999023438).abs() < 1e-6, "{n}");
}

#[test]
fn an_answer_without_room_says_so() {
    let mut s = sheet();
    s.execute("cell.set", json!({"cell": "D6", "input": "x"})).unwrap();
    assert_eq!(said(&s, "=A1:A3*2"), answer("not enough free cells"));
    assert_eq!(entered(&mut s, "D5", "=A1:A3*2"), Value::Error(CellError::Spill));
    let of = part(s.active().unwrap(), &asked("=SUM(A1:A3*2)"), 5, 12);
    assert_eq!(of.as_deref(), Some("80 and 2 more cells"), "a part needs no room");
    let of = part(s.active().unwrap(), &asked("=SUM(INDIRECT(\"A1:A3\")*2)"), 5, 24);
    assert_eq!(of.as_deref(), Some("80 and 2 more cells"), "nor one that is entered in the copy");
}

/// Laying out a long answer costs more than working it out: it is shown as it is.
#[test]
fn a_long_answer_is_not_laid_out() {
    let mut s = sheet();
    s.execute("cell.set", json!({"cell": "D6", "input": "x"})).unwrap();
    assert_eq!(said(&s, "=SEQUENCE(2000"), answer("not enough free cells"));
    assert_eq!(said(&s, "=SEQUENCE(2001"), answer("1 and 2,000 more cells"));
}

/// The look at the cells stops after `LOOK_AT` of them; the formula's own ranges all count.
#[test]
fn its_own_cell_is_noticed_after_a_very_long_range() {
    let mut s = sheet();
    let sh = Arc::make_mut(&mut s.active_mut().unwrap().wb).sheet_mut(0).unwrap();
    for row in 0..=LOOK_AT as u32 {
        sh.cells.set(CellRef::new(row, 7), Cell::value(Value::Number(1.0)));
    }
    sh.cells.set(CellRef::parse("A4").unwrap(), Cell::value(Value::Number(148.0)));
    assert_eq!(in_a4(&s, "=SUM(H:H, A1:A3"), answer("20149"));
    assert_eq!(in_a4(&s, "=SUM(H:H, A1:A4"), answer(OWN));
}

/// A formula typed over one that fills several cells: those cells go away on Enter.
#[test]
fn the_cells_of_the_old_answer_do_not_count() {
    let mut s = sheet();
    s.execute("cell.set", json!({"cell": "D5", "input": "=A1:A3*2"})).unwrap();
    let before = said(&s, "=SUM(D6:D7");
    s.execute("cell.set", json!({"cell": "D5", "input": "=SUM(D6:D7)"})).unwrap();
    let Value::Number(n) = s.active().unwrap().wb.sheet(0).unwrap().value(CellRef::parse("D5").unwrap()) else { panic!() };
    assert_eq!(before, answer(&n.to_string()), "as after Enter");
}

#[test]
fn a_date_in_another_formula_language_is_a_date_too() {
    let s = sheet();
    let of = |text: &str, locale| whole(s.active().unwrap(), &Asked { locale, ..asked(text) });
    let today = of("=TODAY()", FormulaLocale::En);
    assert!(matches!(&today, Found::Answer(a) if a.matches('/').count() == 2), "{today:?}");
    assert_eq!(of("=HOY()", FormulaLocale::Es), today);
    assert_eq!(of("=DATE(2026;1;3", FormulaLocale::Es), answer("1/3/2026"));
}

#[test]
fn a_random_number_in_another_cell_or_a_name_gives_no_answer() {
    let mut s = sheet();
    s.execute("cell.set", json!({"cell": "C1", "input": "=RAND()"})).unwrap();
    s.execute("cell.set", json!({"cell": "C2", "input": "=C1*2"})).unwrap();
    s.execute("formulas.defineName", json!({"name": "Dice", "refersTo": "=RANDBETWEEN(1,6)"})).unwrap();
    for f in ["=C1+1", "=SUM(C1:C2", "=C2", "=Dice+1"] {
        assert_eq!(said(&s, f), Found::Nothing, "{f}");
    }
    assert_eq!(said(&s, "=A1+1"), answer("41"));
}
