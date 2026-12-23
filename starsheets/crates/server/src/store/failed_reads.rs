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

/// What the person is told.
pub(crate) const NOT_SAVED: &str = "Starbase couldn't read its records a moment ago, so this wasn't saved. Try again.";

#[derive(Debug)]
struct NotSaved;

impl std::fmt::Display for NotSaved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(NOT_SAVED)
    }
}

impl std::error::Error for NotSaved {}

pub(crate) fn not_saved() -> io::Error {
    io::Error::other(NotSaved)
}

pub(crate) fn is_not_saved(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|e| e.is::<NotSaved>())
}

thread_local! {
    /// Without a request: the files this thread could not read, and whether a write was refused.
    static HERE: RefCell<BTreeMap<PathBuf, bool>> = const { RefCell::new(BTreeMap::new()) };
    /// Store locks this thread holds now.
    static HELD: Cell<u32> = const { Cell::new(0) };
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

/// Whether a write of `path` must be refused now.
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
