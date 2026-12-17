//! Card 319 v3 S5b: what arrives on each kept copy when Keep runs (spec rule 8), pure, so the
//! server's answer and the app's ticks work it out with the same code. Rule 4 (James 2026-12-11
//! 21:21) bins a lesser copy whose date, place or camera the kept copy lacks; those details
//! move onto the copy kept instead, and the page shows them arriving ("from <name>").
//!
//! Review r906 (M1, M2, L1, L2): Keep (`keep_moves::run`) decides with these same functions, so
//! the page's default, its `arriving` list and what Keep moves cannot differ:
//! - a column receives on its *receiver*, its first file that is mine (own space AND may edit,
//!   [`receiver`]); `has` is that file's own details, never another row of the stack;
//! - the place moves like the date and camera, also onto a receiver in a folder shared with other
//!   people (James 2026-12-12: "Copy the location.");
//! - a moment photo (a different picture) never gives and never receives (rule 8).

use crate::lookalike_rule::Details;

/// One of the details a lesser copy can carry over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Date,
    Place,
    Camera,
}

impl Field {
    pub const ALL: [Field; 3] = [Field::Date, Field::Place, Field::Camera];
    /// The answer's word.
    pub fn id(self) -> &'static str {
        match self {
            Field::Date => "date",
            Field::Place => "place",
            Field::Camera => "camera",
        }
    }
    pub fn parse(s: &str) -> Option<Field> {
        Field::ALL.into_iter().find(|f| f.id() == s)
    }
    /// The copy has this detail recorded.
    pub fn of(self, d: Details) -> bool {
        match self {
            Field::Date => d.date,
            Field::Place => d.place,
            Field::Camera => d.camera,
        }
    }
}

/// One column of a group, in the answer's order (best-ranked first, as rule 8 reads it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Col {
    pub version: usize,
    /// The column index of its version's best copy.
    pub version_best: usize,
    /// It may receive details: it has a receiver (see [`receiver`]).
    pub mine: bool,
    /// What it gives when binned: recorded on any of its files.
    pub details: Details,
    /// What its receiver file itself has recorded (what it lacks when kept).
    pub has: Details,
    /// The moment photo itself: a different picture, it moves nothing and receives nothing (rule
    /// 8). Review r906 L5 (lead 2026-12-12): only the photo whose every link in the group is a
    /// moment link; two copies linked as the same picture still move details between them even
    /// when one of them also has a moment link.
    pub moment: bool,
}

/// One file as [`receiver`] reads it (review r906 L1 + M3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// In my own space.
    pub own: bool,
    /// I may edit it.
    pub may_edit: bool,
    /// Its folder takes a write (not read-only storage, the server may write there) and its
    /// sidecar can be read: Keep can really add details to it.
    pub writable: bool,
}

/// The one definition of a receiver (review r906 L1 + M3), used by the page and by Keep: a file
/// in my own space that I may edit, whose folder takes a write and whose sidecar reads. A
/// column's receiver is its first such file, in the column's file order; a column without one
/// never receives, so the next eligible kept column does (rule 8 order, [`target`]).
pub fn receiver(files: impl IntoIterator<Item = Can>) -> Option<usize> {
    files.into_iter().position(|c| c.own && c.may_edit && c.writable)
}

/// One detail arriving on a kept column, and the binned column it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub field: Field,
    pub from: usize,
}

/// Rule 8's target for binned column `c` under the ticks `bin` (true = binned): its version's
/// best if kept and mine; else the highest-ranked kept column of mine in that version; else the
/// group's highest-ranked kept column of mine. None: nothing of mine is kept (rule 7 refuses).
pub fn target(cols: &[Col], c: usize, bin: &[bool]) -> Option<usize> {
    // A column missing from `bin` counts as binned: never a target the page did not tick as kept.
    // A moment column is never a target, and never has one (it moves nothing).
    let kept = |k: usize| cols[k].mine && !cols[k].moment && !bin.get(k).copied().unwrap_or(true);
    let col = cols.get(c).filter(|c| !c.moment)?;
    if col.version_best < cols.len() && kept(col.version_best) {
        return Some(col.version_best);
    }
    (0..cols.len()).find(|&k| cols[k].version == col.version && kept(k)).or_else(|| (0..cols.len()).find(|&k| kept(k)))
}

