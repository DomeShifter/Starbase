//! The whole-library Photos list (`GET api/photos?all=1`), built once per person and kept, then
//! only what changed since (`&since=<stamp>`), and the folder counts (`?counts=1`). Card 188.
//!
//! Every write to the index is noted in its [`Journal`] by SQLite's update hook, so no writer
//! can forget to. A poll reads the journal without the index lock: nothing new means the kept
//! list answers; a few changed rows are read again in one query. A reply's `stamp` is
//! `<boot>.<permission count>.<journal number>`: a restart, a permission change, a number the
//! journal no longer reaches back to, or an unknown `stamp` all get the full list (`"full": true`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::Response;
use rusqlite::hooks::Action;
use serde_json::{Value, json};

use super::albums::{Seen, seen_in};
use super::index::{COLUMNS, Row, row};
use super::routes::{iso, photo_json, stack_raw_pairs, stars_of};
use super::visible::Visible;
use super::{Photos, service};
use crate::{App, Shared, auth, error, send_json, sharing};

/// Notes kept: an older `since` gets the full list.
const RING: usize = 20_000;
/// A kept list not asked for in this long is dropped.
const IDLE: Duration = Duration::from_secs(600);
/// All kept lists together stay under this (oldest-used dropped first). Card 364 S2: one
/// 100,000-picture list is ~55-100 MB, so the old 64 MB threw it away on every request. Sized
/// for the design target, 100k pictures and 3 people taking turns (~285 MB): at 256 MB each
/// turn evicted the next person's list and every request rebuilt. Peak measured 1.7 of 3 GB.
const CAP_BYTES: usize = 512 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// A row of `photos` (its rowid) was added, changed or removed.
    Photo(i64),
    /// Some picture's AI tags changed.
    Tags,
}

/// The index's change journal: a numbered ring of notes, one per changed row.
pub struct Journal {
    boot: u64,
    ring: Mutex<Ring>,
    /// Card 312 P2: moves on every write to a table the Look-alikes answer reads (pictures,
    /// sketches, pairs, "Not duplicates" marks, per-shot marks, settings), read lock-free.
    looks: AtomicU64,
}

#[derive(Default)]
struct Ring {
    n: u64,
    notes: VecDeque<(u64, Note)>,
}

/// What changed after a journal number.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    pub now: u64,
    pub rows: Vec<i64>,
    pub tags: bool,
}

impl Journal {
    pub fn new() -> Arc<Journal> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
        Arc::new(Journal {
            boot: t.wrapping_mul(31).wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)),
            ring: Mutex::default(),
            looks: AtomicU64::new(0),
        })
    }

    /// Card 312 P2: the Look-alikes count ([`Journal::looks`]).
    pub fn looks(&self) -> u64 {
        self.looks.load(Ordering::SeqCst)
    }

    fn ring(&self) -> std::sync::MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn note(&self, what: Note) {
        let mut r = self.ring();
        r.n += 1;
        let n = r.n;
        r.notes.push_back((n, what));
        if r.notes.len() > RING {
            r.notes.pop_front();
        }
    }

    /// Marks a picture row changed (a star, or AI tags read again).
    pub fn note_photo(&self, rowid: i64) {
        self.note(Note::Photo(rowid));
    }

    pub fn boot(&self) -> u64 {
        self.boot
    }

    pub fn now(&self) -> u64 {
        self.ring().n
    }

    /// The changes after `since`; `None` when the ring no longer reaches back that far (or
    /// `since` is from the future: another journal's number).
    pub fn since(&self, since: u64) -> Option<Changes> {
        let r = self.ring();
        if since > r.n || r.notes.front().is_some_and(|(k, _)| *k > since + 1) {
            return None;
        }
        let mut c = Changes { now: r.n, ..Default::default() };
        let mut had = HashSet::new();
        for (_, what) in r.notes.iter().rev().take_while(|(k, _)| *k > since) {
            match what {
                Note::Photo(id) if had.insert(*id) => c.rows.push(*id),
                Note::Photo(_) => {}
                Note::Tags => c.tags = true,
            }
        }
        Some(c)
    }

    /// The update hook for the index's connection: notes rows of `photos` and AI tag changes.
    /// Look-alikes (card 312 P2) also moves on Photos being switched on or off for a folder
    /// (`folders`, review r895: that write went unseen unless it came through the API).
    pub(super) fn hook(self: &Arc<Self>) -> impl FnMut(Action, &str, &str, i64) + Send + 'static {
        let j = self.clone();
        move |_, _, table, rowid| match table {
            _ if table == "photos" || table == "settings" || table == "folders" || table.starts_with("lookalike_") => {
                j.looks.fetch_add(1, Ordering::SeqCst);
                if table == "photos" {
                    j.note(Note::Photo(rowid));
                }
            }
            "ai_tags" | "ai_tags_removed" => j.note(Note::Tags),
            _ => {}
        }
    }
}

/// What moves when anyone's permissions may have changed (card 187's counter: every saved
/// share, Locked, folder, account or id-map change).
pub fn perm_key(store: &crate::store::Store) -> u64 {
    sharing::access_gen(&store.root)
}

/// One listed picture, kept small: its reply row (stars and AI tags in) as JSON text plus the
/// few fields the list sorts, stacks and compares on. A parsed row costs ~15x more (19,110
/// pictures: ~110 MB parsed, ~10 MB as text), which pushed a test server past its limit (OOM).
struct Pic {
    path: String,
    json: Box<str>,
    id: Box<str>,
    name: Box<str>,
    folder: Box<str>,
    media: Box<str>,
    modified: i64,
    starred: bool,
    taken: Option<Box<str>>,
    /// The thumbnail key its AI words hang on.
    v: Option<Box<str>>,
    /// Its AI words as JSON text, to see whether they moved.
    ai: Option<Box<str>>,
    /// A raw file: its entry in the jpeg's `stack` (as [`stack_raw_pairs`] makes it), as JSON text.
    stack_file: Option<Box<str>>,
}

impl Pic {
    fn new(path: String, v: &Value) -> Pic {
        let s = |k: &str| -> Box<str> { v[k].as_str().unwrap_or("").into() };
        let media = s("media");
        let stack_file = (&*media == "image/x-raw").then(|| {
            json!({ "id": v["id"], "name": v["name"], "size": v["size"], "media": v["media"], "v": v["v"], "state": v["state"] }).to_string().into()
        });
        Pic {
            json: v.to_string().into(),
            id: s("id"),
            name: s("name"),
            folder: s("folder"),
            media,
            modified: v["modified"].as_i64().unwrap_or(0),
            starred: v["starred"] == true,
            taken: v["taken"].as_str().map(Into::into),
            v: v["v"].as_str().map(Into::into),
            ai: v.get("ai").map(|a| a.to_string().into()),
            stack_file,
            path,
        }
    }

    /// The reply row, parsed (only for the few rows a poll sends).
    fn value(&self) -> Value {
        serde_json::from_str(&self.json).unwrap_or(Value::Null)
    }

    /// (folder, lower-case name without extension): a jpeg and its raw file share it.
    fn stem(&self) -> (String, String) {
        let name = &*self.name;
        (self.folder.to_string(), name.rsplit_once('.').map_or(name, |(s, _)| s).to_lowercase())
    }

    fn bytes(&self) -> usize {
        let o = |t: &Option<Box<str>>| t.as_ref().map_or(0, |t| t.len());
        200 + self.path.len()
            + self.json.len()
            + self.id.len()
            + self.name.len()
            + self.folder.len()
            + self.media.len()
            + o(&self.taken)
            + o(&self.v)
            + o(&self.ai)
            + o(&self.stack_file)
    }
}

/// Pictures made and tagged at a time while a list is built: the parsed rows never all exist at once.
const BATCH: usize = 1000;

/// Card 312 P3.4: what a request narrows the kept list to (Favourites, a typed search), applied over the
/// same visible, stacked rows as the unfiltered list: nothing it keeps was not already in `all=1`.
#[derive(Clone, Default)]
pub(super) struct Filter {
    /// Only the pictures this person starred.
    pub fav: bool,
    /// The search box's words (the app's rule, `starbase_design::photo_search`); empty = no search.
    pub q: String,
}

impl Filter {
    pub(super) fn none(&self) -> bool {
        !self.fav && self.q.trim().is_empty()
    }

