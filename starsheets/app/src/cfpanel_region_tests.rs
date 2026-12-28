//! Card 691: what is typed in a colour rule means the same as in a cell, in every Locale.

use super::*;
use crate::testregion::{GERMANY, UK, US, region};

fn draft(condition: &str, v1: &str, v2: &str) -> Draft {
    let mut d = Draft::new("A1:A9".into());
    d.condition = CONDITIONS.iter().position(|c| c.0 == condition).unwrap();
    d.value1 = v1.into();
    d.value2 = v2.into();
    d
}

/// The value the rule holds.
fn holds(condition: &str, typed: &str) -> String {
    rule_json(&draft(condition, typed, "")).unwrap()["value"].as_str().unwrap().to_string()
}

fn sheet_with(d: &Draft) -> gridcraft_engine::Session {
    let mut s = gridcraft_engine::Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("home.conditionalFormat", json!({ "range": "A1:A9", "rule": rule_json(d).unwrap() })).unwrap();
    s
}

fn stored(s: &gridcraft_engine::Session) -> CfRule {
    s.active().unwrap().wb.active().unwrap().cond_formats[0].rule.clone()
}

/// The rule after its editor was opened on it and Done pressed.
fn opened_and_kept(rule: &CfRule) -> CfRule {
    let mut d = draft_from(rule, &gridcraft_engine::model::Theme::default()).unwrap();
    d.range = "A1:A9".into();
    stored(&sheet_with(&d))
}

#[test]
fn a_typed_date_follows_the_locale() {
    for (at, typed, want) in [(US, "3/4/2026", "46085"), (UK, "3/4/2026", "46115"), (GERMANY, "3.4.2026", "46115")] {
        let _l = region(at).enter();
        for condition in ["Date is", "Date is before", "Date is after"] {
            assert_eq!(holds(condition, typed), want, "{condition} {typed} in locale {at}");
        }
        assert_eq!(holds("Date is", "2026-04-03"), "46115", "year first, in locale {at}");
    }
}

#[test]
fn an_impossible_date_is_refused() {
    let _l = region(UK).enter();
    for typed in ["31/2/2026", "46115", "soon"] {
        assert!(rule_json(&draft("Date is", typed, "")).is_err(), "{typed}");
    }
}

#[test]
fn a_typed_number_follows_the_locale() {
    let _l = region(GERMANY).enter();
    assert_eq!(holds("Greater than", "1,5"), "1.5");
    assert_eq!(holds("Greater than", "1.234,5"), "1234.5");
    assert_eq!(holds("Greater than", "2,5%"), "2.5%");
    let both = rule_json(&draft("Is between", "1,5", "2,5")).unwrap();
    assert_eq!((&both["value"], &both["value2"]), (&json!("1.5"), &json!("2.5")));
    for as_typed in ["=B1*2", "$B$1", "\"1,5\"", "abc"] {
        assert_eq!(holds("Is equal to", as_typed), as_typed);
    }
}

#[test]
fn a_colour_scale_point_follows_the_locale() {
    let _l = region(GERMANY).enter();
    let mut d = Draft::new("A1:A9".into());
    d.scale = true;
    d.points[0].kind = 3;
    d.points[0].value = "1,5".into();
    assert_eq!(rule_json(&d).unwrap()["stops"][0]["value"], json!(1.5));
    let back = draft_from(&stored(&sheet_with(&d)), &gridcraft_engine::model::Theme::default()).unwrap();
    assert_eq!(back.points[0].value, "1,5", "shown as it was typed");
}

/// Files from before this change: made in one Locale, opened in another, through .xlsx.
#[test]
fn a_saved_rule_keeps_its_meaning() {
    for value in ["46115", "1.5", "1234.5", "2.5%", "\"1,5\"", "\"1.5\"", "\"3/4/2026\"", "\"abc\"", "1.234"] {
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        let rule = json!({ "type": "cellIs", "operator": "greater", "value": value, "style": { "fill": "#B7E1CD" } });
        s.execute("home.conditionalFormat", json!({ "range": "A1:A9", "rule": rule })).unwrap();
        let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap();
        let (file, _) = gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap();
        let was = file.active().unwrap().cond_formats[0].rule.clone();
        let CfRule::CellIs { a: before, .. } = &was else { panic!("{was:?}") };
        for at in [UK, US, GERMANY] {
            let _l = region(at).enter();
            let CfRule::CellIs { a: after, .. } = opened_and_kept(&was) else { panic!() };
            assert_eq!(&after, before, "{value} opened in locale {at}");
        }
    }
}