/// For every column, the details that would arrive on it from the binned columns (rule 8: only
/// what its receiver has not recorded, each from the highest-ranked binned column that has it),
/// in field order. A binned column receives nothing; a moment column gives nothing.
pub fn arriving(cols: &[Col], bin: &[bool]) -> Vec<Vec<Arrival>> {
    let mut out: Vec<Vec<Arrival>> = vec![Vec::new(); cols.len()];
    // Best-ranked binned column first, so the first that has a field gives it.
    for c in (0..cols.len()).filter(|&c| bin.get(c).copied().unwrap_or(false)) {
        let Some(t) = target(cols, c, bin) else { continue };
        for f in Field::ALL {
            if f.of(cols[c].details) && !f.of(cols[t].has) && !out[t].iter().any(|a| a.field == f) {
                out[t].push(Arrival { field: f, from: c });
            }
        }
    }
    for a in &mut out {
        a.sort_by_key(|x| x.field);
    }
    out
}

/// What of column `c` arrives somewhere (its reason "its date moves to <kept>"), and where.
pub fn moves_from(arr: &[Vec<Arrival>], c: usize) -> (Details, Option<usize>) {
    let mut d = Details::default();
    let mut to = None;
    for (t, list) in arr.iter().enumerate() {
        for a in list.iter().filter(|a| a.from == c) {
            match a.field {
                Field::Date => d.date = true,
                Field::Place => d.place = true,
                Field::Camera => d.camera = true,
            }
            to = Some(t);
        }
    }
    (d, to)
}

// ---- Card 368 S3b: the giver rule of Look-alikes v3 (James's answers of 17 Dec), pure and not
// yet used by anything that writes: `arriving` above stays Keep's rule until S4a.

/// What one file has recorded: the values themselves, not only yes or no.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vals {
    /// The taken date as the details store it (`YYYY-MM-DDTHH:MM:SS[+HH:MM]`).
    pub taken: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f64>,
    pub make: Option<String>,
    pub model: Option<String>,
}

impl Vals {
    /// "Any part recorded" counts as has (spec S9): half a place, or a make without a model, is
    /// a value of the file's own and is never filled or replaced.
    pub fn has(&self, f: Field) -> bool {
        match f {
            Field::Date => self.taken.is_some(),
            Field::Place => self.lat.is_some() || self.lon.is_some() || self.alt.is_some(),
            Field::Camera => self.make.is_some() || self.model.is_some(),
        }
    }
    pub fn flags(&self) -> Details {
        Details { date: self.has(Field::Date), place: self.has(Field::Place), camera: self.has(Field::Camera) }
    }
}

/// One file of a column (a column is a stack of identical files).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    /// Its path: the last tie-break, so the order the files arrive in never decides.
    pub path: String,
    pub can: Can,
    /// I may send it to the Bin.
    pub may_bin: bool,
    /// Its disk entry; `None` = not known. Two names of one disk entry are one file: the second
    /// name is never binned, and neither is a file whose entry is not known.
    pub entry: Option<u64>,
    /// Starred or in an album.
    pub marked: bool,
    /// In a sorted folder (the best-copy "Folder" check).
    pub sorted: bool,
    /// The file's own time; smaller is older.
    pub time: i64,
    pub vals: Vals,
}

/// One column of a group as [`arriving_all`] reads it, in the answer's order (best-ranked first).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColAll {
    pub version: usize,
    /// The column index of its version's best copy.
    pub version_best: usize,
    /// The moment photo itself ([`Col::moment`]).
    pub moment: bool,
    /// Still being read: what it records is not known yet, so it gives nothing, receives nothing
    /// and none of its files goes to the Bin.
    pub unread: bool,
    /// Its date was typed by the person: never replaced (E30).
    pub typed: bool,
    pub files: Vec<File>,
}

impl ColAll {
    /// The same column as [`arriving`] reads it.
    pub fn as_col(&self) -> Col {
        Col { version: self.version, version_best: self.version_best, moment: self.moment, ..Col::default() }
    }
}

/// One detail arriving on a kept column: from which column, and which file of its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Give {
    pub field: Field,
    pub from: usize,
    pub file: usize,
}