    /// Whether row `p` passes (the app's `Shell::rank`, text part: date, then own words, then AI tags).
    fn keeps(&self, p: &Pic) -> bool {
        use starbase_design::photo_search as ps;
        if self.fav && !p.starred {
            return false;
        }
        if self.q.trim().is_empty() {
            return true;
        }
        if let Some(d) = ps::parse_date(&self.q) {
            return ps::year_month(p.taken.as_deref(), p.modified).is_some_and(|ym| d.holds(ym));
        }
        let v = p.value();
        let words = |k: &Value| -> Vec<String> { k.as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).collect() };
        let taken = p.taken.as_deref().unwrap_or("");
        // The day as the grid words it ("12 October 2025"); a picture without a camera date has no day here.
        let day = match (taken.get(0..4), taken.get(5..7), taken.get(8..10)) {
            (Some(y), Some(m), Some(d)) => m
                .parse::<usize>()
                .ok()
                .filter(|m| (1..=12).contains(m))
                .map_or(String::new(), |m| format!("{} {} {y}", d.parse::<u32>().unwrap_or(0), ps::MONTHS[m - 1])),
            _ => String::new(),
        };
        let own = format!(
            "{} {} {} {taken} {day} {}",
            p.name,
            v["gps"]["place"].as_str().unwrap_or(""),
            v["camera"].as_str().unwrap_or(""),
            words(&v["labels"]).join(" ")
        )
        .to_lowercase();
        ps::rank(&own, &words(&v["ai"]), &self.q).is_some()
    }
}

/// Card 312 P3.2: month counts and the (stamp, zone) they were counted for.
type KeptCounts = (String, i64, Vec<(String, u64)>);

/// One person's kept list.
struct Entry {
    boot: u64,
    perm: u64,
    n: u64,
    /// The journal number this list was built at: a client older than that can't be told what left.
    built_at: u64,
    pics: HashMap<i64, Pic>,
    /// Rows that left the list (rowid → picture id), for `removed`.
    gone: HashMap<i64, Vec<String>>,
    /// Paths this person may see → (picture id, may see its position).
    seen: HashMap<String, (String, bool)>,
    /// Card 687: how many of the ids uploads added under `perm` are taken in ([`take_in`]).
    ids_seen: usize,
    /// Ids among those whose folder couldn't be listed: asked again at the next question.
    ids_waiting: Vec<(String, String)>,
    stars: HashSet<String>,
    used: Instant,
    bytes: usize,
    /// Card 312: the folder tree's numbers, kept with the stamp they were counted at (the stamp moves on every write).
    tally: Option<(String, Tally)>,
    /// Card 312 P3.2: the rows bucketed by timeline month, kept with the stamp, zone and order they
    /// were made for, so one month is answered in O(its rows) (the stamp moves on every write).
    months: Option<MonthIx>,
    /// Card 312 P3.2: the month counts, kept with the (stamp, zone) they were counted for.
    month_counts: Option<KeptCounts>,
    /// Card 364 slice 5: the whole list written out as JSON text once, kept with the (stamp, sort,
    /// desc) it was written for and shared (not copied) by every all-photos reply until the stamp
    /// moves. With its row count.
    full: Option<(FullKey, axum::body::Bytes, usize)>,
    /// How many times this list was written out as JSON (a test reads it: a counts poll must not).
    listed: std::sync::atomic::AtomicU64,
}

/// What a kept full text was written for: (stamp, sort, desc).
type FullKey = (String, String, bool);

/// The folder tree's numbers: rows per folder (a stacked RAW is not a row), favourites, rows in all.
#[derive(Clone)]
struct Tally {
    folders: HashMap<String, u64>,
    fav: u64,
    total: u64,
}

impl Entry {
    /// No list yet (`boot` 0 never matches a journal): the next request builds it.
    fn empty() -> Entry {
        Entry {
            boot: 0,
            perm: 0,
            n: 0,
            built_at: 0,
            pics: HashMap::new(),
            gone: HashMap::new(),
            seen: HashMap::new(),
            ids_seen: 0,
            ids_waiting: Vec::new(),
            stars: HashSet::new(),
            used: Instant::now(),
            bytes: 0,
            tally: None,
            months: None,
            month_counts: None,
            full: None,
            listed: Default::default(),
        }
    }

    /// Drops the month buckets and counts (also dropped by the stamp moving; this is belt and braces)
    /// and the kept full text (card 364 slice 5: out of date once rows change, so it is not held
    /// until the next all-photos reply).
    fn forget_months(&mut self) {
        self.months = None;
        self.month_counts = None;
        self.forget_full();
    }

    /// Drops the kept full text (card 364 slice 5) and takes it off [`Entry::bytes`].
    fn forget_full(&mut self) {
        if let Some((_, old, _)) = self.full.take() {
            self.bytes = self.bytes.saturating_sub(old.len());
        }
    }

    /// What the list holds, near enough, for [`CAP_BYTES`].
    fn measure(&mut self) {
        let pics: usize = self.pics.values().map(Pic::bytes).sum();
        let seen: usize = self.seen.iter().map(|(p, (id, _))| 80 + p.len() + id.len()).sum();
        let gone: usize = self.gone.values().flatten().map(|id| 60 + id.len()).sum();
        let full = self.full.as_ref().map_or(0, |(_, text, _)| text.len());
        self.bytes = pics + seen + gone + full;
    }
}

type Key = (usize, String);
static KEPT: LazyLock<Mutex<HashMap<Key, Arc<Mutex<Entry>>>>> = LazyLock::new(Default::default);

fn kept() -> std::sync::MutexGuard<'static, HashMap<Key, Arc<Mutex<Entry>>>> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

fn key_of(svc: &Arc<Photos>, me: Option<&auth::User>) -> Key {
    (Arc::as_ptr(svc) as usize, me.map(|u| u.username.clone()).unwrap_or_default())
}

/// Drops lists unused for [`IDLE`], then the oldest-used until all fit in [`CAP_BYTES`].
/// Never `me`'s list (card 364 S2: the caller is about to use it; dropping it rebuilt a big
/// library's list on every request) nor a list in use (locked: its holder keeps it alive anyway).
/// The cap counts the lists of `me`'s library (a server runs one; a test process runs many side
/// by side, and their lists must not push each other out).
fn evict(all: &mut HashMap<Key, Arc<Mutex<Entry>>>, me: &Key) {
    let mut sizes: Vec<(Key, Instant, usize)> = all.iter().filter_map(|(k, e)| e.try_lock().ok().map(|e| (k.clone(), e.used, e.bytes))).collect();
    sizes.retain(|(k, used, _)| {
        let old = k != me && used.elapsed() > IDLE;
        if old {
            all.remove(k);
        }
        !old && k.0 == me.0
    });
    sizes.sort_by_key(|s| s.1);
    let mut total: usize = sizes.iter().map(|s| s.2).sum();
    for (k, _, b) in sizes {
        if total <= CAP_BYTES {
            break;
        }
        if &k == me {
            continue;
        }
        all.remove(&k);
        total -= b;
    }
}

/// Throws this library's kept lists away, as eviction does (tests). Only this library's: other
/// tests in the same process keep theirs (card 364 S2: a global clear rebuilt their lists).
#[cfg(test)]
pub fn drop_kept(svc: &Arc<Photos>) {
    kept().retain(|k, _| k.0 != Arc::as_ptr(svc) as usize);
}

/// How many kept lists there are and their size together (tests).
#[cfg(test)]
pub fn kept_size() -> (usize, usize) {
    let all = kept();
    (all.len(), all.values().filter_map(|e| e.try_lock().ok().map(|e| e.bytes)).sum())
}

/// Tests (card 364 S2): full list builds per (library, person), and a size multiplier per
/// library so a small fake library counts as a big one against [`CAP_BYTES`].
#[cfg(test)]
static BUILDS: LazyLock<Mutex<HashMap<Key, u64>>> = LazyLock::new(Default::default);
#[cfg(test)]
static SCALE: LazyLock<Mutex<HashMap<usize, usize>>> = LazyLock::new(Default::default);
/// Tests: libraries whose next index read for a list fails (taken out as it is used).
#[cfg(test)]
static FAIL_ROWS: LazyLock<Mutex<HashSet<usize>>> = LazyLock::new(Default::default);

/// Tests: how many times `username`'s full list was built from scratch.
#[cfg(test)]
pub(super) fn builds(svc: &Arc<Photos>, username: &str) -> u64 {
    BUILDS.lock().unwrap_or_else(|e| e.into_inner()).get(&(Arc::as_ptr(svc) as usize, username.to_string())).copied().unwrap_or(0)
}

/// Tests: every kept list of this library counts `times` its size against the cap.
#[cfg(test)]
pub(super) fn count_as(svc: &Arc<Photos>, times: usize) {
    SCALE.lock().unwrap_or_else(|e| e.into_inner()).insert(Arc::as_ptr(svc) as usize, times);
}

/// Tests: the next list read of this library's index fails.
#[cfg(test)]
pub(super) fn fail_next_rows(svc: &Arc<Photos>) {
    FAIL_ROWS.lock().unwrap_or_else(|e| e.into_inner()).insert(Arc::as_ptr(svc) as usize);
}

#[cfg(test)]
pub(super) fn take_fail_rows(svc: &Photos) -> bool {
    FAIL_ROWS.lock().unwrap_or_else(|e| e.into_inner()).remove(&(svc as *const Photos as usize))
}

/// Tests (card 364 slice 4c-2): libraries whose next read of changed rows by id (a kept list's
/// refresh) fails (taken out as it is used).
#[cfg(test)]
static FAIL_BY_ID: LazyLock<Mutex<HashSet<usize>>> = LazyLock::new(Default::default);

