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
use crate::taken::{decimals, earlier, moment, same_moment};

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
    /// "Any part recorded" (spec S9): a make without a model is a value of the file's own and
    /// is never filled or replaced. For a place the giver rule asks [`Vals::placed`] instead.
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
    /// A whole place: both halves. What a giver needs, and (lead, 18 Dec) what a kept file
    /// needs to count as having a place: half a place is no place and is filled.
    pub fn placed(&self) -> bool {
        self.lat.is_some() && self.lon.is_some()
    }
    /// What a kept file has of its own, as the giver rule and Keep's page check read it: a
    /// date, a WHOLE place, any part of a camera.
    pub fn holds(&self) -> Details {
        Details { date: self.has(Field::Date), place: self.placed(), camera: self.has(Field::Camera) }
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
    /// The columns this one carries a "Not duplicates" mark with (card 368 S12-B data review:
    /// no kept copy gives its date across a mark, directly or through the versions they head).
    pub apart: Vec<usize>,
}

impl ColAll {
    /// The same column as [`arriving`] reads it.
    pub fn as_col(&self) -> Col {
        let recv = stack_keeper(&self.files).filter(|&k| takes(&self.files[k]));
        let any = |f: Field| self.files.iter().any(|x| x.vals.has(f));
        Col {
            version: self.version,
            version_best: self.version_best,
            mine: recv.is_some(),
            details: Details { date: any(Field::Date), place: any(Field::Place), camera: any(Field::Camera) },
            has: recv.map(|k| self.files[k].vals.flags()).unwrap_or_default(),
            moment: self.moment,
        }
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

/// The dates a camera writes when its clock was never set (E29).
const UNSET_CLOCKS: [&str; 3] = ["1970-01-01T00:00:00", "1980-01-01T00:00:00", "2000-01-01T00:00:00"];

/// The furthest a place's clock runs ahead of UTC (14 hours), in seconds.
const ZONE_MAX: i64 = 14 * 3600;

/// E29: a date that may be copied: it reads, it is not a camera's never-set clock (or year 0)
/// and it is not in the future. `now` is the present time in the same form, in UTC. A date
/// with a zone is in the future when its moment is after now; a date without a zone may have
/// been written anywhere, so it is in the future only later than now + 14 hours (lead, 17 Dec).
/// When `now` does not read, no date is usable.
pub fn usable_date(s: &str, now: &str) -> bool {
    let (Some((local, zone)), Some((at, _))) = (moment(s), moment(now)) else { return false };
    let unset = s.starts_with("0000") || UNSET_CLOCKS.iter().any(|u| s.starts_with(u));
    let future = match zone {
        Some(z) => local - z > at,
        None => local > at + ZONE_MAX,
    };
    !unset && !future
}

/// The date a kept file has of its own (lead, 17 Dec): one the person typed, whatever it looks
/// like, or one that is usable ([`usable_date`]). A never-set clock, a date in the future and
/// text that does not read are no date: the file counts as lacking one, so it is filled and
/// keeps nobody else's date safe.
fn own_date<'a>(f: &'a File, typed: bool, now: &str) -> Option<&'a str> {
    f.vals.taken.as_deref().filter(|d| typed || usable_date(d, now))
}

/// The date was written with a zone.
fn zoned(d: &str) -> bool {
    moment(d).is_some_and(|m| m.1.is_some())
}

/// The file can take details: the one definition, [`receiver`].
fn takes(f: &File) -> bool {
    receiver([f.can]) == Some(0)
}

/// The file really goes when its column, or its stack, sends it to the Bin: mine, and I may.
fn goes(f: &File) -> bool {
    f.can.own && f.may_bin
}

/// P13: file `i` of `files` goes when the stack keeps file `one`: both disk entries known, and no
/// other file of the stack is the same entry (E25: two names of one entry never go, also when
/// neither is the one file: binning both would take the picture away).
fn leaves_stack(files: &[File], i: usize, one: usize) -> bool {
    let f = &files[i];
    goes(f) && f.entry.is_some() && files[one].entry.is_some() && files.iter().enumerate().all(|(j, x)| j == i || x.entry != f.entry)
}

/// How exact a place is, as the merge ranks places: a height recorded first, then the decimal
/// places it was written with.
fn place_score(v: &Vals) -> (bool, usize) {
    (v.alt.is_some(), decimals(v.lat.unwrap_or(0.0)) + decimals(v.lon.unwrap_or(0.0)))
}

/// Both dates are written on the same calendar day.
fn same_day(a: &str, b: &str) -> bool {
    a.get(..10) == b.get(..10)
}

