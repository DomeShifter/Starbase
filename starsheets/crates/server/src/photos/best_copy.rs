//! Card 319: the ONE best-copy ranking of a Look-alikes group (spec card319-s1 §1), in the
//! owner-approved order. Pairwise: the thresholds and the per-pair branch (same picture data or
//! saved again) make "better than" non-transitive, so nothing here ever sorts with
//! [`compare`]; [`rank`] only sorts by keys and integers.
// Card 319 S1 step 4 wires the route to this; until then only tests use parts of it.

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
    /// Card 368 S13b (owner, 20 Dec): the neutral final pick, meaning nothing: the content
    /// fingerprint (sha of the bytes) of its first file, else its path while the index has no
    /// fingerprint yet. The save time decides nothing.
    pub tie: String,
    /// Card 368 S13b: the earliest USABLE date taken of its files ([`taken_of`]); `Unread` when
    /// a file of it could not be read to tell (check 10 is then a tie, never a guess).
    pub taken: Fact<String>,
}

/// Card 368 S13b: a version's date taken for check 10, from its files' dates as the page holds
/// them (the build's one date source: a saved-only date is already taken out): the earliest one
/// that is usable (`usable_date`: not a never-set clock, not in the future) by `now` (UTC), else
/// `None` (no date). `blind` (a file of it could not be read to tell): `Unread`, never a guess.
pub fn taken_of<'a>(dates: impl IntoIterator<Item = Option<&'a str>>, blind: bool, now: &str) -> Fact<String> {
    if blind {
        return Fact::Unread;
    }
    let usable = dates.into_iter().flatten().filter(|d| starbase_design::lookalike_arrive::usable_date(d, now));
    usable.reduce(|a, d| if starbase_design::taken::earlier(d, a) { d } else { a }).map_or(Fact::None, |d| Fact::Rec(d.to_string()))
}