/// Tests: the next refresh read of this library's changed rows fails.
#[cfg(test)]
pub(super) fn fail_next_by_id(svc: &Arc<Photos>) {
    FAIL_BY_ID.lock().unwrap_or_else(|e| e.into_inner()).insert(Arc::as_ptr(svc) as usize);
}

#[cfg(test)]
fn take_fail_by_id(svc: &Photos) -> bool {
    FAIL_BY_ID.lock().unwrap_or_else(|e| e.into_inner()).remove(&(svc as *const Photos as usize))
}

/// Tests: notes a build and applies the library's size multiplier.
#[cfg(test)]
fn test_note(key: &Key, e: &mut Entry, built: Option<&str>) {
    if let Some(why) = built {
        *BUILDS.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default() += 1;
        let others = kept_size();
        WHY.lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), format!("last build: {why}; other kept lists then: {} totalling {} MB", others.0, others.1 >> 20));
    }
    if let Some(&x) = SCALE.lock().unwrap_or_else(|e| e.into_inner()).get(&key.0) {
        e.measure();
        e.bytes *= x;
    }
}

#[cfg(test)]
static WHY: LazyLock<Mutex<HashMap<Key, String>>> = LazyLock::new(Default::default);

/// Tests: the counted size of `username`'s kept list (None = not kept, or in use).
#[cfg(test)]
pub(super) fn kept_bytes(svc: &Arc<Photos>, username: &str) -> Option<usize> {
    kept().get(&(Arc::as_ptr(svc) as usize, username.to_string())).and_then(|e| e.try_lock().ok().map(|e| e.bytes))
}

/// Tests: why `username`'s list was last built, and its kept size now (for failure messages).
#[cfg(test)]
pub(super) fn build_why(svc: &Arc<Photos>, username: &str) -> String {
    let key = (Arc::as_ptr(svc) as usize, username.to_string());
    let size = kept_bytes(svc, username).map(|b| b >> 20);
    let why = WHY.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned().unwrap_or_default();
    format!("{why}; its kept size now: {size:?} MB")
}

/// Tests: runs eviction over made-up lists (name, bytes, idle seconds, in use = locked) for a
/// request by `me`, on a map of its own; returns the names kept, sorted. A name starting
/// "other-" is a list of another library.
#[cfg(test)]
pub(super) fn evict_case(lists: &[(&str, usize, u64, bool)], me: &str) -> Vec<String> {
    let key = |name: &str| -> Key { (if name.starts_with("other-") { 2 } else { 1 }, name.to_string()) };
    let mut all: HashMap<Key, Arc<Mutex<Entry>>> = HashMap::new();
    for (name, bytes, idle, _) in lists {
        let mut e = Entry::empty();
        e.bytes = *bytes;
        e.used = Instant::now().checked_sub(Duration::from_secs(*idle)).unwrap_or_else(Instant::now);
        all.insert(key(name), Arc::new(Mutex::new(e)));
    }
    let held: Vec<Arc<Mutex<Entry>>> = lists.iter().filter(|l| l.3).map(|l| all[&key(l.0)].clone()).collect();
    let guards: Vec<_> = held.iter().map(|e| e.lock().unwrap()).collect();
    evict(&mut all, &key(me));
    drop(guards);
    let mut kept: Vec<String> = all.into_keys().map(|k| k.1).collect();
    kept.sort();
    kept
}

/// Puts each picture's AI words in (`"ai"`), or takes stale ones out. Only while AI tags are on.
fn add_tags(svc: &Photos, vals: &mut [&mut Value]) {
    if !svc.tags_on() {
        return;
    }
    let want: HashSet<String> = vals.iter().filter_map(|p| p["v"].as_str().map(str::to_string)).collect();
    let model = svc.tags_model();
    let found = svc.with_db(|ix| super::tags::words_by_tag(ix, model, want.iter().map(String::as_str)));
    for p in vals.iter_mut() {
        match p["v"].as_str().and_then(|v| found.get(v)) {
            Some(w) => p["ai"] = json!(w),
            None => {
                if let Some(o) = p.as_object_mut() {
                    o.remove("ai");
                }
            }
        }
    }
}

/// The reply row for an index row, with the star in (tags come after, in a batch).
fn pic_of(svc: &Photos, mut r: Row, id: &str, gps: bool, stars: &HashSet<String>) -> (String, Value) {
    svc.video_fields(&mut r);
    let mut v = photo_json(&r, id, gps);
    v["starred"] = json!(stars.contains(&format!("f:{id}")));
    (r.path, v)
}

/// Tags a batch of reply rows, then keeps them as text. Returns the time the tags took.
fn keep(svc: &Photos, batch: &mut Vec<(i64, (String, Value))>, pics: &mut HashMap<i64, Pic>) -> Duration {
    let t0 = Instant::now();
    add_tags(svc, &mut batch.iter_mut().map(|(_, (_, v))| v).collect::<Vec<_>>());
    let took = t0.elapsed();
    for (rowid, (path, v)) in batch.drain(..) {
        pics.insert(rowid, Pic::new(path, &v));
    }
    took
}

/// Reads every kept picture's AI words again (not the `skip` ones, just read). Returns the rows
/// whose words moved (their text is made again).
fn retag(svc: &Photos, pics: &mut HashMap<i64, Pic>, skip: &HashSet<i64>) -> Vec<i64> {
    if !svc.tags_on() {
        return Vec::new();
    }
    let want: HashSet<String> = pics.iter().filter(|(k, _)| !skip.contains(*k)).filter_map(|(_, p)| p.v.as_deref().map(str::to_string)).collect();
    let model = svc.tags_model();
    let found = svc.with_db(|ix| super::tags::words_by_tag(ix, model, want.iter().map(String::as_str)));
    let mut moved = Vec::new();
    for (k, p) in pics.iter_mut().filter(|(k, _)| !skip.contains(*k)) {
        let ai: Option<Box<str>> = p.v.as_deref().and_then(|v| found.get(v)).map(|w| json!(w).to_string().into());
        if ai != p.ai {
            let mut v = p.value();
            match found.get(p.v.as_deref().unwrap_or("")).filter(|_| ai.is_some()) {
                Some(w) => v["ai"] = json!(w),
                None => {
                    if let Some(o) = v.as_object_mut() {
                        o.remove("ai");
                    }
                }
            }
            *p = Pic::new(std::mem::take(&mut p.path), &v);
            moved.push(*k);
        }
    }
    moved
}

/// Per-step times of one full build, for the log line (card 188 step 0).
#[derive(Default)]
pub struct Timing {
    pub access_ms: u128,
    pub seen_ms: u128,
    pub rows_ms: u128,
    pub json_ms: u128,
    pub tags_ms: u128,
}

/// Builds a person's list from scratch: who may see what, one read of the index, the rows.
/// Card 344 S4: only giving ids to pictures in extra folders holds the store lock (it writes the
/// id map, at most once per finished scan). Who may see what is read from the kept view and
/// every picture is checked WITHOUT the lock, as Moments does (events.rs): at 100k pictures that
/// work held the lock 103-231 ms per first list. `perm` was read BEFORE this read (`with_current`)
/// and the list is kept under it: a change racing the build leaves the list under the old
/// number, so the next request builds it again and never answers from it as current.
fn build(a: &App, svc: &Photos, me: Option<&auth::User>, stars: HashSet<String>, perm: u64, t: &mut Timing) -> Result<Entry, Unreadable> {
    {
        let _g = a.lock.lock().unwrap_or_else(|e| e.into_inner());
        super::give_mount_ids(&a.store);
    }
    let t0 = Instant::now();
    // Before the view: an id added after this is taken in at the next question ([`take_in`]).
    let ids_seen = sharing::ids_position(&a.store.root, perm);
    let acc = sharing::Access::cached(&a.store, a.auth, me, false);
    t.access_ms = t0.elapsed().as_millis();
    let t0 = Instant::now();
    // The one Photos rule (card 345 S2): my library, each folder listed once (card 187).
    let mine: Vec<Seen> = Visible::library(a, &acc, svc);
    t.seen_ms = t0.elapsed().as_millis();
    #[cfg(test)]
    mid_build(&a.store.root);
    Ok(Entry { ids_seen, ..entry_of(svc, mine, stars, perm, t)? })
}

/// Tests (card 344 S4): a change to run once in the next list build for the store at this root,
/// after who may see what was read and before the list is kept (a change racing the build).
#[cfg(test)]
type MidBuild = Vec<(std::path::PathBuf, Box<dyn FnOnce() + Send>)>;
#[cfg(test)]
static MID_BUILD: LazyLock<Mutex<MidBuild>> = LazyLock::new(Default::default);

