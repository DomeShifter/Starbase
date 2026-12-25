//! Card 535: a folder goes to a place where nothing is: made new, copied, moved or renamed.
//!
//! An id that is still recorded at that place, or anywhere in it, belongs to an earlier folder that
//! went outside Starbase and that no walk has dropped yet (inside a linked server folder none ever
//! does). Sharing hangs on the id, so left there it would give the people of the earlier folder the
//! new one. [`Store::forget_left`] takes those ids away BEFORE the folder is put there: stopped
//! halfway, there is no folder yet that anybody could see.
//!
//! The earlier folder may also be only away (its storage not mounted). So nothing is forgotten unless
//! the disk says "not found" (any other answer refuses), and when no folder comes there after all, the
//! ids go back ([`whole_change`]). Callers hold the store lock throughout.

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
        index.retain(|_, p| !left(p));
        folders.retain(|_, p| !left(p));
        match self.save_index(index).and_then(|()| self.save_folders(&folders)) {
            Ok(()) => Ok(Some(before)),
            Err(e) => Err(self.take_back(before, index, e, Ok(()))),
        }
    }

    /// Runs `put`, which puts a folder at `path`, without the ids left there. Refused when something
    /// is there now, or when the disk can't say.
    pub(super) fn at_free_place<T>(&self, index: &mut Index, path: &str, put: impl FnOnce(&mut Index) -> R<T>) -> R<T> {
        match probe(self.lstat(path)) {
            Probe::Absent => {}
            Probe::Present(_) => return Err(Bad::new(409, format!("Something called \u{201c}{}\u{201d} is there now.", base_of(path)))),
            Probe::Unknown(e) => return Err(e.into()),
        }
        let left = self.forget_left(index, path)?;
        #[cfg(test)]
        tests::meanwhile();
        put(index).inspect_err(|bad| {
            // Half a folder may be there: then the ids stay away from it.
            if let (Some(before), Probe::Absent) = (left, probe(self.lstat(path))) {
                self.take_back(before, index, io::Error::other(bad.msg.clone()), Ok(()));
            }
        })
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
            self.at_free_place(index, &path, |_| Ok(self.make_dir(&path)?))?;
            let mut ids = self.load_folders();
            let id = random_hex(8);
            ids.insert(id.clone(), path.clone());
            self.save_folders(&ids)?;
            return Ok((path, id));
        }
        Err(Bad::new(409, "no free name"))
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
