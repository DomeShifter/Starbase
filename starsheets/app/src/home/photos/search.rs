//! "Search photos" (card 127 step 5): what typing suggests and the filter chips on the results.
//! Typing shows suggestions grouped People, Places, Dates, Albums, Things (AI tags); picking one
//! turns it into a chip. The results are the whole library's grid, newest first, narrowed by the
//! words typed AND every chip. A year ("2023"), a month ("October", "oct") or both ("Oct 2025")
//! is understood as a date, never as a part of a file name.

use std::collections::{BTreeSet, HashMap, HashSet};

use egui::{Ui, vec2};

use super::shell::Scope;
use super::{Got, Pic};
use crate::house;
use crate::store::Backend;

pub(in crate::home) const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A date the search understood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum DateQ {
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
pub(in crate::home) fn month_of(word: &str) -> Option<u32> {
    let w = word.trim().trim_end_matches('.').to_lowercase();
    if w.len() < 3 {
        return None;
    }
    MONTHS.iter().position(|m| m.to_lowercase().starts_with(&w)).map(|i| i as u32 + 1)
}

/// A year from a word: four digits, 1900..=2100.
pub(in crate::home) fn year_of(word: &str) -> Option<i32> {
    let w = word.trim();
    if w.len() != 4 || !w.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    w.parse().ok().filter(|y| (1900..=2100).contains(y))
}

/// The whole query as a date: "2023", "October", "oct 2025", "2025 October", "10/2025",
/// "2025-10". None when any word is not part of a date.
pub(in crate::home) fn parse_date(q: &str) -> Option<DateQ> {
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
pub(in crate::home) fn year_month(p: &Pic) -> Option<(i32, u32)> {
    if let Some(t) = p.taken.as_deref()
        && t.len() >= 7
        && let (Ok(y), Ok(m)) = (t[0..4].parse::<i32>(), t[5..7].parse::<u32>())
        && (1..=12).contains(&m)
    {
        return Some((y, m));
    }
    if p.modified <= 0 {
        return None;
    }
    // Days since 1970 → civil date (Howard Hinnant's algorithm).
    let z = p.modified.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    Some((y, m))
}

/// A filter chip on the search results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::home) enum Chip {
    /// Only photos (false) or only videos (true).
    Kind(bool),
    Place(String),
    Person {
        id: String,
        name: String,
    },
    Date(DateQ),
    Album {
        id: String,
        name: String,
    },
    /// An AI tag ("Things").
    Thing(String),
    /// A phrase matched by descriptive search (card 144); the server finds the pictures.
    Described(String),
}

impl Chip {
    pub fn label(&self) -> String {
        match self {
            Chip::Kind(false) => "Photos".into(),
            Chip::Kind(true) => "Videos".into(),
            Chip::Place(p) | Chip::Thing(p) => p.clone(),
            Chip::Person { name, .. } | Chip::Album { name, .. } => name.clone(),
            Chip::Date(d) => d.label(),
            Chip::Described(q) => format!("Photos of \u{201c}{q}\u{201d}"),
        }
    }

    /// The suggestion group it is listed under.
    pub fn group(&self) -> &'static str {
        match self {
            Chip::Kind(_) => "Type",
            Chip::Place(_) => "Places",
            Chip::Person { .. } => "People",
            Chip::Date(_) => "Dates",
            Chip::Album { .. } => "Albums",
            Chip::Thing(_) => "Things",
            Chip::Described(_) => "Description",
        }
    }

    /// The test-hook / house::target key: "place:Paris", "date:2023", "kind:videos".
    pub fn key(&self) -> String {
        match self {
            Chip::Kind(v) => format!("kind:{}", if *v { "videos" } else { "photos" }),
            Chip::Place(p) => format!("place:{p}"),
            Chip::Person { id, .. } => format!("person:{id}"),
            Chip::Date(d) => format!("date:{}", d.label()),
            Chip::Album { id, .. } => format!("album:{id}"),
            Chip::Thing(t) => format!("thing:{t}"),
            Chip::Described(q) => format!("describe:{q}"),
        }
    }

    /// Whether `p` passes this chip. `people`: a person's picture ids (None = not loaded yet:
    /// nothing passes until they are); `albums`: an album's picture ids.
    pub fn passes(&self, p: &Pic, people: &HashMap<String, HashSet<String>>, albums: &HashMap<String, HashSet<String>>) -> bool {
        match self {
            Chip::Kind(video) => p.media.starts_with("video/") == *video,
            Chip::Place(place) => p.place.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(place)),
            Chip::Person { id, .. } => people.get(id).is_some_and(|s| s.contains(&p.id)),
            Chip::Date(d) => year_month(p).is_some_and(|ym| d.holds(ym)),
            Chip::Album { id, .. } => albums.get(id).is_some_and(|s| s.contains(&p.id)),
            Chip::Thing(t) => p.ai.iter().any(|a| a.eq_ignore_ascii_case(t)),
            // Checked by the shell against the server's answer (`described`).
            Chip::Described(_) => true,
        }
    }
}

