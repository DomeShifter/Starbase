//! Locales for tests, from the same table the settings use.

use starsheets_sync::InputLocale;
use starsheets_sync::region::{LOCALE_SEPARATORS, LOCALES, SEPARATORS};

pub(crate) const UK: usize = 0;
pub(crate) const US: usize = 1;
pub(crate) const GERMANY: usize = 5;

/// Locale `i` of the settings' list, with its own separators; `.enter()` puts it in force.
pub(crate) fn region(i: usize) -> InputLocale {
    let (_, day_first, date, time, _) = LOCALES[i];
    let (_, decimal, group) = SEPARATORS[LOCALE_SEPARATORS[i]];
    InputLocale { day_first, date: date.into(), time: time.into(), number: None, decimal: Some(decimal), group: Some(group) }
}
