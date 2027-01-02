//! When the face worker groups the faces again (card 552). After every sixteen pictures took hours
//! while thousands came in, so the run is owed for a while and one covers many rounds.
//!
//! - At most [`FACES`] new faces wait for a run. With many more, a stranger's faces lie too far apart
//!   in the list to be grouped together, and a single one joins whoever it resembles.
//! - While somebody uses People the run comes after every round: an answer there turns every face
//!   still waiting into a question.
//! - So it does while a run looks again at faces that joined before such an answer
//!   ([`faces::rechecks_asked`]). Every run may take some of those out of a person, and they never come
//!   back: with fewer runs more would stay, wrong ones too.
//! - A run that covered several rounds is followed by one more, which looks again at the faces that
//!   have just joined. A run after every round always did that.
//! - What is owed is noted in the index ([`KEY`]) before the first face is kept, so a restart knows.

use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

use super::faces;
use super::index::Index;

/// The most new faces, and the most pictures, that wait for a run.
pub const FACES: usize = 500;
pub const PICTURES: usize = 250;
/// The longest a run is owed (pictures that trickle in, thumbnails that don't get done).
pub const LONGEST: Duration = Duration::from_secs(600);
/// People counts as in use for this long after it asked for something.
pub const PEOPLE: Duration = Duration::from_secs(300);

/// Setting present while a run is owed.
pub const KEY: &str = "regroup_owed";

/// A face model and its pictures (None: every picture of the server).
pub type Library<'a> = (&'a str, Option<&'a HashSet<String>>);

/// What came in since the last run.
#[derive(Debug, Default)]
pub struct Owed {
    pictures: usize,
    faces: usize,
    /// Rounds of the worker; 0: nothing is owed.
    rounds: usize,
    since: Option<Instant>,
    /// The face models it is about, unless `every` one may be.
    models: BTreeSet<String>,
    every: bool,
    /// Owed a run when they can be reached again (a folder that went missing meanwhile).
    away: BTreeSet<String>,
    /// New pictures are among them, not only older ones looked at again.
    fresh: bool,
    /// [`KEY`] is in the index.
    noted: bool,
}

impl Owed {
    /// What the last time of this program left behind. An index that can't be asked counts as owed.
    pub fn start(ix: &Index, now: Instant) -> Owed {
        let noted = ix.conn().query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE k = ?1)", [KEY], |r| r.get(0)).unwrap_or(true);
        if !noted && !faces::regroup_unfinished(ix) {
            return Owed::default();
        }
        Owed { rounds: 2, since: Some(now), every: true, fresh: true, noted, ..Owed::default() }
    }

    pub fn any(&self) -> bool {
        self.rounds > 0
    }

    /// New pictures wait for a run.
    pub fn fresh(&self) -> bool {
        self.any() && self.fresh
    }

    /// Before a round keeps its first face. Not written: the run comes right after the round.
    pub fn note(&mut self, ix: &Index) {
        if !self.noted {
            self.noted = faces::set_setting(ix, KEY, "1").is_ok();
        }
    }

    /// A round kept the faces of `pictures` pictures.
    pub fn round(&mut self, now: Instant, pictures: usize, faces: usize, models: BTreeSet<String>, fresh: bool) {
        if pictures > 0 {
            self.pictures += pictures;
            self.faces += faces;
            self.rounds += 1;
            self.since.get_or_insert(now);
            self.models.extend(models);
            self.fresh |= fresh;
        }
    }

    /// Is the run due now? `often`: it is due after every round.
    pub fn due(&self, now: Instant, often: bool) -> bool {
        let long = self.since.is_none_or(|s| now.duration_since(s) >= LONGEST);
        self.any() && (often || !self.noted || self.faces >= FACES || self.pictures >= PICTURES || long)
    }

    /// The runs at the start and the end of a turn: the one that is due, and the one after an answer in People
    /// (`answered`). `run` groups one library again and says whether that worked. False: one failed;
    /// it stays owed.
    pub fn turn(
        &mut self,
        now: Instant,
        often: bool,
        answered: bool,
        libraries: &[Library],
        mut run: impl FnMut(&str, Option<&HashSet<String>>) -> bool,
    ) -> bool {
        for (model, _) in libraries {
            if self.away.remove(*model) {
                self.models.insert(model.to_string());
                self.rounds += 2;
                self.since.get_or_insert(now);
            }
        }
        let mut ok = true;
        if self.due(now, often) {
            ok = self.settle(now, false, libraries, &mut run);
        }
        if answered {
            ok = self.settle(now, true, libraries, &mut run);
        }
        ok
    }

    /// Runs until nothing is owed. False: one failed.
    pub fn rest(&mut self, now: Instant, libraries: &[Library], mut run: impl FnMut(&str, Option<&HashSet<String>>) -> bool) -> bool {
        (0..2).all(|_| !self.any() || self.settle(now, false, libraries, &mut run))
    }

    /// One run over the libraries there are now (never over one that is gone: that would be every
    /// picture of the server). `all`: also those with nothing new.
    fn settle(&mut self, now: Instant, all: bool, libraries: &[Library], run: &mut impl FnMut(&str, Option<&HashSet<String>>) -> bool) -> bool {
        let mut ok = true;
        for (model, thumbs) in libraries {
            if all || self.every || self.models.contains(*model) {
                ok &= run(model, *thumbs);
            }
        }
        if !ok {
            self.every |= all;
            self.rounds = self.rounds.max(1);
            self.since.get_or_insert(now);
            return false;
        }
        self.away.extend(self.models.iter().filter(|m| !libraries.iter().any(|(l, _)| l == m)).cloned());
        let (away, noted) = (std::mem::take(&mut self.away), self.noted);
        *self = if self.rounds > 1 {
            let models = std::mem::take(&mut self.models);
            Owed { rounds: 1, since: Some(now), models, every: self.every, fresh: self.fresh, away, noted, ..Owed::default() }
        } else {
            Owed { away, noted, ..Owed::default() }
        };
        true
    }

    /// After the runs: nothing owed any more, not for a folder that went missing either, so the note
    /// goes. (It stays when that fails: one run too many after the next start.)
    pub fn end(&mut self, ix: &Index) {
        if self.noted && !self.any() && self.away.is_empty() {
            self.noted = ix.conn().execute("DELETE FROM settings WHERE k = ?1", [KEY]).is_err();
        }
    }
}