/// Whether some word of `text` starts with `q` (both lower case already for `q`).
fn word_starts(text: &str, q: &str) -> bool {
    let t = text.to_lowercase();
    t.starts_with(q) || t.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(q))
}

/// At most this many suggestions per group.
pub(in crate::home) const PER_GROUP: usize = 4;

/// What typing `q` suggests, grouped in the order People, Places, Dates, Albums, Things.
/// `people` and `albums` are (id, name); `pics` is the whole library listing (places, dates and
/// AI tags come from it, so only things that would find something are suggested).
pub(in crate::home) fn suggestions(q: &str, pics: &[Pic], people: &[(String, String)], albums: &[(String, String)]) -> Vec<Chip> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    out.extend(
        people.iter().filter(|(_, n)| word_starts(n, &q)).take(PER_GROUP).map(|(id, name)| Chip::Person { id: id.clone(), name: name.clone() }),
    );
    let places: BTreeSet<&str> = pics.iter().filter_map(|p| p.place.as_deref()).filter(|pl| word_starts(pl, &q)).collect();
    out.extend(places.into_iter().take(PER_GROUP).map(|p| Chip::Place(p.to_string())));
    out.extend(date_suggestions(&q, pics).into_iter().map(Chip::Date));
    out.extend(
        albums.iter().filter(|(_, n)| word_starts(n, &q)).take(PER_GROUP).map(|(id, name)| Chip::Album { id: id.clone(), name: name.clone() }),
    );
    let mut things: Vec<&str> = Vec::new();
    for t in pics.iter().flat_map(|p| p.ai.iter()) {
        if things.len() < PER_GROUP && word_starts(t, &q) && !things.iter().any(|x| x.eq_ignore_ascii_case(t)) {
            things.push(t);
        }
    }
    out.extend(things.into_iter().map(|t| Chip::Thing(t.to_string())));
    out
}

/// Dates for `q` (lower case): the date it spells ("2023", "oct 2025"), years the library has that
/// start with the digits typed ("20" → 2025, 2024…), and for a month, the years it has that month.
fn date_suggestions(q: &str, pics: &[Pic]) -> Vec<DateQ> {
    let have: BTreeSet<(i32, u32)> = pics.iter().filter_map(year_month).collect();
    let years: BTreeSet<i32> = have.iter().map(|ym| ym.0).collect();
    let mut out = Vec::new();
    match parse_date(q) {
        Some(d @ DateQ::Month(m)) => {
            out.push(d);
            out.extend(have.iter().rev().filter(|ym| ym.1 == m).take(PER_GROUP - 1).map(|ym| DateQ::YearMonth(ym.0, m)));
        }
        Some(d) => out.push(d),
        None if !q.is_empty() && q.len() < 4 && q.bytes().all(|b| b.is_ascii_digit()) => {
            out.extend(years.iter().rev().filter(|y| y.to_string().starts_with(q)).take(PER_GROUP).map(|y| DateQ::Year(*y)));
        }
        None => {}
    }
    out
}

/// The descriptive-search suggestion for a query (card 144): only when the server offers it, and
/// for at least 3 letters that are not a date.
pub(in crate::home) fn describe_suggestion(q: &str, on: bool) -> Option<Chip> {
    let q = q.trim();
    (on && q.chars().count() >= 3 && q.chars().count() <= 120 && parse_date(q).is_none()).then(|| Chip::Described(q.to_string()))
}

