//! Card 616: Group by in Drive's folders, Starred and the home pages of the apps: which pages offer
//! what, what is remembered for each, and which items stand under which heading. The headings
//! themselves, the layout and the words of the dates and types are the design crate's (`group.rs`,
//! `virt::Blocks`, `ui::list_heading`).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use starbase_design::group::{DateGroup, GroupBy, TypeGroup};
use starbase_design::{days, people::SameNames};

use super::*;

/// Where the choices are kept: "folders=date,sheet=owner" (setting `drive.group`).
const KEY: &str = "starsheets_home_group";

/// The choice for each kind of page. A page that isn't here has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct GroupChoices(BTreeMap<String, GroupBy>);

impl GroupChoices {
    /// Reads what was kept. A part this build can't read (damaged, or from a newer one) is left out;
    /// the other pages' choices stay.
    pub(super) fn parse(text: &str) -> GroupChoices {
        let part = |p: &str| {
            let (place, by) = p.split_once('=')?;
            let by = GroupBy::from_word(by)?;
            starbase_design::settings::GROUP_PLACES.contains(&place).then(|| (place.to_string(), by))
        };
        GroupChoices(text.split(',').filter_map(part).collect())
    }

    pub(super) fn text(&self) -> String {
        self.0.iter().map(|(place, by)| format!("{place}={}", by.word())).collect::<Vec<_>>().join(",")
    }
}

/// One heading and how many of the items shown stand under it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Group {
    pub words: String,
    pub n: usize,
}

/// The headings of what is shown, in order; empty = not grouped.
pub(super) type Groups = Rc<[Group]>;

/// What the groups depend on besides the rows and the sort: a change makes the order anew.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GroupKey {
    by: GroupBy,
    /// Today, for the date groups: past midnight "Today" is another day.
    today: i64,
    /// The names of the shared drives, for the owner groups: they come after the file list.
    drives: Vec<(String, String)>,
}

/// The heading an item stands under. Two items are in one group when their headings are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Heading {
    Date(DateGroup),
    Type(TypeGroup),
    /// A username, never the name shown: two people can have one name. "" = not known.
    Owner(String),
}

/// The day number ([`days`]) of a moment, in the local time of that moment (as the Modified column).
pub(super) fn local_day(unix: i64) -> Option<i64> {
    if unix <= 0 {
        return None;
    }
    #[cfg(test)]
    if let Some(ahead) = TEST_ZONE.get() {
        return Some(days::UNIX_EPOCH_DAY + (unix + ahead(unix)).div_euclid(86_400));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(unix as f64 * 1000.0));
        d.get_time().is_finite().then(|| days::day(i64::from(d.get_full_year()), i64::from(d.get_month()) + 1, i64::from(d.get_date())))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use chrono::{Datelike as _, TimeZone as _};
        let d = chrono::Local.timestamp_opt(unix, 0).single()?;
        Some(days::day(i64::from(d.year()), i64::from(d.month()), i64::from(d.day())))
    }
}

#[cfg(test)]
thread_local! {
    /// The moment the tests' clock stands at.
    pub(super) static TEST_NOW: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
    /// Seconds the tests' time zone is ahead of UTC at a moment (negative = behind); None = the machine's own zone.
    pub(super) static TEST_ZONE: std::cell::Cell<Option<fn(i64) -> i64>> = const { std::cell::Cell::new(None) };
}

pub(super) fn today() -> i64 {
    local_day(filters::now_unix()).unwrap_or(0)
}

pub(super) fn type_of(name: &str) -> TypeGroup {
    // Presentations and boards first: `file_kind` doesn't know them.
    match filters::kind_of(name) {
        "slides" => TypeGroup::Presentations,
        "board" => TypeGroup::Boards,
        _ => match items::file_kind(name) {
            "sheet" => TypeGroup::Spreadsheets,
            "doc" => TypeGroup::Documents,
            "image" => TypeGroup::Images,
            "video" => TypeGroup::Videos,
            "audio" => TypeGroup::Audio,
            "pdf" => TypeGroup::Pdfs,
            "text" => TypeGroup::Text,
            _ => TypeGroup::Other,
        },
    }
}