/// The first of `list` (given in tie order) that no later one beats.
fn pick<T: Copy>(list: impl Iterator<Item = T>, better: impl Fn(T, T) -> bool) -> Option<T> {
    list.reduce(|best, x| if better(x, best) { x } else { best })
}

/// P13: the one file a kept stack keeps, and the only one written. Only a file in my own space;
/// the first difference decides: (1) it can take details, (2) starred or in an album, (3) in a
/// sorted folder, (4) the oldest, (5) the first by path. No file of mine: none.
pub fn stack_keeper(files: &[File]) -> Option<usize> {
    let his = |f: &File| f.can.own;
    let key = |i: usize| {
        let f = &files[i];
        let cannot = !takes(f);
        (cannot, !f.marked, !f.sorted, f.time, &f.path)
    };
    (0..files.len()).filter(|&i| his(&files[i])).min_by(|&a, &b| key(a).cmp(&key(b)))
}

/// P5, P5a, P13 and P14 for one group under the ticks `bin` (true = binned), pure: the page and
/// Keep are to work it out with this same code. Per kept column: its one file, its other
/// identical files that go, the missing details that arrive on the one file and the earlier
/// date that replaces its later one.
///
/// - **Who receives:** a kept column's one file, when it can take details. Never someone else's
///   file, a column still being read, or a column the ticks do not cover.
/// - **Who gives a missing detail (P5):** any file of the group, kept or binned, mine or not,
///   and the other files of the receiver's own stack. Never a column still being read; a moment
///   photo neither gives to nor gets from another column.
/// - **Which value (P5a):** the earliest usable date ([`usable_date`]; at the same moment a date
///   with a zone beats one without); the most exact place (a place needs both halves to be
///   given); a camera with make and model before a make or model alone, and within each the
///   camera of the copy the date came from, else the best-ranked copy's. A tie: my own file
///   first, then the best-ranked column, then the path.
/// - **Has:** any part of a camera recorded ([`Vals::has`]): never filled. A place counts only
///   whole ([`Vals::placed`]; lead, 18 Dec): half a place is filled by a whole one, and
///   whoever writes must write over the half. The date is an exception too (lead,
///   17 Dec): a kept file's own date that is a never-set clock, in the future or unreadable is
///   no date (`own_date`): it is filled (in `added`, never `replaced`), so whoever writes must
///   write over it. A date the person typed always counts and is never touched.
/// - **Replace (P14):** only the date, only from a file that really goes to the Bin or from a
///   kept copy of mine of ANOTHER version with no "Not duplicates" mark between them
///   ([`kept_giver`]; card 368 S12-B: one earliest date for every version's kept copy), only when it is usable, earlier, not on the same written day, and the kept date was
///   not typed.
pub fn arriving_all(cols: &[ColAll], bin: &[bool], now: &str) -> Plan {
    let mut keeper = Vec::with_capacity(cols.len());
    let mut stack_bin: Vec<Vec<usize>> = Vec::with_capacity(cols.len());
    for (c, col) in cols.iter().enumerate() {
        let one = if bin.get(c) == Some(&false) && !col.unread { stack_keeper(&col.files) } else { None };
        stack_bin.push(one.map_or_else(Vec::new, |k| (0..col.files.len()).filter(|&i| i != k && leaves_stack(&col.files, i, k)).collect()));
        keeper.push(one);
    }
    let at = |(c, i): (usize, usize)| &cols[c].files[i];
    let gives = |c: usize| bin.get(c).is_some() && !cols[c].unread;
    // Every file that may give, in tie order.
    let mut all: Vec<(usize, usize)> = (0..cols.len()).filter(|&c| gives(c)).flat_map(|c| (0..cols[c].files.len()).map(move |i| (c, i))).collect();
    all.sort_by(|&a, &b| (!at(a).can.own, a.0, &at(a).path).cmp(&(!at(b).can.own, b.0, &at(b).path)));
    let going = |(c, i): (usize, usize)| if bin.get(c) == Some(&true) { !cols[c].unread && goes(at((c, i))) } else { stack_bin[c].contains(&i) };
    let dated = |s: (usize, usize)| at(s).vals.taken.as_deref().filter(|d| usable_date(d, now));
    // Earlier wins; at the same moment a date with a zone beats one without (the merge's rule).
    let sooner = |a: (usize, usize), b: (usize, usize)| {
        let zone_wins = |x: &str, y: &str| same_moment(x, y) && zoned(x) && !zoned(y);
        matches!((dated(a), dated(b)), (Some(x), Some(y)) if earlier(x, y) || zone_wins(x, y))
    };
    let finer = |a: (usize, usize), b: (usize, usize)| place_score(&at(a).vals) > place_score(&at(b).vals);
    let placed = |s: (usize, usize)| at(s).vals.placed();
    let cam = |s: (usize, usize)| at(s).vals.has(Field::Camera);
    // A whole camera: make and model.
    let whole = |s: (usize, usize)| at(s).vals.make.is_some() && at(s).vals.model.is_some();
    let give = |field: Field, s: Option<(usize, usize)>| s.map(|(from, file)| Give { field, from, file });
    let mut added = vec![Vec::new(); cols.len()];
    let mut replaced = vec![None; cols.len()];
    for (t, col) in cols.iter().enumerate() {
        let Some(k) = keeper[t] else { continue };
        let me = &col.files[k];
        if !takes(me) {
            continue;
        }
        let typed = col.typed;
        let srcs: Vec<(usize, usize)> =
            all.iter().copied().filter(|&(c, i)| (c, i) != (t, k) && (c == t || !(col.moment || cols[c].moment))).collect();
        let mine = own_date(me, typed, now);
        let lacks = |f: Field| match f {
            Field::Date => mine.is_none(),
            Field::Place => !me.vals.placed(),
            Field::Camera => !me.vals.has(f),
        };
        let date_from = if lacks(Field::Date) { pick(srcs.iter().copied().filter(|&s| dated(s).is_some()), sooner) } else { None };
        let place_from = if lacks(Field::Place) { pick(srcs.iter().copied().filter(|&s| placed(s)), finer) } else { None };
        // Card 368 S12-B (James 19 Dec, "Date taken only"): a kept copy of ANOTHER version gives
        // its earlier date too, so every version's kept copy ends on the group's earliest date:
        // only my own kept file, never across a "Not duplicates" mark ([`kept_giver`]). Never a
        // moment photo or a column still being read (`srcs` and `all` leave those out).
        let earlier_from = |ok: &dyn Fn((usize, usize)) -> bool| {
            mine.filter(|_| !typed).and_then(|mine| {
                let may = |s: (usize, usize)| ok(s) && dated(s).is_some_and(|g| earlier(g, mine) && !same_day(g, mine));
                pick(srcs.iter().copied().filter(|&s| may(s)), sooner)
            })
        };
        let swap = earlier_from(&|s| going(s) || kept_giver(cols, &keeper, bin, t, s));
        // The replace as it was before S12-B (a copy that goes): the camera follows its date, so
        // `"fill": 2`, which never replaces, picks the camera it always did (data review SHOULD).
        let swap_bin = earlier_from(&|s| going(s));
        let camera_from = if lacks(Field::Camera) {
            let best_ranked = |ok: &dyn Fn((usize, usize)) -> bool| {
                srcs.iter().copied().filter(|&s| ok(s)).min_by(|&a, &b| (a.0, &at(a).path).cmp(&(b.0, &at(b).path)))
            };
            // A whole camera before a part of one; within each, the date's copy first.
            let dates = date_from.or(swap_bin);
            let whole_from = dates.filter(|&s| whole(s)).or_else(|| best_ranked(&whole));
            whole_from.or_else(|| dates.filter(|&s| cam(s))).or_else(|| best_ranked(&cam))
        } else {
            None
        };
        added[t] = [give(Field::Date, date_from), give(Field::Place, place_from), give(Field::Camera, camera_from)].into_iter().flatten().collect();
        replaced[t] = give(Field::Date, swap);
    }
    Plan { keeper, stack_bin, added, replaced }
}

