//! Card 319: may Keep bin this Look-alikes copy? The ONE rule, with no egui, so the server's
//! Keep-time check (`verify_keep`, server photos/lookalike_keep.rs) and the app's tick box
//! (`lookalikes::binnable`, app home/photos/lookalikes.rs) cannot drift apart (data reviews of
//! 2b-a1/2b-a2). Ownership, stars, albums, ratings and edits are checked by the server elsewhere
//! (Protect, `keep_reason`, at bin time); this rule is only what the page's answer said.

/// Why a copy is left where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The server put it in the stay bucket (starred, in an album, rated, edited, changed, close
    /// call, someone else's, still reading): never binned, whatever else is true.
    Stay,
    /// A separate photo taken a moment apart that the person did not tick.
    Moment,
    /// The best copy's own files while it is still the best.
    KeptByPage,
}

/// One copy as the page's answer described it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Copy<'a> {
    /// The server's bucket: `"keep" | "bin" | "stay"`; anything else (an older answer, Exact
    /// copies) adds no rule of its own.
    pub bucket: &'a str,
    /// A separate photo taken a moment apart.
    pub moment: bool,
    /// The person ticked it (a moment copy is binned only when named in `chosen`).
    pub chosen: bool,
    /// Another copy was made the best, so the old best's files may go.
    pub new_best: bool,
}

/// `Ok` when Keep may bin `c`; else why it stays. Order matters: the stay bucket comes before
/// the moment check, so a stay copy is never binned even when ticked.
pub fn may_bin(c: Copy<'_>) -> Result<(), Left> {
    if c.bucket == "stay" {
        return Err(Left::Stay);
    }
    if c.moment {
        return if c.chosen { Ok(()) } else { Err(Left::Moment) };
    }
    if c.bucket == "keep" && !c.new_best {
        return Err(Left::KeptByPage);
    }
    Ok(())
}

// ---- v3 (spec "## Spec v3 (2026-12-11)" rules 3-7). Not used by the live page yet: the server
// answer (S3), Keep (S4) and the app's ticks (S6a) switch over to it in later slices. The v2
// `may_bin` above stays exactly as it is until then.

/// Why a copy is a Hard keep (rule 6): never binned, even when ticked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hard {
    /// Another person's file.
    NotMine,
    /// "Shared with you".
    Shared,
    /// Still reading its details.
    Reading,
    /// Not compared yet: no final pair to any other column.
    NotCompared,
    /// Its sidecar could not be read (UNCHECKED).
    Unchecked,
    /// The kept file under a second name.
    SecondName,
}

/// Which of date taken, place (GPS) and camera details a copy has recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub date: bool,
    pub place: bool,
    pub camera: bool,
}

impl Details {
    /// What `self` has recorded that `best` has not (rule 4: "lacks", never "differs").
    pub fn adds_to(self, best: Details) -> Details {
        Details { date: self.date && !best.date, place: self.place && !best.place, camera: self.camera && !best.camera }
    }
    pub fn any(self) -> bool {
        self.date || self.place || self.camera
    }
}

/// What one column is by default (rule 3) before anyone ticks anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    Hard,
    Moment,
    Keep,
    Bin,
}

impl Bucket {
    /// The word the server's answer carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Bucket::Hard => "hard",
            Bucket::Moment => "moment",
            Bucket::Keep => "keep",
            Bucket::Bin => "bin",
        }
    }
    /// `None` for any word this build does not know (fails closed in `may_bin_v3`).
    pub fn parse(s: &str) -> Option<Bucket> {
        match s {
            "hard" => Some(Bucket::Hard),
            "moment" => Some(Bucket::Moment),
            "keep" => Some(Bucket::Keep),
            "bin" => Some(Bucket::Bin),
            _ => None,
        }
    }
}

/// The reason behind a default bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Hard(Hard),
    /// A separate photo taken a moment apart: kept unless ticked.
    Moment,
    /// Its version's best copy (a one-column version is its own best).
    Best,
    /// A lesser copy that records what the kept copy has not: binned by default, and those
    /// details move onto the kept copy on Keep ("its date moves to <kept>", rule 4 of 11 Dec).
    Moves(Details),
    /// A lesser copy that adds nothing: binned by default.
    Lesser,
    /// A lesser copy whose place can't move to the kept copy, in a folder shared with others
    /// (review r906 M1, lead decision 2026-12-12): kept by default, so its place is not lost.
    PlaceStays,
}

/// What `default_bucket` needs to know about one column.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    pub hard: Option<Hard>,
    pub moment: bool,
    /// It is its version's best copy.
    pub version_best: bool,
    /// What this copy has recorded.
    pub own: Details,
    /// What its version's best copy has recorded.
    pub best: Details,
}