/// The Group by rows of the Sort menu: None, then `offers`. Gives what was clicked.
pub(super) fn group_rows(ui: &mut Ui, offers: &[GroupBy], now: Option<GroupBy>) -> Option<Option<GroupBy>> {
    house::menu_inset(ui, |ui| house::caps(ui, "Group by"));
    let mut picked = None;
    for by in std::iter::once(None).chain(offers.iter().copied().map(Some)) {
        let (words, what) = by.map_or(("None", "none"), |b| (b.label(), b.word()));
        // "Date modified" is a row of Sort by too: the name for tests says which one this is.
        if house::menu_row_as(ui, Some(if by == now { "check" } else { "" }), words, &format!("Group by {what}")) {
            picked = Some(by);
        }
    }
    picked
}

impl Home {
    /// The kind of page shown, as the choices are kept by, and what it can be grouped by; None where
    /// there is no Group by. What a search finds isn't grouped, wherever it is typed.
    fn group_page(&self) -> Option<(&'static str, Vec<GroupBy>)> {
        if self.searching() {
            return None;
        }
        let (place, types) = match self.view.as_ref()? {
            View::Mine(_) | View::Shared(Some(_)) | View::Everyone(_) | View::Drive(..) => ("folders", true),
            View::Starred => ("starred", true),
            // An app's home has files of one type.
            View::Kind(kind) => (*kind, false),
            _ => return None,
        };
        let offered = [(GroupBy::Date, true), (GroupBy::Type, types), (GroupBy::Owner, self.accounts)];
        Some((place, offered.into_iter().filter(|(_, on)| *on).map(|(by, _)| by).collect()))
    }

    /// What this page can be grouped by (the menu's rows after None); empty = no Group by here.
    pub(super) fn group_offers(&self) -> Vec<GroupBy> {
        self.group_page().map(|(_, offers)| offers).unwrap_or_default()
    }

    /// What this page is grouped by. A choice that it doesn't offer counts as none.
    pub(super) fn grouped_by(&self) -> Option<GroupBy> {
        let (place, offers) = self.group_page()?;
        self.sort.group.0.get(place).copied().filter(|by| offers.contains(by))
    }

    /// Chooses Group by for this kind of page and keeps it. Sort stays as it is.
    pub(super) fn set_group(&mut self, by: Option<GroupBy>) {
        let Some((place, offers)) = self.group_page() else { return };
        if by.is_some_and(|by| !offers.contains(&by)) {
            return;
        }
        match by {
            Some(by) => self.sort.group.0.insert(place.to_string(), by),
            None => self.sort.group.0.remove(place),
        };
        self.store.set_setting(KEY, &self.sort.group.text());
    }

    pub(super) fn load_groups(&mut self) {
        self.sort.group = GroupChoices::parse(&self.store.setting(KEY).unwrap_or_default());
    }

    pub(super) fn group_key(&self) -> Option<GroupKey> {
        let by = self.grouped_by()?;
        Some(GroupKey {
            by,
            today: if by == GroupBy::Date { today() } else { 0 },
            drives: if by == GroupBy::Owner {
                self.drv.drives.iter().flatten().map(|d| (d.id.clone(), d.name.clone())).collect()
            } else {
                Vec::new()
            },
        })
    }

    /// Puts `items` in groups. Inside a group they stay in the order they had: the sort's.
    fn grouped<T>(&self, by: GroupBy, items: Vec<T>, of: impl Fn(&T) -> Heading) -> (Vec<T>, Vec<Group>) {
        let mut at: HashMap<Heading, usize> = HashMap::new();
        let mut groups: Vec<(Heading, Vec<T>)> = Vec::new();
        for item in items {
            let h = of(&item);
            let i = *at.entry(h.clone()).or_insert_with(|| {
                groups.push((h, Vec::new()));
                groups.len() - 1
            });
            groups[i].1.push(item);
        }
        let names = if by == GroupBy::Owner { self.owner_names(groups.iter().map(|(h, _)| h)) } else { SameNames::default() };
        let words = |h: &Heading| match h {
            Heading::Date(d) => d.words(),
            Heading::Type(t) => t.words().to_string(),
            Heading::Owner(who) => {
                let name = self.owner_name(who);
                // "Sam Hill (sam2)" where another person has the same name.
                if !who.is_empty() && !who.starts_with('+') && who != &self.space && names.username_shown(&name, who, "") {
                    format!("{name} ({who})")
                } else {
                    name
                }
            }
        };
        // Oldest first only when that is how the dates are sorted.
        let oldest = self.sort.sort_by == 1 && !self.sort.descending;
        // Me, then by name, and the ones nobody can name last.
        let rank = |who: &str| if who.is_empty() { 2 } else { u8::from(who != self.space) };
        groups.sort_by(|(a, _), (b, _)| match (a, b) {
            (Heading::Date(a), Heading::Date(b)) => a.order(*b, oldest),
            (Heading::Type(a), Heading::Type(b)) => a.cmp(b),
            (Heading::Owner(a), Heading::Owner(b)) => {
                rank(a).cmp(&rank(b)).then_with(|| self.owner_name(a).to_lowercase().cmp(&self.owner_name(b).to_lowercase())).then_with(|| a.cmp(b))
            }
            _ => Ordering::Equal,
        });
        let heads = groups.iter().map(|(h, items)| Group { words: words(h), n: items.len() }).collect();
        (groups.into_iter().flat_map(|(_, items)| items).collect(), heads)
    }