/// What Keep would do with the details and the identical files, per column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// A kept column's one file ([`stack_keeper`]): the file that stays and the only one written.
    pub keeper: Vec<Option<usize>>,
    /// A kept column's other identical files of mine: they go to the Bin (P13).
    pub stack_bin: Vec<Vec<usize>>,
    /// Missing details that arrive on a kept column's one file (P5, value chosen by P5a).
    pub added: Vec<Vec<Give>>,
    /// The earlier date that replaces a kept column's later one (P14).
    pub replaced: Vec<Option<Give>>,
}

/// One detail of a column on its way to a kept column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub to: usize,
    pub field: Field,
    /// It replaces the kept copy's later date (P14) instead of filling a gap.
    pub replace: bool,
}

/// E29: a date that may be copied. `now` is the present time in the same form, in UTC.
pub fn usable_date(s: &str, now: &str) -> bool {
    let _ = (s, now);
    false
}

/// P13: the one file a kept stack keeps.
pub fn stack_keeper(files: &[File]) -> Option<usize> {
    let _ = files;
    None
}

/// P5, P5a, P13 and P14 for one group under the ticks `bin` (true = binned).
pub fn arriving_all(cols: &[ColAll], bin: &[bool], now: &str) -> Plan {
    let _ = (bin, now);
    let n = cols.len();
    Plan { keeper: vec![None; n], stack_bin: vec![Vec::new(); n], added: vec![Vec::new(); n], replaced: vec![None; n] }
}

/// P12: per column, what it holds that goes to the Bin with it and reaches no kept copy of mine.
pub fn lost_with_bin(cols: &[ColAll], bin: &[bool], now: &str) -> Vec<Details> {
    let _ = (bin, now);
    vec![Details::default(); cols.len()]
}