/// Tests only (card 364 slice 2): the store-lock timing test and the big kept-list tests take
/// turns, so a 2,500-file build running in parallel never counts as lock hold in the timing test.
#[cfg(test)]
pub(crate) static TIMED_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Tests outside this file: [`MID_BUILD`]'s next change for the store at `root`.
#[cfg(test)]
pub(super) fn at_mid_build(root: &std::path::Path, f: impl FnOnce() + Send + 'static) {
    MID_BUILD.lock().unwrap_or_else(|e| e.into_inner()).push((root.to_path_buf(), Box::new(f)));
}

#[cfg(test)]
fn mid_build(root: &std::path::Path) {
    let f = {
        let mut all = MID_BUILD.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().position(|(r, _)| r == root).map(|i| all.remove(i).1)
    };
    if let Some(f) = f {
        f();
    }
}

fn entry_of(svc: &Photos, mine: Vec<Seen>, stars: HashSet<String>, perm: u64, t: &mut Timing) -> Result<Entry, Unreadable> {
    let t0 = Instant::now();
    // Who may see what, made first: `mine` is gone before any row is read (card 364 S2).
    let seen: HashMap<String, (String, bool)> = mine.into_iter().map(|(id, path, gps)| (path, (id, gps))).collect();
    let mut pics = HashMap::with_capacity(seen.len());
    let mut batch = Vec::with_capacity(BATCH);
    let mut tags = Duration::ZERO;
    let mut reads = Duration::ZERO;
    // The index a batch at a time, by id (never every row at once). The journal number is read
    // under the index lock with the first batch: a write after it, to a row already read or
    // still to come, is in the next poll's changes (a refresh reads that row again).
    let mut n = None;
    let mut after = i64::MIN;
    loop {
        let t1 = Instant::now();
        let got = svc.with_db(|ix| {
            n.get_or_insert_with(|| svc.journal().now());
            ix.rows_after(after, BATCH)
        });
        #[cfg(test)]
        let got = if take_fail_rows(svc) { Err(rusqlite::Error::InvalidQuery) } else { got };
        reads += t1.elapsed();
        let rows = match got {
            Ok(rows) => rows,
            Err(err) => {
                // Fails closed: nothing is kept (the slot stays `boot` 0), so the next request
                // reads again, and this one answers 503, never a half or empty list (card 364 4c-2).
                eprintln!("Photos: couldn't read the index for a list: {err}");
                return Err(Unreadable);
            }
        };
        let Some(last) = rows.last().map(|r| r.id) else { break };
        let more = rows.len() >= BATCH;
        for r in rows {
            if let Some((id, gps)) = seen.get(&r.path) {
                batch.push((r.id, pic_of(svc, r, id, *gps, &stars)));
                if batch.len() >= BATCH {
                    tags += keep(svc, &mut batch, &mut pics);
                }
            }
        }
        after = last;
        if !more {
            break;
        }
    }
    let n = n.unwrap_or_else(|| svc.journal().now());
    tags += keep(svc, &mut batch, &mut pics);
    t.rows_ms = reads.as_millis();
    t.tags_ms = tags.as_millis();
    t.json_ms = t0.elapsed().saturating_sub(tags + reads).as_millis();
    let mut e = Entry {
        boot: svc.journal().boot(),
        perm,
        n,
        built_at: n,
        pics,
        gone: HashMap::new(),
        seen,
        ids_seen: 0,
        ids_waiting: Vec::new(),
        stars,
        used: Instant::now(),
        bytes: 0,
        tally: None,
        months: None,
        month_counts: None,
        full: None,
        listed: Default::default(),
    };
    e.measure();
    Ok(e)
}

/// The index could not be read for a kept-list reply (card 364 slice 4c-2): the reply is
/// [`unreadable`] (503), never an empty list that looks like "no pictures".
#[derive(Debug)]
pub(super) struct Unreadable;

/// The reply for [`Unreadable`]: 503 with the usual error body (the app shows its error and
/// keeps what it showed).
pub(super) fn unreadable() -> Response<Body> {
    error(503, "Photos couldn't read its index just now. Try again shortly.")
}

/// Card 687: takes the pictures uploaded since into who may see what ([`Entry::seen`]), by the rule the
/// list was built with ([`Visible::library_check`]). An upload moves no permission count (card 276), so
/// nothing else tells a kept list of it. Call before [`refresh`]: a row that is there already is noted in
/// the journal, as a star is, and read by it, so the stamp moves and the page hears of the picture.
/// `false` = the list must be built again.
fn take_in(a: &App, svc: &Photos, me: Option<&auth::User>, e: &mut Entry) -> bool {
    let Some((upto, added)) = sharing::ids_added(&a.store.root, e.perm, e.ids_seen) else { return false };
    let mut ids = std::mem::take(&mut e.ids_waiting);
    // Cheap, before any view or folder is read. A folder switched on later moves the count.
    ids.extend(added.into_iter().filter(|(_, path)| super::media_of(path).is_some() && svc.covers(path)));
    e.ids_seen = upto;
    if ids.is_empty() {
        return true;
    }
    // This view may be newer than `perm`: it lets in no more than it may now, and the count that moved
    // has the list built again at the next question.
    let acc = sharing::Access::cached(&a.store, a.auth, me, false);
    let mut check = Visible::library_check(a, &acc, svc);
    let mut fresh: Vec<String> = Vec::new();
    for (id, at) in ids {
        match check.has(&id) {
            Some((id, path, gps)) => match e.seen.get(&path) {
                Some((had, _)) if *had == id => {}
                // Another picture was here: what the list says of this place is out of date.
                Some(_) => return false,
                None => {
                    e.bytes += 80 + path.len() + id.len();
                    e.seen.insert(path.clone(), (id, gps));
                    fresh.push(path);
                }
            },
            None if check.only_its_folder_refuses(&id) => e.ids_waiting.push((id, at)),
            None => {}
        }
    }
    if fresh.is_empty() {
        return true;
    }
    // One without a row yet is noted when its row is written.
    let Ok(rows) = svc.rows_of_paths(&fresh.iter().map(String::as_str).collect::<Vec<_>>()) else { return false };
    for r in rows {
        svc.journal().note_photo(r.id);
    }
    true
}

/// Brings a kept list up to the journal's present. `false` = it can't be (too far behind, or
/// the changed rows could not be read: the list is then built again, never trimmed by a guess).
fn refresh(svc: &Photos, e: &mut Entry, stars: HashSet<String>) -> bool {
    let j = svc.journal().clone();
    if stars != e.stars {
        let moved: HashSet<&String> = stars.symmetric_difference(&e.stars).collect();
        for (rowid, p) in &e.pics {
            if moved.contains(&format!("f:{}", p.id)) {
                j.note_photo(*rowid);
            }
        }
        e.stars = stars;
        e.forget_months();
    }
    for _ in 0..3 {
        let Some(c) = j.since(e.n) else { return false };
        if c.rows.is_empty() && !c.tags {
            return true;
        }
        // Rows are about to change: the month buckets are made again on the next month asked.
        e.forget_months();
        let got = svc.with_db(|ix| {
            let c = j.since(e.n)?;
            Some((rows_by_id(ix, &c.rows), c))
        });
        #[cfg(test)]
        let got = if take_fail_by_id(svc) { got.map(|(_, c)| (Err(rusqlite::Error::InvalidQuery), c)) } else { got };
        let Some((rows, c)) = got else { return false };
        // Card 364 slice 4c-2: a row that could not be read is not gone. Refused: the list is
        // built again from the whole index (or that read fails and the reply is 503).
        let rows = match rows {
            Ok(rows) => rows,
            Err(err) => {
                eprintln!("Photos: couldn't read changed rows for a kept list: {err}");
                return false;
            }
        };
        let mut fresh: HashSet<i64> = HashSet::new();
        let mut batch = Vec::new();
        let mut found: HashMap<i64, Row> = rows.into_iter().map(|r| (r.id, r)).collect();
        for rowid in &c.rows {
            match found.remove(rowid).and_then(|r| e.seen.get(&r.path).cloned().map(|s| (r, s))) {
                Some((r, (id, gps))) => {
                    // The index reuses a freed rowid: a different picture there means the old one left.
                    if let Some(old) = e.pics.get(rowid).filter(|o| o.path != r.path) {
                        e.gone.entry(*rowid).or_default().push(old.id.to_string());
                    }
                    batch.push((*rowid, pic_of(svc, r, &id, gps, &e.stars)));
                    fresh.insert(*rowid);
                    if batch.len() >= BATCH {
                        keep(svc, &mut batch, &mut e.pics);
                    }
                }
                None => {
                    if let Some(p) = e.pics.remove(rowid) {
                        e.gone.entry(*rowid).or_default().push(p.id.to_string());
                    }
                }
            }
        }
        keep(svc, &mut batch, &mut e.pics);
        if c.tags {
            // Tags were read again somewhere: compare every picture's words, note the ones
            // that moved (every person's kept list then reads those rows again).
            for k in retag(svc, &mut e.pics, &fresh) {
                j.note_photo(k);
            }
        }
        e.measure();
        e.n = c.now;
    }
    // Three rounds and still moving (a busy writer): what is in hand is right up to `e.n`.
    true
}

