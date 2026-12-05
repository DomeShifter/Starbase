//! A per-account memory of "which pictures may I see" for People (card 257). Working it out
//! checks every picture of the library (its sharing and its file on disk): 0.5 to 0.9 s at 50k
//! pictures, and People asked it on every request (a merge of 20 groups asked it 22 times).
//!
//! Correctness first (the same rules as the Drive's list cache, listcache.rs):
//! - the key holds the server's folder and who is asking, so nobody is ever given another
//!   person's answer;
//! - every request that can change who may see a picture (sharing, moving, renaming, deleting or
//!   binning a file, library folders, accounts: anything but a plain read and People's own saves),
//!   every live save and every file found on disk bumps a count; an answer kept under an older
//!   count is never used again;
//! - the count is read BEFORE the answer is worked out, so an answer that raced a change is kept
//!   under the old count and thrown away;
//! - `TTL` is the backstop for changes made outside the server (files changed by hand);
//! - a picture new to the library is checked when first seen (one picture, not all).

use super::albums::Seen;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(30);
const MAX_ACCOUNTS: usize = 64;

/// Each picture (file id) checked: what I may see of it, or None.
pub(super) type Memo = HashMap<String, Option<Seen>>;
type Entry = (u64, Instant, Arc<Memo>);
static CACHE: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);

pub(super) fn key(a: &crate::App, me: &Option<crate::auth::User>) -> String {
    format!("{}\u{0}{}\u{0}{}", a.store.root.display(), a.auth, me.as_ref().map_or("", |u| u.username.as_str()))
}

/// What this account was last given, if nothing has changed since (and it is fresh).
pub(super) fn get(key: &str) -> Option<(Instant, Arc<Memo>)> {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let (g, at, m) = cache.get(key)?;
    (*g == crate::listcache::vis_start() && at.elapsed() < TTL).then(|| (*at, m.clone()))
}

/// Keeps `old` (made at `at`) plus `new`, worked out under count `gen_at_start`.
pub(super) fn put(key: String, gen_at_start: u64, old: Option<(Instant, Arc<Memo>)>, new: Vec<(String, Option<Seen>)>) {
    if gen_at_start != crate::listcache::vis_start() {
        return;
    }
    // A picture added later never makes the answer live longer than the first check.
    let (at, mut memo) = match old {
        Some((at, m)) => (at, Arc::unwrap_or_clone(m)),
        None => (Instant::now(), Memo::new()),
    };
    memo.extend(new);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= MAX_ACCOUNTS && !cache.contains_key(&key) {
        cache.retain(|_, (g, t, _)| *g == gen_at_start && t.elapsed() < TTL);
        if cache.len() >= MAX_ACCOUNTS {
            cache.clear();
        }
    }
    cache.insert(key, (gen_at_start, at, Arc::new(memo)));
}