/// Everything of column `c` that arrives somewhere under `plan`.
pub fn moves_from_all(plan: &Plan, c: usize) -> Vec<Move> {
    let _ = (plan, c);
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(date: bool, place: bool, camera: bool) -> Details {
        Details { date, place, camera }
    }
    fn col(version: usize, version_best: usize, mine: bool, details: Details) -> Col {
        Col { version, version_best, mine, details, has: details, ..Col::default() }
    }

    /// Rule 8 target order: version best if kept and mine; else the version's first kept of
    /// mine; else the group's first kept of mine; else none.
    #[test]
    fn lookalike_arrive_target_follows_rule_8_order() {
        let none = Details::default();
        // Version 0 = columns 0, 1, 2 (best 0); version 1 = columns 3, 4 (best 3).
        let cols = [col(0, 0, true, none), col(0, 0, true, none), col(0, 0, true, none), col(1, 3, true, none), col(1, 3, true, none)];
        assert_eq!(target(&cols, 2, &[false, false, true, false, false]), Some(0), "its version's best");
        assert_eq!(target(&cols, 2, &[true, false, true, false, false]), Some(1), "best binned: the version's next kept");
        assert_eq!(target(&cols, 2, &[true, true, true, false, false]), Some(3), "whole version binned: the group's first kept");
        assert_eq!(target(&cols, 4, &[false, false, false, true, true]), Some(0), "the group's first kept, best-ranked");
        assert_eq!(target(&cols, 2, &[true; 5]), None, "nothing kept");
        // Another person's best is never a target: the next kept copy of mine in the version.
        let cols = [col(0, 0, false, none), col(0, 0, true, none), col(0, 0, true, none)];
        assert_eq!(target(&cols, 2, &[false, false, true]), Some(1));
        let cols = [col(0, 0, false, none), col(0, 0, true, none)];
        assert_eq!(target(&cols, 1, &[false, true]), None, "only another person's copy is kept");
    }

    /// Each missing field arrives from the highest-ranked binned column that has it; a field the
    /// kept copy has (any value) never arrives; binned columns receive nothing.
    #[test]
    fn lookalike_arrive_lists_what_arrives_and_from_whom() {
        let cols = [col(0, 0, true, d(false, false, true)), col(0, 0, true, d(true, false, false)), col(0, 0, true, d(true, true, true))];
        let arr = arriving(&cols, &[false, true, true]);
        assert_eq!(arr[0], vec![Arrival { field: Field::Date, from: 1 }, Arrival { field: Field::Place, from: 2 }]);
        assert!(arr[1].is_empty() && arr[2].is_empty(), "{arr:?}");
        assert_eq!(moves_from(&arr, 1), (d(true, false, false), Some(0)));
        assert_eq!(moves_from(&arr, 2), (d(false, true, false), Some(0)), "its date is not the one that moves");
        // Ticks change (the app recomputes): column 1 unticked, so the date now comes from 2.
        let arr = arriving(&cols, &[false, false, true]);
        assert_eq!(arr[0], vec![Arrival { field: Field::Date, from: 2 }, Arrival { field: Field::Place, from: 2 }]);
        assert!(arr[1].is_empty(), "a kept lesser copy receives nothing while the best is kept: {arr:?}");
        // The best binned: everything arrives on the next kept column of its version.
        let arr = arriving(&cols, &[true, false, true]);
        assert_eq!(arr[1], vec![Arrival { field: Field::Place, from: 2 }, Arrival { field: Field::Camera, from: 0 }]);
        assert_eq!(moves_from(&arr, 0), (d(false, false, true), Some(1)));
        assert_eq!(moves_from(&arr, 1), (Details::default(), None), "a kept column moves nothing");
    }

    /// James 2026-12-12 ("Copy the location."): a place arrives on the kept copy like any other
    /// detail; where the kept copy's folder is shared plays no part (the page has no such input).
    #[test]
    fn lookalike_arrive_a_place_moves_like_any_detail() {
        let cols = [col(0, 0, true, d(false, false, false)), col(0, 0, true, d(true, true, false)), col(0, 0, true, d(true, false, true))];
        let arr = arriving(&cols, &[false, true, true]);
        assert_eq!(
            arr[0],
            vec![Arrival { field: Field::Date, from: 1 }, Arrival { field: Field::Place, from: 1 }, Arrival { field: Field::Camera, from: 2 }],
            "{arr:?}"
        );
        // The receiver has a place already: only the date arrives.
        let placed = [col(0, 0, true, d(false, true, false)), cols[1]];
        assert_eq!(arriving(&placed, &[false, true])[0], vec![Arrival { field: Field::Date, from: 1 }]);
    }

    /// Review r906 M2: a moment column gives nothing and is never a target, even ranked first.
    #[test]
    fn lookalike_arrive_a_moment_photo_moves_nothing() {
        let moment = Col { moment: true, ..col(0, 0, true, d(true, true, true)) };
        let cols = [moment, col(1, 1, true, d(false, false, false)), col(1, 1, true, d(true, false, false))];
        // The moment photo ticked: nothing arrives anywhere.
        assert!(arriving(&cols, &[true, false, false]).iter().all(Vec::is_empty));
        assert_eq!(target(&cols, 0, &[true, false, false]), None);
        // Its whole version binned: the moment photo (ranked first, kept) is not a target.
        assert_eq!(target(&cols, 2, &[false, true, true]), None);
        assert!(arriving(&cols, &[false, true, true]).iter().all(Vec::is_empty));
        assert_eq!(target(&cols, 2, &[false, false, true]), Some(1));
    }

    /// Review r906 L1 + L2: the receiver is the first file that is mine AND editable; `has` is
    /// that file's own details, so a stack whose other row has a date still receives one.
    #[test]
    fn lookalike_arrive_receiver_and_its_own_details() {
        let can = |own, may_edit, writable| Can { own, may_edit, writable };
        assert_eq!(receiver([can(true, false, true), can(false, true, true), can(true, true, true), can(true, true, true)]), Some(2));
        assert_eq!(receiver([can(true, false, true), can(false, true, true)]), None, "view-only own, or another person's editable");
        // M3: an editable file of mine whose folder can't be written (read-only storage) or whose
        // sidecar can't be read is never the receiver: the next file that can is.
        assert_eq!(receiver([can(true, true, false), can(true, true, true)]), Some(1));
        assert_eq!(receiver([can(true, true, false)]), None);
        // Column 0's stack has a date on another row (details), not on its receiver (has).
        let stack = Col { has: d(false, false, false), ..col(0, 0, true, d(true, false, false)) };
        let arr = arriving(&[stack, col(0, 0, true, d(true, false, false))], &[false, true]);
        assert_eq!(arr[0], vec![Arrival { field: Field::Date, from: 1 }]);
    }
}
