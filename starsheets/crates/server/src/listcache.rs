//! A short memory for the Drive's two slow answers: the file list (GET /api/files) and the
//! storage total (GET /api/usage). On a network share each takes 0.2 to 1.7 s because it walks
//! the whole tree; the answer is kept per person for a few seconds.
//!
//! Correctness first:
//! - the key holds who is asking (and the server's folder and the whole query), so nobody is
//!   ever given another person's answer;
//! - every request that can change what the list shows (anything but a plain read, and opening a
//!   file, which feeds "Recent") and every live save bumps a counter when it is done; an answer
//!   stored under an older count is never used again, so a person sees their own change at once;
//! - the count is read BEFORE the answer is worked out, so an answer that raced a change is
//!   stored under the old count and thrown away;
//! - the few seconds (`TTL`) are the backstop for changes made outside the server (files put
//!   into the folder by hand).
//!
//! Memory and speed on big libraries (card 273: ~46k files = a 4.2 MB answer that took ~55 MB
//! as a `serde_json::Value`):
//! - the answer is kept as the finished bytes, shared (not copied) by every request that uses it;
//! - one build at a time per key ([`turn`]): requests that come while it is being worked out wait
//!   for it and use its bytes when the build began after they came ([`get_since`]), so twelve at
//!   once cost one build, not twelve.

use axum::body::Bytes;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(5);
const MAX_ENTRIES: usize = 256;

static GEN: AtomicU64 = AtomicU64::new(0);
/// The same for "which pictures may each person see" (People, photos/vis_cache.rs): bumped by
/// every [`changed`], but not by People's own saves (naming, merging, moving faces), which never
/// change who may see a picture.
static VIS: AtomicU64 = AtomicU64::new(0);
type Entry = (u64, Instant, Bytes);
static CACHE: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);
/// One build at a time per key; a key's gate is dropped when nobody holds or waits for it.
static TURNS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);

/// Something that may change the list or the storage total has happened (or is about to).
pub fn changed() {
    #[cfg(test)]
    count_here();
    VIS.fetch_add(1, Ordering::SeqCst);
    GEN.fetch_add(1, Ordering::SeqCst);
}

/// Like [`changed`] for a request that can change the list but never who may see a picture.
pub fn changed_not_visibility() {
    #[cfg(test)]
    count_here();
    GEN.fetch_add(1, Ordering::SeqCst);
}