#[test]
fn opening_a_rule_and_pressing_done_leaves_it_equal() {
    for (value, kept) in [
        ("=B1", "B1"),
        ("=2*3", "2*3"),
        ("=$G$5", "$G$5"),
        ("=\"a\"&\"b\"", "\"a\"&\"b\""),
        ("=1/2", "1/2"),
        ("=(5)", "(5)"),
        ("abc", "\"abc\""),
        ("5\" pipe", "\"5\"\" pipe\""),
        ("\" a\"", "\" a\""),
        ("1.5", "1.5"),
    ] {
        let rule = json!({ "type": "cellIs", "operator": "between", "value": value, "value2": value, "style": { "fill": "#B7E1CD" } });
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("home.conditionalFormat", json!({ "range": "A1:A9", "rule": rule })).unwrap();
        let CfRule::CellIs { a, b, .. } = stored(&s) else { panic!() };
        assert_eq!((a.as_str(), b.as_deref()), (kept, Some(kept)), "as the file keeps it");
        for at in [UK, US, GERMANY] {
            let _l = region(at).enter();
            let CfRule::CellIs { a, b, .. } = opened_and_kept(&stored(&s)) else { panic!() };
            assert_eq!((a.as_str(), b.as_deref()), (kept, Some(kept)), "{value} opened in locale {at}");
        }
    }
}

#[test]
fn text_is_exactly_keeps_the_text_typed() {
    let _l = region(GERMANY).enter();
    let mut d = draft("Text is exactly", "1,5", "");
    let text = stored(&sheet_with(&d));
    let CfRule::CellIs { a, .. } = &text else { panic!() };
    assert_eq!(a, "\"1,5\"");
    assert_eq!(opened_and_kept(&text), text, "opened again and kept");
    let _l = region(UK).enter();
    d.follow_locale();
    assert_eq!(stored(&sheet_with(&d)), text, "the Locale changed while it was open");
}

/// What the panel's list says, and the editor opened from it, for a rule on cells holding `cells`.
fn shown(value: &str, cells: &[&str]) -> Option<(String, String)> {
    let mut s = sheet_with(&draft("Is equal to", value, ""));
    for (i, input) in cells.iter().enumerate() {
        s.execute("cell.set", json!({ "cell": format!("A{}", i + 1), "input": input })).unwrap();
    }
    let wb = &s.active().unwrap().wb;
    let sh = wb.active().unwrap();
    date_rule(wb, sh, &sh.cond_formats[0]).map(|(condition, day)| (CONDITIONS[condition].0.to_string(), day))
}

#[test]
fn a_date_rule_opens_as_the_date_that_was_typed() {
    for (at, day) in [(US, "4/3/2026"), (UK, "03/04/2026"), (GERMANY, "03.04.2026")] {
        let _l = region(at).enter();
        let (condition, text) = shown("46115", &["When", "2026-01-01", "", "2026-05-02"]).expect("a column of dates under a heading");
        assert_eq!((condition.as_str(), text.as_str()), ("Date is", day), "in locale {at}");
        assert_eq!(holds(&condition, &text), "46115", "and is read as the same day");
        assert_eq!(shown("46115", &["2026-01-01", "12"]), None, "numbers among them: could be a number");
        assert_eq!(shown("100.5", &["2026-01-01"]), None);
        assert_eq!(shown("100", &["12"]), None);
    }
}

#[test]
fn a_changed_locale_keeps_the_open_rule() {
    let _l = region(UK).enter();
    let mut day = draft("Date is", "03/04/2026", "");
    let mut number = draft("Is between", "1.5", "2.5");
    let before = [rule_json(&day), rule_json(&number)];
    let _l = region(GERMANY).enter();
    day.follow_locale();
    number.follow_locale();
    assert_eq!((day.value1.as_str(), number.value2.as_str()), ("03.04.2026", "2,5"));
    assert_eq!([rule_json(&day), rule_json(&number)], before);
}
