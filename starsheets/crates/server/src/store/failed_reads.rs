//! Card 514: after a failed read of a records file (shares, accounts, sign-ins, public links, the
//! Bin list...) nothing is written over that file from the same request.
//!
//! [`Store::load_json`](super::Store::load_json) gives an empty map when a read fails, and about
//! fifty places change what it gave them and save it. Which read a map came from is not visible in
//! the map, and a later read of the same request may work, so the request itself remembers the
//! failure ([`crate::lockstat::Acc`], which travels with it onto its blocking threads) and the one
//! place that writes these files refuses. The next request starts from the file; a request that
//! only looked never holds up anybody else.
//!
//! Work with no request behind it (timers, live rooms, start-up) remembers it per thread: refused
//! until the store lock it holds is released, or once when it holds none.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// What the person is told.
pub(crate) const NOT_SAVED: &str = "Starbase couldn't read its records a moment ago, so this wasn't saved. Try again.";

/// What the person is told when a move could be neither saved nor taken back.
const HALF_DONE: &str = "This was moved, but Starbase couldn't save where it is now. Check who it is shared with.";

/// What the person is told when it was moved back, but not every record of it could be written.
const BACK_UNSURE: &str = "This couldn't be saved and is back where it was. Check who it is shared with, then try again.";

/// What the person is told when many files moved and something about them could not be saved.
const LANDED: &str = "The files are at their new place, but not everything about them could be saved. Check who they are shared with.";

#[derive(Debug)]
struct NotSaved(&'static str);

impl std::fmt::Display for NotSaved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for NotSaved {}

pub(crate) fn not_saved() -> io::Error {
    io::Error::other(NotSaved(NOT_SAVED))
}

pub(super) fn half_done() -> io::Error {
    io::Error::other(NotSaved(HALF_DONE))
}

pub(super) fn back_unsure() -> io::Error {
    io::Error::other(NotSaved(BACK_UNSURE))
}

/// `e` came after a change was made: the person is told what did happen.
pub(crate) fn but(e: &io::Error, told: &'static str) -> io::Error {
    eprintln!("{told} ({e})");
    io::Error::other(NotSaved(told))
}

pub(super) fn landed(e: &io::Error) -> io::Error {
    but(e, LANDED)
}

pub(crate) fn is_not_saved(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|e| e.is::<NotSaved>())
}

thread_local! {
    /// Without a request: the files this thread could not read, and whether a write was refused.
    static HERE: RefCell<BTreeMap<PathBuf, bool>> = const { RefCell::new(BTreeMap::new()) };
    /// Store locks this thread holds now.
    static HELD: Cell<u32> = const { Cell::new(0) };
    /// Reads of records files that failed on this thread.
    static FAILED_HERE: Cell<u64> = const { Cell::new(0) };
}

/// Reads of records files that failed since the start.
static FAILED: AtomicU64 = AtomicU64::new(0);

/// A read failed just now, whoever made it.
pub(crate) fn count_one() {
    FAILED.fetch_add(1, Relaxed);
    unsure_here();
}

/// As [`count`], for the reads this thread made: whoever worked something out here can tell
/// whether a read failed meanwhile, whatever goes wrong elsewhere (card 518).
pub(crate) fn count_here() -> u64 {
    FAILED_HERE.get()
}

/// Moves on with every failed read: what was worked out while it moved is used once, never kept
/// (a view of who may see what would leave people out for two minutes, or let them in).
pub(crate) fn count() -> u64 {
    FAILED.load(Relaxed)
}

/// What this thread works out now can't be told: a record it needs could not be read earlier.
pub(crate) fn unsure_here() {
    FAILED_HERE.set(FAILED_HERE.get() + 1);
}

/// The bytes of a records file that is not read through [`super::Store::load_json`] (a shared
/// drive's own record, card 518); `None`: not there. The caller says whom an error concerns.
pub(crate) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    told_once(path, super::read_file(path))
}

/// [`read`] for a `look` at the records file or folder `path` (is it there, what is in it).
pub(crate) fn look<T>(path: &Path, look: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<Option<T>> {
    #[cfg(test)]
    let look = |p: &Path| if super::fails_anywhere(p) { Err(io::Error::other("injected look failure")) } else { look(p) };
    told_once(path, look(path))
}

/// Files the log says can't be read, until one of these reads of them works again.
static TOLD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn told_once<T>(path: &Path, got: io::Result<T>) -> io::Result<Option<T>> {
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    match got {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            if told.insert(path.to_path_buf()) {
                eprintln!("Could not read {} ({e}): who may open what it is about can't be told until it can.", path.display());
            }
            Err(e)
        }
        got => {
            told.remove(path);
            Ok(got.ok())
        }
    }
}

/// A read of `path` failed and its reader was given an empty map.
pub(super) fn note(path: &Path) {
    match crate::lockstat::current() {
        Some(request) => request.note_failed_read(path),
        None => HERE.with(|h| {
            h.borrow_mut().insert(path.to_path_buf(), false);
        }),
    }
}

/// Whether a write of `path`, or a change built from it, must be refused now.
pub(super) fn refuses(path: &Path) -> bool {
    if let Some(request) = crate::lockstat::current() {
        return request.had_failed_read(path);
    }
    HERE.with(|h| {
        let mut h = h.borrow_mut();
        let Some(refused) = h.get_mut(path) else { return false };
        *refused = true;
        if HELD.get() == 0 {
            h.remove(path);
        }
        true
    })
}

/// A write of `path` is no longer refused for a failed read. Only for [`super::Store::save_whole`],
/// whose map does not come from that read.
pub(super) fn forgive(path: &Path) {
    match crate::lockstat::current() {
        Some(request) => request.forgive_failed_read(path),
        None => HERE.with(|h| {
            h.borrow_mut().remove(path);
        }),
    }
}

pub(crate) fn lock_taken() {
    HELD.set(HELD.get() + 1);
}

/// The read-change-write under this lock is over: what was refused in it may be tried again.
pub(crate) fn lock_released() {
    HELD.set(HELD.get().saturating_sub(1));
    if HELD.get() == 0 {
        HERE.with(|h| h.borrow_mut().retain(|_, refused| !*refused));
    }
}
