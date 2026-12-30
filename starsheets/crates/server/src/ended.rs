//! Card 547: sign-ins and desktop apps that have ended while their list (sessions.json,
//! devices.json) couldn't be saved. They count for nothing here until the list is saved without them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde_json::{Map, Value};

/// Most of them for one list.
const MOST: usize = 10_000;

/// By list, the hashes that have ended.
static ENDED: LazyLock<Mutex<HashMap<PathBuf, HashSet<String>>>> = LazyLock::new(Mutex::default);

fn all() -> MutexGuard<'static, HashMap<PathBuf, HashSet<String>>> {
    ENDED.lock().unwrap_or_else(|e| e.into_inner())
}

/// These have ended, whatever the list at `path` says.
pub(crate) fn add(path: &Path, hashes: impl IntoIterator<Item = String>) {
    let mut all = all();
    let ended = all.entry(path.to_path_buf()).or_default();
    for hash in hashes {
        if ended.len() < MOST {
            ended.insert(hash);
        }
    }
}

/// Takes them out of `list`, just read from `path`.
pub(crate) fn without(path: &Path, list: &mut Map<String, Value>) {
    if let Some(ended) = all().get(path) {
        list.retain(|hash, _| !ended.contains(hash));
    }
}

/// `list` was saved at `path`: what isn't in it needs no remembering.
pub(crate) fn saved(path: &Path, list: &Map<String, Value>) {
    let mut all = all();
    if let Some(ended) = all.get_mut(path) {
        ended.retain(|hash| list.contains_key(hash));
        if ended.is_empty() {
            all.remove(path);
        }
    }
}