/// The search words still to match by text once the query is a date: a date query is handled
/// by its date alone ("2023" must not also need "2023" in the file name).

pub(in crate::home) fn text_part(q: &str) -> &str {
    if parse_date(q).is_some() { "" } else { q }
}

impl super::PhotoMode {
    /// What the search box suggests now (see [`suggestions`]).
    pub(in crate::home) fn suggestions(&self) -> Vec<Chip> {
        if self.shell.query.trim().is_empty() {
            return Vec::new();
        }
        let people: Vec<(String, String)> =
            self.alb.ppl.named.iter().filter(|c| !c.name.is_empty()).map(|c| (c.id.clone(), c.name.clone())).collect();
        let albums: Vec<(String, String)> = self.alb.albums.iter().map(|c| (c.id.clone(), c.name.clone())).collect();
        let mut out = suggestions(&self.shell.query, &self.shell.full, &people, &albums);
        out.extend(describe_suggestion(&self.shell.query, self.shell.describe_on));
        out.into_iter().filter(|c| !self.shell.chips.contains(c)).collect()
    }

    /// While a search is on, the grid lists the whole library (Everything); when it is cleared,
    /// the set chosen before comes back. Also asks once for the names suggestions need.
    pub(in crate::home) fn search_scope(&mut self, ctx: &egui::Context, store: &Backend) {
        let on = self.shell.searching() && self.alb.tab.folder_grid();
        if on {
            self.people_boot(ctx, store);
            if !self.shell.describe_asked {
                self.shell.describe_asked = true;
                super::albums::get(ctx, store, &self.library_inbox, "api/photos/tags", Got::DescribeState);
            }
            self.alb.boot_cards(ctx, store, &self.library_inbox);
        }
        if on && self.shell.before_search.is_none() && self.shell.scope != Scope::All {
            self.shell.before_search = Some(self.shell.scope);
            self.set_scope(ctx, store, Scope::All);
        } else if !on && let Some(back) = self.shell.before_search.take() {
            self.set_scope(ctx, store, back);
        }
    }

    /// Adds a filter chip (Photos and Videos replace each other) and narrows the results.
    pub(in crate::home) fn add_chip(&mut self, ctx: &egui::Context, store: &Backend, chip: Chip) {
        match &chip {
            Chip::Person { id, .. } if !self.shell.people_files.contains_key(id) => {
                let key = id.clone();
                super::albums::get(ctx, store, &self.library_inbox, &format!("api/photos/people/{}", crate::store::enc(id)), move |v| {
                    Got::PersonPics(key, v)
                });
            }
            Chip::Described(q) if !self.shell.described.contains_key(q) => {
                let vs: Vec<&str> = self.shell.full.iter().filter_map(|p| p.v.as_deref()).collect();
                let key = q.clone();
                let body = serde_json::json!({"q": q, "v": vs});
                super::albums::post_get(ctx, store, &self.library_inbox, "api/photos/tags/describe", body, move |v| Got::Described(key, v));
            }
            Chip::Album { id, .. } => {
                let files = self.alb.albums.iter().find(|c| &c.id == id).map(|c| c.files.iter().cloned().collect()).unwrap_or_default();
                self.shell.album_files.insert(id.clone(), files);
            }
            _ => {}
        }
        if matches!(chip, Chip::Kind(_)) {
            self.shell.chips.retain(|c| !matches!(c, Chip::Kind(_)));
        }
        if !self.shell.chips.contains(&chip) {
            self.shell.chips.push(chip);
        }
        self.search_scope(ctx, store);
        self.refilter();
    }

    pub(in crate::home) fn remove_chip(&mut self, ctx: &egui::Context, store: &Backend, key: &str) {
        self.shell.chips.retain(|c| c.key() != key);
        self.search_scope(ctx, store);
        self.refilter();
    }