/// The rows with these rowids, in one query per 500. Any failed read (a chunk, or one row of
/// it) is an error, never a shorter list: a missing row reads as "gone" (card 364 slice 4c-2).
fn rows_by_id(ix: &super::index::Index, ids: &[i64]) -> rusqlite::Result<Vec<Row>> {
    let mut out = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut st = ix.conn().prepare(&format!("SELECT {COLUMNS} FROM photos WHERE id IN ({marks})"))?;
        for r in st.query_map(rusqlite::params_from_iter(chunk.iter()), row)? {
            out.push(r?);
        }
    }
    Ok(out)
}

/// The full list as JSON text: sorted as the folder listing sorts ((key, path), each made once),
/// raw files stacked under their jpeg as [`stack_raw_pairs`] does, written straight from the
/// kept text (no parsed copy of the list). Returns the text and how many rows it has.
fn full_json(e: &Entry, sort: &str, desc: bool) -> (String, usize) {
    e.listed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    rows_json(e, sort, desc, |_| true)
}

/// Card 364 slice 5: the full list text for (stamp, sort, desc), written once and then shared by
/// every reply until the stamp moves (a cheap clone of the same bytes, never a second copy).
/// Text that is not JSON is never kept or sent: it answers `[]`, as the reply always did.
fn full_kept(e: &mut Entry, sort: &str, desc: bool) -> (axum::body::Bytes, usize) {
    let key: FullKey = (gen_of(e), sort.to_string(), desc);
    if let Some((k, text, n)) = &e.full
        && *k == key
    {
        return (text.clone(), *n);
    }
    // The old text goes before the new one is written: never two in memory at once (a reply
    // still sending it keeps its own clone until it is sent).
    e.forget_full();
    let (text, n) = full_json(e, sort, desc);
    let text = json_or_empty(text);
    e.bytes += text.len();
    e.full = Some((key, text.clone(), n));
    (text, n)
}

/// Card 312 P3: the timeline month of a row for a viewer `tz` seconds east of UTC ("YYYY-MM"),
/// by the app's rule (timeline.rs `day_of`): the taken date as the camera wrote it, else the
/// modified time on the viewer's clock; "" = No date.
pub(super) fn month_of(taken: Option<&str>, modified: i64, tz: i64) -> String {
    if let Some(t) = taken
        && let (Some(y), Some(m), Some(d)) = (t.get(0..4), t.get(5..7), t.get(8..10))
        && let (Ok(y), Ok(m), Ok(d)) = (y.parse::<i32>(), m.parse::<u32>(), d.parse::<u32>())
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
    {
        return format!("{y:04}-{m:02}");
    }
    if modified > 0 { super::routes::iso(modified + tz)[..7].to_string() } else { String::new() }
}

/// The list's rows (a stacked RAW is not a row) counted per timeline month, newest month first, "" last.
fn month_counts(e: &Entry, tz: i64) -> Vec<(String, u64)> {
    let all: Vec<&Pic> = e.pics.values().collect();
    let (_, hidden) = stacked(&all);
    let mut n: HashMap<String, u64> = HashMap::new();
    for p in all.iter().enumerate().filter(|(i, _)| !hidden.contains(i)).map(|(_, p)| p) {
        *n.entry(month_of(p.taken.as_deref(), p.modified, tz)).or_default() += 1;
    }
    let mut out: Vec<(String, u64)> = n.into_iter().collect();
    out.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| b.0.cmp(&a.0)));
    out
}

/// The rows `keep` lets through, in list order, as JSON text (stacks worked out over the whole list,
/// so a RAW rides on its JPEG whatever month it was taken in).
fn rows_json(e: &Entry, sort: &str, desc: bool, keep: impl Fn(&Pic) -> bool) -> (String, usize) {
    let all: Vec<&Pic> = sorted(e, sort, desc).into_iter().map(|(_, p)| p).collect();
    let (stacks, hidden) = stacked(&all);
    let mut out = String::with_capacity(e.pics.values().map(|p| p.json.len() + 1).sum::<usize>() + 2);
    out.push('[');
    let mut n = 0;
    for (i, p) in all.iter().enumerate() {
        if hidden.contains(&i) || !keep(p) {
            continue;
        }
        if n > 0 {
            out.push(',');
        }
        n += 1;
        match stacks.get(&i) {
            // A row is an object: its closing brace makes way for the stack.
            Some(s) if p.json.ends_with('}') => {
                out.push_str(&p.json[..p.json.len() - 1]);
                out.push_str(",\"stack\":[");
                out.push_str(&s.join(","));
                out.push_str("]}");
            }
            _ => out.push_str(&p.json),
        }
    }
    out.push(']');
    (out, n)
}

/// The list's pictures (with their rowids) in list order: the folder listing's (key, path) sort.
fn sorted<'a>(e: &'a Entry, sort: &str, desc: bool) -> Vec<(i64, &'a Pic)> {
    let mut all: Vec<(i64, &Pic)> = e.pics.iter().map(|(k, p)| (*k, p)).collect();
    all.sort_by_cached_key(|(_, p)| {
        let k = match sort {
            "name" => p.name.to_lowercase(),
            "modified" => format!("{:020}", p.modified),
            _ => p.taken.as_deref().map(|t| t.chars().take(19).collect()).unwrap_or_else(|| iso(p.modified)),
        };
        (k, p.path.clone())
    });
    if desc {
        all.reverse();
    }
    all
}

/// Card 312 P3.2: one list's rows bucketed by timeline month, made once per (stamp, zone, order)
/// by one pass of the scan's own rules ([`sorted`], [`stacked`], [`month_of`]); a month is then
/// written out in O(its rows). Each row: its rowid and its stacked RAW files' rowids, in list order.
struct MonthIx {
    key: (String, i64, String, bool),
    rows: HashMap<String, Vec<(i64, Vec<i64>)>>,
}

impl MonthIx {
    fn make(e: &Entry, key: (String, i64, String, bool)) -> MonthIx {
        let all = sorted(e, &key.2, key.3);
        let pics: Vec<&Pic> = all.iter().map(|(_, p)| *p).collect();
        let (stacks, hidden) = stack_ix(&pics);
        let mut raws: HashMap<usize, Vec<i64>> = stacks.into_iter().map(|(j, r)| (j, r.into_iter().map(|i| all[i].0).collect())).collect();
        let mut rows: HashMap<String, Vec<(i64, Vec<i64>)>> = HashMap::new();
        for (i, (rowid, p)) in all.iter().enumerate() {
            if hidden.contains(&i) {
                continue;
            }
            rows.entry(month_of(p.taken.as_deref(), p.modified, key.1)).or_default().push((*rowid, raws.remove(&i).unwrap_or_default()));
        }
        MonthIx { key, rows }
    }

    fn bytes(&self) -> usize {
        self.rows.iter().map(|(m, r)| 64 + m.len() + r.iter().map(|(_, s)| 40 + 8 * s.len()).sum::<usize>()).sum()
    }
}

/// One month's rows as JSON text, from the month buckets (made first if missing or out of date):
/// the same text [`rows_json`] writes with a month filter.
fn month_json(e: &mut Entry, sort: &str, desc: bool, month: &str, tz: i64, filt: &Filter) -> (String, usize) {
    make_month_ix(e, sort, desc, tz);
    let Some(ix) = e.months.as_ref() else { return ("[]".into(), 0) };
    let rows = ix.rows.get(month).map_or(&[][..], Vec::as_slice);
    let mut out = String::from("[");
    let mut n = 0;
    for (rowid, raws) in rows {
        let Some(p) = e.pics.get(rowid).filter(|p| filt.keeps(p)) else { continue };
        if n > 0 {
            out.push(',');
        }
        n += 1;
        let stack: Vec<&str> = raws.iter().filter_map(|r| e.pics.get(r).and_then(|r| r.stack_file.as_deref())).collect();
        if !stack.is_empty() && p.json.ends_with('}') {
            // A row is an object: its closing brace makes way for the stack.
            out.push_str(&p.json[..p.json.len() - 1]);
            out.push_str(",\"stack\":[");
            out.push_str(&stack.join(","));
            out.push_str("]}");
        } else {
            out.push_str(&p.json);
        }
    }
    out.push(']');
    (out, n)
}

/// The month buckets for (stamp, zone, order), made first if missing or out of date.
fn make_month_ix(e: &mut Entry, sort: &str, desc: bool, tz: i64) {
    let key = (gen_of(e), tz, sort.to_string(), desc);
    if !e.months.as_ref().is_some_and(|m| m.key == key) {
        e.months = None;
        let ix = MonthIx::make(e, key);
        e.measure();
        e.bytes += ix.bytes();
        e.months = Some(ix);
    }
}

