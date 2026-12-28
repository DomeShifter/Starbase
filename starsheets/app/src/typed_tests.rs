use super::*;
use crate::testregion::{GERMANY, UK, US, region};
use starsheets_sync::region::LOCALES;

#[test]
fn every_locale_reads_back_what_it_shows() {
    for (at, (name, ..)) in LOCALES.iter().enumerate() {
        let _l = region(at).enter();
        for day in [1, 59, 46_085, 46_115, 46_381, 2_958_465] {
            assert_eq!(date_text(day).as_deref().and_then(date), Some(day), "{name}: {day}");
        }
        assert_eq!(date(&date_example()), Some(EXAMPLE), "{name}");
        for n in [0.0, 1.5, -2.25, 1234.0, 1_234_567.125, 0.001] {
            assert_eq!(number(&number_text(n)), Some(n), "{name}: {n}");
            assert_eq!(rule_value(&rule_text(&n.to_string())), n.to_string(), "{name}");
        }
    }
}

#[test]
fn the_hints_are_the_locales_own() {
    for (at, pattern, example) in [(UK, "dd/mm/yyyy", "25/12/2026"), (US, "m/d/yyyy", "12/25/2026"), (GERMANY, "dd.mm.yyyy", "25.12.2026")] {
        let _l = region(at).enter();
        assert_eq!((date_pattern(), date_example().as_str()), (pattern, example));
    }
    // A chosen format that drops the year can't say which day it was.
    let mut own = region(UK);
    own.date = "d mmmm".into();
    let _l = own.enter();
    assert_eq!((date_pattern(), date_example().as_str()), ("yyyy-mm-dd", "2026-12-25"));
}

#[test]
fn only_a_whole_day_is_a_date_and_never_a_number() {
    let _l = region(UK).enter();
    for text in ["", "46115", "10:30", "3/4/2026 10:30", "31/2/2026", "0", "text", "'3/4/2026"] {
        assert_eq!(date(text), None, "{text}");
    }
    for text in ["", "3/4/2026", "10:30", "text", "=1", "\"5\"", "'5"] {
        assert_eq!(number(text), None, "{text}");
        assert_eq!(rule_value(text), text);
    }
}

#[test]
fn labels_with_thousands_marks_are_numbers() {
    let _l = region(GERMANY).enter();
    assert_eq!(label_number("1.234"), Some(1234.0));
    assert_eq!(label_number("1.234,5"), Some(1234.5));
    assert_eq!(label_number("3.4.2026"), None);
}

#[test]
fn a_changed_locale_keeps_the_meaning_of_what_is_typed() {
    let (uk, _l) = (region(UK), region(US).enter());
    let mut day = "03/04/2026".to_string();
    carry_date(&uk, &mut day);
    assert_eq!(day, "4/3/2026");
    let _l = region(GERMANY).enter();
    for (typed, now) in [("1.5", "1,5"), ("2.5%", "2,5%"), ("1,5", "\"1,5\""), ("=B1", "=B1"), ("abc", "abc"), ("", "")] {
        let mut text = typed.to_string();
        carry_number(&uk, &mut text);
        assert_eq!(text, now, "{typed}");
    }
}
