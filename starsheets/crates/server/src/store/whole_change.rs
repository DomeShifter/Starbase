//! Card 514: a change on the disk and its records happen together or not at all.
//!
//! A rename, a move, a put-back and an account removal first change the disk and then save where
//! things are now. A save refused in between used to leave a folder at its new place while its id
//! (and so its shares, stars and links) stayed at the old one. So:
//! 1. [`Store::before`] runs before the first change on the disk: it refuses when this request
//!    has seen a read of these records fail, and keeps what they say now;
//! 2. when a save fails after the change, [`Store::take_back`] writes the kept records back; the
//!    caller has moved the item back first.
//!
//! Callers hold the store lock from 1 to the end, so nobody else's change is written over. Only
//! when the disk refuses the way back too does the item stay at its new place, and it is said.

use super::*;

/// What the records said before a change.
pub(crate) struct Before {
    index: Index,
    folders: Index,
    others: Vec<(PathBuf, Map<String, Value>)>,
}

impl Store {
    /// Err when this request (or background step) could not read one of the records a change of
    /// files, folders or the Bin is built from: what it was given then is empty, not true.
    pub(crate) fn records_read(&self) -> io::Result<()> {
        let unread = [self.index_path(), self.folders_path(), self.bin_index_path(), self.meta().join("transfers.json")];
        if unread.iter().any(|p| failed_reads::refuses(p)) { Err(failed_reads::not_saved()) } else { Ok(()) }
    }

    /// Every one of `names` (in the records folder) reads now, and did all through this request.
    pub(crate) fn all_read(&self, names: &[&str]) -> io::Result<()> {
        names.iter().try_for_each(|name| self.read_whole(name).map(|_| ()))
    }

    fn read_whole(&self, name: &str) -> io::Result<(PathBuf, Map<String, Value>)> {
        let path = self.meta().join(name);
        if failed_reads::refuses(&path) {
            return Err(failed_reads::not_saved());
        }
        let map = self.try_load_json(&path)?;
        Ok((path, map))
    }

    /// The records before a change that starts from `index`; `others` = further files in the
    /// records folder that it may write.
    pub(crate) fn before(&self, index: &Index, others: &[&str]) -> io::Result<Before> {
        let folders = self.load_folders();
        self.records_read()?;
        let others = others.iter().map(|name| self.read_whole(name)).collect::<io::Result<_>>()?;
        Ok(Before { index: index.clone(), folders, others })
    }

    /// [`Self::before`] for something going from `from` to `to`: into or out of a shared drive its
    /// shares and links end too ([`crate::sharing::after_move_landed`]).
    pub(crate) fn before_move(&self, index: &Index, from: &str, to: &str) -> io::Result<Before> {
        self.before(index, if space_of(from) == space_of(to) { &[] } else { &["sharing.json", "publiclinks.json"] })
    }

    /// Saving failed with `e` after the disk changed. `back` = how moving the item back went: then
    /// the records say again what they said, and the person is told `e`.
    pub(crate) fn take_back(&self, before: Before, index: &mut Index, e: io::Error, back: io::Result<()>) -> io::Error {
        if let Err(b) = back {
            eprintln!("a change that couldn't be saved ({e}) couldn't be taken back either: {b}");
            return failed_reads::half_done();
        }
        *index = before.index;
        // A second try each: the file read that failed a moment ago may work now.
        let twice = |save: &dyn Fn() -> io::Result<()>| save().or_else(|_| save());
        let mut saved = vec![twice(&|| self.save_index(index)), twice(&|| self.save_folders(&before.folders))];
        for (path, map) in before.others {
            let was = Value::Object(map);
            saved.push(twice(&|| self.save_json(&path, &was)));
        }
        for failed in saved.into_iter().filter_map(Result::err) {
            eprintln!("a change was taken back on the disk, but a record of it could not be written: {failed}");
        }
        crate::listcache::changed();
        e
    }
}