/// Card 312 P3.4: the month counts of the rows that pass `filt` (months with none are left out), newest first, "" last.
fn month_counts_filtered(e: &mut Entry, tz: i64, filt: &Filter) -> Vec<(String, u64)> {
    make_month_ix(e, "taken", false, tz);
    let Some(ix) = e.months.as_ref() else { return Vec::new() };
    let mut out: Vec<(String, u64)> = ix
        .rows
        .iter()
        .map(|(m, rows)| (m.clone(), rows.iter().filter(|(id, _)| e.pics.get(id).is_some_and(|p| filt.keeps(p))).count() as u64))
        .filter(|(_, n)| *n > 0)
        .collect();
    out.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| b.0.cmp(&a.0)));
    out
}

/// The month counts, kept per (stamp, zone).
fn month_counts_kept(e: &mut Entry, tz: i64) -> Vec<(String, u64)> {
    let stamp = gen_of(e);
    if !e.month_counts.as_ref().is_some_and(|(g, z, _)| *g == stamp && *z == tz) {
        e.month_counts = Some((stamp, tz, month_counts(e, tz)));
    }
    e.month_counts.as_ref().map(|(_, _, c)| c.clone()).unwrap_or_default()
}

/// Which pictures ride on a JPEG as a stack: (JPEG's index -> its RAW files' text, the RAW files'
/// indexes, which leave the list).
fn stacked<'a>(all: &[&'a Pic]) -> (HashMap<usize, Vec<&'a str>>, HashSet<usize>) {
    let (stacks, hidden) = stack_ix(all);
    let stacks = stacks.into_iter().map(|(j, r)| (j, r.into_iter().filter_map(|i| all[i].stack_file.as_deref()).collect())).collect();
    (stacks, hidden)
}

/// [`stacked`] by position: (JPEG's index -> its RAW files' indexes in list order, the RAW files' indexes).
fn stack_ix(all: &[&Pic]) -> (HashMap<usize, Vec<usize>>, HashSet<usize>) {
    let mut jpegs: HashMap<(String, String), usize> = HashMap::new();
    for (i, p) in all.iter().enumerate() {
        if &*p.media == "image/jpeg" {
            jpegs.entry(p.stem()).or_insert(i);
        }
    }
    let mut stacks: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut hidden = HashSet::new();
    for (i, p) in all.iter().enumerate() {
        if p.stack_file.is_none() {
            continue;
        }
        if let Some(&j) = jpegs.get(&p.stem()) {
            stacks.entry(j).or_default().push(i);
            hidden.insert(i);
        }
    }
    (stacks, hidden)
}

fn gen_of(e: &Entry) -> String {
    format!("{:x}.{}.{}", e.boot, e.perm, e.n)
}

/// `"<boot>.<perm>.<n>"` → its parts.
fn parse_gen(g: &str) -> Option<(u64, u64, u64)> {
    let mut it = g.split('.');
    let b = u64::from_str_radix(it.next()?, 16).ok()?;
    let p = it.next()?.parse().ok()?;
    let n = it.next()?.parse().ok()?;
    it.next().is_none().then_some((b, p, n))
}

/// The changes after `since` as a reply: changed rows (raw+JPEG pairs whole) and removed ids.
fn diff(svc: &Photos, e: &Entry, since: u64) -> Option<(Vec<Value>, Vec<String>)> {
    let c = svc.journal().since(since)?;
    // Only what the kept list has taken in (it may be a little behind the journal).
    let rows = c.rows;
    let mut want: HashSet<(String, String)> = HashSet::new();
    let mut changed_ids: HashSet<&str> = HashSet::new();
    for r in &rows {
        if let Some(p) = e.pics.get(r) {
            want.insert(p.stem());
            changed_ids.insert(&p.id);
        }
        // The other half of a pair that lost a picture is sent again, unstacked.
        for id in e.gone.get(r).into_iter().flatten() {
            if let Some(p) = e.pics.values().find(|p| *p.id == **id) {
                want.insert(p.stem());
            }
        }
    }
    let changed: Vec<Value> =
        if want.is_empty() { Vec::new() } else { e.pics.values().filter(|p| want.contains(&p.stem())).map(Pic::value).collect() };
    let changed_ids: HashSet<String> =
        changed.iter().filter_map(|v| v["id"].as_str().map(str::to_string)).chain(changed_ids.into_iter().map(str::to_string)).collect();
    let mut removed: Vec<String> = rows.iter().filter_map(|r| e.gone.get(r)).flatten().filter(|id| !changed_ids.contains(*id)).cloned().collect();
    removed.sort();
    removed.dedup();
    Some((stack_raw_pairs(changed), removed))
}

/// What one request gets: the full list or the changes, and how many pictures still wait.
pub enum Reply {
    /// `photos` is the list as JSON text (an array; the full list's is the kept, shared copy), `n` its length.
    Full {
        stamp: String,
        photos: axum::body::Bytes,
        n: usize,
    },
    Changes {
        stamp: String,
        changed: Vec<Value>,
        removed: Vec<String>,
    },
}

/// The kept list for `me`, up to date (built when missing or out of date), and the reply.
/// Call without the store lock held. The last value says whether the kept list answered.
pub(super) fn answer(
    a: &App,
    svc: &Arc<Photos>,
    me: Option<&auth::User>,
    stars: HashSet<String>,
    (sort, desc): (&str, bool),
    since: Option<&str>,
    filt: &Filter,
) -> Result<(Reply, Timing, bool), Unreadable> {
    let ((stamp, changes, text), t, hit) = with_current(a, svc, me, stars, |e| {
        let stamp = gen_of(e);
        // A narrowed list is always sent whole (the app's `since` follows the unfiltered list).
        let since = since.filter(|_| filt.none());
        let asked = since.and_then(parse_gen).filter(|(b, p, n)| *b == e.boot && *p == e.perm && *n <= e.n && *n >= e.built_at);
        if let Some(c) = asked.and_then(|(_, _, n)| diff(svc, e, n)) {
            return (stamp, Some(c), None);
        }
        let text = if filt.none() {
            full_kept(e, sort, desc)
        } else {
            let (text, n) = rows_json(e, sort, desc, |p| filt.keeps(p));
            (json_or_empty(text), n)
        };
        (stamp, None, Some(text))
    })?;
    if let Some((changed, removed)) = changes {
        return Ok((Reply::Changes { stamp, changed, removed }, t, hit));
    }
    let (photos, n) = text.unwrap_or_else(|| (axum::body::Bytes::from_static(b"[]"), 0));
    Ok((Reply::Full { stamp, photos, n }, t, hit))
}

/// List text as reply bytes; text that is not JSON answers `[]`, as the reply always did.
fn json_or_empty(text: String) -> axum::body::Bytes {
    axum::body::Bytes::from(if serde_json::from_str::<serde::de::IgnoredAny>(&text).is_ok() { text } else { "[]".to_string() })
}

/// Card 312 P3 `api/photos?all=1&months=1&tz=`: the stamp and the rows per timeline month.
pub(super) fn months(
    a: &App,
    svc: &Arc<Photos>,
    me: Option<&auth::User>,
    stars: HashSet<String>,
    tz: i64,
    filt: &Filter,
) -> Result<(String, Vec<(String, u64)>), Unreadable> {
    Ok(with_current(a, svc, me, stars, |e| (gen_of(e), if filt.none() { month_counts_kept(e, tz) } else { month_counts_filtered(e, tz, filt) }))?.0)
}

/// Card 312 P3.4 `api/photos?all=1&ids=1&tz=&fav=&q=`: the ids of every row that passes (Select all), in list order, with the stamp.
pub(super) fn row_ids(
    a: &App,
    svc: &Arc<Photos>,
    me: Option<&auth::User>,
    stars: HashSet<String>,
    filt: &Filter,
) -> Result<(String, Vec<String>), Unreadable> {
    Ok(with_current(a, svc, me, stars, |e| {
        let all = sorted(e, "taken", true);
        let pics: Vec<&Pic> = all.iter().map(|(_, p)| *p).collect();
        let (_, hidden) = stack_ix(&pics);
        let ids = pics.iter().enumerate().filter(|(i, p)| !hidden.contains(i) && filt.keeps(p)).map(|(_, p)| p.id.to_string()).collect();
        (gen_of(e), ids)
    })?
    .0)
}

/// Card 312 P3 `api/photos?all=1&month=YYYY-MM&tz=`: the stamp and one month's rows ("" = No date), as JSON text.
pub(super) fn month_rows(
    a: &App,
    svc: &Arc<Photos>,
    me: Option<&auth::User>,
    stars: HashSet<String>,
    q: (&str, bool, &str, i64),
    filt: &Filter,
) -> Result<(String, Box<serde_json::value::RawValue>, usize), Unreadable> {
    let (sort, desc, month, tz) = q;
    let (stamp, (text, n)) = with_current(a, svc, me, stars, |e| (gen_of(e), month_json(e, sort, desc, month, tz, filt)))?.0;
    let raw =
        serde_json::value::RawValue::from_string(text).unwrap_or_else(|_| serde_json::value::RawValue::from_string("[]".into()).expect("[] is JSON"));
    Ok((stamp, raw, n))
}