/// Card 368 S12-B (data review of b74cbff3): file `file` of column `from`, which stays, may give
/// its earlier date to column `to`'s kept copy. Every rule fails closed:
/// - only a kept column of ANOTHER version, and only its one file ([`stack_keeper`]): my own
///   file that I keep. Never someone else's file or one shared with me by name: a date only in
///   their file could be deleted by them, so it never stands in for a copy of mine (MUST 1);
/// - never across a "Not duplicates" mark ([`ColAll::apart`]) between the two columns or any two
///   columns of their versions (MUST 2); a mark naming a column not in the group is a doubt:
///   nothing is given at all.
pub fn kept_giver(cols: &[ColAll], keeper: &[Option<usize>], bin: &[bool], to: usize, (from, file): (usize, usize)) -> bool {
    let n = cols.len();
    if from >= n || to >= n || cols.iter().any(|c| c.apart.iter().any(|&y| y >= n)) {
        return false;
    }
    let (vf, vt) = (cols[from].version, cols[to].version);
    let apart = cols.iter().enumerate().any(|(x, c)| {
        c.apart.iter().any(|&y| {
            let pair = (cols[x].version, cols[y].version);
            pair == (vf, vt) || pair == (vt, vf)
        })
    });
    let mine = keeper.get(from) == Some(&Some(file)) && cols[from].files.get(file).is_some_and(|f| f.can.own);
    bin.get(from) == Some(&false) && vf != vt && mine && !apart
}

