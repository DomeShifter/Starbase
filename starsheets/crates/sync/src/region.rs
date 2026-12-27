//! The regions Sheets offers, and the one a text file (.csv, .tsv) is read with: its owner's, day first when
//! unknown, so that everybody who opens the file sees the same dates.

use gridcraft_engine::core::parse::LocaleScope;
use serde_json::Value as Json;

use crate::InputLocale;

/// How numbers are written: label, decimal mark, thousands separator.
pub const SEPARATORS: &[(&str, char, char)] =
    &[("1,234.56", '.', ','), ("1.234,56", ',', '.'), ("1 234,56", ',', '\u{202f}'), ("1'234.56", '.', '\'')];

/// Each locale's way of writing numbers (an index into SEPARATORS), in LOCALES order.
pub const LOCALE_SEPARATORS: &[usize] = &[0, 0, 0, 0, 0, 1, 1, 2, 1, 1, 1, 0];

/// A locale: name, day first?, date, time and date-time formats.
pub const LOCALES: &[(&str, bool, &str, &str, &str)] = &[
    ("English (United Kingdom)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("English (United States)", false, "m/d/yyyy", "h:mm:ss AM/PM", "m/d/yyyy h:mm:ss"),
    ("English (Ireland)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("English (Australia)", true, "d/mm/yyyy", "h:mm:ss AM/PM", "d/mm/yyyy h:mm:ss"),
    ("English (Canada)", false, "yyyy-mm-dd", "h:mm:ss AM/PM", "yyyy-mm-dd h:mm:ss"),
    ("Deutsch (Deutschland)", true, "dd.mm.yyyy", "hh:mm:ss", "dd.mm.yyyy hh:mm:ss"),
    ("Español (España)", true, "d/m/yyyy", "hh:mm:ss", "d/m/yyyy hh:mm:ss"),
    ("Français (France)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("Italiano (Italia)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("Nederlands (Nederland)", true, "d-m-yyyy", "hh:mm:ss", "d-m-yyyy hh:mm:ss"),
    ("Português (Brasil)", true, "dd/mm/yyyy", "hh:mm:ss", "dd/mm/yyyy hh:mm:ss"),
    ("日本語 (日本)", false, "yyyy/mm/dd", "hh:mm:ss", "yyyy/mm/dd hh:mm:ss"),
];

/// The region in somebody's `sheets.formats` setting, for reading a text file. Never chosen or unreadable: the first
/// one, day first. Only the order of day and month and the date format: numbers are read with a point.
pub fn file_region(formats: Option<&Json>) -> InputLocale {
    let field = |name: &str| formats.and_then(|f| f.get(name));
    let locale = field("locale").and_then(Json::as_u64).and_then(|n| LOCALES.get(usize::try_from(n).ok()?)).unwrap_or(&LOCALES[0]);
    let (_, day_first, date, ..) = *locale;
    let own = field("date").and_then(Json::as_str).filter(|d| !d.is_empty());
    InputLocale { day_first, date: own.unwrap_or(date).to_string(), ..InputLocale::default() }
}

/// A locale in force on this thread; the one before comes back when it is dropped, also after a panic.
#[must_use = "the old locale comes back as soon as this is dropped"]
pub struct LocaleTurn {
    own: InputLocale,
    _engine: LocaleScope,
}

impl InputLocale {
    /// Puts this locale in force until the answer is dropped. Every reading or typing for somebody goes through this:
    /// threads are used again, so what the last job left there counts for nothing.
    pub fn enter(&self) -> LocaleTurn {
        let turn = LocaleTurn { own: InputLocale::current(), _engine: LocaleScope::enter() };
        self.apply();
        turn
    }
}

impl Drop for LocaleTurn {
    fn drop(&mut self) {
        // The engine's half comes back by itself, after this.
        crate::LOCALE.with(|l| *l.borrow_mut() = std::mem::take(&mut self.own));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gridcraft_engine::core::{DateSystem, Value, parse};
    use serde_json::json;

    #[test]
    fn a_file_is_read_day_first_unless_its_owner_chose_otherwise() {
        let uk = (true, "dd/mm/yyyy".to_string());
        let read = |v: Json| {
            let r = file_region(Some(&v));
            (r.day_first, r.date)
        };
        assert_eq!((file_region(None).day_first, file_region(None).date), uk);
        for odd in [json!(null), json!("x"), json!({}), json!({"locale": 99}), json!({"locale": -1, "date": 5})] {
            assert_eq!(read(odd.clone()), uk, "{odd}");
        }
        assert_eq!(read(json!({"locale": 1, "date": "m/d/yyyy"})), (false, "m/d/yyyy".into()));
        assert_eq!(read(json!({"locale": 4})), (false, "yyyy-mm-dd".into()));
    }

    #[test]
    fn a_locale_ends_with_its_turn() {
        let day = || parse::parse_input("3/4/2026", DateSystem::D1900).value;
        let us = day();
        {
            let _de = InputLocale { day_first: true, decimal: Some(','), group: Some('.'), ..InputLocale::default() }.enter();
            assert_ne!(day(), us);
            {
                // Without separators of its own: the usual ones, not those that were left here.
                let _plain = file_region(None).enter();
                assert_eq!(parse::number_separators(), None);
            }
            assert_eq!((parse::number_separators(), InputLocale::current().decimal), (Some((',', '.')), Some(',')));
        }
        assert_eq!((day(), InputLocale::current(), parse::number_separators()), (us.clone(), InputLocale::default(), None));
        assert!(matches!(us, Value::Number(_)));
    }
}