/// The kept list for `me`, up to date (built when missing or out of date), handed to `f` under its lock.
/// Call without the store lock held. Also returns the timing and whether the kept list answered.
fn with_current<R>(
    a: &App,
    svc: &Arc<Photos>,
    me: Option<&auth::User>,
    stars: HashSet<String>,
    f: impl FnOnce(&mut Entry) -> R,
) -> Result<(R, Timing, bool), Unreadable> {
    let key = key_of(svc, me);
    let perm = perm_key(&a.store);
    // One slot per person, made first: a second request waits for the first one's build
    // instead of building its own (single flight).
    let slot = {
        let mut all = kept();
        evict(&mut all, &key);
        all.entry(key).or_insert_with(|| Arc::new(Mutex::new(Entry::empty()))).clone()
    };
    let mut t = Timing::default();
    let mut e = slot.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(test)]
    let why = match () {
        _ if e.boot == 0 => "no kept list (new or evicted)",
        _ if e.boot != svc.journal().boot() => "boot moved",
        _ if e.perm != perm => "access number moved",
        _ => "refresh refused (stars, new ids or journal too far behind)",
    };
    let hit = e.boot != 0 && e.boot == svc.journal().boot() && e.perm == perm && take_in(a, svc, me, &mut e) && refresh(svc, &mut e, stars.clone());
    let built = if hit {
        Ok(())
    } else {
        // The old list goes before the new one is built: never two in memory at once (card 188 OOM).
        *e = Entry::empty();
        // A failed read leaves the slot empty (`boot` 0: the next request builds again).
        build(a, svc, me, stars, perm, &mut t).map(|b| *e = b)
    };
    #[cfg(test)]
    test_note(&key_of(svc, me), &mut e, (!hit).then_some(why));
    built?;
    e.used = Instant::now();
    let r = f(&mut e);
    Ok((r, t, hit))
}

/// Test hook (card 312): how many times `me`'s kept list was written out as JSON.
#[cfg(test)]
pub(super) fn lists_written(svc: &Arc<Photos>, username: &str) -> u64 {
    kept()
        .get(&(Arc::as_ptr(svc) as usize, username.to_string()))
        .map_or(0, |s| s.lock().unwrap_or_else(|e| e.into_inner()).listed.load(std::sync::atomic::Ordering::Relaxed))
}

/// How many pictures still wait to be read (the queue and the ones being read).
pub(super) fn waiting(svc: &Photos) -> u64 {
    let (q, w) = svc.queued();
    (q + w) as u64
}

/// `GET api/photos?counts=1`: how many pictures each folder holds (only that folder, not the
/// ones inside it) and how many are favourites, from the kept list. For the folder tree.
pub async fn counts(app: &Shared, me: Option<auth::User>) -> Response<Body> {
    let stars = stars_of(app, me.as_ref()).await;
    let a = app.clone();
    let got = crate::lockstat::spawn_blocking(move || {
        let svc = service(&a.store)?;
        // Card 312: answered from the kept list's counts (kept per stamp), never by writing the list out.
        let Ok(((tally, stamp), _, _)) = with_current(&a, &svc, me.as_ref(), stars, |e| {
            let stamp = gen_of(e);
            if !e.tally.as_ref().is_some_and(|(g, _)| *g == stamp) {
                let mut folders: HashMap<String, u64> = HashMap::new();
                let mut fav = 0u64;
                // The numbers are the list's rows: a RAW stacked on its JPEG is not counted twice.
                let all: Vec<&Pic> = e.pics.values().collect();
                let (_, hidden) = stacked(&all);
                for p in all.iter().enumerate().filter(|(i, _)| !hidden.contains(i)).map(|(_, p)| p) {
                    *folders.entry(p.folder.to_string()).or_default() += 1;
                    fav += u64::from(p.starred);
                }
                let total = (all.len() - hidden.len()) as u64;
                e.tally = Some((stamp.clone(), Tally { folders, fav, total }));
            }
            (e.tally.as_ref().map(|(_, t)| t.clone()).expect("just set"), stamp)
        }) else {
            // Card 364 slice 4c-2: a failed read is 503, never counts of 0.
            return Some(Err(Unreadable));
        };
        // Counted outside the kept list's lock (it takes the store lock itself).
        // Card 364 slice 4c-1: a failed read of the shared folders is 503 too, never counts of 0.
        let Ok(shared) = shared_counts_kept(&a, &svc, me.as_ref()) else { return Some(Err(Unreadable)) };
        let Tally { mut folders, fav, total } = tally;
        // Folders shared with me: their own rows count them, the total (All photos) does not.
        // Also sent apart (card 312 P3: the timeline by months takes the side menu's numbers from here).
        let apart = shared.clone();
        for (f, n) in shared {
            *folders.entry(f).or_default() += n;
        }
        Some(Ok(json!({"folders": folders, "favourites": fav, "total": total, "gen": stamp, "waiting": waiting(&svc), "shared_folders": apart, "drive_folders": drive_counts(&a, me.as_ref())})))
    })
    .await;
    match got {
        Ok(Some(Ok(v))) => send_json(&v, 200),
        Ok(Some(Err(Unreadable))) => unreadable(),
        Ok(None) => send_json(&json!({"folders": {}, "favourites": 0, "total": 0, "waiting": 0}), 200),
        Err(_) => error(500, "server error"),
    }
}

/// Card 312 P3.3: what [`shared_counts`] answered, kept per person with the generation it was counted at
/// (access number, the journal's boot and its number). The counts poll asks the journal's number first: while
/// nothing changed it answers from here and takes no store lock at all.
type SharedKept = ((u64, u64, u64), HashMap<String, u64>);
static SHARED_KEPT: LazyLock<Mutex<HashMap<Key, SharedKept>>> = LazyLock::new(Default::default);
/// Test hook: how many times each person's shared folders were really counted.
#[cfg(test)]
static SHARED_RECOUNTS: LazyLock<Mutex<HashMap<Key, u64>>> = LazyLock::new(Default::default);

#[cfg(test)]
pub(super) fn shared_recounts(svc: &Arc<Photos>, username: &str) -> u64 {
    SHARED_RECOUNTS.lock().unwrap_or_else(|e| e.into_inner()).get(&(Arc::as_ptr(svc) as usize, username.to_string())).copied().unwrap_or(0)
}

/// [`shared_counts`], recounted only when the generation moved. The generation is read BEFORE counting, so
/// a change that lands meanwhile makes the kept answer older than the journal and the next poll recounts.
/// Card 364 slice 4c-1: a count whose index read failed is [`Unreadable`] and is NOT kept (the old kept
/// answer, for an older generation, is not served either: it is stale), so wrong numbers never stay.
pub(super) fn shared_counts_kept(a: &App, svc: &Arc<Photos>, me: Option<&auth::User>) -> Result<HashMap<String, u64>, Unreadable> {
    let key = key_of(svc, me);
    let gen_now = (perm_key(&a.store), svc.journal().boot(), svc.journal().now());
    if let Some((g, v)) = SHARED_KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && *g == gen_now
    {
        return Ok(v.clone());
    }
    #[cfg(test)]
    {
        *SHARED_RECOUNTS.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default() += 1;
    }
    let v = shared_counts(a, svc, me)?;
    let mut all = SHARED_KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() > 256 {
        all.clear();
    }
    all.insert(key, (gen_now, v.clone()));
    Ok(v)
}

/// How many pictures each folder shared with me by name holds (card 292): not in my library,
/// so not in the kept list; counted from those folders' own index rows, RAW pairs stacked as
/// the list does. Card 344 S5: only the ids for extra folders are given under the store lock;
/// who may see what and every picture's check run with it FREE (51 ms held per count at 100,000
/// files before). [`shared_counts_kept`] reads its number BEFORE calling this, so a change
/// racing the count is counted again by the next poll.
pub(super) fn shared_counts(a: &App, svc: &Photos, me: Option<&auth::User>) -> Result<HashMap<String, u64>, Unreadable> {
    {
        let _g = a.lock.lock().unwrap_or_else(|e| e.into_inner());
        super::give_mount_ids(&a.store);
    }
    let who = sharing::Access::cached(&a.store, a.auth, me, false);
    let mut dirs = HashMap::new();
    let mine: Vec<Seen> =
        who.file_paths.iter().filter(|(_, p)| who.shared_with_me_by_name(p)).filter_map(|(id, _)| seen_in(a, &who, id, &mut dirs)).collect();
    #[cfg(test)]
    mid_shared(&a.store.root);
    if mine.is_empty() {
        return Ok(HashMap::new());
    }
    let paths: HashMap<String, String> = mine.into_iter().map(|(id, p, _)| (p, id)).collect();
    let folders: HashSet<String> = paths.keys().map(|p| crate::store::parent_of(p)).collect();
    let none = HashSet::new();
    let mut pics = Vec::new();
    for f in folders {
        for r in svc.try_rows(&f, false)? {
            if let Some(id) = paths.get(&r.path) {
                let (path, v) = pic_of(svc, r, id, false, &none);
                pics.push(Pic::new(path, &v));
            }
        }
    }
    let all: Vec<&Pic> = pics.iter().collect();
    let (_, hidden) = stacked(&all);
    let mut out: HashMap<String, u64> = HashMap::new();
    for p in all.iter().enumerate().filter(|(i, _)| !hidden.contains(i)).map(|(_, p)| p) {
        *out.entry(p.folder.to_string()).or_default() += 1;
    }
    Ok(out)
}

