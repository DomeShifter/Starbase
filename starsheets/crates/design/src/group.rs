//! Which heading an item of a grouped list stands under (card 616): by date, by type or by a name, for
//! any app's list. No egui and no clock: today is passed in, so the page, its tests and what it keeps
//! between frames agree on it.

use crate::days::{MONTHS, weekday, ymd};

/// What a list is grouped by. The words are the ones kept in a person's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupBy {
    /// The date it was last changed.
    Date,
    Type,
    Owner,
    Folder,
    /// The date you last opened it.
    Opened,
    /// The date it went to the Bin.
    Deleted,
}

impl GroupBy {
    pub const ALL: [GroupBy; 6] = [GroupBy::Date, GroupBy::Type, GroupBy::Owner, GroupBy::Folder, GroupBy::Opened, GroupBy::Deleted];

    /// The word kept in the settings.
    pub fn word(self) -> &'static str {
        match self {
            GroupBy::Date => "date",
            GroupBy::Type => "type",
            GroupBy::Owner => "owner",
            GroupBy::Folder => "folder",
            GroupBy::Opened => "opened",
            GroupBy::Deleted => "deleted",
        }
    }

    pub fn from_word(word: &str) -> Option<GroupBy> {
        GroupBy::ALL.into_iter().find(|g| g.word() == word)
    }

    /// Its row in a Group by menu.
    pub fn label(self) -> &'static str {
        match self {
            GroupBy::Date => "Date modified",
            GroupBy::Type => "Type",
            GroupBy::Owner => "Owner",
            GroupBy::Folder => "Folder",
            GroupBy::Opened => "Last opened",
            GroupBy::Deleted => "Date deleted",
        }
    }
}

/// The date headings, newest first (so sorting them puts the newest on top; [`DateGroup::order`] also
/// gives the other direction).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DateGroup {
    /// After today (a clock that is wrong, or another time zone).
    Later,
    Today,
    Yesterday,
    /// From this week's Monday on, also where that is in last month.
    ThisWeek,
    ThisMonth,
    /// A month before this one: (year, month 1 to 12).
    Month(std::cmp::Reverse<(i64, i64)>),
    /// The date isn't known.
    Unknown,
}

impl DateGroup {
    /// The group of an item of day `day` (a day number of [`crate::days`]; None = not known).
    pub fn of(day: Option<i64>, today: i64) -> DateGroup {
        let Some(day) = day else { return DateGroup::Unknown };
        let (y, m, _) = ymd(day);
        match today - day {
            i64::MIN..=-1 => DateGroup::Later,
            0 => DateGroup::Today,
            1 => DateGroup::Yesterday,
            _ if day >= today - weekday(today) => DateGroup::ThisWeek,
            _ if (y, m) == (ymd(today).0, ymd(today).1) => DateGroup::ThisMonth,
            _ => DateGroup::Month(std::cmp::Reverse((y, m))),
        }
    }

    pub fn words(self) -> String {
        match self {
            DateGroup::Later => "Later".into(),
            DateGroup::Today => "Today".into(),
            DateGroup::Yesterday => "Yesterday".into(),
            DateGroup::ThisWeek => "Earlier this week".into(),
            DateGroup::ThisMonth => "Earlier this month".into(),
            DateGroup::Month(std::cmp::Reverse((y, m))) => {
                format!("{} {y}", usize::try_from(m - 1).ok().and_then(|m| MONTHS.get(m)).unwrap_or(&""))
            }
            DateGroup::Unknown => "No date".into(),
        }
    }

    /// Compares two groups for the order on the page; without a date is last in both directions.
    pub fn order(self, other: DateGroup, oldest_first: bool) -> std::cmp::Ordering {
        let known = (self == DateGroup::Unknown).cmp(&(other == DateGroup::Unknown));
        known.then_with(|| if oldest_first { other.cmp(&self) } else { self.cmp(&other) })
    }
}

/// The type headings, in the order they stand on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TypeGroup {
    Folders,
    Spreadsheets,
    Documents,
    Presentations,
    Boards,
    Images,
    Videos,
    Audio,
    Pdfs,
    Text,
    Other,
}

