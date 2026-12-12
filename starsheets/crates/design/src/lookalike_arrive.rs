//! Card 319 v3 S5b: what arrives on each kept copy when Keep runs (spec rule 8), pure, so the
//! server's answer and the app's ticks work it out with the same code. Rule 4 (James 2026-12-11
//! 21:21) bins a lesser copy whose date, place or camera the kept copy lacks; those details
//! move onto the copy kept instead, and the page shows them arriving ("from <name>").
//!
//! Review r906 (M1, M2, L1, L2): Keep (`keep_moves::run`) decides with these same functions, so
//! the page's default, its `arriving` list and what Keep moves cannot differ:
//! - a column receives on its *receiver*, its first file that is mine (own space AND may edit,
//!   [`receiver`]); `has` is that file's own details, never another row of the stack;
//! - a place never moves onto a receiver whose folder is shared with others (the PLACE_SHARED
//!   privacy guard): the copy holding it stays ([`stays`]), by default too (lead decision
//!   2026-12-12: binning it would lose the place);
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
    /// Its receiver's folder is shared with other people: a place never moves onto it.
    pub place_private: bool,
    /// The moment photo itself: a different picture, it moves nothing and receives nothing (rule
    /// 8). Review r906 L5 (lead 2026-12-12): only the photo whose every link in the group is a
    /// moment link; two copies linked as the same picture still move details between them even
    /// when one of them also has a moment link.
    pub moment: bool,
}

/// The reason a copy stays by default because of the place privacy guard.
pub const PLACE_PRIVATE: &str = "its place can't move to a shared folder";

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

/// The privacy guard (M1): binned column `c` stays because it has a place, and its target's
/// receiver has none and is in a folder shared with others. It then gives nothing at all.
pub fn stays(cols: &[Col], c: usize, bin: &[bool]) -> bool {
    let Some(col) = cols.get(c) else { return false };
    if col.moment || !bin.get(c).copied().unwrap_or(false) || !col.details.place {
        return false;
    }
    target(cols, c, bin).is_some_and(|t| cols[t].place_private && !cols[t].has.place)
}

/// The page's default ticks with the privacy guard applied: every column that would stay is
/// unticked (kept), again until none would (unticking one can change another's target). Returns
/// the columns it unticked; `bin` is left as the ticks Keep will get.
pub fn settle(cols: &[Col], bin: &mut [bool]) -> Vec<usize> {
    let mut kept = Vec::new();
    loop {
        let now: Vec<usize> = (0..cols.len()).filter(|&c| stays(cols, c, bin)).collect();
        if now.is_empty() {
            return kept;
        }
        for c in now {
            bin[c] = false;
            kept.push(c);
        }
    }
}

/// For every column, the details that would arrive on it from the binned columns (rule 8: only
/// what its receiver has not recorded, each from the highest-ranked binned column that has it),
/// in field order. A binned column receives nothing; a moment column and one that [`stays`]
/// give nothing.
pub fn arriving(cols: &[Col], bin: &[bool]) -> Vec<Vec<Arrival>> {
    let mut out: Vec<Vec<Arrival>> = vec![Vec::new(); cols.len()];
    // Best-ranked binned column first, so the first that has a field gives it.
    for c in (0..cols.len()).filter(|&c| bin.get(c).copied().unwrap_or(false)) {
        if stays(cols, c, bin) {
            continue;
        }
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

    /// Review r906 M1: a place never moves onto a receiver in a shared folder; the copy holding
    /// it stays and gives nothing (not even its date); with it kept by default (settle), the next
    /// binned copy gives the date, and `arriving` names it.
    #[test]
    fn lookalike_arrive_a_place_stays_out_of_a_shared_folder() {
        let shared = Col { place_private: true, ..col(0, 0, true, d(false, false, false)) };
        let cols = [shared, col(0, 0, true, d(true, true, false)), col(0, 0, true, d(true, false, true))];
        let mut bin = vec![false, true, true];
        assert!(stays(&cols, 1, &bin) && !stays(&cols, 2, &bin));
        let arr = arriving(&cols, &bin);
        assert_eq!(arr[0], vec![Arrival { field: Field::Date, from: 2 }, Arrival { field: Field::Camera, from: 2 }], "{arr:?}");
        assert_eq!(settle(&cols, &mut bin), vec![1]);
        assert_eq!(bin, vec![false, false, true]);
        assert_eq!(arriving(&cols, &bin), arr, "the same arrivals with the place copy kept");
        // Not shared, or the receiver has a place already: it moves as usual.
        let open = [col(0, 0, true, d(false, false, false)), cols[1]];
        assert!(!stays(&open, 1, &[false, true]));
        let placed = [Col { place_private: true, ..col(0, 0, true, d(false, true, false)) }, cols[1]];
        assert!(!stays(&placed, 1, &[false, true]));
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