/// How many pictures each folder of the shared drives I'm in holds (card 585), for their rows in the
/// side menu: never in All photos' numbers. From the file list, which holds only drives I'm in (asked
/// again here: `in_drive` alone is also true for a drive I'm not in), so a
/// drive nobody has opened in Photos yet has its number too and no picture is read for it.
pub(super) fn drive_counts(a: &App, me: Option<&auth::User>) -> HashMap<String, u64> {
    let who = sharing::Access::cached(&a.store, a.auth, me, false);
    let mut dirs: HashMap<String, Vec<(&str, &str)>> = HashMap::new();
    for p in who.file_paths.values().filter(|p| who.in_drive(p) && !p.split('/').any(|s| s.starts_with('.')) && who.unseen_drive(p).is_none()) {
        if let Some((media, _)) = super::media_of(p) {
            dirs.entry(crate::store::parent_of(p)).or_default().push((p, media));
        }
    }
    let rows = |dir: &str, pics: &[(&str, &str)]| {
        if !pics.iter().any(|(_, m)| *m == "image/x-raw") {
            return pics.len();
        }
        // A RAW beside its JPEG is one picture, as in the list.
        let pics: Vec<Pic> =
            pics.iter().map(|(p, m)| Pic::new(p.to_string(), &json!({"name": p.rsplit('/').next(), "folder": dir, "media": m}))).collect();
        pics.len() - stacked(&pics.iter().collect::<Vec<_>>()).1.len()
    };
    dirs.iter().map(|(dir, pics)| (dir.clone(), rows(dir, pics) as u64)).collect()
}

/// Card 344 S5 test hook: per store folder, run once at the end of a shared-counts build's picture
/// checks (to read whether the store lock is held, or to change a share mid-build).
#[cfg(test)]
type MidShared = (std::path::PathBuf, Box<dyn FnOnce() + Send>);
#[cfg(test)]
static MID_SHARED: LazyLock<Mutex<Vec<MidShared>>> = LazyLock::new(Default::default);

#[cfg(test)]
fn mid_shared(root: &std::path::Path) {
    let f = {
        let mut all = MID_SHARED.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().position(|(r, _)| r == root).map(|i| all.remove(i).1)
    };
    if let Some(f) = f {
        f();
    }
}

#[cfg(test)]
#[path = "shared_counts_unlocked_tests.rs"]
mod shared_counts_unlocked_tests;

#[cfg(test)]
#[path = "month_index_tests.rs"]
mod month_index_tests;

#[cfg(test)]
#[path = "full_kept_tests.rs"]
mod full_kept_tests;

#[cfg(test)]
#[path = "tilehash_size_tests.rs"]
mod tilehash_size_tests;

#[cfg(test)]
mod text_tests {
    use super::*;

    fn pic(id: &str, name: &str, media: &str, taken: &str) -> Value {
        json!({"id": id, "name": name, "folder": "a", "media": media, "size": 1, "modified": 5, "state": "ready", "v": id, "taken": taken, "starred": false})
    }

    /// Card 312 measure (run by hand: `-- --ignored --nocapture poll_cost_20k`): the server work of one counts
    /// poll on a 20k list, the old way (list written out, then counted) and now (kept tally).
    #[test]
    #[ignore]
    fn poll_cost_20k() {
        // SB_POLL_N=100000 for the 100k figure (card 312 counts follow-up).
        let n: i64 = std::env::var("SB_POLL_N").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
        let mut e = Entry::empty();
        for i in 0..n {
            let v = json!({"id": format!("id{i}"), "name": format!("IMG_{i:05}.jpg"), "folder": format!("f{}", i % 40), "media": "image/jpeg", "size": 1, "modified": i, "state": "ready", "v": i, "taken": format!("2020-01-01T00:{:02}:{:02}", (i / 60) % 60, i % 60), "starred": i % 7 == 0});
            e.pics.insert(i, Pic::new(format!("f{}/IMG_{i:05}.jpg", i % 40), &v));
        }
        let count = |e: &Entry| {
            let all: Vec<&Pic> = e.pics.values().collect();
            let (_, hidden) = stacked(&all);
            all.len() - hidden.len()
        };
        let runs = 20;
        let t = Instant::now();
        for _ in 0..runs {
            let (text, _) = full_json(&e, "taken", false);
            std::hint::black_box((text.len(), count(&e)));
        }
        let old = t.elapsed() / runs;
        let t = Instant::now();
        for _ in 0..runs {
            std::hint::black_box(count(&e));
        }
        let tally_build = t.elapsed() / runs;
        println!(
            "POLL-COST {n} photos: old (list written + counted) {old:?} per poll; now: count once {tally_build:?}, then repeat polls clone the kept numbers (about 0)"
        );
    }

    /// Card 312 P3 measure on the design target (100k pictures, ten years): what the timeline
    /// downloads before its first tiles, the old way (the whole list) and by months (the month
    /// counts, the newest month and one ahead). Bytes are exact; prints `MONTHS-BYTES`.
    #[test]
    fn months_first_screen_is_a_small_part_of_the_full_list_100k() {
        let mut e = Entry::empty();
        for i in 0..100_000i64 {
            let (y, m) = (2016 + i / 10_000, 1 + (i / 834) % 12);
            let taken = format!("{y}-{m:02}-{:02}T{:02}:{:02}:00", 1 + i % 28, i % 24, i % 60);
            let v = json!({"id": format!("id{i:06}"), "name": format!("IMG_{i:06}.jpg"), "folder": format!("ada/Photos/{y}"), "media": "image/jpeg", "size": 2_400_000, "modified": 1_600_000_000 + i, "state": "ready", "v": format!("{i:x}"), "taken": taken, "width": 4032, "height": 3024, "starred": false});
            e.pics.insert(i, Pic::new(format!("ada/Photos/{y}/IMG_{i:06}.jpg"), &v));
        }
        let (full, n) = full_json(&e, "taken", true);
        assert_eq!(n, 100_000);
        let months = month_counts(&e, 0);
        assert_eq!(months.iter().map(|m| m.1).sum::<u64>(), 100_000, "month counts match the full list");
        let months_text = serde_json::to_string(&months.iter().map(|(m, n)| json!({"m": m, "n": n})).collect::<Vec<_>>()).unwrap();
        let first: usize =
            months.iter().take(2).map(|(m, _)| rows_json(&e, "taken", true, |p| month_of(p.taken.as_deref(), p.modified, 0) == *m).0.len()).sum();
        let by_months = months_text.len() + first;
        println!(
            "MONTHS-BYTES 100000 photos in {} months: whole list {} bytes; by months {} bytes (counts {} + first two months {}) = {:.2}% of the whole list",
            months.len(),
            full.len(),
            by_months,
            months_text.len(),
            first,
            100.0 * by_months as f64 / full.len() as f64
        );
        assert!(by_months * 20 < full.len(), "the first screen downloads under 5% of the whole list");
    }

    /// The kept text answers exactly what the parsed rows did: same order, raw file stacked under its jpeg.
    #[test]
    fn full_text_matches_the_parsed_list() {
        let rows = [
            pic("1", "b.jpg", "image/jpeg", "2020-01-02T00:00:00"),
            pic("2", "B.CR2", "image/x-raw", "2020-01-03T00:00:00"),
            pic("3", "c.png", "image/png", "2020-01-01T00:00:00"),
            pic("4", "d.CR2", "image/x-raw", "2020-01-04T00:00:00"),
        ];
        let mut e = Entry::empty();
        for (i, v) in rows.iter().enumerate() {
            e.pics.insert(i as i64, Pic::new(format!("a/{}", v["name"].as_str().unwrap()), v));
        }
        let (text, n) = full_json(&e, "taken", false);
        let got: Value = serde_json::from_str(&text).unwrap();
        let want = stack_raw_pairs(vec![rows[2].clone(), rows[0].clone(), rows[1].clone(), rows[3].clone()]);
        assert_eq!(n, 3);
        assert_eq!(got, Value::Array(want));
        e.measure();
        assert!(e.bytes < 4 * 1000, "kept text is small: {}", e.bytes);
    }
}
#[cfg(test)]
#[path = "library_unlocked_tests.rs"]
mod library_unlocked_tests;
#[cfg(test)]
#[path = "search_size_tests.rs"]
mod search_size_tests;