/// Card 368 S13b: check 10 by the date taken alone: Greater when `a` was taken on an earlier
/// DAY (the shared `earlier_day`, the rule Keep's replace uses), or `a` has a date and `b` none.
/// None when the dates do not decide: same day, no date on either, or either side unread.
pub fn by_taken(a: &Version, b: &Version) -> Option<Ordering> {
    use starbase_design::taken::earlier_day;
    match (&a.taken, &b.taken) {
        (Fact::Rec(x), Fact::Rec(y)) if earlier_day(x, y) => Some(Ordering::Greater),
        (Fact::Rec(x), Fact::Rec(y)) if earlier_day(y, x) => Some(Ordering::Less),
        (Fact::Rec(_), Fact::None) => Some(Ordering::Greater),
        (Fact::None, Fact::Rec(_)) => Some(Ordering::Less),
        _ => None,
    }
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
/// The order the checks are asked and listed in (card 368 S3a, James 17 Dec): file size comes
/// 5th, right after camera original. The ids above never change (older tabs name rows by id).
pub const ALL: [Check; 10] = [Yours, Pixels, Quality, Original, Size, People, Place, Notes, Folder, Oldest];
/// Same picture data: quality and file size say nothing (the same picture, other metadata).
pub const SAME: [Check; 7] = [Yours, Pixels, People, Place, Notes, Folder, Oldest];
/// Saved again (or changed, or not a JPEG).
pub const RESAVE: [Check; 9] = [Yours, Pixels, Quality, Original, Size, Place, Notes, Folder, Oldest];

impl Check {
    pub fn id(self) -> u8 {
        self as u8
    }
    /// Where this check is asked in [`ALL`], from 1 (its id says nothing about the order).
    pub fn asked(self) -> u8 {
        ALL.iter().position(|&c| c == self).map_or(0, |i| i as u8 + 1)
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
            // Card 368 S13b: check 10 decides only by the date taken (a tie is no loss).
            Oldest => "lost.later_taken",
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
            Oldest => "Earliest date taken",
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
        // Card 368 S13b (owner, 20 Dec): the earlier day taken; same day, no date on either or
        // a file not readable is a TIE (the save time decides nothing). Never None: a blind file
        // is never "still reading".
        Oldest => Some(by_taken(a, b).unwrap_or(Ordering::Equal)),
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
    /// Card 368 S13b: it lost at check 10 by the date taken (`lost.later_taken`); same day, no
    /// date on either, or a file not readable is a tie, never a loss at check 10.
    pub by_taken: bool,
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
        // Card 368 S13b: the date taken (null + "none" = "No date taken").
        Oldest => fact_value(&v.taken, |d| json!(d)),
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

/// The best copy when none is given (card 341, C0-7): the first copy in key order that no other
/// copy beats; when every copy is beaten (a circle), the most pairwise wins, then the lowest key.
/// The pairwise wins are counted once per copy (they were recounted at every step of the fold,
/// O(n^3)); the answer is the same.
fn pick_best(vs: &[Version], by_key: &[usize]) -> usize {
    let n = vs.len();
    let beats = |i: usize, j: usize| compare(&vs[i], &vs[j]).winner == Win::A;
    if let Some(i) = by_key.iter().copied().find(|&i| (0..n).all(|j| j == i || !beats(j, i))) {
        return i;
    }
    let wins: Vec<usize> = (0..n).map(|i| (0..n).filter(|&j| j != i && beats(i, j)).count()).collect();
    by_key
        .iter()
        .copied()
        .fold(None, |acc: Option<usize>, i| match acc {
            Some(a) if wins[a] >= wins[i] => Some(a),
            _ => Some(i),
        })
        .unwrap_or(0)
}

/// How version `i` stands against version `best` (any index, not only the group's best copy):
/// the per-check cells and the deciding check. `rank` uses it with the group's best; card 319
/// S11 (G1) uses it with the column's own v3 version best, so a lesser copy of version 2 shows
/// where it lost to version 2's best and version 2's best shows `best` on every cell.
pub fn verdict_against(vs: &[Version], i: usize, best: usize) -> Verdict {
    let v = &vs[i];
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
            } else if !list.contains(&c)
                || unread(c, v)
                || unread(c, &vs[best])
                || (c == Oldest && (v.taken == Fact::Unread || vs[best].taken == Fact::Unread))
            {
                // A date not readable is never shown as "same" (card 368 S13b): it tied unseen.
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
    let by_taken = lost.as_ref().is_some_and(|l| l.check == Some(Oldest)) && by_taken(&vs[best], v).is_some();
    Verdict { lost, edit_pair, close_call, branch: p.branch, cells, by_taken }
}

/// Ranks a group's versions (spec §1 `rank`). `centre` = the group's given best copy.
pub fn rank(vs: &[Version], centre: Option<usize>) -> Ranking {
    let n = vs.len();
    if n == 0 {
        return Ranking { best: 0, order: Vec::new(), per: Vec::new(), won: Vec::new(), only: Vec::new(), reading: false };
    }
    let mut by_key: Vec<usize> = (0..n).collect();
    // Card 368 S13b: the final pick is neutral: the content fingerprint, then the path.
    by_key.sort_by(|&x, &y| vs[x].tie.cmp(&vs[y].tie).then(vs[x].key.cmp(&vs[y].key)).then(x.cmp(&y)));
    let best = centre.filter(|&c| c < n).unwrap_or_else(|| pick_best(vs, &by_key));
    let reading = vs.iter().any(|v| ALL.iter().any(|&c| unread(c, v)));
    let per: Vec<Verdict> = (0..n).map(|i| verdict_against(vs, i, best)).collect();
    // Order: best, then the closest losers (the deciding check asked latest; ties and close
    // calls first). By the place in the order asked, never the id: the route picks each
    // version's best copy, and so what is binned by default, from this order (card 368 S3a).
    let closeness = |i: usize| match (&per[i].lost, per[i].close_call) {
        (_, Some(_)) => 12u8,
        (Some(Lost { check: None, .. }), _) => 11,
        (Some(Lost { check: Some(c), .. }), _) => c.asked(),
        (None, None) => 0,
    };
    let mut order: Vec<usize> = by_key.iter().copied().filter(|&i| i != best).collect();
    // Card 368 S13b (plan row 9): equally close losers are ordered against each other by the
    // same checks that pick the group's best (every check, the date taken included, then the
    // neutral order): the copy that beats more of them goes first. So each version's best copy
    // is the one that beats its own copies (a bigger copy before a smaller dated one; equal
    // copies by the earlier day taken), never one picked by the date or the fingerprint alone.
    let wins: Vec<usize> = (0..n)
        .map(|i| {
            if i == best {
                return 0;
            }
            order.iter().filter(|&&j| j != i && closeness(j) == closeness(i) && compare(&vs[i], &vs[j]).winner == Win::A).count()
        })
        .collect();
    order.sort_by(|&x, &y| closeness(y).cmp(&closeness(x)).then(wins[y].cmp(&wins[x])));
    order.insert(0, best);
    let mut won: Vec<Check> = per.iter().filter_map(|p| p.lost.as_ref()?.check).collect();
    won.sort_by_key(|c| c.asked());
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

/// One `lookalike_shot` row's marks as stored (card 319 S1b). `version` None: not read yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotMarks {
    pub scan: Option<String>,
    pub quality: Option<u8>,
    pub software: Option<String>,
    pub notes: Option<bool>,
    pub date_changed: Option<bool>,
    pub people: Option<Vec<String>>,
    pub rating: Option<i32>,
    pub edited_name: bool,
    pub version: Option<i64>,
}

/// Every stored row's marks by thumbnail key (one query, inside the route's `with_db`).
pub fn load_marks(ix: &super::index::Index) -> rusqlite::Result<std::collections::HashMap<String, ShotMarks>> {
    let mut s = ix
        .conn()
        .prepare("SELECT thumb, scan, quality, software, notes, date_changed, people, rating, edited_name, marks_version FROM lookalike_shot")?;
    let rows = s.query_map([], |r| {
        let people: Option<String> = r.get(6)?;
        Ok((
            r.get::<_, String>(0)?,
            ShotMarks {
                scan: r.get(1)?,
                quality: r.get::<_, Option<i64>>(2)?.map(|q| q.clamp(0, 100) as u8),
                software: r.get(3)?,
                notes: r.get(4)?,
                date_changed: r.get(5)?,
                people: people.and_then(|p| serde_json::from_str(&p).ok()),
                rating: r.get(7)?,
                edited_name: r.get::<_, Option<bool>>(8)?.unwrap_or(false),
                version: r.get(9)?,
            },
        ))
    })?;
    rows.collect()
}

/// True when the stored marks count as not read: no row, never read, or read by an older
/// version from a capped header of a big file that found no EXIF or no XMP (the 1 MB cap could
/// have cut them off: it is read again whole, card 319 S1b).
pub fn marks_unread(m: Option<&ShotMarks>, size: u64) -> bool {
    match m.and_then(|m| m.version.map(|v| (m, v))) {
        None => true,
        Some((m, v)) => v < super::copy_marks::MARKS_VERSION && size > super::copy_marks::HEADER_CAP && (m.notes.is_none() || m.people.is_none()),
    }
}

/// Camera original (spec §3): yes only if no editor software, camera notes kept, the date not
/// changed, no -edited name and not in an export folder; the first failing reason is recorded.
/// No EXIF at all and nothing else failing: not recorded.
pub fn original_of(m: &ShotMarks, export: bool) -> Fact<Original> {
    let mut why = Vec::new();
    if m.software.as_deref().is_some_and(super::copy_marks::editor_software) {
        why.push("software");
    }
    if m.notes == Some(false) {
        why.push("no_notes");
    }
    if m.date_changed == Some(true) {
        why.push("date_changed");
    }
    if m.edited_name {
        why.push("edited_name");
    }
    if export {
        why.push("export_folder");
    }
    if why.is_empty() && m.notes.is_none() {
        return Fact::None;
    }
    Fact::Rec(Original { yes: why.is_empty(), why, software: m.software.clone() })
}

/// One distinct picture's files as the route sees them: (path, size, mtime_ns).
pub struct VersionIn<'a> {
    pub files: Vec<(&'a str, u64, i64)>,
    pub mine: bool,
    pub owner: Option<String>,
    pub pixels: (u32, u32),
    pub place: Option<(f64, f64)>,
    /// Card 368 S13b: the version's date taken for check 10 ([`taken_of`]).
    pub taken: Fact<String>,
    /// Card 368 S13b: its first file's content fingerprint (`None`: not worked out yet).
    pub hash: Option<String>,
}

/// Builds a [`Version`] from its files (the first stands for it) and its stored marks.
pub fn version_of(i: &VersionIn, marks: Option<&ShotMarks>) -> Version {
    let (key, size) = i.files.first().map(|f| (f.0.to_string(), f.1)).unwrap_or_default();
    let unread = marks_unread(marks, size);
    let folder = i.files.iter().map(|f| folder_kind(f.0)).max().unwrap_or(FolderKind::Sorted);
    let export = folder_kind(&key) == FolderKind::Export;
    let folders: std::collections::HashSet<&str> = i.files.iter().map(|f| f.0.rsplit_once('/').map_or("", |p| p.0)).collect();
    let m = marks.cloned().unwrap_or_default();
    Version {
        key: key.clone(),
        mine: i.mine,
        owner: i.owner.clone(),
        pixels: i.pixels,
        scan: if unread { None } else { m.scan.clone() },
        quality: if unread { Fact::Unread } else { m.quality.map_or(Fact::None, Fact::Rec) },
        original: if unread { Fact::Unread } else { original_of(&m, export) },
        people: if unread { Fact::Unread } else { m.people.clone().map_or(Fact::None, |names| Fact::Rec(People { names, rating: m.rating })) },
        place: i.place.map_or(Fact::None, Fact::Rec),
        notes: if unread { Fact::Unread } else { m.notes.map_or(Fact::None, Fact::Rec) },
        folder,
        folders: folders.len(),
        size,
        edit: is_edit(&key, if unread { None } else { m.software.as_deref() }),
        // "h:" before a fingerprint, "p:" before a path: the two never interleave.
        tie: i.hash.as_ref().map_or_else(|| format!("p:{key}"), |h| format!("h:{h}")),
        taken: i.taken.clone(),
    }
}

/// A version's place in the group (spec §2 buckets) and, when it stays, the key why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    Keep,
    Bin,
    Stay,
}

impl Bucket {
    pub fn id(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Bin => "bin",
            Self::Stay => "stay",
        }
    }
}

/// What the route knows about one version besides its rank: a Stay key from today's guards
/// (`starred`, `album`, `rated`, `edited`, `theirs`, `shared`, `unchecked`) and the moment link.
#[derive(Clone, Debug, Default)]
pub struct Guard {
    pub stay: Option<&'static str>,
    pub moment: bool,
    /// The pair with the best copy says the picture was changed (cropped, colours, turned,
    /// smaller), not just saved again: see [`tickable`].
    pub changed: bool,
}

/// James, 10 Dec (binding): only a copy "saved again" from the best one may be ticked for the
/// Bin. A cropped, recoloured, turned or much smaller copy always stays, and so does a pair
/// whose stored cut is a crop (an older tier-1 "saved" with `crop_pct` at the crop line). Any
/// other or missing label stays too (fails closed).
pub fn tickable(reason: &str, crop_pct: i64) -> bool {
    // A "saved" pair cut or zoomed beyond resampling noise is a crop (card 319 review round 2).
    reason == "saved" && (0..=i64::from(super::lookalike::SAVED_CUT_MAX)).contains(&crop_pct)
}

/// THE one place that decides each version's bucket (spec §4, owner answers 10 Dec): the best
/// copy and moment photos are kept (never ticked); an edit against the camera original stays
/// ("Your edit, kept", Q1); a close call stays (Q2); a guarded or still-reading version stays;
/// a changed copy (not "saved" again) stays (James, 10 Dec); only a plain loser is ticked.
pub fn decide(r: &Ranking, vs: &[Version], g: &[Guard]) -> Vec<(Bucket, Option<&'static str>)> {
    let reading = |v: &Version| ALL.iter().any(|&c| unread(c, v));
    (0..vs.len())
        .map(|i| {
            let p = &r.per[i];
            let gi = g.get(i).cloned().unwrap_or_default();
            if i == r.best {
                (Bucket::Keep, None)
            } else if gi.moment {
                (Bucket::Keep, Some("moment_default"))
            } else if let Some(s) = gi.stay {
                (Bucket::Stay, Some(s))
            } else if p.edit_pair.is_some() {
                (Bucket::Stay, Some("edit"))
            } else if gi.changed {
                (Bucket::Stay, Some("changed"))
            } else if p.close_call.is_some() {
                (Bucket::Stay, Some("close_call"))
            } else if reading(&vs[i]) || reading(&vs[r.best]) || p.lost.is_none() {
                (Bucket::Stay, Some("reading"))
            } else {
                (Bucket::Bin, None)
            }
        })
        .collect()
}

/// The why key of a version (spec §2 `why`), said from its side.
pub fn why_key(r: &Ranking, i: usize, moment: bool) -> &'static str {
    let p = &r.per[i];
    if i == r.best {
        if r.won.is_empty() && r.per.len() > 1 { "kept.no_difference" } else { "kept" }
    } else if moment {
        "moment"
    } else if p.edit_pair.is_some() {
        "edit"
    } else if p.close_call.is_some() {
        "close_call"
    } else {
        match &p.lost {
            Some(Lost { check: Some(Oldest), .. }) if p.by_taken => "lost.later_taken",
            Some(Lost { check: Some(c), .. }) => c.lost_key(),
            _ => "lost.no_difference",
        }
    }
}