    /// The chip row above the search results: Photos / Videos, the chips chosen (click to
    /// remove), then quick filters for the years and places the results hold. Targets:
    /// `photos:chip:<key>` (chosen) and `photos:chip-add:<key>` (offered).
    pub(in crate::home) fn search_chips_ui(&mut self, ui: &mut Ui, store: &Backend) {
        if !(self.shell.searching() && self.alb.tab.folder_grid()) {
            return;
        }
        let ctx = ui.ctx().clone();
        let mut offered: Vec<Chip> = vec![Chip::Kind(false), Chip::Kind(true)];
        let years: BTreeSet<i32> = self.pics.iter().filter_map(year_month).map(|ym| ym.0).collect();
        if !self.shell.chips.iter().any(|c| matches!(c, Chip::Date(_))) && years.len() > 1 {
            offered.extend(years.iter().rev().take(5).map(|y| Chip::Date(DateQ::Year(*y))));
        }
        if !self.shell.chips.iter().any(|c| matches!(c, Chip::Place(_))) {
            let places: BTreeSet<&str> = self.pics.iter().filter_map(|p| p.place.as_deref()).collect();
            if places.len() > 1 {
                offered.extend(places.into_iter().take(3).map(|p| Chip::Place(p.to_string())));
            }
        }
        offered.retain(|c| !self.shell.chips.contains(c));
        let (mut add, mut remove) = (None, None);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(house::S, house::S);
            for c in &self.shell.chips {
                let b = ui.add(house::quiet_with(Some("close"), &c.label(), true)).on_hover_text("Remove this filter");
                house::target(&ctx, &format!("photos:chip:{}", c.key()), b.rect);
                if b.clicked() {
                    remove = Some(c.key());
                }
            }
            for c in offered {
                let b = ui.add(house::quiet_with(None, &c.label(), false));
                house::target(&ctx, &format!("photos:chip-add:{}", c.key()), b.rect);
                if b.clicked() {
                    add = Some(c);
                }
            }
        });
        ui.add_space(house::S);
        if let Some(k) = remove {
            self.remove_chip(&ctx, store, &k);
        }
        if let Some(c) = add {
            self.add_chip(&ctx, store, c);
        }
    }
}