/// Rules 3, 4 and 6: Hard first, then moment photos, then the version's best (kept); every other
/// copy is binned. Rule 4 as James decided it on 2026-12-11 21:21 (replacing "a copy that adds a
/// date, place or camera is kept"): a lesser copy recording what the best has not is binned too,
/// and those details move onto the kept copy on Keep (`Why::Moves`; rule 8's target, see
/// `lookalike_arrive`). People tags, stars, ratings, albums and shares move the same way.
pub fn default_bucket(f: Facts) -> (Bucket, Why) {
    if let Some(h) = f.hard {
        return (Bucket::Hard, Why::Hard(h));
    }
    if f.moment {
        return (Bucket::Moment, Why::Moment);
    }
    if f.version_best {
        return (Bucket::Keep, Why::Best);
    }
    let adds = f.own.adds_to(f.best);
    if adds.any() { (Bucket::Bin, Why::Moves(adds)) } else { (Bucket::Bin, Why::Lesser) }
}

/// Why a ticked copy is still not binned (v3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// A Hard keep.
    Hard,
    /// A moment photo not in `chosen`, or with no direct final moment pair.
    Moment,
    /// A default-keep copy not in `chosen`.
    DefaultKeep,
    /// A bucket word this build does not know: never binned.
    Unknown,
}

/// One copy the v3 Keep wants to bin, as the answer and the request describe it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask<'a> {
    /// The answer's default bucket word (`Bucket::as_str`).
    pub bucket: &'a str,
    /// Its file id is in the request's `chosen` (the person moved it away from its default).
    pub chosen: bool,
    /// A direct, final `moment` pair to the group exists (moment photos only).
    pub moment_pair: bool,
}

/// Rule 5-6 and 11: `Ok` when Keep may bin this copy. Unknown buckets fail closed.
pub fn may_bin_v3(a: Ask<'_>) -> Result<(), Hold> {
    match Bucket::parse(a.bucket) {
        None => Err(Hold::Unknown),
        Some(Bucket::Hard) => Err(Hold::Hard),
        Some(Bucket::Moment) => {
            if a.chosen && a.moment_pair {
                Ok(())
            } else {
                Err(Hold::Moment)
            }
        }
        Some(Bucket::Keep) => {
            if a.chosen {
                Ok(())
            } else {
                Err(Hold::DefaultKeep)
            }
        }
        Some(Bucket::Bin) => Ok(()),
    }
}

/// One file of a group for `keeps_one`.
#[derive(Clone, Copy, Debug)]
pub struct Held<'a> {
    pub id: &'a str,
    /// In the caller's own space (not another person's, not "Shared with you").
    pub mine: bool,
}