// Tests (card 390 S4c): the counts above are server-wide and tests run side by side, so each test
// thread counts the changes made on it (a `#[tokio::test]` runs its requests on its own thread).
#[cfg(test)]
thread_local! {
    static HERE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_here() {
    HERE.with(|h| h.set(h.get() + 1));
}

/// Tests: how many times the kept lists were dated on this thread ([`changed`],
/// [`changed_not_visibility`], [`touched`]).
#[cfg(test)]
pub fn changes_here() -> u64 {
    HERE.with(std::cell::Cell::get)
}

/// What one finished request may have changed (card 346 S3). Anything not named here is [`All`]:
/// when in doubt every kept answer goes.
///
/// [`All`]: Touched::All
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touched<'a> {
    /// Anything: every kept answer goes ([`changed`]).
    All,
    /// Only this person's own marks on files (stars, Recent): only their answers go.
    Mine(&'a str),
    /// One file's name or content (file `id`), staying in its folder, so who may see it is the
    /// same: only the whole lists that show it go, and every storage total and every other query.
    File(&'a str),
}

/// Drops the kept answers `t` may have changed. The others are kept: they are moved on to the
/// new count under the same lock as the count moves, so an answer still being worked out (started
/// under the old count) is never kept by it, and an answer already out of date stays out of date.
pub fn touched(t: Touched) {
    #[cfg(test)]
    count_here();
    if let Touched::File(id) = t
        && (id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'))
    {
        return changed();
    }
    if t == Touched::All {
        return changed();
    }
    VIS.fetch_add(1, Ordering::SeqCst);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let old = GEN.fetch_add(1, Ordering::SeqCst);
    // A file no up-to-date list shows: nothing tells who can see it (a name the walk skips, or
    // lists not kept): every answer goes.
    if let Touched::File(id) = t
        && !cache.iter().any(|(k, (g, _, b))| *g >= old && whole_list(k).is_some() && shows(b, id))
    {
        return;
    }
    for (k, (g, _, b)) in cache.iter_mut() {
        if *g >= old && !may_hold(k, b, t) {
            // (Only a test's answer is dated later than now: `put_ahead`.)
            *g = (*g).max(old + 1);
        }
    }
}

/// What a finished `method` request to `/api/<p>` by `me` may have changed (no person: [`Touched::All`]).
/// A star and opening a file (Recent) are the person's own marks; a rename and a save change one
/// file in its own folder. Anything else (moves, deletes, uploads, shares, folders...) is All.
pub fn scope_of<'a>(method: &str, p: &'a [String], me: Option<&'a str>) -> Touched<'a> {
    let Some(me) = me else { return Touched::All };
    match (method, p) {
        ("POST", [f, _, s]) if f == "files" && s == "star" => Touched::Mine(me),
        ("GET", [f, _]) if f == "files" => Touched::Mine(me),
        ("POST", [f, id, s]) if f == "files" && s == "rename" => Touched::File(id),
        ("PUT", [f, id]) if f == "files" && id != "uploads" => Touched::File(id),
        _ => Touched::All,
    }
}

/// The person of a key for the whole list (`files`, no query); None for any other key.
fn whole_list(key: &str) -> Option<&str> {
    let mut parts = key.split('\u{0}');
    let (_root, _outside, viewer, what, query) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    (parts.next().is_none() && what == "files" && query == "[]").then_some(viewer)
}

/// Whether the list bytes hold the file id (as a JSON string).
fn shows(b: &[u8], id: &str) -> bool {
    let quoted = format!("\"{id}\"");
    b.windows(quoted.len()).any(|w| w == quoted.as_bytes())
}

/// Whether the kept answer under `key` may show what `t` changed (unsure: yes).
fn may_hold(key: &str, b: &[u8], t: Touched) -> bool {
    match t {
        Touched::All => true,
        Touched::Mine(me) => key.split('\u{0}').nth(2).is_none_or(|viewer| viewer == me),
        Touched::File(id) => whole_list(key).is_none() || shows(b, id),
    }
}

/// Whether a (non-GET) request leaves who may see each picture alone: People's own saves under
/// `/api/photos/people/` (names, merges, faces moved or marked) only touch the faces database.
pub fn keeps_visibility(p: &[String]) -> bool {
    p.len() >= 2 && p[0] == "photos" && p[1] == "people"
}

/// The visibility count to read before working out who may see what.
pub fn vis_start() -> u64 {
    VIS.load(Ordering::SeqCst)
}

/// Whether a request of this kind can change what the list shows: the route table's `lists`
/// column (card 336 S2); a request with no row, any but a GET.
pub fn may_change(method: &str, p: &[String]) -> bool {
    crate::routes::changes_list(method, p)
}

/// Per store: how many times a folder in it changed outside the server (changesource.rs). It is
/// part of every key of that store, so an answer worked out before the change (even one still
/// being built when it came) is never found again; the global count is left alone, so other
/// stores and the visibility cache keep theirs.
static OUTSIDE: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

fn outside_count(root: &str) -> u64 {
    OUTSIDE.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or(0)
}

/// A folder in the store at `root` changed outside the server. The list is still one answer per
/// person for the whole store, so every answer of that store goes; `folder` is taken now so
/// callers stay the same once the list is kept per folder (card 26, spec v2 step 1).
pub fn folder_changed(root: &std::path::Path, _folder: &str) {
    let root = root.display().to_string();
    *OUTSIDE.lock().unwrap_or_else(|e| e.into_inner()).entry(root.clone()).or_insert(0) += 1;
    let prefix = format!("{root}\u{0}");
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| !k.starts_with(&prefix));
}

/// The key for a cacheable request (the list or the storage total), None for any other.
pub fn key(root: &std::path::Path, viewer: &str, method: &str, p: &[String], q: &HashMap<String, String>) -> Option<String> {
    if method != "GET" || p.len() != 1 || !matches!(p[0].as_str(), "files" | "usage") {
        return None;
    }
    let mut query: Vec<(&String, &String)> = q.iter().collect();
    query.sort();
    let root = root.display().to_string();
    let outside = outside_count(&root);
    Some(format!("{root}\u{0}{outside}\u{0}{viewer}\u{0}{}\u{0}{query:?}", p[0]))
}

/// The count to read before working an answer out.
pub fn start() -> u64 {
    GEN.load(Ordering::SeqCst)
}

/// The kept answer, if nothing has changed since it was worked out.
pub fn get(key: &str) -> Option<Bytes> {
    get_since(key, GEN.load(Ordering::SeqCst))
}

/// The kept answer if it was worked out from a count of at least `gen` (read when the request
/// came in, so every change finished before then is in it), within the few seconds.
pub fn get_since(key: &str, since: u64) -> Option<Bytes> {
    let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let (g, at, b) = cache.get(key)?;
    (*g >= since && at.elapsed() < TTL).then(|| b.clone())
}

/// Keeps a finished answer. It is kept even when something changed while it was worked out:
/// [`get`] then skips it, but requests that were already waiting for it may still use it.
pub fn put(key: String, gen_at_start: u64, b: Bytes) {
    healed(&key);
    let now = GEN.load(Ordering::SeqCst);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    // Card 364 slice 3: answers past the few seconds are never given again ([`get_since`]): they
    // go at every put, not only at MAX_ENTRIES (a 100k list is ~20 MB per person). One worked out
    // before a change is still kept for its few seconds, for the requests already waiting on it.
    cache.retain(|_, (_, at, _)| at.elapsed() < TTL);
    if cache.len() >= MAX_ENTRIES {
        cache.retain(|_, (g, at, _)| *g >= now && at.elapsed() < TTL);
        if cache.len() >= MAX_ENTRIES {
            cache.clear();
        }
    }
    if cache.get(&key).is_some_and(|(g, ..)| *g > gen_at_start) {
        return;
    }
    cache.insert(key, (gen_at_start, Instant::now(), b));
}

/// Tests only: keeps an answer that neither time nor another test's change makes too old; only its
/// own key going out of use ([`folder_changed`]) ends it.
#[cfg(test)]
pub fn put_ahead(key: String, b: Bytes) {
    let far = Instant::now() + Duration::from_secs(3600);
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (u64::MAX / 2, far, b));
}

/// The right to work out this key's answer: held while building, so others wait for it (not
/// for the store lock) and then use what it kept.
pub struct Turn {
    key: String,
    gate: Arc<tokio::sync::Mutex<()>>,
    _guard: Option<tokio::sync::OwnedMutexGuard<()>>,
}

pub async fn turn(key: &str) -> Turn {
    let gate = TURNS.lock().unwrap_or_else(|e| e.into_inner()).entry(key.to_string()).or_default().clone();
    // The Turn exists before the wait, so a request dropped while it waits still cleans up the
    // gate (nobody else needs it by then).
    let mut t = Turn { key: key.to_string(), gate: gate.clone(), _guard: None };
    t._guard = Some(gate.lock_owned().await);
    t
}

/// Card 364 slice 3: one store's whole-tree list builds, one at a time. [`turn`] is per person
/// (per key), so two people asking at once used to build two 100k lists side by side.
static WHOLE_TREE: LazyLock<Mutex<HashMap<std::path::PathBuf, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);

