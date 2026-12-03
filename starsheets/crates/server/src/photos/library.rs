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
use super::{Photos, service};
use crate::{App, Shared, auth, error, send_json, sharing};

/// Notes kept: an older `since` gets the full list.
const RING: usize = 20_000;
/// A kept list not asked for in this long is dropped.
const IDLE: Duration = Duration::from_secs(600);
/// All kept lists together stay under this (oldest-used dropped first).
const CAP_BYTES: usize = 64 << 20;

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
        Arc::new(Journal { boot: t.wrapping_mul(31).wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)), ring: Mutex::default() })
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
    pub(super) fn hook(self: &Arc<Self>) -> impl FnMut(Action, &str, &str, i64) + Send + 'static {
        let j = self.clone();
        move |_, _, table, rowid| match table {
            "photos" => j.note(Note::Photo(rowid)),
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

/// Who may see what: card 187's kept view (no Locked pictures in the library list).
fn access(a: &App, me: Option<&auth::User>) -> std::sync::Arc<sharing::Access> {
    super::give_mount_ids(&a.store);
    sharing::Access::cached(&a.store, a.auth, me, false)
}

/// One listed picture: its index rowid, path and the reply row (stars and AI tags in).
struct Pic {
    path: String,
    v: Value,
}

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
    stars: HashSet<String>,
    used: Instant,
    bytes: usize,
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
fn evict(all: &mut HashMap<Key, Arc<Mutex<Entry>>>) {
    let mut sizes: Vec<(Key, Instant, usize)> = all.iter().filter_map(|(k, e)| e.try_lock().ok().map(|e| (k.clone(), e.used, e.bytes))).collect();
    sizes.retain(|(k, used, _)| {
        let old = used.elapsed() > IDLE;
        if old {
            all.remove(k);
        }
        !old
    });
    sizes.sort_by_key(|s| s.1);
    let mut total: usize = sizes.iter().map(|s| s.2).sum();
    for (k, _, b) in sizes {
        if total <= CAP_BYTES {
            break;
        }
        all.remove(&k);
        total -= b;
    }
}

/// Throws every kept list away, as eviction does (tests).
#[cfg(test)]
pub fn drop_kept() {
    kept().clear();
}

/// How many kept lists there are and their size together (tests).
#[cfg(test)]
pub fn kept_size() -> (usize, usize) {
    let all = kept();
    (all.len(), all.values().filter_map(|e| e.try_lock().ok().map(|e| e.bytes)).sum())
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
fn pic_of(svc: &Photos, mut r: Row, id: &str, gps: bool, stars: &HashSet<String>) -> Pic {
    svc.video_fields(&mut r);
    let mut v = photo_json(&r, id, gps);
    v["starred"] = json!(stars.contains(&format!("f:{id}")));
    Pic { path: r.path, v }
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
/// Only the first part holds the store lock; the index work after it doesn't.
fn build(a: &App, svc: &Photos, me: Option<&auth::User>, stars: HashSet<String>, perm: u64, t: &mut Timing) -> Entry {
    let mine: Vec<Seen> = {
        let _g = a.lock.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = Instant::now();
        let acc = access(a, me);
        t.access_ms = t0.elapsed().as_millis();
        let t0 = Instant::now();
        // Folder link checks once per folder, never one file check each (card 187).
        let mut dirs = HashMap::new();
        let mine = acc.file_paths.keys().filter_map(|id| seen_in(a, &acc, id, &mut dirs)).collect();
        t.seen_ms = t0.elapsed().as_millis();
        mine
    };
    entry_of(svc, mine, stars, perm, t)
}

fn entry_of(svc: &Photos, mine: Vec<Seen>, stars: HashSet<String>, perm: u64, t: &mut Timing) -> Entry {
    let t0 = Instant::now();
    // The journal number is read under the index lock with the rows: a write after it is
    // in the next poll's changes, never lost between them.
    let (n, rows) = svc.with_db(|ix| (svc.journal().now(), ix.in_folder("", true).unwrap_or_default()));
    t.rows_ms = t0.elapsed().as_millis();
    let t0 = Instant::now();
    let seen: HashMap<String, (String, bool)> = mine.into_iter().map(|(id, path, gps)| (path, (id, gps))).collect();
    let mut pics = HashMap::with_capacity(seen.len());
    for r in rows {
        if let Some((id, gps)) = seen.get(&r.path) {
            let rowid = r.id;
            pics.insert(rowid, pic_of(svc, r, id, *gps, &stars));
        }
    }
    t.json_ms = t0.elapsed().as_millis();
    let t0 = Instant::now();
    add_tags(svc, &mut pics.values_mut().map(|p| &mut p.v).collect::<Vec<_>>());
    t.tags_ms = t0.elapsed().as_millis();
    let bytes = pics.values().map(|p| 400 + p.path.len() * 3).sum();
    Entry { boot: svc.journal().boot(), perm, n, built_at: n, pics, gone: HashMap::new(), seen, stars, used: Instant::now(), bytes }
}

/// Brings a kept list up to the journal's present. `false` = it can't be (too far behind).
fn refresh(svc: &Photos, e: &mut Entry, stars: HashSet<String>) -> bool {
    let j = svc.journal().clone();
    if stars != e.stars {
        let moved: HashSet<&String> = stars.symmetric_difference(&e.stars).collect();
        for (rowid, p) in &e.pics {
            if p.v["id"].as_str().is_some_and(|id| moved.contains(&format!("f:{id}"))) {
                j.note_photo(*rowid);
            }
        }
        e.stars = stars;
    }
    for _ in 0..3 {
        let Some(c) = j.since(e.n) else { return false };
        if c.rows.is_empty() && !c.tags {
            return true;
        }
        let got = svc.with_db(|ix| {
            let c = j.since(e.n)?;
            Some((rows_by_id(ix, &c.rows), c))
        });
        let Some((rows, c)) = got else { return false };
        let mut fresh: HashSet<i64> = HashSet::new();
        let mut found: HashMap<i64, Row> = rows.into_iter().map(|r| (r.id, r)).collect();
        for rowid in &c.rows {
            match found.remove(rowid).and_then(|r| e.seen.get(&r.path).cloned().map(|s| (r, s))) {
                Some((r, (id, gps))) => {
                    // The index reuses a freed rowid: a different picture there means the old one left.
                    if let Some(old) = e.pics.get(rowid).filter(|o| o.path != r.path) {
                        e.gone.entry(*rowid).or_default().push(old.v["id"].as_str().unwrap_or("").to_string());
                    }
                    e.pics.insert(*rowid, pic_of(svc, r, &id, gps, &e.stars));
                    fresh.insert(*rowid);
                }
                None => {
                    if let Some(p) = e.pics.remove(rowid) {
                        e.gone.entry(*rowid).or_default().push(p.v["id"].as_str().unwrap_or("").to_string());
                    }
                }
            }
        }
        if c.tags {
            // Tags were read again somewhere: compare every picture's words, note the ones
            // that moved (every person's kept list then reads those rows again).
            let before: HashMap<i64, Value> = e.pics.iter().map(|(k, p)| (*k, p.v["ai"].clone())).collect();
            add_tags(svc, &mut e.pics.values_mut().map(|p| &mut p.v).collect::<Vec<_>>());
            for (k, p) in &e.pics {
                if !fresh.contains(k) && before.get(k) != Some(&p.v["ai"]) {
                    j.note_photo(*k);
                }
            }
        } else {
            add_tags(svc, &mut e.pics.iter_mut().filter(|(k, _)| fresh.contains(k)).map(|(_, p)| &mut p.v).collect::<Vec<_>>());
        }
        e.n = c.now;
    }
    // Three rounds and still moving (a busy writer): what is in hand is right up to `e.n`.
    true
}

/// The rows with these rowids, in one query per 500.
fn rows_by_id(ix: &super::index::Index, ids: &[i64]) -> Vec<Row> {
    let mut out = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(",");
        let Ok(mut st) = ix.conn().prepare(&format!("SELECT {COLUMNS} FROM photos WHERE id IN ({marks})")) else { continue };
        if let Ok(rows) = st.query_map(rusqlite::params_from_iter(chunk.iter()), row) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// The sort key the folder listing uses: (key, path), each made once.
fn sorted(e: &Entry, sort: &str, desc: bool) -> Vec<Value> {
    let mut all: Vec<&Pic> = e.pics.values().collect();
    all.sort_by_cached_key(|p| {
        let secs = p.v["modified"].as_i64().unwrap_or(0);
        let k = match sort {
            "name" => p.v["name"].as_str().unwrap_or("").to_lowercase(),
            "modified" => format!("{secs:020}"),
            _ => p.v["taken"].as_str().map(|t| t.chars().take(19).collect()).unwrap_or_else(|| iso(secs)),
        };
        (k, p.path.clone())
    });
    if desc {
        all.reverse();
    }
    all.into_iter().map(|p| p.v.clone()).collect()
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
    let stem_of = |v: &Value| {
        let name = v["name"].as_str().unwrap_or("");
        (v["folder"].as_str().unwrap_or("").to_string(), name.rsplit_once('.').map_or(name, |(s, _)| s).to_lowercase())
    };
    let mut want: HashSet<(String, String)> = HashSet::new();
    let mut changed_ids: HashSet<&str> = HashSet::new();
    for r in &rows {
        if let Some(p) = e.pics.get(r) {
            want.insert(stem_of(&p.v));
            changed_ids.insert(p.v["id"].as_str().unwrap_or(""));
        }
        // The other half of a pair that lost a picture is sent again, unstacked.
        for id in e.gone.get(r).into_iter().flatten() {
            if let Some(p) = e.pics.values().find(|p| p.v["id"].as_str() == Some(id.as_str())) {
                want.insert(stem_of(&p.v));
            }
        }
    }
    let changed: Vec<Value> =
        if want.is_empty() { Vec::new() } else { e.pics.values().filter(|p| want.contains(&stem_of(&p.v))).map(|p| p.v.clone()).collect() };
    let changed_ids: HashSet<String> =
        changed.iter().filter_map(|v| v["id"].as_str().map(str::to_string)).chain(changed_ids.into_iter().map(str::to_string)).collect();
    let mut removed: Vec<String> = rows.iter().filter_map(|r| e.gone.get(r)).flatten().filter(|id| !changed_ids.contains(*id)).cloned().collect();
    removed.sort();
    removed.dedup();
    Some((stack_raw_pairs(changed), removed))
}

/// What one request gets: the full list or the changes, and how many pictures still wait.
pub enum Reply {
    Full { stamp: String, photos: Vec<Value> },
    Changes { stamp: String, changed: Vec<Value>, removed: Vec<String> },
}

/// The kept list for `me`, up to date (built when missing or out of date), and the reply.
/// Call without the store lock held. The last value says whether the kept list answered.
pub(super) fn answer(
    a: &App,
    svc: &Arc<Photos>,
    me: Option<&auth::User>,
    stars: HashSet<String>,
    sort: &str,
    desc: bool,
    since: Option<&str>,
) -> (Reply, Timing, bool) {
    let key = key_of(svc, me);
    let perm = perm_key(&a.store);
    let slot = {
        let mut all = kept();
        evict(&mut all);
        all.get(&key).cloned()
    };
    let mut t = Timing::default();
    let mut hit = false;
    let slot = match slot {
        Some(s) => {
            let mut e = s.lock().unwrap_or_else(|e| e.into_inner());
            hit = e.boot == svc.journal().boot() && e.perm == perm && refresh(svc, &mut e, stars.clone());
            if !hit {
                *e = build(a, svc, me, stars, perm, &mut t);
            }
            drop(e);
            s
        }
        None => {
            let s = Arc::new(Mutex::new(build(a, svc, me, stars, perm, &mut t)));
            kept().insert(key, s.clone());
            s
        }
    };
    let mut e = slot.lock().unwrap_or_else(|e| e.into_inner());
    e.used = Instant::now();
    let stamp = gen_of(&e);
    let asked = since.and_then(parse_gen).filter(|(b, p, n)| *b == e.boot && *p == e.perm && *n <= e.n && *n >= e.built_at);
    if let Some((changed, removed)) = asked.and_then(|(_, _, n)| diff(svc, &e, n)) {
        return (Reply::Changes { stamp, changed, removed }, t, hit);
    }
    (Reply::Full { stamp, photos: stack_raw_pairs(sorted(&e, sort, desc)) }, t, hit)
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
    let got = tokio::task::spawn_blocking(move || {
        let svc = service(&a.store)?;
        let _ = answer(&a, &svc, me.as_ref(), stars, "taken", false, None);
        let slot = kept().get(&key_of(&svc, me.as_ref())).cloned()?;
        let e = slot.lock().unwrap_or_else(|e| e.into_inner());
        let mut folders: HashMap<String, u64> = HashMap::new();
        let mut fav = 0u64;
        for p in e.pics.values() {
            *folders.entry(p.v["folder"].as_str().unwrap_or("").to_string()).or_default() += 1;
            fav += u64::from(p.v["starred"] == true);
        }
        Some(json!({"folders": folders, "favourites": fav, "total": e.pics.len(), "gen": gen_of(&e), "waiting": waiting(&svc)}))
    })
    .await;
    match got {
        Ok(Some(v)) => send_json(&v, 200),
        Ok(None) => send_json(&json!({"folders": {}, "favourites": 0, "total": 0, "waiting": 0}), 200),
        Err(_) => error(500, "server error"),
    }
}
