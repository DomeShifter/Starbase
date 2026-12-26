//! The id maps (`index.json`: file id -> path, `folders.json`: folder id -> path) kept in memory
//! (card 187), so a request no longer re-reads them, or walks the whole folder tree, to learn
//! which file has which id.
//!
//! - Every write still goes to the JSON file at once (write-through, [`super::Store::save_json`]),
//!   so the file format, NAS copies and backups are unchanged.
//! - A copy is trusted only while the file on disk has the size and modification time it had when
//!   the copy was made: a file written by anything else (a restore, a copy made by hand) is read
//!   again. That costs one `stat`, not a walk. The stamp also counts this server's own changes
//!   ([`changed`]), as a journal line does not change the file.
//! - Files added or removed outside Starbase are picked up by the Drive list (which walks anyway)
//!   and by a background walk every few minutes ([`super::Store::rewalk`]).
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use serde_json::{Map, Value};

use super::Index;

/// Size, modified time, and how many times this server changed the map since it started
/// ([`changed`]): a journal line (card 276) leaves the file's size and time as they were.
pub(super) type Stamp = (u64, Option<SystemTime>, u64);

/// Per file: bumped after every journal line and whole write by this server.
static VERSIONS: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// This server just changed what `path` reads as (a journal line written, or a whole write
/// renamed in): a copy stamped before it no longer matches. Without it, a reader that took its
/// stamp and read the map just before an upload's line could store its copy after the upload's
/// [`put`], and the next whole write would drop the new id (card 276 review).
pub(super) fn changed(path: &Path) {
    *VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).entry(path.to_path_buf()).or_default() += 1;
}

fn version(path: &Path) -> u64 {
    VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).get(path).copied().unwrap_or(0)
}

/// Files kept in memory, each with the file stamp it was read at.
pub(super) struct Cache<T>(Mutex<BTreeMap<PathBuf, (Stamp, Arc<T>)>>);

/// The id maps.
static MAPS: Cache<Index> = Cache::new();
/// The Bin/Move/Restore jobs (`batches.json`): every chunk of a job and every status poll needs
/// one record, and re-parsing the whole file (every job's ids and results, megabytes after a few
/// big jobs) each time, on many threads, ran the server out of memory (card 189).
pub(super) static DOCS: Cache<Map<String, Value>> = Cache::new();

#[cfg(test)]
thread_local! {
    /// How many times this thread parsed a file into [`DOCS`] (tests: a job reads its file once).
    pub(super) static DOC_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    let v = version(path);
    fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok(), v))
}

impl<T> Cache<T> {
    const fn new() -> Self {
        Cache(Mutex::new(BTreeMap::new()))
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, (Stamp, Arc<T>)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The copy of `path`, from memory when the file has not changed since; `read` loads it.
    pub(super) fn get(&self, path: &Path, read: impl FnOnce() -> T) -> Arc<T> {
        self.get_if(path, || (read(), true))
    }

    /// [`Self::get`] where `read` also says whether its result may be kept (card 177 review
    /// r3 MUST 2): a result built on a failed read is never kept, whatever another thread's
    /// good read did to the "read failed" mark in the meantime.
    pub(super) fn get_if(&self, path: &Path, read: impl FnOnce() -> (T, bool)) -> Arc<T> {
        let now = stamp(path);
        if let Some((s, v)) = self.lock().get(path)
            && Some(*s) == now
        {
            return v.clone();
        }
        let (v, keep) = read();
        let v = Arc::new(v);
        // The stamp read before the file was: a write racing the read leaves a stamp that no
        // longer matches, so the next call reads again rather than trusting a half-old copy.
        if let Some(s) = now
            && keep
            && !super::read_failed(path)
        {
            self.lock().insert(path.to_path_buf(), (s, v.clone()));
        }
        v
    }

    /// The copy of `path` to change and write back: taken out of memory (no copy is made unless
    /// a reader still holds it), loaded by `read` when the file changed.
    pub(super) fn take(&self, path: &Path, read: impl FnOnce() -> T) -> T
    where
        T: Clone,
    {
        let now = stamp(path);
        match self.lock().remove(path) {
            Some((s, v)) if Some(s) == now => Arc::unwrap_or_clone(v),
            _ => read(),
        }
    }

    /// `v` was just written to `path`: remember it under the file's new stamp.
    pub(super) fn put(&self, path: &Path, v: Arc<T>) {
        let mut all = self.lock();
        match stamp(path) {
            // Built on a read that failed (card 276 re-review N1): never kept.
            Some(_) if super::read_failed(path) => all.remove(path),
            Some(s) => all.insert(path.to_path_buf(), (s, v)),
            None => all.remove(path),
        };
    }

    fn forget(&self, path: &Path) {
        self.lock().remove(path);
    }
}

/// The map saved at `path`, from memory when the file has not changed since; `read` loads it.
pub(super) fn get(path: &Path, read: impl FnOnce() -> Index) -> Arc<Index> {
    MAPS.get(path, read)
}

/// [`get`] where `read` also says whether its map may be kept: `false` for a map built on a
/// read that failed (never cached, so the next call reads the file again).
pub(super) fn get_if(path: &Path, read: impl FnOnce() -> (Index, bool)) -> Arc<Index> {
    MAPS.get_if(path, read)
}

/// The map saved at `path`, taken out of memory to change (no copy unless a reader holds it);
/// hand it back with [`put`].
pub(super) fn take(path: &Path, read: impl FnOnce() -> Index) -> Index {
    MAPS.take(path, read)
}

/// `map` was just written to `path`: remember it under the file's new stamp.
pub(super) fn put(path: &Path, map: Index) {
    MAPS.put(path, Arc::new(map));
}

/// Something else was written to `path`: forget the copy (the next read loads the file).
pub(super) fn forget(path: &Path) {
    MAPS.forget(path);
    DOCS.forget(path);
}

/// `STARBASE_TIMING=1`: one line per whole-tree walk, to see how often and how slow they are.
pub(super) fn timing() -> bool {
    static ON: LazyLock<bool> = LazyLock::new(|| std::env::var("STARBASE_TIMING").is_ok_and(|v| v == "1"));
    *ON
}
