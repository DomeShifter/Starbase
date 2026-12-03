//! The id maps (`index.json`: file id -> path, `folders.json`: folder id -> path) kept in memory
//! (card 187), so a request no longer re-reads them, or walks the whole folder tree, to learn
//! which file has which id.
//!
//! - Every write still goes to the JSON file at once (write-through, [`super::Store::save_json`]),
//!   so the file format, NAS copies and backups are unchanged.
//! - A copy is trusted only while the file on disk has the size and modification time it had when
//!   the copy was made: a file written by anything else (a restore, a copy made by hand) is read
//!   again. That costs one `stat`, not a walk.
//! - Files added or removed outside Starbase are picked up by the Drive list (which walks anyway)
//!   and by a background walk every few minutes ([`super::Store::rewalk`]).
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use super::Index;

type Stamp = (u64, Option<SystemTime>);
/// Each id file's map in memory, with the file stamp it was read at.
type Maps = HashMap<PathBuf, (Stamp, Arc<Index>)>;
static MAPS: LazyLock<Mutex<Maps>> = LazyLock::new(Default::default);

fn stamp(path: &Path) -> Option<Stamp> {
    fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))
}

/// The map saved at `path`, from memory when the file has not changed since; `read` loads it.
pub(super) fn get(path: &Path, read: impl FnOnce() -> Index) -> Arc<Index> {
    let now = stamp(path);
    if let Some((s, map)) = MAPS.lock().unwrap_or_else(|e| e.into_inner()).get(path)
        && Some(*s) == now
    {
        return map.clone();
    }
    let map = Arc::new(read());
    // The stamp read before the file was: a write racing the read leaves a stamp that no longer
    // matches, so the next call reads again rather than trusting a half-old copy.
    if let Some(s) = now {
        MAPS.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), (s, map.clone()));
    }
    map
}

/// `map` was just written to `path`: remember it under the file's new stamp.
pub(super) fn put(path: &Path, map: Index) {
    let mut maps = MAPS.lock().unwrap_or_else(|e| e.into_inner());
    match stamp(path) {
        Some(s) => maps.insert(path.to_path_buf(), (s, Arc::new(map))),
        None => maps.remove(path),
    };
}

/// Something else was written to `path`: forget the copy (the next read loads the file).
pub(super) fn forget(path: &Path) {
    MAPS.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
}

/// `STARBASE_TIMING=1`: one line per whole-tree walk, to see how often and how slow they are.
pub(super) fn timing() -> bool {
    static ON: LazyLock<bool> = LazyLock::new(|| std::env::var("STARBASE_TIMING").is_ok_and(|v| v == "1"));
    *ON
}