/// P12: per column, what it holds that goes to the Bin with it and reaches no kept copy of
/// mine: no kept column's one file has that detail or receives it. A moment photo that stays is
/// a different picture and does not count; a column still being read is never binned. A date
/// counts as held only when it could be given ([`usable_date`], the giver's own test): a
/// never-set clock, a date in the future or text that does not read is no date, so it is not
/// lost with its copy (card 368 S3c). A place counts as held only when it could be given too:
/// both halves (the giver's own test). A latitude, a longitude or a height alone is never
/// given, so holding its copy back would save nothing (card 368 S4a-0).
pub fn lost_with_bin(cols: &[ColAll], bin: &[bool], now: &str) -> Vec<Details> {
    let plan = arriving_all(cols, bin, now);
    let safe = |f: Field| {
        cols.iter().enumerate().any(|(t, col)| {
            let has = plan.keeper[t].is_some_and(|k| {
                let one = &col.files[k];
                match f {
                    Field::Date => own_date(one, col.typed, now).is_some(),
                    Field::Place => one.vals.placed(),
                    Field::Camera => one.vals.has(f),
                }
            });
            !col.moment && (has || plan.added[t].iter().any(|g| g.field == f))
        })
    };
    let holds = |x: &File, f: Field| match f {
        Field::Date => x.vals.taken.as_deref().is_some_and(|d| usable_date(d, now)),
        Field::Place => x.vals.lat.is_some() && x.vals.lon.is_some(),
        Field::Camera => x.vals.has(f),
    };
    let lost = |c: usize, f: Field| bin.get(c) == Some(&true) && !cols[c].unread && cols[c].files.iter().any(|x| goes(x) && holds(x, f)) && !safe(f);
    (0..cols.len()).map(|c| Details { date: lost(c, Field::Date), place: lost(c, Field::Place), camera: lost(c, Field::Camera) }).collect()
}

/// Column `t` is a kept copy of mine that can't be written under `plan`: its one file
/// ([`stack_keeper`]) can't take details ([`receiver`]). A moment photo is a different picture
/// and never counts; a column with no one file (binned, or still being read) is not blocked.
/// Card 368 S11: the one rule for the page and for Keep (moved here from the server).
pub fn blocked(cols: &[ColAll], plan: &Plan, t: usize) -> bool {
    !cols[t].moment && plan.keeper[t].is_some_and(|k| !takes(&cols[t].files[k]))
}

/// Card 368 S10 (P12, E14, M13): per column, what goes to the Bin with it under the ticks `bin`
/// and reaches no kept copy of mine: [`lost_with_bin`], and an earlier date that would replace
/// a kept copy's later one were that copy not read-only (P14, [`blocked`]). The page warns of
/// exactly this (amber); a filling Keep works it out again from the disk and refuses when the
/// page's list differs, and names it in its reply. Card 368 S11: moved here from the server so
/// the page and Keep use this one rule.
pub fn lost_for_ticks(cols: &[ColAll], bin: &[bool], now: &str) -> Vec<Details> {
    let plan = arriving_all(cols, bin, now);
    let blocked = |t: usize| blocked(cols, &plan, t);
    let mut out = lost_with_bin(cols, bin, now);
    // The same rule over the same columns, the blocked copies taken as writable: what it would
    // replace there is what can't be written.
    let mut open = cols.to_vec();
    for t in (0..cols.len()).filter(|&t| blocked(t)) {
        for f in open[t].files.iter_mut().filter(|f| f.can.own) {
            f.can = Can { own: true, may_edit: true, writable: true };
        }
    }
    let wish = arriving_all(&open, bin, now);
    for t in (0..cols.len()).filter(|&t| blocked(t)) {
        if let Some(g) = wish.replaced[t].filter(|g| bin.get(g.from) == Some(&true)) {
            out[g.from].date = true;
        }
    }
    out
}

/// Everything of column `c` that arrives on another column under `plan` (its reason "its date
/// moves to <kept>"), fills first, then the replace, per receiving column.
pub fn moves_from_all(plan: &Plan, c: usize) -> Vec<Move> {
    let mut out = Vec::new();
    for (to, list) in plan.added.iter().enumerate().filter(|(to, _)| *to != c) {
        out.extend(list.iter().filter(|g| g.from == c).map(|g| Move { to, field: g.field, replace: false }));
        out.extend(plan.replaced.get(to).copied().flatten().filter(|g| g.from == c).map(|g| Move { to, field: g.field, replace: true }));
    }
    out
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
