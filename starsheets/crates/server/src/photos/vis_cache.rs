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
/// (visibility count, listing epoch, first checked at, the answer).
type Entry = (u64, u64, Instant, Arc<Memo>);
static CACHE: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);

/// Card 345 S3: the entry holds the store's listing count (`epoch`, NOT part of the key: a file
/// watcher report must replace an account's answer, never pile a new one up beside it). An answer
/// kept under another count is a miss, so People never keeps what the library dropped.
pub(super) fn key(a: &crate::App, me: &Option<crate::auth::User>) -> String {
    format!("{}\u{0}{}\u{0}{}", a.store.root.display(), a.auth, me.as_ref().map_or("", |u| u.username.as_str()))
}

/// What this account was last given, if nothing has changed since (and it is fresh).
pub(super) fn get(key: &str, epoch: u64) -> Option<(Instant, Arc<Memo>)> {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let (g, ep, at, m) = cache.get(key)?;
    (*g == crate::listcache::vis_start() && *ep == epoch && at.elapsed() < TTL).then(|| (*at, m.clone()))
}

/// Keeps `old` (made at `at`) plus `new`, worked out under count `gen_at_start`.
pub(super) fn put(key: String, gen_at_start: u64, epoch: u64, old: Option<(Instant, Arc<Memo>)>, new: Vec<(String, Option<Seen>)>) {
    if gen_at_start != crate::listcache::vis_start() {
        return;
    }
    // A picture added later never makes the answer live longer than the first check.
    let (at, old_arc) = match old {
        Some((at, m)) => (at, Some(m)),
        None => (Instant::now(), None),
    };
    // Card 341: the answer is remembered once and shared (Arc). When nobody else is reading it,
    // the new pictures are added to that same map under the lock (a few inserts); copying the
    // whole map (100k entries) on every addition made each request cost more as the library grew.
    let (old_arc, new) = match add_in_place(&key, epoch, old_arc, new) {
        Ok(()) => return,
        Err(back) => back,
    };
    // Another request is still reading the old answer (or it was replaced meanwhile): copy
    // outside the lock, so the reader keeps its unchanged snapshot.
    let mut memo = old_arc.map_or_else(Memo::new, Arc::unwrap_or_clone);
    memo.extend(new);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= MAX_ACCOUNTS && !cache.contains_key(&key) {
        cache.retain(|_, (g, ep, t, _)| *g == gen_at_start && *ep == epoch && t.elapsed() < TTL);
        if cache.len() >= MAX_ACCOUNTS {
            cache.clear();
        }
        #[cfg(test)]
        PUSHED_OUT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    cache.insert(key, (gen_at_start, epoch, at, Arc::new(memo)));
}

/// Test hook: how many times a put found the cache full and dropped other accounts' answers. One
/// test process shares this cache across every test's server folders (64 accounts in all), so a
/// test that counts rebuilds must know when ANOTHER test pushed its answers out.
#[cfg(test)]
pub(super) static PUSHED_OUT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Adds `new` to the answer kept for `key` when `old` is exactly that answer (the same Arc, so
/// it was given out under the current count: `put` has just checked it) and no reader holds it. Otherwise hands everything back untouched.
///
/// Safety rule: this must never change the entry's stored count or start time (`entry.0`,
/// `entry.2`; its listing epoch `entry.1` too). `get` rejects any entry whose count or epoch is not the current one or whose start time is
/// older than `TTL`, so an addition can neither make a stale answer look current nor make an
/// answer live longer than its first check.
#[allow(clippy::type_complexity)]
fn add_in_place(
    key: &str,
    epoch: u64,
    old: Option<Arc<Memo>>,
    new: Vec<(String, Option<Seen>)>,
) -> Result<(), (Option<Arc<Memo>>, Vec<(String, Option<Seen>)>)> {
    let Some(old) = old else { return Err((None, new)) };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entry) = cache.get_mut(key) else { return Err((Some(old), new)) };
    if entry.1 != epoch || !Arc::ptr_eq(&entry.3, &old) {
        return Err((Some(old), new));
    }
    drop(old); // the kept answer is now held by the cache alone, unless a reader has it
    match Arc::get_mut(&mut entry.3) {
        Some(memo) => {
            memo.extend(new);
            Ok(())
        }
        None => Err((Some(entry.3.clone()), new)),
    }
}

/// Test hook (card 341): makes the entry kept for `key` look `by` older than it is.
#[cfg(test)]
pub(super) fn backdate(key: &str, by: Duration) {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = cache.get_mut(key) {
        entry.2 = entry.2.checked_sub(by).expect("the clock is older than the backdating");
    }
}

/// Test hook (card 345 S3 review): how many entries are kept for stores under `root`.
#[cfg(test)]
pub(super) fn entries_under(root: &str) -> usize {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).keys().filter(|k| k.starts_with(root)).count()
}
