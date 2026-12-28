//! What is typed in a Sheets panel (a rule, a filter, a bound), read the way a cell reads it: the
//! engine's own `parse_input`, so dates and numbers follow the Locale and year first is always a
//! date. What a panel shows goes through the same marks, so it reads back as the same.
//!
//! What is kept in the file never follows a Locale: a date is its number, a number has a point.

use std::borrow::Cow;

use gridcraft_engine::core::{Value, date::DateSystem, parse};
use gridcraft_engine::numfmt::{FormatKind, NumberFormat, text_function};
use starsheets_sync::InputLocale;

const SYSTEM: DateSystem = DateSystem::D1900;
const YEAR_FIRST: &str = "yyyy-mm-dd";
/// 25 December 2026: which part is the day shows in every order.
const EXAMPLE: i64 = 46_381;

/// The number a cell would hold for `text`, and the kind of format it would get.
fn entered(text: &str) -> Option<(f64, FormatKind)> {
    let p = parse::parse_input(text.trim(), SYSTEM);
    let Value::Number(n) = p.value else { return None };
    Some((n, p.format.map_or(FormatKind::General, |f| NumberFormat::parse_cached(f).kind())))
}

/// A typed day as its spreadsheet number; None for anything a cell wouldn't read as a date.
pub(crate) fn date(text: &str) -> Option<i64> {
    let (n, kind) = entered(text)?;
    (kind == FormatKind::Date && n >= 1.0 && n.fract() == 0.0).then_some(n as i64)
}

/// The Locale's date format and the day written in it, or year first when the Locale's own
/// doesn't read back as the same day (no year, two digits of it).
fn written(day: i64) -> Option<(&'static str, String)> {
    [parse::input_locale().date.unwrap_or(YEAR_FIRST), YEAR_FIRST].into_iter().find_map(|code| {
        let text = text_function(&Value::Number(day as f64), code, SYSTEM).ok()?;
        (date(&text) == Some(day)).then_some((code, text))
    })
}

/// A day as the panels show it; None when no written date means it.
pub(crate) fn date_text(day: i64) -> Option<String> {
    written(day).map(|(_, text)| text)
}

/// How to type a date, for an empty box: "dd/mm/yyyy".
pub(crate) fn date_pattern() -> &'static str {
    written(EXAMPLE).map_or(YEAR_FIRST, |(code, _)| code)
}

/// A date as an example of what to type: "25/12/2026".
pub(crate) fn date_example() -> String {
    date_text(EXAMPLE).unwrap_or_default()
}

/// A typed number (also with thousands marks, a currency or a percent sign); None for a date, a
/// time and text.
pub(crate) fn number(text: &str) -> Option<f64> {
    let (n, kind) = entered(text)?;
    (!matches!(kind, FormatKind::Date | FormatKind::Time)).then_some(n)
}

/// A number as the panels show it, with the Locale's decimal mark.
pub(crate) fn number_text(n: f64) -> String {
    parse::localize_number_text(&n.to_string()).into_owned()
}

/// A rule's value box as the file keeps it: a typed number with a decimal point (a percentage
/// stays one); a formula, a reference and text just as typed.
pub(crate) fn rule_value(text: &str) -> String {
    let t = text.trim();
    let Some(n) = number(t) else { return t.to_string() };
    match t.strip_suffix('%').and_then(number) {
        Some(n) => format!("{n}%"),
        None => n.to_string(),
    }
}

/// Whether a kept value is a number or a percentage, as [`rule_value`] writes them.
pub(crate) fn is_kept_number(kept: &str) -> bool {
    kept.strip_suffix('%').unwrap_or(kept).parse::<f64>().is_ok_and(f64::is_finite)
}

/// The reverse of [`rule_value`]: a kept number with the Locale's decimal mark, the rest as it is.
pub(crate) fn rule_text(kept: &str) -> String {
    if is_kept_number(kept) { parse::localize_number_text(kept).into_owned() } else { kept.to_string() }
}

/// The number in an item's label. The engine writes labels with the Locale's marks, without
/// saying which are numbers: "1.234" is a thousand here, though typed in a cell it isn't.
pub(crate) fn label_number(label: &str) -> Option<f64> {
    let plain: Cow<str> = match parse::number_separators() {
        Some((decimal, group)) => label
            .chars()
            .map(|c| match c {
                c if c == decimal => '.',
                c if c == group => ',',
                c => c,
            })
            .collect(),
        None => label.into(),
    };
    parse::number_stored_as_text(&plain)
}

/// The Locale changed while a rule was open: a date typed before means the same day after.
pub(crate) fn carry_date(was: &InputLocale, text: &mut String) {
    let day = {
        let _then = was.enter();
        date(text)
    };
    if let Some(now) = day.and_then(date_text) {
        *text = now;
    }
}

/// The same for a number; text that only now reads as a number stays text, in quotes.
pub(crate) fn carry_number(was: &InputLocale, text: &mut String) {
    let kept = {
        let _then = was.enter();
        number(text).map(|_| rule_value(text))
    };
    match kept {
        Some(kept) => *text = rule_text(&kept),
        None if number(text).is_some() => *text = format!("\"{}\"", text.trim()),
        None => {}
    }
}

#[cfg(test)]
#[path = "typed_tests.rs"]
mod tests;