/// Held (on a blocking thread) while one whole-tree list of the store at `root` is built.
pub struct WholeTreeTurn {
    _guard: tokio::sync::OwnedMutexGuard<()>,
    #[cfg(test)]
    root: std::path::PathBuf,
}

pub fn whole_tree_turn(root: &std::path::Path) -> WholeTreeTurn {
    let gate = WHOLE_TREE.lock().unwrap_or_else(|e| e.into_inner()).entry(root.to_path_buf()).or_default().clone();
    let t = WholeTreeTurn {
        _guard: gate.blocking_lock_owned(),
        #[cfg(test)]
        root: root.to_path_buf(),
    };
    #[cfg(test)]
    test_building(&t.root, 1);
    t
}

/// Card 693: the same for measuring the storage total, which doesn't hold the store lock either.
/// Its own line, so the number and the list don't wait for each other. Blocking thread only.
pub fn storage_turn(root: &std::path::Path) -> WholeTreeTurn {
    whole_tree_turn(&root.join(".storage"))
}

#[cfg(test)]
impl Drop for WholeTreeTurn {
    fn drop(&mut self) {
        test_building(&self.root, -1);
    }
}

/// Tests only: per store root, (builds running now, most at once, pause per build in ms).
#[cfg(test)]
type Builds = HashMap<std::path::PathBuf, (i64, i64, u64)>;
#[cfg(test)]
pub static TEST_BUILDS: LazyLock<Mutex<Builds>> = LazyLock::new(Default::default);
#[cfg(test)]
fn test_building(root: &std::path::Path, by: i64) {
    let pause = {
        let mut b = TEST_BUILDS.lock().unwrap();
        let Some(e) = b.get_mut(root) else { return };
        e.0 += by;
        e.1 = e.1.max(e.0);
        e.2
    };
    if by > 0 && pause > 0 {
        std::thread::sleep(Duration::from_millis(pause));
    }
}