/// Card 319 S11 (review r1031 M1): WHICH file of a column gives a moving date, place or camera:
/// of the candidates that record it, the one with the smallest file id (never the order the
/// caller happens to list them in). Keep and the page's `v3.details` both call this, so the
/// pop-up shows the value Keep writes.
pub fn mover<I: AsRef<str>, T>(cands: impl IntoIterator<Item = (I, T)>, has: impl Fn(&T) -> bool) -> Option<T> {
    cands.into_iter().filter(|(_, t)| has(t)).min_by(|a, b| a.0.as_ref().cmp(b.0.as_ref())).map(|(_, t)| t)
}

/// The cells as JSON (spec §2 `cells`).
pub fn cells_json(cells: &[Cell]) -> Value {
    Value::Array(cells.iter().map(|c| json!({"check": c.check.id(), "value": c.value, "recorded": c.recorded, "outcome": c.outcome})).collect())
}

/// The rule order for the app's "How the best copy is picked" panel.
pub fn rule_json() -> Value {
    json!({"same": SAME.iter().map(|c| c.id()).collect::<Vec<_>>(), "resave": RESAVE.iter().map(|c| c.id()).collect::<Vec<_>>()})
}

/// `ids` (indexes into `vs`) best first by [`rank`] (never a sort with a comparator).
pub fn ranked(vs: &[Version], ids: &[usize]) -> Vec<usize> {
    let sub: Vec<Version> = ids.iter().map(|&i| vs[i].clone()).collect();
    rank(&sub, None).order.iter().map(|&k| ids[k]).collect()
}

