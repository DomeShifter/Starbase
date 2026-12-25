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