/// How long a run of failed builds makes the requests that wait for the same list give up at once.
const FAIL_FOR: Duration = Duration::from_secs(3);
/// Builds that failed one after another, per key: (how many, when the last one failed).
static FAILS: LazyLock<Mutex<HashMap<String, (u32, Instant)>>> = LazyLock::new(Default::default);

/// A build for this key failed. Never kept as an answer: only counted, so that when a second one
/// fails too, the requests still waiting give up quickly instead of each trying (and failing) in turn.
pub fn failed(key: &str) {
    let mut f = FAILS.lock().unwrap_or_else(|e| e.into_inner());
    if f.len() >= MAX_ENTRIES {
        f.retain(|_, (_, at)| at.elapsed() < FAIL_FOR);
    }
    let n = f.get(key).filter(|(_, at)| at.elapsed() < FAIL_FOR).map_or(0, |(n, _)| *n);
    f.insert(key.to_string(), (n + 1, Instant::now()));
}

/// Whether two builds in a row have just failed for this key (a single failure is retried by the
/// next waiter: it may have been a one-off).
pub fn failing(key: &str) -> bool {
    FAILS.lock().unwrap_or_else(|e| e.into_inner()).get(key).is_some_and(|(n, at)| *n >= 2 && at.elapsed() < FAIL_FOR)
}

/// A build worked: forget earlier failures.
fn healed(key: &str) {
    FAILS.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
}

/// Tests only: make the next `n` builds of this key fail; counts the builds tried.
#[cfg(test)]
static FAULTS: LazyLock<Mutex<HashMap<String, (usize, usize)>>> = LazyLock::new(Default::default);
#[cfg(test)]
pub fn test_fault(key: &str, fail_n: usize) {
    FAULTS.lock().unwrap().insert(key.to_string(), (fail_n, 0));
}
/// Tests only: how many builds were tried for this key since [`test_fault`].
#[cfg(test)]
pub fn test_attempts(key: &str) -> usize {
    FAULTS.lock().unwrap().get(key).map_or(0, |(_, n)| *n)
}
/// Tests only: whether this build must fail (and the try is counted).
#[cfg(test)]
pub fn test_should_fail(key: &str) -> bool {
    let mut f = FAULTS.lock().unwrap();
    let Some((left, tried)) = f.get_mut(key) else { return false };
    *tried += 1;
    if *left > 0 {
        *left -= 1;
        return true;
    }
    false
}

impl Drop for Turn {
    fn drop(&mut self) {
        self._guard = None;
        let mut turns = TURNS.lock().unwrap_or_else(|e| e.into_inner());
        // Only this Turn and the map hold the gate: nobody else waits, so it can go.
        if Arc::strong_count(&self.gate) == 2 {
            turns.remove(&self.key);
        }
    }
}

#[cfg(test)]
#[path = "listcache_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "listcache_rows_tests.rs"]
mod rows_tests;

#[cfg(test)]
#[path = "listcache_scope_tests.rs"]
mod scope_tests;
