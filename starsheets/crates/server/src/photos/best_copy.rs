//! Card 319: the ONE best-copy ranking of a Look-alikes group (spec card319-s1 §1), in the
//! owner-approved order. Pairwise: the thresholds and the per-pair branch (same picture data or
//! saved again) make "better than" non-transitive, so nothing here ever sorts with
//! [`compare`]; [`rank`] only sorts by keys and integers.
// Card 319 S1 step 4 wires the route to this; until then only tests use parts of it.
#![cfg_attr(not(test), allow(dead_code))]

use serde_json::{Value, json};
use std::cmp::Ordering;

/// A mark of a file: recorded, not recorded in the file, or not read yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Fact<T> {
    Rec(T),
    None,
    Unread,
}

/// Check 4: a camera original (no editor software, camera notes kept, date not changed, not an
/// `-edited` name, not in an export folder); `why` = every reason it is not, in check order
/// (empty when it is one), so "no_notes" never hides "edited_name".
#[derive(Clone, Debug, PartialEq)]
pub struct Original {
    pub yes: bool,
    pub why: Vec<&'static str>,
    pub software: Option<String>,
}

/// An edit (owner, Q1 "edit vs camera original: keep both"): a `-edited`/`_edited` name or a
/// picture editor in the file's software tag.
pub fn is_edit(path: &str, software: Option<&str>) -> bool {
    super::copy_marks::edited_name(path) || software.is_some_and(super::copy_marks::editor_software)
}

/// Check 5: people named in the file's XMP (and its own rating, shown only).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct People {
    pub names: Vec<String>,
    pub rating: Option<i32>,
}

/// Check 8, worst to best (a version takes its best file's). An upload inbox is the copy to bin
/// (`dups_keep::is_inbox`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FolderKind {
    Inbox,
    Export,
    Downloads,
    Unsorted,
    Sorted,
}

impl FolderKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Export => "export",
            Self::Downloads => "downloads",
            Self::Unsorted => "unsorted",
            Self::Inbox => "inbox",
            Self::Sorted => "sorted",
        }
    }
}

/// The folder kind of a picture's path (spec §3).
pub fn folder_kind(path: &str) -> FolderKind {
    let parts: Vec<String> = path.split('/').rev().skip(1).map(str::to_lowercase).collect();
    if parts.iter().any(|p| p.contains("export") || p.contains("for facebook")) {
        FolderKind::Export
    } else if parts.iter().any(|p| p.starts_with("download")) {
        FolderKind::Downloads
    } else if parts.iter().any(|p| p.contains("unsorted") || p == "small files") {
        FolderKind::Unsorted
    } else if super::dups_keep::is_inbox(path.rsplit_once('/').map_or("", |p| p.0)) {
        FolderKind::Inbox
    } else {
        FolderKind::Sorted
    }
}

