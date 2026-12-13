//! The photo search's own rules, shared by the app (what the grid filters by) and the server (what
//! it filters by before it sends a month): one place, so a search finds the same pictures in both
//! (card 312 P3.4). A year ("2023"), a month ("October", "oct") or both ("Oct 2025") is a date.

pub const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A date the search understood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateQ {
    Year(i32),
    /// 1..=12, any year.
    Month(u32),
    YearMonth(i32, u32),
}

impl DateQ {
    pub fn label(self) -> String {
        match self {
            DateQ::Year(y) => y.to_string(),
            DateQ::Month(m) => MONTHS[m as usize - 1].to_string(),
            DateQ::YearMonth(y, m) => format!("{} {y}", MONTHS[m as usize - 1]),
        }
    }

    /// Whether a picture taken (year, month) is in this date.
    pub fn holds(self, (y, m): (i32, u32)) -> bool {
        match self {
            DateQ::Year(want) => y == want,
            DateQ::Month(want) => m == want,
            DateQ::YearMonth(wy, wm) => y == wy && m == wm,
        }
    }
}

/// A month from a word: its full name or any start of it of three letters or more ("oct",
/// "octo"), any case. "ma" is too short to tell March from May.
pub fn month_of(word: &str) -> Option<u32> {
    let w = word.trim().trim_end_matches('.').to_lowercase();
    if w.len() < 3 {
        return None;
    }
    MONTHS.iter().position(|m| m.to_lowercase().starts_with(&w)).map(|i| i as u32 + 1)
}

/// A year from a word: four digits, 1900..=2100.
pub fn year_of(word: &str) -> Option<i32> {
    let w = word.trim();
    if w.len() != 4 || !w.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    w.parse().ok().filter(|y| (1900..=2100).contains(y))
}

/// The whole query as a date: "2023", "October", "oct 2025", "2025 October", "10/2025",
/// "2025-10". None when any word is not part of a date.
pub fn parse_date(q: &str) -> Option<DateQ> {
    let words: Vec<&str> = q.split(|c: char| c.is_whitespace() || c == ',' || c == '/' || c == '-').filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [w] => year_of(w).map(DateQ::Year).or_else(|| month_of(w).map(DateQ::Month)),
        [a, b] => {
            let num_month = |w: &str| w.parse::<u32>().ok().filter(|m| (1..=12).contains(m) && w.len() <= 2);
            let month = |w: &str| month_of(w).or_else(|| num_month(w));
            if let (Some(y), Some(m)) = (year_of(b), month(a)) {
                Some(DateQ::YearMonth(y, m))
            } else if let (Some(y), Some(m)) = (year_of(a), month(b)) {
                Some(DateQ::YearMonth(y, m))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// When a picture was taken (or, without a camera date, last changed): (year, month).
pub fn year_month(taken: Option<&str>, modified: i64) -> Option<(i32, u32)> {
    if let Some(t) = taken
        && t.len() >= 7
        && let (Ok(y), Ok(m)) = (t[0..4].parse::<i32>(), t[5..7].parse::<u32>())
        && (1..=12).contains(&m)
    {
        return Some((y, m));
    }
    if modified <= 0 {
        return None;
    }
    // Days since 1970 → civil date (Howard Hinnant's algorithm).
    let z = modified.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    Some((y, m))
}

/// The search words still to match by text once the query is a date: a date query is handled
/// by its date alone ("2023" must not also need "2023" in the file name).
pub fn text_part(q: &str) -> &str {
    if parse_date(q).is_some() { "" } else { q }
}

/// None when `query` finds nothing in a picture with these words; else where it goes in the results:
/// 0 = every word is in its own words (`own`, lower case: name, place, camera, date, labels), 1 = some
/// word is found only in an AI tag. An AI tag matches a word when one of the tag's words starts with
/// it ("boat" and "boa" find "boat", "oat" does not). An empty query finds everything.
pub fn rank(own: &str, ai: &[String], query: &str) -> Option<u8> {
    let q = query.trim().to_lowercase();
    let ai: Vec<String> = ai.iter().map(|t| t.to_lowercase()).collect();
    let in_ai = |w: &str| ai.iter().any(|t| t.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(w)));
    let mut rank = 0;
    for w in q.split_whitespace() {
        if own.contains(w) {
            continue;
        }
        if !in_ai(w) {
            return None;
        }
        rank = 1;
    }
    Some(rank)
}