impl crate::home::Home {
    /// The suggestions under "Search photos", grouped with small-caps headings; picking one adds
    /// its chip and empties the box. Open while the box has the keys or the pointer is over the
    /// list; Escape or a click elsewhere closes it. Targets: `photos:suggest` (the list),
    /// `photos:suggest:<key>` (a row).
    pub(in crate::home) fn photo_suggest_ui(&mut self, ui: &mut Ui, input: &egui::Response) {
        let ctx = ui.ctx().clone();
        if input.changed() || input.gained_focus() {
            self.photos.suggest_open = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.photos.suggest_open = false;
        }
        let list = self.photos.suggestions();
        if !self.photos.suggest_open || list.is_empty() {
            return;
        }
        let width = input.rect.width() + 57.0;
        let pos = egui::pos2(input.rect.left() - 41.0, input.rect.bottom() + 16.0);
        let mut picked = None;
        let area = egui::Area::new(egui::Id::unique("photo_suggest")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                house::menu(ui, width);
                let mut group = "";
                for c in &list {
                    if c.group() != group {
                        group = c.group();
                        ui.horizontal(|ui| house::caps(ui, group));
                    }
                    let top = ui.cursor().top();
                    let icon = match c {
                        Chip::Person { .. } => "person",
                        Chip::Place(_) => "location_on",
                        Chip::Date(_) => "calendar_month",
                        Chip::Album { .. } => "photo_album",
                        Chip::Described(_) => "search",
                        _ => "sell",
                    };
                    if house::menu_row(ui, Some(icon), &c.label(), "", true) {
                        picked = Some(c.clone());
                    }
                    let row = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top());
                    house::target(&ctx, &format!("photos:suggest:{}", c.key()), row);
                }
            });
        });
        house::target(&ctx, "photos:suggest", area.response.rect);
        let clicked_away = ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !input.rect.expand(16.0).contains(p));
        if clicked_away {
            self.photos.suggest_open = false;
        }
        if let Some(c) = picked {
            self.photos.suggest_open = false;
            self.search.clear();
            self.photos.shell.query.clear();
            self.photos.add_chip(&ctx, &self.store, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_offered_only_when_on() {
        assert_eq!(describe_suggestion("red car at night", false), None, "off: tag-word search only");
        assert_eq!(describe_suggestion("red car", true), Some(Chip::Described("red car".into())));
        assert_eq!(describe_suggestion("ab", true), None);
        assert_eq!(describe_suggestion("2023", true), None, "a date stays a date");
        let c = Chip::Described("kids on a sofa".into());
        assert_eq!((c.key().as_str(), c.group()), ("describe:kids on a sofa", "Description"));
    }

    #[test]
    fn described_chip_keeps_only_the_answer() {
        let mut sh = super::super::shell::Shell::default();
        let mut a = pic("a", None, None, &[], "image/jpeg");
        a.v = Some("0123456789abcdef".into());
        let mut b = pic("b", None, None, &[], "image/jpeg");
        b.v = Some("fedcba9876543210".into());
        sh.full = vec![a, b];
        sh.chips.push(Chip::Described("red car".into()));
        assert!(sh.filtered().is_empty(), "nothing until the server answered");
        sh.take_described("red car", &serde_json::json!({"found": [{"v": "0123456789abcdef", "score": 0.2}]}));
        assert_eq!(sh.filtered().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn described_results_best_score_first() {
        let mut sh = super::super::shell::Shell::default();
        let mut a = pic("a", None, None, &[], "image/jpeg");
        a.v = Some("0123456789abcdef".into());
        let mut b = pic("b", None, None, &[], "image/jpeg");
        b.v = Some("fedcba9876543210".into());
        let mut c = pic("c", None, None, &[], "image/jpeg");
        c.v = Some("00000000000000cc".into());
        sh.full = vec![a, b, c];
        sh.chips.push(Chip::Described("red car".into()));
        let found = serde_json::json!({"found": [
            {"v": "0123456789abcdef", "score": 0.11},
            {"v": "00000000000000cc", "score": 0.31},
            {"v": "fedcba9876543210", "score": 0.2},
        ]});
        sh.take_described("red car", &found);
        assert_eq!(sh.filtered().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
    }

    fn pic(id: &str, taken: Option<&str>, place: Option<&str>, ai: &[&str], media: &str) -> Pic {
        Pic {
            id: id.into(),
            name: format!("{id}.jpg"),
            taken: taken.map(str::to_string),
            place: place.map(str::to_string),
            ai: ai.iter().map(|s| s.to_string()).collect(),
            media: media.into(),
            ..Pic::default()
        }
    }

    #[test]
    fn dates_parse_every_form() {
        let cases: &[(&str, Option<DateQ>)] = &[
            ("2023", Some(DateQ::Year(2023))),
            (" 2023 ", Some(DateQ::Year(2023))),
            ("October", Some(DateQ::Month(10))),
            ("oct", Some(DateQ::Month(10))),
            ("OCT.", Some(DateQ::Month(10))),
            ("sept", Some(DateQ::Month(9))),
            ("Oct 2025", Some(DateQ::YearMonth(2025, 10))),
            ("2025 october", Some(DateQ::YearMonth(2025, 10))),
            ("october, 2025", Some(DateQ::YearMonth(2025, 10))),
            ("10/2025", Some(DateQ::YearMonth(2025, 10))),
            ("2025-10", Some(DateQ::YearMonth(2025, 10))),
            ("ma", None),
            ("20", None),
            ("12345", None),
            ("1800", None),
            ("Paris", None),
            ("oct paris", None),
            ("13/2025", None),
            ("", None),
        ];
        for (q, want) in cases {
            assert_eq!(parse_date(q), *want, "query {q:?}");
        }
        for (i, m) in MONTHS.iter().enumerate() {
            assert_eq!(month_of(m), Some(i as u32 + 1), "{m}");
            assert_eq!(month_of(&m[..3]), Some(i as u32 + 1), "{m} short");
        }
    }

    #[test]
    fn year_month_from_camera_date_or_modified() {
        assert_eq!(year_month(&pic("a", Some("2023:10:12 10:00:00"), None, &[], "image/jpeg")), Some((2023, 10)));
        assert_eq!(year_month(&pic("a", Some("2023-02-01"), None, &[], "image/jpeg")), Some((2023, 2)));
        // 2024-02-29 12:00 UTC.
        let leap = Pic { modified: 1_709_208_000, ..pic("b", None, None, &[], "image/jpeg") };
        assert_eq!(year_month(&leap), Some((2024, 2)));
        let jan = Pic { modified: 1_704_067_200, ..pic("c", None, None, &[], "image/jpeg") }; // 2024-01-01
        assert_eq!(year_month(&jan), Some((2024, 1)));
        assert_eq!(year_month(&pic("d", None, None, &[], "image/jpeg")), None);
    }

    #[test]
    fn suggestions_grouped_in_order() {
        let pics = vec![
            pic("1", Some("2023:10:01 00:00:00"), Some("Paris"), &["boat", "sky"], "image/jpeg"),
            pic("2", Some("2025:10:05 00:00:00"), Some("Pariska"), &["Park bench"], "image/jpeg"),
            pic("3", Some("2024:03:05 00:00:00"), Some("London"), &[], "video/mp4"),
        ];
        let people = vec![("p1".to_string(), "Parveen".to_string()), ("p2".to_string(), "Ann".to_string())];
        let albums = vec![("a1".to_string(), "Paris trip".to_string())];
        let s = suggestions("par", &pics, &people, &albums);
        let groups: Vec<&str> = s.iter().map(Chip::group).collect();
        assert_eq!(groups, ["People", "Places", "Places", "Albums", "Things"], "{s:?}");
        assert_eq!(s[1], Chip::Place("Paris".into()));
        assert_eq!(s[4], Chip::Thing("Park bench".into()));
        assert_eq!(suggestions("2023", &pics, &people, &albums), vec![Chip::Date(DateQ::Year(2023))]);
        assert_eq!(
            suggestions("20", &pics, &[], &[]),
            vec![Chip::Date(DateQ::Year(2025)), Chip::Date(DateQ::Year(2024)), Chip::Date(DateQ::Year(2023))]
        );
        assert_eq!(
            suggestions("october", &pics, &[], &[]),
            vec![Chip::Date(DateQ::Month(10)), Chip::Date(DateQ::YearMonth(2025, 10)), Chip::Date(DateQ::YearMonth(2023, 10))]
        );
        assert!(suggestions("  ", &pics, &people, &albums).is_empty());
        assert!(suggestions("zzz", &pics, &people, &albums).is_empty());
    }

    #[test]
    fn every_chip_kind_filters() {
        let a = pic("a", Some("2023:10:01 00:00:00"), Some("Paris"), &["boat"], "image/jpeg");
        let b = pic("b", Some("2025:03:01 00:00:00"), Some("London"), &[], "video/mp4");
        let people = HashMap::from([("p1".to_string(), HashSet::from(["a".to_string()]))]);
        let albums = HashMap::from([("al".to_string(), HashSet::from(["b".to_string()]))]);
        let cases: Vec<(Chip, bool, bool)> = vec![
            (Chip::Kind(false), true, false),
            (Chip::Kind(true), false, true),
            (Chip::Place("paris".into()), true, false),
            (Chip::Person { id: "p1".into(), name: "P".into() }, true, false),
            (Chip::Person { id: "unloaded".into(), name: "U".into() }, false, false),
            (Chip::Date(DateQ::Year(2023)), true, false),
            (Chip::Date(DateQ::Month(3)), false, true),
            (Chip::Date(DateQ::YearMonth(2025, 3)), false, true),
            (Chip::Album { id: "al".into(), name: "A".into() }, false, true),
            (Chip::Thing("Boat".into()), true, false),
        ];
        for (c, want_a, want_b) in cases {
            assert_eq!(c.passes(&a, &people, &albums), want_a, "{c:?} on a");
            assert_eq!(c.passes(&b, &people, &albums), want_b, "{c:?} on b");
        }
    }

    #[test]
    fn date_query_is_not_text() {
        assert_eq!(text_part("2023"), "");
        assert_eq!(text_part("oct 2025"), "");
        assert_eq!(text_part("boat"), "boat");
    }
}
