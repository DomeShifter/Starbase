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