// ---- Card 319 v3 S3: the answer's versions and default Keep/Bin (dark: the live page and the
// old Keep still use the buckets above; S4/S6a switch over).

use starbase_design::lookalike_arrive as arrive;
use starbase_design::lookalike_rule as rule;
use starbase_design::lookalike_versions as lv;

/// One stored pair row as the version rule reads it. Identical tier first; a "saved" pair past
/// the saved-cut (a crop or zoom) is NOT the same look; an unknown reason never is.
pub fn v3_pair(reason: &str, crop_pct: i64, identical: bool) -> lv::Pair {
    match reason {
        _ if identical => lv::Pair::Identical,
        "saved" if tickable(reason, crop_pct) => lv::Pair::Saved,
        "saved" => lv::Pair::SavedFar,
        "smaller" => lv::Pair::Smaller,
        "colours" => lv::Pair::Colours,
        "turned" => lv::Pair::Turned,
        "moment" => lv::Pair::Moment,
        r if r.starts_with("cropped") => lv::Pair::Cropped,
        _ => lv::Pair::Other,
    }
}

/// What the route knows about one column of a group (a stack of same-content files).
#[derive(Clone, Debug)]
pub struct V3In {
    /// rows[0].path: the column's stable key.
    pub key: String,
    /// Its place in the group's `rank` order (0 = the group's best).
    pub pos: usize,
    pub moment: bool,
    /// A Starbase edit, or a pair still waiting: its own version (kept).
    pub alone: bool,
    pub hard: Option<rule::Hard>,
    /// What any of its files has recorded (what it gives when binned).
    pub details: rule::Details,
    /// Review r906 L1 + M3: it has a receiver (`lookalike_arrive::receiver`: a file that is mine,
    /// I may edit, whose folder takes a write and whose sidecar reads); L2: what that file itself
    /// has recorded.
    pub mine: bool,
    pub has: rule::Details,
    /// Review r906 L5: the moment photo itself (`lookalike_arrive::Col::moment`): a moment link
    /// and no other link in the group. `moment` (card 320, never ticked) is wider: any moment link.
    pub moment_photo: bool,
}

