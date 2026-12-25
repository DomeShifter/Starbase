//! Card 535: a folder goes to a place where nothing is: made new, copied, moved or renamed.
//!
//! An id that is still recorded at that place, or anywhere in it, belongs to an earlier folder that
//! went outside Starbase and that no walk has dropped yet (inside a linked server folder none ever
//! does). Sharing hangs on the id, so left there it would give the people of the earlier folder the
//! new one. [`Store::forget_left`] takes those ids away BEFORE the folder is put there: stopped
//! halfway, there is no folder yet that anybody could see.
//!
//! The earlier folder may also be only away (its storage not mounted). So nothing is forgotten unless
//! the disk says "not found" (any other answer refuses), and when this operation put nothing there
//! after all, the ids go back ([`Store::give_back`]), whatever is at the place by then. Callers hold the
//! store lock throughout.
//!
//! A network disk can say no to what it did. So after an error, and only then, there is a look at what
//! came of it: what was to be moved is gone from its old place ([`went`]), or an empty folder is where one
//! was to be made. Then it did happen, and the ids stay away. (An earlier folder that is empty and comes
//! back at that very moment loses its ids too.) When that look fails as well, they go back.
//!
//! The ids given up are written to the server log first, with their paths: when the earlier folder comes
//! back later, or the server stopped in between, its sharing can be put right by hand.

use super::*;

impl Store {
    /// Takes away the ids left at and in `path`, where nothing is now. Returns the records as they
    /// were, for [`Self::take_back`]; None when no id was left there.
    pub(super) fn forget_left(&self, index: &mut Index, path: &str) -> io::Result<Option<whole_change::Before>> {
        let mut folders = self.load_folders();
        self.records_read()?;
        let left = |p: &String| transfer::inside(p, path);
        if !index.values().any(left) && !folders.values().any(left) {
            return Ok(None);
        }
        let before = self.before(index, &[])?;
        let of = |ids: &Index| ids.iter().filter(|(_, p)| left(p)).map(|(id, p)| (id.clone(), json!(p))).collect::<Map<_, _>>();
        let ids = json!({"folders": of(&folders), "files": of(index)});
        crate::log::note(self, &format!("something new goes to {path:?}, the ids left there are given up: {ids}"));
        index.retain(|_, p| !left(p));
        folders.retain(|_, p| !left(p));
        match self.save_index(index).and_then(|()| self.save_folders(&folders)) {
            Ok(()) => Ok(Some(before)),
            Err(e) => {
                self.give_back(before, index, path)?;
                Err(e)
            }
        }
    }

    /// Nothing was put at `path` after all: the ids [`Self::forget_left`] took away are there again.
    /// Err (words for the person) when they could not be written.
    pub(super) fn give_back(&self, before: whole_change::Before, index: &mut Index, path: &str) -> io::Result<()> {
        let e = self.take_back(before, index, io::Error::other("nothing was put there"), Ok(()));
        let failed = failed_reads::is_not_saved(&e);
        let how = if failed { "could not be saved, so they are not given back" } else { "are given back" };
        crate::log::note(self, &format!("nothing was put at {path:?}, the ids left there {how}"));
        if failed { Err(failed_reads::not_put()) } else { Ok(()) }
    }

    /// Runs `put`, which puts a folder at `path`, without the ids left there. Refused when something
    /// is there now, or when the disk can't say. `put` sets its flag once something of its own is
    /// there (and clears it when that went away again): only then do the ids stay away.
    pub(super) fn at_free_place<T>(&self, index: &mut Index, path: &str, put: impl FnOnce(&mut Index, &mut bool) -> R<T>) -> R<T> {
        match probe(self.lstat(path)) {
            Probe::Absent => {}
            Probe::Present(_) => return Err(Bad::new(409, format!("Something called \u{201c}{}\u{201d} is there now.", base_of(path)))),
            Probe::Unknown(e) => return Err(e.into()),
        }
        let left = self.forget_left(index, path)?;
        #[cfg(test)]
        tests::meanwhile();
        let mut placed = false;
        let done = put(index, &mut placed);
        if let (Err(_), Some(before), false) = (&done, left, placed) {
            self.give_back(before, index, path)?;
        }
        done
    }

    /// Makes a new folder in `parent` under a free name ("Name", "Name (2)", …), with an id of its
    /// own: (its path, its id). Nothing replaces the folder, so it is never journaled (card 277 M1).
    pub(super) fn new_folder(&self, index: &mut Index, parent: &str, name: Option<&str>) -> R<(String, String)> {
        let name = if name.unwrap_or("").is_empty() { "New folder".to_string() } else { clean_name(name) };
        if self.spaces && join(parent, &name) == crate::mounts::account_mount_dir(parent) && !parent.contains('/') {
            return Err(Bad::new(403, "The deployment manages this mount folder."));
        }
        for n in 1..10000 {
            let path = join(parent, &numbered(&name, n, ""));
            if matches!(probe(self.lstat(&path)), Probe::Present(_)) {
                continue;
            }
            self.at_free_place(index, &path, |_, placed| self.make_top(&path, placed))?;
            let mut ids = self.load_folders();
            let id = random_hex(8);
            ids.insert(id.clone(), path.clone());
            self.save_folders(&ids)?;
            return Ok((path, id));
        }
        Err(Bad::new(409, "no free name"))
    }

    /// Makes the folder `rel`, for [`Self::at_free_place`].
    pub(super) fn make_top(&self, rel: &str, placed: &mut bool) -> R<()> {
        let made = self.make_dir(rel);
        *placed = made.is_ok() || fs::read_dir(self.full(rel)).is_ok_and(|mut inside| inside.next().is_none());
        Ok(made?)
    }

    /// Makes the folder `rel` (with a test seam).
    fn make_dir(&self, rel: &str) -> io::Result<()> {
        #[cfg(test)]
        if tests::MAKE_FAILS.with(|f| f.borrow().iter().any(|d| d == rel)) {
            return Err(io::Error::other("injected: the disk refuses the folder"));
        }
        fs::create_dir(self.full(rel))
    }
}

/// After an error of a rename, from a look at where it started and where it was to go: it happened all the
/// same. A look that fails is no yes.
pub(super) fn went(from: io::Result<fs::Metadata>, to: io::Result<fs::Metadata>) -> bool {
    matches!(probe(from), Probe::Absent) && !matches!(probe(to), Probe::Absent)
}