impl TypeGroup {
    pub fn words(self) -> &'static str {
        match self {
            TypeGroup::Folders => "Folders",
            TypeGroup::Spreadsheets => "Spreadsheets",
            TypeGroup::Documents => "Documents",
            TypeGroup::Presentations => "Presentations",
            TypeGroup::Boards => "Kanban boards",
            TypeGroup::Images => "Images",
            TypeGroup::Videos => "Videos",
            TypeGroup::Audio => "Audio",
            TypeGroup::Pdfs => "PDFs",
            TypeGroup::Text => "Text files",
            TypeGroup::Other => "Other files",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::days::day;

    fn words(d: (i64, i64, i64), today: (i64, i64, i64)) -> String {
        DateGroup::of(Some(day(d.0, d.1, d.2)), day(today.0, today.1, today.2)).words()
    }

    #[test]
    fn date_headings_on_a_saturday() {
        let today = (2026, 12, 26);
        for (d, want) in [
            ((2026, 12, 27), "Later"),
            ((2031, 1, 1), "Later"),
            ((2026, 12, 26), "Today"),
            ((2026, 12, 25), "Yesterday"),
            ((2026, 12, 24), "Earlier this week"),
            ((2026, 12, 21), "Earlier this week"),
            ((2026, 12, 20), "Earlier this month"),
            ((2026, 12, 1), "Earlier this month"),
            ((2026, 11, 30), "November 2026"),
            ((2025, 12, 26), "December 2025"),
        ] {
            assert_eq!(words(d, today), want, "{d:?}");
        }
        assert_eq!(DateGroup::of(None, day(2026, 12, 26)).words(), "No date");
    }

    #[test]
    fn the_week_starts_on_monday_and_wins_over_the_month() {
        // Monday: yesterday is a Sunday of last week, the day before it is only in the month.
        assert_eq!(words((2026, 12, 20), (2026, 12, 21)), "Yesterday");
        assert_eq!(words((2026, 12, 19), (2026, 12, 21)), "Earlier this month");
        // Sunday: the whole week from Monday on.
        assert_eq!(words((2026, 12, 14), (2026, 12, 20)), "Earlier this week");
        assert_eq!(words((2026, 12, 13), (2026, 12, 20)), "Earlier this month");
        // Thursday 3 December: Monday was in November, and still this week.
        assert_eq!(words((2026, 11, 30), (2026, 12, 3)), "Earlier this week");
        assert_eq!(words((2026, 11, 29), (2026, 12, 3)), "November 2026");
        // 1 January, a Friday.
        assert_eq!(words((2026, 12, 31), (2027, 1, 1)), "Yesterday");
        assert_eq!(words((2026, 12, 28), (2027, 1, 1)), "Earlier this week");
        assert_eq!(words((2026, 12, 27), (2027, 1, 1)), "December 2026");
    }

    #[test]
    fn date_groups_in_both_directions() {
        let today = day(2026, 12, 26);
        let days = [None, Some(today - 400), Some(today), Some(today + 2), Some(today - 40), Some(today - 1), Some(today - 10), Some(today - 3)];
        let sorted = |oldest: bool| {
            let mut g: Vec<DateGroup> = days.iter().map(|d| DateGroup::of(*d, today)).collect();
            g.sort_by(|a, b| a.order(*b, oldest));
            g.into_iter().map(DateGroup::words).collect::<Vec<_>>()
        };
        let mut want = vec!["Later", "Today", "Yesterday", "Earlier this week", "Earlier this month", "November 2026", "November 2025", "No date"];
        assert_eq!(sorted(false), want);
        want[..7].reverse();
        assert_eq!(sorted(true), want, "oldest first, and no date still last");
    }

    #[test]
    fn the_words_kept_read_back() {
        for g in GroupBy::ALL {
            assert_eq!(GroupBy::from_word(g.word()), Some(g));
        }
        assert_eq!(GroupBy::from_word("Date"), None);
    }
}