/// One column's v3 answer: its version (index, in order of the versions' bests), the version
/// best's column, and its default bucket with the reason.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V3Out {
    pub version: usize,
    pub best: usize,
    pub bucket: rule::Bucket,
    pub why: rule::Why,
    /// S5b: a default-binned column whose details move: the kept column they arrive on.
    pub moves_to: Option<usize>,
    /// Card 368 S3b-B (E14): a lesser copy kept by default because these details of its own can
    /// reach no kept copy of mine (the kept copy can't be written). Nothing set: not such a copy.
    pub holds: rule::Details,
}

/// S5b: a group's v3 answer: each column's default, what arrives on each kept column under the
/// default ticks, and the columns as `lookalike_arrive` reads them (so the app can work the
/// arrivals out again from its own ticks with the same function).
#[derive(Clone, Debug)]
pub struct V3All {
    pub out: Vec<V3Out>,
    pub arriving: Vec<Vec<arrive::Arrival>>,
    pub cols: Vec<arrive::Col>,
}

/// S5b: rules 2-4, 6 and 8 for one group. Rule 4 of 11 Dec: a lesser copy whose date, place or
/// camera the kept copy lacks is binned by default and those details move to rule 8's target; its
/// reason names only the fields that really arrive from it (a higher-ranked binned copy with the
/// same field gives it instead).
pub fn v3_answer(cols: &[V3In], edges: &[(usize, usize, lv::Pair)]) -> V3All {
    v3_answer_held(cols, edges, &|_| Vec::new())
}