/// One distinct picture of a group (a set of identical files), built by the route.
#[derive(Clone, Debug)]
pub struct Version {
    /// rows[0].path (rows sorted by path): the deterministic tie-break.
    pub key: String,
    pub mine: bool,
    /// The owner's name when it is not mine.
    pub owner: Option<String>,
    pub pixels: (u32, u32),
    /// Card 320's picture-data hash (None: not a JPEG / not read).
    pub scan: Option<String>,
    pub quality: Fact<u8>,
    pub original: Fact<Original>,
    pub people: Fact<People>,
    pub place: Fact<(f64, f64)>,
    pub notes: Fact<bool>,
    pub folder: FolderKind,
    pub folders: usize,
    pub size: u64,
    /// [`is_edit`]: an edit and a non-edit of one picture are both kept (step 1b).
    pub edit: bool,
    /// The oldest file time of its files (seconds).
    pub oldest_s: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Check {
    Yours = 1,
    Pixels = 2,
    Quality = 3,
    Original = 4,
    People = 5,
    Place = 6,
    Notes = 7,
    Folder = 8,
    Size = 9,
    Oldest = 10,
}

use Check::*;
pub const ALL: [Check; 10] = [Yours, Pixels, Quality, Original, People, Place, Notes, Folder, Size, Oldest];
/// Same picture data: quality and file size say nothing (the same picture, other metadata).
pub const SAME: [Check; 7] = [Yours, Pixels, People, Place, Notes, Folder, Oldest];
/// Saved again (or changed, or not a JPEG).
pub const RESAVE: [Check; 9] = [Yours, Pixels, Quality, Original, Place, Notes, Folder, Size, Oldest];

impl Check {
    pub fn id(self) -> u8 {
        self as u8
    }
    /// The text key said from the losing side (`lost.*`).
    pub fn lost_key(self) -> &'static str {
        match self {
            Yours => "lost.not_yours",
            Pixels => "lost.smaller_picture",
            Quality => "lost.lower_quality",
            Original => "lost.not_camera_original",
            People => "lost.no_people_tags",
            Place => "lost.no_place",
            Notes => "lost.no_camera_notes",
            Folder => "lost.unsorted_folder",
            Size => "lost.smaller_file",
            Oldest => "lost.newer_file",
        }
    }
    /// The legacy `reason` line of a best copy that won here (the research's wording).
    pub fn won_line(self, branch: Branch) -> &'static str {
        match self {
            Yours => "Your own copy",
            Pixels => "Biggest picture",
            Quality => "Higher quality save",
            Original => "Camera original",
            People if branch == Branch::Same => "Same picture · has people tags",
            People => "Has people tags",
            Place => "Has the place",
            Notes => "Has the camera notes",
            Folder => "In a sorted folder",
            Size => "Less compressed",
            Oldest => "Oldest copy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    Same,
    Resave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Win {
    A,
    B,
    Tie,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub winner: Win,
    pub check: Option<Check>,
    pub branch: Branch,
}

pub fn branch(a: &Version, b: &Version) -> Branch {
    match (&a.scan, &b.scan) {
        (Some(x), Some(y)) if x == y => Branch::Same,
        _ => Branch::Resave,
    }
}

/// The "having" value of a fact: not recorded counts as not having.
fn has<T>(f: &Fact<T>, yes: impl Fn(&T) -> bool) -> Option<bool> {
    match f {
        Fact::Rec(v) => Some(yes(v)),
        Fact::None => Some(false),
        Fact::Unread => None,
    }
}

/// One check between `a` and `b`: Greater when `a` is better; None when it can't be compared
/// (unread marks; a quality on only one side).
pub fn check(c: Check, a: &Version, b: &Version) -> Option<Ordering> {
    let both = |x: Option<bool>, y: Option<bool>| Some(x?.cmp(&y?));
    match c {
        Yours => Some(a.mine.cmp(&b.mine)),
        Pixels => Some((a.pixels.0 as u64 * a.pixels.1 as u64).cmp(&(b.pixels.0 as u64 * b.pixels.1 as u64))),
        Quality => match (&a.quality, &b.quality) {
            (Fact::Rec(x), Fact::Rec(y)) if x.abs_diff(*y) >= 2 => Some(x.cmp(y)),
            (Fact::Unread, _) | (_, Fact::Unread) => None,
            _ => Some(Ordering::Equal),
        },
        Original => both(has(&a.original, |o| o.yes), has(&b.original, |o| o.yes)),
        People => both(has(&a.people, |p| !p.names.is_empty()), has(&b.people, |p| !p.names.is_empty())),
        Place => both(has(&a.place, |_| true), has(&b.place, |_| true)),
        Notes => both(has(&a.notes, |n| *n), has(&b.notes, |n| *n)),
        Folder => Some(a.folder.cmp(&b.folder)),
        Size => {
            let (big, small) = (a.size.max(b.size) as u128, a.size.min(b.size) as u128);
            Some(if big * 100 >= small * 102 { a.size.cmp(&b.size) } else { Ordering::Equal })
        }
        Oldest => Some(b.oldest_s.cmp(&a.oldest_s)),
    }
}

/// The first check of the pair's branch where `a` and `b` differ decides.
pub fn compare(a: &Version, b: &Version) -> Pair {
    let br = branch(a, b);
    let list: &[Check] = if br == Branch::Same { &SAME } else { &RESAVE };
    for &c in list {
        match check(c, a, b) {
            Some(Ordering::Greater) => return Pair { winner: Win::A, check: Some(c), branch: br },
            Some(Ordering::Less) => return Pair { winner: Win::B, check: Some(c), branch: br },
            _ => {}
        }
    }
    Pair { winner: Win::Tie, check: None, branch: br }
}

/// One cell of the Compare table: the value, whether the file recorded it, and how it stands
/// against the best copy (`best | same | lost | worse | better | na`).
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub check: Check,
    pub value: Value,
    pub recorded: &'static str,
    pub outcome: &'static str,
}

/// Why a version is not the best: the deciding check (None: a full tie) with both sides' values.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub check: Option<Check>,
    pub mine: Value,
    pub best: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditPair {
    pub mine_is_edit: bool,
    pub check: Option<Check>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// None for an edit pair: it is never a plain loser (see `edit_pair`).
    pub lost: Option<Lost>,
    /// One of it and the best copy is an edit and the other is not (`Version::edit`): the owner
    /// keeps both (Q1). Holds what the ranking would have said (`mine_is_edit`, deciding check).
    pub edit_pair: Option<EditPair>,
    /// It beats the best copy pairwise (checks in a circle): it stays (owner, Q2).
    pub close_call: Option<Check>,
    pub branch: Branch,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ranking {
    pub best: usize,
    /// Best first, then the others, latest deciding check first, then by key.
    pub order: Vec<usize>,
    /// Per input index.
    pub per: Vec<Verdict>,
    /// The checks the best copy won at (ascending) and where it alone has the value.
    pub won: Vec<Check>,
    pub only: Vec<Check>,
    /// Some marks are not read yet: those checks were skipped.
    pub reading: bool,
}

fn fact_value<T>(f: &Fact<T>, v: impl Fn(&T) -> Value) -> (Value, &'static str) {
    match f {
        Fact::Rec(x) => (v(x), "rec"),
        Fact::None => (Value::Null, "none"),
        Fact::Unread => (Value::Null, "unread"),
    }
}

/// A check's value for one version (spec §2 value types); `best` for the size gap.
pub fn value(c: Check, v: &Version, best: &Version) -> (Value, &'static str) {
    match c {
        Yours => (if v.mine { json!(true) } else { json!({"yours": false, "owner": v.owner}) }, "rec"),
        Pixels => (json!([v.pixels.0, v.pixels.1]), "rec"),
        Quality => fact_value(&v.quality, |q| json!(q)),
        Original => fact_value(&v.original, |o| json!({"yes": o.yes, "why": o.why, "software": o.software})),
        People => fact_value(&v.people, |p| json!({"names": p.names, "rating": p.rating})),
        Place => fact_value(&v.place, |&(lat, lon)| json!({"lat": lat, "lon": lon, "name": null})),
        Notes => fact_value(&v.notes, |n| json!(n)),
        Folder => (json!({"kind": v.folder.id(), "folders": v.folders}), "rec"),
        Size => {
            let gap = v.size.abs_diff(best.size) as u128 * 1000 / best.size.max(1) as u128;
            (json!({"bytes": v.size, "gap_pct_x10": gap as u64}), "rec")
        }
        Oldest => (json!(iso(v.oldest_s)), "rec"),
    }
}

/// Seconds since 1970 as an ISO date (UTC).
pub fn iso(s: i64) -> String {
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // Civil from days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn unread(c: Check, v: &Version) -> bool {
    match c {
        Quality => v.quality == Fact::Unread,
        Original => v.original == Fact::Unread,
        People => v.people == Fact::Unread,
        Place => v.place == Fact::Unread,
        Notes => v.notes == Fact::Unread,
        _ => false,
    }
}

/// Ranks a group's versions (spec §1 `rank`). `centre` = the group's given best copy.
pub fn rank(vs: &[Version], centre: Option<usize>) -> Ranking {
    let n = vs.len();
    if n == 0 {
        return Ranking { best: 0, order: Vec::new(), per: Vec::new(), won: Vec::new(), only: Vec::new(), reading: false };
    }
    let mut by_key: Vec<usize> = (0..n).collect();
    by_key.sort_by(|&x, &y| vs[x].key.cmp(&vs[y].key).then(x.cmp(&y)));
    let beats = |i: usize, j: usize| compare(&vs[i], &vs[j]).winner == Win::A;
    let best = centre.filter(|&c| c < n).unwrap_or_else(|| {
        by_key.iter().copied().find(|&i| (0..n).all(|j| j == i || !beats(j, i))).unwrap_or_else(|| {
            // A circle: the most pairwise wins, then the lowest key (first in key order).
            let wins = |i: usize| (0..n).filter(|&j| j != i && beats(i, j)).count();
            by_key
                .iter()
                .copied()
                .fold(None, |acc: Option<usize>, i| match acc {
                    Some(a) if wins(a) >= wins(i) => Some(a),
                    _ => Some(i),
                })
                .unwrap_or(0)
        })
    });
    let reading = vs.iter().any(|v| ALL.iter().any(|&c| unread(c, v)));
    let mut per = Vec::with_capacity(n);
    for (i, v) in vs.iter().enumerate() {
        let p = compare(&vs[best], v);
        let (lost, close_call) = match p.winner {
            _ if i == best => (None, None),
            Win::B => (None, p.check),
            _ => (Some(Lost { check: p.check, mine: Value::Null, best: Value::Null }), None),
        };
        let edit_pair = (i != best && v.edit != vs[best].edit).then_some(EditPair { mine_is_edit: v.edit, check: p.check });
        let lost = if edit_pair.is_some() { None } else { lost };
        let list: &[Check] = if p.branch == Branch::Same { &SAME } else { &RESAVE };
        let cells: Vec<Cell> = ALL
            .iter()
            .map(|&c| {
                let (value, recorded) = value(c, v, &vs[best]);
                let outcome = if i == best {
                    "best"
                } else if lost.as_ref().is_some_and(|l| l.check == Some(c)) {
                    "lost"
                } else if close_call == Some(c) {
                    "better"
                } else if !list.contains(&c) || unread(c, v) || unread(c, &vs[best]) {
                    "na"
                } else {
                    match check(c, &vs[best], v) {
                        Some(Ordering::Greater) => "worse",
                        Some(Ordering::Less) => "better",
                        _ => "same",
                    }
                };
                Cell { check: c, value, recorded, outcome }
            })
            .collect();
        let lost = lost.map(|l| match l.check {
            Some(c) => Lost { check: Some(c), mine: value(c, v, &vs[best]).0, best: value(c, &vs[best], &vs[best]).0 },
            None => l,
        });
        per.push(Verdict { lost, edit_pair, close_call, branch: p.branch, cells });
    }
    // Order: best, then the closest losers (latest deciding check; ties and close calls first).
    let closeness = |i: usize| match (&per[i].lost, per[i].close_call) {
        (_, Some(_)) => 12u8,
        (Some(Lost { check: None, .. }), _) => 11,
        (Some(Lost { check: Some(c), .. }), _) => c.id(),
        (None, None) => 0,
    };
    let mut order: Vec<usize> = by_key.iter().copied().filter(|&i| i != best).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(closeness(i)));
    order.insert(0, best);
    let mut won: Vec<Check> = per.iter().filter_map(|p| p.lost.as_ref()?.check).collect();
    won.sort();
    won.dedup();
    let having = [Original, People, Place, Notes];
    let only: Vec<Check> = having
        .iter()
        .copied()
        .filter(|&c| {
            let h = |v: &Version| match c {
                Original => has(&v.original, |o| o.yes),
                People => has(&v.people, |p| !p.names.is_empty()),
                Place => has(&v.place, |_| true),
                _ => has(&v.notes, |n| *n),
            } == Some(true);
            n > 1 && h(&vs[best]) && (0..n).all(|j| j == best || !h(&vs[j]))
        })
        .collect();
    Ranking { best, order, per, won, only, reading }
}

/// The best copy's legacy `reason` line: what beat the closest other copy.
pub fn reason_line(r: &Ranking) -> String {
    let Some(&next) = r.order.get(1) else { return "Only copy".into() };
    let v = &r.per[next];
    match (&v.lost, v.close_call) {
        (Some(Lost { check: Some(c), .. }), _) => c.won_line(v.branch).into(),
        (_, Some(_)) => "Close call: kept the first one found".into(),
        _ => "No real difference: kept the first one found".into(),
    }
}