    /// The name an owner's group stands under: a person as everywhere in Drive, a shared drive by its
    /// own name.
    pub(super) fn owner_name(&self, who: &str) -> String {
        match who.strip_prefix('+') {
            Some(id) => self.drive_info(id).map_or_else(|| "Shared drive".to_string(), |d| d.name.clone()),
            None => self.person(who),
        }
    }

    /// The names two people have, among everybody this account knows and the owners shown.
    fn owner_names<'a>(&self, shown: impl Iterator<Item = &'a Heading>) -> SameNames {
        let mut who: std::collections::BTreeSet<&str> = self.people.keys().map(String::as_str).collect();
        who.extend(shown.filter_map(|h| if let Heading::Owner(w) = h { Some(w.as_str()) } else { None }));
        let named: Vec<(String, &str)> = who.into_iter().filter(|w| !w.is_empty() && !w.starts_with('+')).map(|w| (self.person(w), w)).collect();
        SameNames::of_people(named.iter().map(|(name, who)| (name.as_str(), *who)))
    }

    fn owner_heading(owner: &str) -> Heading {
        // A stand-in for a folder's owner (`~…`) names nobody.
        Heading::Owner(if owner.starts_with('~') { String::new() } else { owner.to_string() })
    }

    fn file_heading(by: GroupBy, today: i64, f: &FileRow) -> Heading {
        match by {
            GroupBy::Type => Heading::Type(type_of(&f.name)),
            GroupBy::Owner => Home::owner_heading(&f.owner),
            _ => Heading::Date(DateGroup::of(local_day(f.modified), today)),
        }
    }

    /// The files of the page in their groups (`key`: [`Home::group_key`]), in the sort's order in each.
    pub(super) fn group_files(&self, key: &GroupKey, files: Vec<FileRow>) -> Vec<FileRow> {
        self.grouped(key.by, files, |f| Home::file_heading(key.by, key.today, f)).0
    }

    /// Everything shown in its groups, and the headings. `items` comes sorted, `mixed` says whether the
    /// folders stand among the files; else they come first and are a group of their own.
    /// `rows`: the folders and files that `items` are.
    pub(super) fn group_items(&self, key: &GroupKey, rows: (&[FolderRow], &[FileRow]), mut items: Vec<Item>, mixed: bool) -> (Vec<Item>, Vec<Group>) {
        let files: HashMap<&str, &FileRow> = rows.1.iter().map(|f| (f.id.as_str(), f)).collect();
        let owners: HashMap<&str, &str> = rows.0.iter().map(|f| (f.path.as_str(), f.owner.as_str())).collect();
        let stats = self.all_folder_stats();
        let nobody = FileRow::default();
        let (by, today) = (key.by, key.today);
        let of = |item: &Item| match item {
            Item::File(id) => Home::file_heading(by, today, files.get(id.as_str()).copied().unwrap_or(&nobody)),
            Item::Folder(p) => match by {
                GroupBy::Type => Heading::Type(TypeGroup::Folders),
                GroupBy::Owner => Home::owner_heading(owners.get(p.as_str()).copied().unwrap_or("")),
                _ => Heading::Date(DateGroup::of(stats.get(p.as_str()).and_then(|s| local_day(s.0)), today)),
            },
        };
        let top = if mixed { 0 } else { items.iter().take_while(|i| matches!(i, Item::Folder(_))).count() };
        let rest = items.split_off(top);
        let mut heads = Vec::new();
        if !items.is_empty() {
            heads.push(Group { words: TypeGroup::Folders.words().into(), n: items.len() });
        }
        let (rest, more) = self.grouped(by, rest, of);
        items.extend(rest);
        heads.extend(more);
        (items, heads)
    }
}
