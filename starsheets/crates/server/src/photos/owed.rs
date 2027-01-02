//! When the face worker groups the faces again (card 552). A stand-in, so that owed_tests.rs and
//! owed_compare_tests.rs can fail: in the tests the first plan's rule (one run when nothing new is
//! left, or after ten minutes), in the program a run after every round, as always.

use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

use super::faces;
use super::index::Index;

/// The longest a run is owed (pictures that trickle in, thumbnails that don't get done).
pub const LONGEST: Duration = Duration::from_secs(600);
/// People counts as in use for this long after it asked for something.
pub const PEOPLE: Duration = Duration::from_secs(300);

/// Setting present while a run is owed.
#[cfg(test)]
pub const KEY: &str = "regroup_owed";

/// A face model and its pictures (None: every picture of the server).
pub type Library<'a> = (&'a str, Option<&'a HashSet<String>>);

/// What came in since the last run.
#[allow(dead_code)]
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
    /// New pictures are among them, not only older ones looked at again.
    fresh: bool,
}

impl Owed {
    /// What the last time of this program left behind. An index that can't be asked counts as owed.
    pub fn start(ix: &Index, now: Instant) -> Owed {
        if !faces::regroup_unfinished(ix) {
            return Owed::default();
        }
        Owed { rounds: 2, since: Some(now), every: true, fresh: true, ..Owed::default() }
    }

    pub fn any(&self) -> bool {
        self.rounds > 0
    }

    /// New pictures wait for a run.
    pub fn fresh(&self) -> bool {
        self.any() && self.fresh
    }

    pub fn note(&mut self, _: &Index) {}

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
    pub fn due(&self, now: Instant, _often: bool) -> bool {
        self.any() && (!cfg!(test) || self.since.is_some_and(|s| now.duration_since(s) >= LONGEST))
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
        for (model, thumbs) in libraries {
            if all || self.every || self.models.contains(*model) {
                run(model, *thumbs);
            }
        }
        for gone in self.models.iter().filter(|m| !libraries.iter().any(|(l, _)| l == m)) {
            run(gone, None);
        }
        *self = Owed::default();
        let _ = now;
        true
    }

    pub fn end(&mut self, _: &Index) {}
}
