//! Calendar days for every app (card 124): the day numbers the shared calendar ([`crate::ui::calendar`])
//! works in, reading a typed due date, and the friendly words a card shows for it ("Today",
//! "Wed 3 Dec", "Overdue · 28 Nov"). No egui, no clock: "today" is always passed in, so tests are
//! fixed.
//!
//! A day is a spreadsheet date number: days since 30 Dec 1899 (so Sheets' cells and the calendar agree).

/// Month names, January first.
pub const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// Unix day 0 (1 Jan 1970) as a day number.
pub const UNIX_EPOCH_DAY: i64 = 25_569;

/// The day number of `year`-`month`-`day` (proleptic Gregorian; Howard Hinnant's days-from-civil).
pub fn day(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + UNIX_EPOCH_DAY
}

/// A day number as (year, month 1-12, day).
pub fn ymd(n: i64) -> (i64, i64, i64) {
    let z = n - UNIX_EPOCH_DAY + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Monday = 0 … Sunday = 6.
pub fn weekday(n: i64) -> i64 {
    (n + 5).rem_euclid(7)
}

/// `YYYY-MM-DD`, the stored form.
pub fn iso(n: i64) -> String {
    let (y, m, d) = ymd(n);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days a Bin item has left of its 30, from the server's `binned` stamp (`YYYY-MM-DD...`). An item
/// with no readable stamp (binned in this tab, not yet read back) shows a full 30. Shared by the
/// Kanban Bin and the Notes Bin (card 148).
pub fn bin_days_left(binned: Option<&str>, today: i64) -> i64 {
    let Some(b) = binned.filter(|b| b.len() >= 10) else { return 30 };
    let n = |r: std::ops::Range<usize>| b.get(r).and_then(|t| t.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (n(0..4), n(5..7), n(8..10)) else { return 30 };
    (30 - (today - day(y, m, d))).clamp(0, 30)
}

/// "1 day left" / "12 days left": the words under every Bin item.
pub fn days_left_words(days: i64) -> String {
    if days == 1 { "1 day left".to_string() } else { format!("{days} days left") }
}

fn valid(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let n = day(y, m, d);
    (ymd(n) == (y, m, d)).then_some(n)
}

fn month_word(word: &str) -> Option<i64> {
    let w = word.trim_end_matches('.').to_lowercase();
    if w.len() < 3 {
        return None;
    }
    MONTHS.iter().position(|m| m.to_lowercase().starts_with(&w)).map(|i| i as i64 + 1)
}

/// Reads a typed date: `2026-12-5`, `5/12/2026` (day first, UK), `5 Dec`, `5 Dec 2026`. A date
/// without a year is the one NEAREST to `today` (last year's, this year's or next year's), so
/// `5 Jan` typed on 23 Dec is next January, and `28 Dec` is still last December on 1 Jan. Half a
/// year away, the nearer one wins; when both are equally near, the later one. `29 Feb` is the
/// nearest year that has one. `None` when it is no real date.
pub fn parse(text: &str, today: i64) -> Option<i64> {
    let t = text.trim();
    let num = |s: &str| s.trim().parse::<i64>().ok();
    let dash: Vec<&str> = t.split('-').collect();
    if dash.len() == 3 && dash[0].len() == 4 {
        return valid(num(dash[0])?, num(dash[1])?, num(dash[2])?);
    }
    let slash: Vec<&str> = t.split('/').collect();
    if slash.len() == 3 {
        return valid(num(slash[2])?, num(slash[1])?, num(slash[0])?);
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() == 2 || words.len() == 3 {
        let d = num(words[0])?;
        let m = month_word(words[1])?;
        if words.len() == 3 {
            return valid(num(words[2])?, m, d);
        }
        return nearest_year(m, d, today);
    }
    None
}

/// The real date `d` `m` in the year nearest to `today` (ties: the later year). Looks four years
/// either way so a 29 Feb always finds a leap year.
fn nearest_year(m: i64, d: i64, today: i64) -> Option<i64> {
    let this = ymd(today).0;
    (this - 4..=this + 4)
        .filter_map(|y| valid(y, m, d))
        .min_by_key(|n| ((n - today).abs(), -n))
}

/// How a due date reads on a chip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Due {
    /// Due today: "Today", in the accent.
    Today,
    /// Before today: "Overdue · 28 Nov", in the error red (the word as well as the colour).
    Overdue(String),
    /// Later: "Wed 3 Dec" (with the year when not this year).
    Later(String),
    /// Old free text that is no date: shown as typed with a neutral "?", never red.
    Unknown(String),
}

impl Due {
    /// The chip's words.
    pub fn words(&self) -> String {
        match self {
            Due::Today => "Today".into(),
            Due::Overdue(d) => format!("Overdue · {d}"),
            Due::Later(d) => d.clone(),
            Due::Unknown(t) => format!("{t} ?"),
        }
    }
}

/// The chip for a stored due text, or `None` when it is empty.
pub fn due(text: &str, today: i64) -> Option<Due> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let Some(n) = parse(t, today) else { return Some(Due::Unknown(t.to_string())) };
    let (y, m, d) = ymd(n);
    let short = format!("{d} {}", &MONTHS[(m - 1) as usize][..3]);
    Some(if n == today {
        Due::Today
    } else if n < today {
        Due::Overdue(if y == ymd(today).0 { short } else { format!("{short} {y}") })
    } else {
        let w = WEEKDAYS[weekday(n) as usize];
        if y == ymd(today).0 { Due::Later(format!("{w} {short}")) } else { Due::Later(format!("{w} {short} {y}")) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_numbers_match_spreadsheets() {
        assert_eq!(day(1970, 1, 1), 25_569);
        assert_eq!(day(1899, 12, 30), 0);
        let n = day(2020, 10, 20);
        assert_eq!(ymd(n), (2020, 10, 20));
        assert_eq!(weekday(n), 1, "a Tuesday");
        assert_eq!(weekday(day(2020, 10, 1)), 3, "Thursday, as in Sheets' picture");
        for n in [0, 60, 366, 25_569, 46_000, 2_958_465] {
            let (y, m, d) = ymd(n);
            assert_eq!(day(y, m, d), n);
        }
    }

    #[test]
    fn typed_dates_are_read_day_first() {
        let today = day(2026, 12, 1);
        let five = day(2026, 12, 5);
        let want = Some(five);
        for t in ["2026-12-05", "2026-12-5", "5/12/2026", "5 Dec", "5 dec 2026", "5 December", " 5 Dec. "] {
            assert_eq!(parse(t, today), want, "{t}");
        }
        for t in ["", "Friday", "31/2/2026", "2026-13-01", "5 De", "next week", "1/1/1800"] {
            assert_eq!(parse(t, today), None, "{t}");
        }
        assert_eq!(iso(five), "2026-12-05");
    }

    #[test]
    fn due_words() {
        let today = day(2026, 12, 1);
        assert_eq!(due("", today), None);
        assert_eq!(due("2026-12-01", today), Some(Due::Today));
        assert_eq!(due("2026-11-28", today).unwrap().words(), "Overdue · 28 Nov");
        assert_eq!(due("2025-11-28", today).unwrap().words(), "Overdue · 28 Nov 2025");
        assert_eq!(due("2026-12-03", today).unwrap().words(), "Thu 3 Dec");
        assert_eq!(due("2027-01-06", today).unwrap().words(), "Wed 6 Jan 2027");
        assert_eq!(due("Friday", today), Some(Due::Unknown("Friday".into())));
        assert_eq!(due("Friday", today).unwrap().words(), "Friday ?");
    }
}