/// [`v3_answer`] with the read-only answer (card 368 S3b-B, E14): `held` reads the defaults and
/// says, per column, which details of its own could reach no kept copy of mine. A column binned
/// by default that holds one is kept by default instead (it only ever keeps more); the arrivals
/// and every other column's reason are worked out after that, so they match the defaults sent.
pub fn v3_answer_held(cols: &[V3In], edges: &[(usize, usize, lv::Pair)], held: &dyn Fn(&[V3Out]) -> Vec<rule::Details>) -> V3All {
    let mut out = v3_columns(cols, edges);
    for (k, d) in held(&out).into_iter().enumerate().filter(|(_, d)| d.any()) {
        if let Some(o) = out.get_mut(k).filter(|o| o.bucket == rule::Bucket::Bin) {
            (o.bucket, o.why, o.holds) = (rule::Bucket::Keep, rule::Why::Lesser, d);
        }
    }
    let acols: Vec<arrive::Col> = cols
        .iter()
        .zip(&out)
        .map(|(c, o)| arrive::Col { version: o.version, version_best: o.best, mine: c.mine, details: c.details, has: c.has, moment: c.moment_photo })
        .collect();
    // James 2026-12-12 ("Copy the location."): the place moves too, shared folder or not.
    let bin: Vec<bool> = out.iter().map(|o| o.bucket == rule::Bucket::Bin).collect();
    let arriving = arrive::arriving(&acols, &bin);
    for (k, o) in out.iter_mut().enumerate() {
        if o.bucket != rule::Bucket::Bin {
            continue;
        }
        let (d, to) = arrive::moves_from(&arriving, k);
        (o.why, o.moves_to) = if d.any() { (rule::Why::Moves(d), to) } else { (rule::Why::Lesser, None) };
    }
    V3All { out, arriving, cols: acols }
}