/// Rule 7: after binning `bin`, at least one of the caller's OWN files stays. Another person's
/// file never counts (it can vanish when they delete it). Pass the files that will really be
/// binned (after `may_bin_v3`); the app greys the last kept box and the server refuses (409)
/// with this same function.
pub fn keeps_one(files: &[Held<'_>], bin: &std::collections::HashSet<&str>) -> bool {
    files.iter().any(|f| f.mine && !bin.contains(f.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bucket_and_flag() {
        let c = |bucket, moment, chosen, new_best| Copy { bucket, moment, chosen, new_best };
        // (copy, answer)
        let table = [
            (c("stay", false, false, false), Err(Left::Stay)),
            (c("stay", true, true, true), Err(Left::Stay)),
            (c("stay", false, true, true), Err(Left::Stay)),
            (c("keep", true, false, false), Err(Left::Moment)),
            (c("bin", true, false, false), Err(Left::Moment)),
            (c("keep", true, true, false), Ok(())),
            (c("keep", false, true, false), Err(Left::KeptByPage)),
            (c("keep", false, false, true), Ok(())),
            (c("bin", false, false, false), Ok(())),
            (c("", false, false, false), Ok(())),
        ];
        for (copy, want) in table {
            assert_eq!(may_bin(copy), want, "{copy:?}");
        }
    }

    #[test]
    fn lookalike_v3_may_bin_buckets() {
        let a = |bucket, chosen, moment_pair| Ask { bucket, chosen, moment_pair };
        let table = [
            (a("hard", true, true), Err(Hold::Hard)),
            (a("hard", false, false), Err(Hold::Hard)),
            (a("moment", false, true), Err(Hold::Moment)),
            (a("moment", true, false), Err(Hold::Moment)),
            (a("moment", true, true), Ok(())),
            (a("keep", false, false), Err(Hold::DefaultKeep)),
            (a("keep", true, false), Ok(())),
            (a("bin", false, false), Ok(())),
            (a("bin", true, false), Ok(())),
            (a("", true, true), Err(Hold::Unknown)),
            (a("stay", true, true), Err(Hold::Unknown)),
            (a("Keep", true, true), Err(Hold::Unknown)),
        ];
        for (ask, want) in table {
            assert_eq!(may_bin_v3(ask), want, "{ask:?}");
        }
        for b in [Bucket::Hard, Bucket::Moment, Bucket::Keep, Bucket::Bin] {
            assert_eq!(Bucket::parse(b.as_str()), Some(b));
        }
    }

    #[test]
    fn lookalike_v3_keeps_one_counts_only_my_files() {
        use std::collections::HashSet;
        let files = [Held { id: "a", mine: true }, Held { id: "b", mine: true }, Held { id: "ben", mine: false }];
        let set = |ids: &[&'static str]| ids.iter().copied().collect::<HashSet<&str>>();
        assert!(keeps_one(&files, &set(&["a"])));
        assert!(keeps_one(&files, &set(&[])));
        // All of mine binned: Ben's file does not count, so refused.
        assert!(!keeps_one(&files, &set(&["a", "b"])), "only Ben's file left");
        assert!(!keeps_one(&files, &set(&["a", "b", "ben"])), "all binned");
        // A group of Ben's files only never "keeps one" of mine.
        assert!(!keeps_one(&[Held { id: "ben", mine: false }], &set(&[])));
    }

    #[test]
    fn lookalike_v3_james_group_defaults() {
        use crate::lookalike_versions::{Col, Edge, Pair, versions};
        // James's group: A date+camera, B date+camera, C none, D none. A~B saved, C~D saved,
        // A~C colours changed. Rank A, B, C, D.
        let col = |key, rank| Col { key, rank, moment: false, alone: false };
        let cols = [col("A", 0), col("B", 1), col("C", 2), col("D", 3)];
        let e = |a, b, pair| Edge { a, b, pair, done: true };
        let edges = [e("A", "B", Pair::Saved), e("C", "D", Pair::Saved), e("A", "C", Pair::Colours), e("A", "D", Pair::Colours)];
        let dc = Details { date: true, place: false, camera: true };
        let none = Details::default();
        let own = [dc, dc, none, none];
        let mut got = [None; 4];
        for v in versions(&cols, &edges) {
            for &m in &v.members {
                let f = Facts { version_best: m == v.best, own: own[m], best: own[v.best], ..Facts::default() };
                got[m] = Some(default_bucket(f));
            }
        }
        assert_eq!(
            got,
            [Some((Bucket::Keep, Why::Best)), Some((Bucket::Bin, Why::Lesser)), Some((Bucket::Keep, Why::Best)), Some((Bucket::Bin, Why::Lesser)),]
        );
    }

    #[test]
    fn lookalike_v3_default_bucket_rules() {
        let d = |date, place, camera| Details { date, place, camera };
        let lesser = |own, best| Facts { own, best, ..Facts::default() };
        // A different date is not "lacking": binned.
        assert_eq!(default_bucket(lesser(d(true, false, false), d(true, false, false))), (Bucket::Bin, Why::Lesser));
        // Rule 4 (James 2026-12-11 21:21): the best has no date: binned, its date moves to the kept copy.
        assert_eq!(default_bucket(lesser(d(true, false, false), d(false, true, true))), (Bucket::Bin, Why::Moves(d(true, false, false))));
        assert_eq!(default_bucket(lesser(d(true, true, true), d(false, false, true))), (Bucket::Bin, Why::Moves(d(true, true, false))));
        // The best records more than the copy: binned.
        assert_eq!(default_bucket(lesser(d(false, false, false), d(true, true, true))), (Bucket::Bin, Why::Lesser));
        // A version's best is kept even when it records nothing.
        let best = Facts { version_best: true, ..Facts::default() };
        assert_eq!(default_bucket(best), (Bucket::Keep, Why::Best));
        // Moment photos are kept, never ticked by default.
        let m = Facts { moment: true, own: d(true, true, true), ..Facts::default() };
        assert_eq!(default_bucket(m), (Bucket::Moment, Why::Moment));
        // Hard wins over everything, even a version's best or a moment photo.
        for h in [Hard::NotMine, Hard::Shared, Hard::Reading, Hard::NotCompared, Hard::Unchecked, Hard::SecondName] {
            let f = Facts { hard: Some(h), moment: true, version_best: true, ..Facts::default() };
            assert_eq!(default_bucket(f), (Bucket::Hard, Why::Hard(h)));
        }
    }
}
