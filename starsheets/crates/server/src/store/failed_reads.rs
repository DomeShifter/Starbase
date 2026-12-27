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
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// What the person is told.
pub(crate) const NOT_SAVED: &str = "Starbase couldn't read its records a moment ago, so this wasn't saved. Try again.";

/// What the person is told when a move could be neither saved nor taken back.
const HALF_DONE: &str = "This was moved, but Starbase couldn't save where it is now. Check who it is shared with.";

/// What the person is told when it was moved back, but not every record of it could be written.
const BACK_UNSURE: &str = "This couldn't be saved and is back where it was. Check who it is shared with, then try again.";

/// What the person is told when many files moved and something about them could not be saved.
const LANDED: &str = "The files are at their new place, but not everything about them could be saved. Check who they are shared with.";

/// What the person is told when nothing could be put at a place, and the ids of what was there before
/// could not be written back either.
const NOT_PUT: &str = "This couldn't be put there. If what had that name before comes back, check who it is shared with.";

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

/// A copy can't tell which pictures are locked.
pub(super) fn locked_unknown() -> io::Error {
    io::Error::other(NotSaved(crate::photolink::LOCKED_UNKNOWN))
}

pub(super) fn half_done() -> io::Error {
    io::Error::other(NotSaved(HALF_DONE))
}

pub(super) fn back_unsure() -> io::Error {
    io::Error::other(NotSaved(BACK_UNSURE))
}

pub(super) fn not_put() -> io::Error {
    io::Error::other(NotSaved(NOT_PUT))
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
    /// Those of them that were the list of locked pictures ([`of_locks`]).
    static LOCKS_HERE: Cell<u64> = const { Cell::new(0) };
}

/// Reads of records files that failed since the start.
static FAILED: AtomicU64 = AtomicU64::new(0);

/// A read failed just now, whoever made it.
pub(crate) fn count_one() {
    FAILED.fetch_add(1, Relaxed);
    FAILED_HERE.set(FAILED_HERE.get() + 1);
}

/// As [`count`], for the reads this thread made: whoever worked something out here can tell
/// whether a read failed meanwhile, whatever goes wrong elsewhere (card 518).
pub(crate) fn count_here() -> u64 {
    FAILED_HERE.get()
}

/// Runs `read`, a look at the list of locked pictures: an error of any kind, damage too, counts as
/// one failed read here and for everybody.
pub(crate) fn of_locks<T>(read: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let before = count_here();
    let got = read();
    if got.is_err() && count_here() == before {
        count_one();
    }
    LOCKS_HERE.set(LOCKS_HERE.get() + count_here() - before);
    got
}

/// [`count_here`] without the list of locked pictures: for who may have a live document open. No
/// live file can be in Locked, and a damaged list must not keep everybody out of their documents,
/// nor in one they were taken off.
pub(crate) fn count_here_but_locks() -> u64 {
    count_here() - LOCKS_HERE.get()
}

/// Moves on with every failed read: what was worked out while it moved is used once, never kept
/// (a view of who may see what would leave people out for two minutes, or let them in).
pub(crate) fn count() -> u64 {
    FAILED.load(Relaxed)
}

/// A read of `path` failed and its reader was given an empty map.
pub(crate) fn note(path: &Path) {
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

/// Whether this thread holds a store lock now.
pub(crate) fn lock_held() -> bool {
    HELD.get() > 0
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