/// Rules 2-4 and 6 for one group. A Hard column (another person's, shared with me, still
/// reading, ...) is walked AFTER every column I can act on, so it is a version's best only when
/// no column of mine is left for it: each version holding one of my actionable columns keeps
/// one of mine by default (S2 data review: a Ben best would default-bin all of mine, and Keep
/// would refuse).
pub fn v3_columns(cols: &[V3In], edges: &[(usize, usize, lv::Pair)]) -> Vec<V3Out> {
    let n = cols.len();
    let vc: Vec<lv::Col> = cols
        .iter()
        .map(|c| lv::Col { key: &c.key, rank: (c.pos + if c.hard.is_some() { n } else { 0 }) as u32, moment: c.moment, alone: c.alone })
        .collect();
    let es: Vec<lv::Edge> = edges.iter().map(|&(a, b, pair)| lv::Edge { a: &cols[a].key, b: &cols[b].key, pair, done: true }).collect();
    let mut out = vec![
        V3Out {
            version: 0,
            best: 0,
            bucket: rule::Bucket::Hard,
            why: rule::Why::Hard(rule::Hard::NotCompared),
            moves_to: None,
            holds: rule::Details::default()
        };
        n
    ];
    for (vi, v) in lv::versions(&vc, &es).iter().enumerate() {
        for &m in &v.members {
            let f = rule::Facts {
                hard: cols[m].hard,
                moment: cols[m].moment,
                version_best: m == v.best,
                own: cols[m].details,
                // Card 368 (SH review): what the best copy lacks is what its RECEIVER file lacks
                // (`has`), not what any file of its stack records. `v3_answer` works the reason
                // of every Bin column out again from the arrivals, so this only keeps a direct
                // caller's `why` in step with it; the bucket never depends on it.
                best: cols[v.best].has,
            };
            let (bucket, why) = rule::default_bucket(f);
            out[m] = V3Out { version: vi, best: v.best, bucket, why, moves_to: None, holds: rule::Details::default() };
        }
    }
    out
}

/// The answer's words for a Hard reason.
pub fn hard_id(h: rule::Hard) -> &'static str {
    match h {
        rule::Hard::NotMine => "not_mine",
        rule::Hard::Shared => "shared",
        rule::Hard::Reading => "reading",
        rule::Hard::NotCompared => "not_compared",
        rule::Hard::Unchecked => "unchecked",
        rule::Hard::SecondName => "second_name",
    }
}

/// The answer's words for a default reason: "best", "lesser", "moment", "hard", or "moves:" and
/// the fields that move from it to the kept copy ("moves:date+place"; the answer's `moves_to`
/// names that copy).
pub fn why_id(w: rule::Why) -> String {
    let fields = |d: rule::Details| {
        [(d.date, "date"), (d.place, "place"), (d.camera, "camera")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join("+")
    };
    match w {
        rule::Why::Hard(_) => "hard".into(),
        rule::Why::Moment => "moment".into(),
        rule::Why::Best => "best".into(),
        rule::Why::Lesser => "lesser".into(),
        rule::Why::Moves(d) => format!("moves:{}", fields(d)),
    }
}

/// A column's default reason as the answer sends it: [`why_id`], or (card 368 S3b-B, E14)
/// "holds:" and the details that keep a lesser copy by default ("holds:date").
pub fn reason_id(o: &V3Out) -> String {
    if !o.holds.any() {
        return why_id(o.why);
    }
    why_id(rule::Why::Moves(o.holds)).replacen("moves:", "holds:", 1)
}
