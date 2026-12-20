//! Card 312 P2: the Look-alikes answer is worked out in the background and kept, not worked out
//! again for every request (19,802 pairs took ~6 s per opening on James's library).
//!
//! - One kept answer per person (`lookalike_keep::owner`: server folder + username), built from
//!   that person's own library, stars, albums and marks, so nothing is shared between people.
//! - It is kept under a generation ([`Gen`]) read BEFORE the working-out starts: the photos
//!   index's Look-alikes count (every write to pictures, sketches, pairs, marks: SQLite's update
//!   hook, so no writer can forget it), the permission count (`sharing::access_gen`), and a count
//!   of finished non-GET API requests ([`changed`]: stars, albums, Keep, moves, uploads...).
//! - A request whose generation matches is answered from the kept answer. Otherwise one
//!   working-out starts (never two at once per person) and the request waits for an answer
//!   worked out after it came, as before card 312 (review r895 round 3: an answer from before
//!   the person's last change is never served, not even marked `refreshing`, because the app
//!   doesn't ask again). A working-out already under way when the request came is waited for
//!   first; if it was started before the change, the request then starts its own.
//! - A kept answer is never replaced by one worked out from an older library ([`Gen::newer`]:
//!   compare-and-set on the generation), whatever order the working-outs finish in.
//! - Review r895: a share, ownership, Locked, account, drive or id-map change (every one moves
//!   `access_gen`) drops the answers kept before it at once (memory, and defence in depth).
//! - And whatever is served, current or not, first loses every group (shown or "Not
//!   duplicates") holding a file the person can't open now ([`allowed`]: their library under
//!   card 187's kept Access view), so a kept answer can never show a picture they lost.
//! - Keep never trusts this: it re-checks the files and the stamp live (card 319 S4), and an
//!   answer worked out since makes a page's older stamp a 409.
//! - Memory: at most [`MAX_ENTRIES`] people and [`CAP_BYTES`] per server folder. Past that the least
//!   recently used answer goes, but only one not used for [`IN_USE`]. A 9th person while 8 are
//!   all busy still gets their answer, held over the limit until the next keep drops it (they
//!   work it out per request, as before card 312): people never push each other out in turn (no
//!   thrashing), and at most one answer is held over the limit at a time.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Response;
use serde_json::Value;

use crate::{Shared, auth};

/// Bump when the answer's shape changes, so no older answer is served.
const SCHEMA: u64 = 2;
const MAX_ENTRIES: usize = 8;
const CAP_BYTES: usize = 96 << 20;
/// An answer used this recently is never pushed out for someone else's (see the module notes).
const IN_USE: Duration = Duration::from_secs(10 * 60);

/// One group as kept: its JSON text, the id of every file it shows, and the space it frees.
struct Group {
    json: String,
    ids: Vec<String>,
    free: u64,
}

/// Card 390 S4a: never a file id. A group whose full id list the build did not give carries it, so
/// no page shows that group (fail closed).
const NO_IDS: &str = "\0no-ids";

impl Group {
    /// `full` (card 390 S4a): every file id of each group, by its `stamp`, from the build itself.
    /// A version's `files` in the JSON stops at 200, so the ids read from the JSON alone miss the
    /// rest of a bigger version and the page filter could not leave out a group holding a file
    /// past the 200th that the person can no longer open. `None` only in tests (ids from the JSON).
    fn new(g: &Value, full: Option<&HashMap<String, Vec<String>>>) -> Group {
        let list = |v: &Value, k: &str| v[k].as_array().cloned().unwrap_or_default();
        let shown: Vec<String> =
            list(g, "photos").iter().flat_map(|p| list(&p["version"], "files")).map(|f| f["id"].as_str().unwrap_or_default().to_string()).collect();
        let ids = match full {
            None => shown,
            Some(full) => {
                let all = g["stamp"].as_str().and_then(|s| full.get(s));
                debug_assert!(all.is_none_or(|a| shown.iter().all(|i| a.contains(i))), "a group's shown files are all in its full id list");
                let mut ids = all.cloned().unwrap_or_else(|| vec![NO_IDS.to_string()]);
                ids.extend(shown);
                ids.sort_unstable();
                ids.dedup();
                ids
            }
        };
        Group { json: g.to_string(), ids, free: g["free"].as_u64().unwrap_or(0) }
    }
}

/// The whole answer for one person, before paging: each group (shown and "Not duplicates")
/// with its file ids, so a page can leave out what the person can't open now and count
/// `total`/`free` from what is left; and the other fields as JSON text.
pub struct Built {
    /// The fields but `offset`, `refreshing`, `groups`, `hidden`, `total` and `free`, as the
    /// end of a JSON object: `,"a":1,...}` (or `}`).
    rest: String,
    groups: Vec<Group>,
    hidden: Vec<Group>,
    /// Whether the answer has a `free` field (a switched-off Photos answer has none).
    has_free: bool,
    /// Card 341 C1-16: which groups the person may open, worked out once per kept view of what
    /// they may open (a new view is a new `Arc`, see [`allowed`]), not again for every page.
    view: Mutex<Option<Kept>>,
    /// Card 390 S4c: when the answer was worked out (its age in the `served` line).
    made: Instant,
}

/// A [`View`] with the set of ids it was worked out for.
type Kept = (Arc<HashSet<String>>, Arc<View>);

/// The groups of a [`Built`] the person may open: positions in `groups` and `hidden`, and the
/// space the shown ones free.
struct View {
    shown: Vec<usize>,
    hidden: Vec<usize>,
    free: u64,
}

impl Built {
    /// Tests: a [`Built`] whose groups' ids are read from their JSON only (no `stamp` needed).
    #[cfg(test)]
    pub fn new(head: &Value, groups: &[Value]) -> Built {
        Built::of(head, groups, None)
    }

    /// `head` is a JSON object; its `hidden` groups, `total` and `free` are worked out per page.
    /// `full`: every file id of each group (shown and hidden) by its `stamp` (see [`Group::new`]).
    pub fn with_ids(head: &Value, groups: &[Value], full: &HashMap<String, Vec<String>>) -> Built {
        Built::of(head, groups, Some(full))
    }

    fn of(head: &Value, groups: &[Value], full: Option<&HashMap<String, Vec<String>>>) -> Built {
        let mut head = head.as_object().cloned().unwrap_or_default();
        let hidden = head.remove("hidden").and_then(|h| h.as_array().cloned()).unwrap_or_default();
        head.remove("total");
        let has_free = head.remove("free").is_some();
        let rest = Value::Object(head).to_string();
        let rest = if rest.len() > 2 { format!(",{}", &rest[1..]) } else { "}".to_string() };
        Built {
            rest,
            groups: groups.iter().map(|g| Group::new(g, full)).collect(),
            hidden: hidden.iter().map(|g| Group::new(g, full)).collect(),
            has_free,
            view: Mutex::new(None),
            made: Instant::now(),
        }
    }

    fn bytes(&self) -> usize {
        let g = |g: &Group| g.json.len() + g.ids.iter().map(|i| i.len() + 24).sum::<usize>() + 64;
        self.rest.len() + self.groups.iter().chain(&self.hidden).map(g).sum::<usize>()
    }

    /// The groups `allowed` may open. Kept with the `Arc` it was worked out for: the same `Arc`
    /// is the same ids (the set is never changed), and holding it here means its address can't
    /// be reused by another set. Any other `Arc` is worked out afresh, never guessed.
    fn view(&self, allowed: &Arc<HashSet<String>>) -> Arc<View> {
        let mut kept = self.view.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((a, v)) = kept.as_ref()
            && Arc::ptr_eq(a, allowed)
        {
            return v.clone();
        }
        let ok = |g: &Group| g.ids.iter().all(|i| allowed.contains(i));
        let at = |gs: &[Group]| gs.iter().enumerate().filter(|(_, g)| ok(g)).map(|(i, _)| i).collect::<Vec<usize>>();
        let (shown, hidden) = (at(&self.groups), at(&self.hidden));
        let free = shown.iter().map(|&i| self.groups[i].free).sum();
        let v = Arc::new(View { shown, hidden, free });
        *kept = Some((allowed.clone(), v.clone()));
        v
    }

    /// One page from `offset`, as the route sends it, without any group holding a file outside
    /// `allowed` (the ids the person may open now). Costs the page, not the library, once the
    /// view for `allowed` is worked out.
    /// `restoring` (card 332 S6c): choices from the decisions file still being put back; read at
    /// each request, never kept with the answer.
    fn page(&self, offset: usize, refreshing: bool, allowed: &Arc<HashSet<String>>, restoring: bool) -> Response<Body> {
        let v = self.view(allowed);
        let groups: Vec<&str> = v.shown.iter().skip(offset).take(super::routes::PAGE).map(|&i| self.groups[i].json.as_str()).collect();
        let hidden: Vec<&str> = v.hidden.iter().map(|&i| self.hidden[i].json.as_str()).collect();
        self.body(offset, refreshing, &groups, &hidden, v.shown.len(), (v.free, restoring))
    }

    fn body(
        &self,
        offset: usize,
        refreshing: bool,
        groups: &[&str],
        hidden: &[&str],
        total: usize,
        (free, restoring): (u64, bool),
    ) -> Response<Body> {
        let free = if self.has_free { format!(",\"free\":{free}") } else { String::new() };
        let body = format!(
            "{{\"offset\":{offset},\"refreshing\":{refreshing},\"groups\":[{}],\"hidden\":[{}],\"total\":{total}{free},\"restoring\":{restoring}{}",
            groups.join(","),
            hidden.join(","),
            self.rest
        );
        Response::builder()
            .status(200)
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap_or_else(|_| crate::error(500, "server error"))
    }

    /// Main's page, unchanged (it scans every group): the reference the tests compare to.
    #[cfg(test)]
    fn page_scan(&self, offset: usize, refreshing: bool, allowed: &HashSet<String>) -> Response<Body> {
        let ok = |g: &&Group| g.ids.iter().all(|i| allowed.contains(i));
        let shown: Vec<&Group> = self.groups.iter().filter(ok).collect();
        let hidden: Vec<&str> = self.hidden.iter().filter(ok).map(|g| g.json.as_str()).collect();
        let groups: Vec<&str> = shown.iter().skip(offset).take(super::routes::PAGE).map(|g| g.json.as_str()).collect();
        let free = if self.has_free { format!(",\"free\":{}", shown.iter().map(|g| g.free).sum::<u64>()) } else { String::new() };
        let body = format!(
            "{{\"offset\":{offset},\"refreshing\":{refreshing},\"groups\":[{}],\"hidden\":[{}],\"total\":{}{free},\"restoring\":false{}",
            groups.join(","),
            hidden.join(","),
            shown.len(),
            self.rest
        );
        Response::builder().status(200).header("content-type", "application/json").body(Body::from(body)).unwrap()
    }
}

/// What the answer was worked out from (see the module notes): schema, server start, Look-alikes
/// writes, `access_gen`, finished requests, background walks that found a hand change (card 390
/// S4a: counted apart from requests so the `served` line can say which one moved).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gen([u64; 6]);

impl Gen {
    /// Who-may-see-what is the same as at `now`.
    fn same_access(&self, now: &Gen) -> bool {
        self.0[0] == now.0[0] && self.0[1] == now.0[1] && self.0[3] == now.0[3]
    }

    /// Worked out from a later library than `other` (same schema and server start; every count
    /// only grows, so at least as far on each and not the same).
    fn newer(&self, other: &Gen) -> bool {
        self.0[..2] == other.0[..2] && self != other && (2..6).all(|i| self.0[i] >= other.0[i])
    }
}

/// Card 390 S4a: which parts of the generation moved since the kept answer, for the `served`
/// line: `empty` (nothing kept: a server start, or dropped), `none` (served as kept), or the moved
/// parts joined by `+` (`start` = schema or server start, `looks`, `access`, `requests`, `walk`).
fn why(kept: Option<&Gen>, now: &Gen) -> String {
    const NAMES: [&str; 6] = ["start", "start", "looks", "access", "requests", "walk"];
    let Some(k) = kept else { return "empty".to_string() };
    let mut moved: Vec<&str> = (0..6).filter(|&i| k.0[i] != now.0[i]).map(|i| NAMES[i]).collect();
    moved.dedup();
    if moved.is_empty() { "none".to_string() } else { moved.join("+") }
}

/// The line logged for every Look-alikes answer served (numbers and words only: no names, no
/// paths). `built` = this request started its own working-out. Card 390 S4c: `age_ms` = how old
/// the answer served is (since it was worked out), `total_ms` = the whole request, the page and
/// the check of what the person may open included (written once the page is made).
fn served_line(waited_ms: u128, built: bool, why: &str, offset: usize, age_ms: u128, total_ms: u128) -> String {
    format!("lookalikes served waited_ms={waited_ms} built={} why={why} offset={offset} age_ms={age_ms} total_ms={total_ms}", u8::from(built))
}

/// Per server folder: finished non-GET API requests, and background walks that found a change.
static REQUESTS: LazyLock<Mutex<HashMap<PathBuf, [u64; 2]>>> = LazyLock::new(Default::default);

fn bump(root: &Path, at: usize) {
    REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).entry(root.to_path_buf()).or_default()[at] += 1;
}

/// A non-GET API request on the server folder `root` has finished (main.rs `handle_paths`).
pub fn changed(root: &Path) {
    bump(root, 0);
}

/// The background walk found files added, moved or gone by hand on `root` (main.rs).
pub fn walked(root: &Path) {
    bump(root, 1);
}

/// `[requests, walks]` counted for `root` so far.
fn counts(root: &Path) -> [u64; 2] {
    REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or_default()
}

/// Tests (card 390 S4c): the 'requests' part of the generation for `root` (finished changes).
#[cfg(test)]
pub fn requests_of(root: &Path) -> u64 {
    counts(root)[0]
}

fn gen_now(app: &Shared) -> Option<Gen> {
    let svc = super::service(&app.store)?;
    let j = svc.journal();
    let [reqs, walks] = counts(&app.store.root);
    Some(Gen([SCHEMA, j.boot(), j.looks(), crate::sharing::access_gen(&app.store.root), reqs, walks]))
}

#[derive(Default)]
struct Slot {
    /// The server folder (tests run many at once; `access_gen` is per server folder).
    root: PathBuf,
    kept: Option<(Gen, Arc<Built>)>,
    /// A working-out is under way (at most one per person).
    running: bool,
    used: Option<Instant>,
    /// Kept over the limits because every other answer was in use: dropped at the next keep.
    over: bool,
    computes: u64,
    /// The ids this person may open, kept with the answer (see [`allowed`]); dropped with it and
    /// counted in its bytes.
    allowed: Option<AllowedKept>,
}

/// Review of #1321 (13 ms -> ~300 ms per page at 100k pictures): the set [`allowed`] worked out,
/// with everything it was worked out from. Used again only while ALL of it is unchanged.
struct AllowedKept {
    /// The Access view (card 187) it was worked out under. `Weak`: holds no view in memory, and
    /// its address is never reused while held; a view changed in place (`Arc::make_mut`, new ids)
    /// moves to a new address, so it no longer matches.
    acc: std::sync::Weak<crate::sharing::Access>,
    /// `Visible::counts` (visibility count, listing epoch), read before the view.
    counts: (u64, u64),
    /// This person's remembered library answer (vis_cache.rs) it was read from: when it was first
    /// checked and how many pictures it holds (any other answer, or one past its TTL: rebuilt).
    memo: (Instant, usize),
    ids: Arc<HashSet<String>>,
    bytes: usize,
}

impl AllowedKept {
    /// Still the answer [`allowed`] would work out now.
    fn fresh(&self, acc: &Arc<crate::sharing::Access>, counts: (u64, u64), memo: Option<(Instant, usize)>) -> bool {
        std::sync::Weak::ptr_eq(&self.acc, &Arc::downgrade(acc)) && self.counts == counts && memo == Some(self.memo)
    }
}

static SLOTS: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(Default::default);

fn slots() -> std::sync::MutexGuard<'static, HashMap<String, Slot>> {
    SLOTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// How many answers were worked out for `owner` ([`super::lookalike_keep::owner`]); tests.
#[cfg_attr(not(test), allow(dead_code))]
pub fn computes(owner: &str) -> u64 {
    slots().get(owner).map_or(0, |s| s.computes)
}

/// Keeps `built` for `owner` unless a newer answer is kept already,
/// drops every answer on the same server folder made before a later who-may-see-what change,
/// then the least recently used other answers past the limits (see the module notes). Never
/// takes the store lock.
fn keep(owner: &str, root: &Path, generation: Gen, built: Arc<Built>) {
    let mut all = slots();
    keep_in(&mut all, owner, root, generation, built, Instant::now());
}

fn keep_in(all: &mut HashMap<String, Slot>, owner: &str, root: &Path, generation: Gen, built: Arc<Built>, at: Instant) {
    // Compare-and-set (review r895 round 3): an answer from an older library, kept late, never
    // replaces a newer one.
    if let Some(s) = all.get_mut(owner)
        && s.kept.as_ref().is_some_and(|(g, _)| g.newer(&generation))
    {
        s.running = false;
        return;
    }
    for s in all.values_mut().filter(|s| s.root == root) {
        if s.kept.as_ref().is_some_and(|(g, _)| g.0[3] < generation.0[3]) {
            (s.kept, s.allowed) = (None, None);
        }
    }
    let s = all.entry(owner.to_string()).or_default();
    s.root = root.to_path_buf();
    s.running = false;
    s.kept = Some((generation, built));
    s.used = Some(at);
    s.over = false;
    // The limits hold per server folder (a server has one; tests run many at once and must not
    // push each other's answers out).
    loop {
        let held: Vec<(&String, usize, Option<Instant>, bool)> = all
            .iter()
            .filter(|(_, s)| s.root == root)
            .filter_map(|(k, s)| s.kept.as_ref().map(|(_, b)| (k, b.bytes() + s.allowed.as_ref().map_or(0, |k| k.bytes), s.used, s.over)))
            .collect();
        let total: usize = held.iter().map(|h| h.1).sum();
        if held.len() <= MAX_ENTRIES && total <= CAP_BYTES {
            break;
        }
        // An answer held over the limits goes first, then the least recently used one not in use.
        let idle = |h: &&(&String, usize, Option<Instant>, bool)| h.3 || h.2.is_none_or(|u| at.saturating_duration_since(u) >= IN_USE);
        let victim = held.iter().filter(|h| h.0 != owner).filter(idle).min_by_key(|h| (!h.3, h.2)).map(|h| h.0.clone());
        match victim {
            Some(k) => {
                if let Some(s) = all.get_mut(&k) {
                    (s.kept, s.over, s.allowed) = (None, false, None);
                }
            }
            None => {
                if let Some(s) = all.get_mut(owner) {
                    s.over = true;
                }
                break;
            }
        }
    }
}

/// Starts one working-out for `owner` under `generation`, off the async threads and off the
/// store lock (the build takes it only for its own short library read, as before). The handle
/// gives the answer straight to the request that started it, so a keep that drops it at once
/// (over the limits) can't leave that request without one.
fn start(app: &Shared, me: Option<auth::User>, owner: String, generation: Gen) -> tokio::task::JoinHandle<Result<Arc<Built>, u16>> {
    let (app, rt) = (app.clone(), tokio::runtime::Handle::current());
    tokio::task::spawn_blocking(move || {
        let t = Instant::now();
        // A panic must not leave `running` set (every later request would wait for nothing).
        let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rt.block_on(super::lookalike_route::build(&app, me))));
        let ms = t.elapsed().as_millis();
        match got {
            Ok(Ok(b)) => {
                #[cfg(test)]
                held(&app.store.root);
                eprintln!("lookalikes built groups={} bytes={} ms={ms}", b.groups.len(), b.bytes());
                let b = Arc::new(b);
                keep(&owner, &app.store.root, generation, b.clone());
                Ok(b)
            }
            other => {
                if let Some(s) = slots().get_mut(&owner) {
                    s.running = false;
                }
                // Card 331 B11: a database error is a 503 ("try again"), never an empty answer.
                Err(match other {
                    Ok(Err(code)) => code,
                    _ => 500,
                })
            }
        }
    })
}

/// Tests (review r895 round 3): the next working-out on server folder `root` stops after it has
/// read the library and before its answer is kept: it says so on the first channel and goes on
/// when the second is sent to (or dropped). Lets a test put a change exactly in between.
#[cfg(test)]
type Hold = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);
#[cfg(test)]
static HOLDS: LazyLock<Mutex<HashMap<PathBuf, Hold>>> = LazyLock::new(Default::default);

#[cfg(test)]
pub fn hold_next(root: &Path) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
    let (reached_tx, reached_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel();
    HOLDS.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf(), (reached_tx, go_rx));
    (reached_rx, go_tx)
}

#[cfg(test)]
fn held(root: &Path) {
    let hold = HOLDS.lock().unwrap_or_else(|e| e.into_inner()).remove(root);
    if let Some((reached, go)) = hold {
        let _ = reached.send(());
        let _ = go.recv();
    }
}

/// The ids of every picture in `me`'s Photos library right now (card 345 S4: the one rule,
/// `Visible::library_listing`, as the answer was built from) under card 187's kept Access view,
/// which moves with every who-may-see-what change. Each picture's answer is remembered per
/// account (vis_cache.rs, dropped on any visibility change or watcher report), so a page costs a
/// pass over the library's ids, not a check of each file. A read only, so WITHOUT the store lock,
/// as card 312 S2b's People list.
///
/// Review of #1321 (speed): the set is kept with the person's kept answer ([`AllowedKept`]) and
/// used again only while the Access view, the visibility count, the listing epoch and the
/// remembered library answer are all the ones it was worked out from; any share, Locked, account,
/// library folder or mount change, any request that can change who sees a picture, and any
/// watcher report moves one of them, so the very next page works it out again. No clock of its
/// own (the remembered answer's TTL still applies). Kept per person: the key, the view and the
/// remembered answer each belong to one person.
async fn allowed(app: &Shared, me: Option<auth::User>) -> Option<Arc<HashSet<String>>> {
    let a = app.clone();
    super::routes::off(move || {
        let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let key = super::lookalike_keep::owner(&a.store.root, &user);
        let vkey = super::vis_cache::key(&a, &me);
        let counts = super::visible::Visible::counts(&a);
        let acc = crate::sharing::Access::cached(&a.store, a.auth, me.as_ref(), false);
        let memo = super::vis_cache::get(&vkey, counts.1).map(|(at, m)| (at, m.len()));
        if let Some(k) = slots().get(&key).and_then(|s| s.allowed.as_ref())
            && k.fresh(&acc, counts, memo)
        {
            return k.ids.clone();
        }
        #[cfg(test)]
        {
            *ALLOWED_BUILDS.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_insert(0) += 1;
        }
        let ids: Arc<HashSet<String>> = Arc::new(super::visible::Visible::library_listing(&a, &acc, &me, counts).ids.into_values().collect());
        // The remembered answer the listing just used (or added to). None (a change came
        // meanwhile, or nothing could be kept): this set is used once, not kept.
        if let Some(memo) = super::vis_cache::get(&vkey, counts.1).map(|(at, m)| (at, m.len()))
            && let Some(s) = slots().get_mut(&key)
            && s.kept.is_some()
        {
            let bytes = ids.iter().map(|i| i.len() + 48).sum::<usize>() + 64;
            s.allowed = Some(AllowedKept { acc: Arc::downgrade(&acc), counts, memo, ids: ids.clone(), bytes });
        }
        ids
    })
    .await
}

/// Tests: how many times [`allowed`] worked the set out for `owner` (`lookalike_keep::owner`).
#[cfg(test)]
static ALLOWED_BUILDS: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

#[cfg(test)]
pub fn allowed_builds(owner: &str) -> u64 {
    ALLOWED_BUILDS.lock().unwrap_or_else(|e| e.into_inner()).get(owner).copied().unwrap_or(0)
}

/// Tests: the set a Look-alikes page for `me` is filtered by right now (through [`allowed`]).
#[cfg(test)]
pub async fn allowed_now(app: &Shared, me: Option<auth::User>) -> HashSet<String> {
    allowed(app, me).await.map(|s| (*s).clone()).unwrap_or_default()
}

/// Tests (card 390 S4a): the first page of `owner`'s KEPT answer as served under `allowed`
/// (nothing worked out again; None when nothing is kept).
#[cfg(test)]
pub fn kept_page(owner: &str, allowed: HashSet<String>) -> Option<Response<Body>> {
    let b = slots().get(owner)?.kept.as_ref()?.1.clone();
    Some(b.page(0, false, &Arc::new(allowed), false))
}

/// `GET /api/photos/lookalikes?offset=N`: the kept answer when it is current, else see above.
pub async fn serve(app: &Shared, me: Option<auth::User>, offset: usize) -> Response<Body> {
    let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let owner = super::lookalike_keep::owner(&app.store.root, &user);
    // This request's own working-out (at most one).
    let mut ours: Option<tokio::task::JoinHandle<Result<Arc<Built>, u16>>> = None;
    // Card 390 S4a: for the `served` line (what moved when this request came; did it build).
    let (t0, mut moved, mut started) = (Instant::now(), None::<String>, false);
    let found = loop {
        let Some(now) = gen_now(app) else { return crate::error(503, super::not_set_up()) };
        if ours.as_ref().is_some_and(|h| h.is_finished())
            && let Some(h) = ours.take()
        {
            // Worked out from the library as it was after this request came (as before card 312,
            // a change made while it was worked out shows in the next one). A failure is a 500,
            // as before: never an older answer (review r895 round 3).
            break h.await.unwrap_or(Err(500));
        }
        {
            let mut all = slots();
            let s = all.entry(owner.clone()).or_insert_with(|| Slot { root: app.store.root.clone(), ..Slot::default() });
            if moved.is_none() {
                moved = Some(why(s.kept.as_ref().map(|(g, _)| g), &now));
            }
            if let Some((g, b)) = &s.kept {
                if *g == now {
                    let b = b.clone();
                    s.used = Some(Instant::now());
                    break Ok(b);
                }
                if !g.same_access(&now) {
                    // Made before a change to who may see what: dropped at once (review r895).
                    (s.kept, s.over, s.allowed) = (None, false, None);
                }
            }
            // Someone else's working-out under way: wait for it (it may be current); once it is
            // kept and still older than now, this request starts its own.
            if !s.running && ours.is_none() {
                s.running = true;
                s.computes += 1;
                started = true;
                ours = Some(start(app, me.clone(), owner.clone(), now));
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let built = match found {
        Ok(b) => b,
        Err(503) => return crate::error(503, "Couldn't read the look-alikes. Try again."),
        Err(code) => return crate::error(code, "server error"),
    };
    let waited_ms = t0.elapsed().as_millis();
    let out = page_of(app, me, &built, offset).await;
    let line =
        served_line(waited_ms, started, moved.as_deref().unwrap_or("empty"), offset, built.made.elapsed().as_millis(), t0.elapsed().as_millis());
    eprintln!("{line}");
    out
}

/// The page of `built` the person is given (what they may open now; 500 when that can't be told).
async fn page_of(app: &Shared, me: Option<auth::User>, built: &Built, offset: usize) -> Response<Body> {
    let Some(ok) = allowed(app, me).await else { return crate::error(500, "server error") };
    // `refreshing` stays in the answer's shape; an older answer is never served (round 3).
    // Card 332 S6c: asked now, outside the kept answer (a flag in it would go stale).
    let restoring = super::routes::off({
        let app = app.clone();
        move || super::service(&app.store).is_some_and(|svc| svc.with_db(super::decisions_ix::restoring))
    })
    .await
    .unwrap_or(false);
    built.page(offset, false, &ok, restoring)
}

#[cfg(test)]
#[path = "lookalike_page_tests.rs"]
mod page_tests;

#[cfg(test)]
#[path = "lookalike_served_tests.rs"]
mod served_tests;

#[cfg(test)]
mod unit {
    use super::*;
    use serde_json::json;

    fn group(key: &str, ids: &[&str], free: u64) -> Value {
        let files: Vec<Value> = ids.iter().map(|i| json!({"id": i})).collect();
        json!({"key": key, "free": free, "photos": [{"version": {"files": files}}]})
    }

    fn body(b: &Built, allowed: &[&str]) -> Value {
        let allowed: Arc<HashSet<String>> = Arc::new(allowed.iter().map(|s| s.to_string()).collect());
        let r = b.page(0, true, &allowed, false);
        let bytes = futures_body(r);
        serde_json::from_slice(&bytes).unwrap()
    }

    fn futures_body(r: Response<Body>) -> Vec<u8> {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(axum::body::to_bytes(r.into_body(), usize::MAX)).unwrap().to_vec()
    }

    /// Review r895 (defence in depth): a group holding any file the person can't open now is
    /// left out of the page, of "Not duplicates" and of `total`/`free`; the rest stays as kept.
    #[test]
    fn a_page_leaves_out_groups_with_files_the_person_cannot_open() {
        let head = json!({"enabled": true, "free": 30, "total": 2, "hidden": [group("h", &["c", "x"], 5)], "rule": 1});
        let b = Built::new(&head, &[group("g1", &["a", "b"], 10), group("g2", &["a", "x"], 20)]);
        let all = body(&b, &["a", "b", "c", "x"]);
        assert_eq!((all["total"].clone(), all["free"].clone(), all["hidden"].as_array().map(Vec::len)), (json!(2), json!(30), Some(1)), "{all}");
        let j = body(&b, &["a", "b", "c"]);
        let keys: Vec<&str> = j["groups"].as_array().unwrap().iter().filter_map(|g| g["key"].as_str()).collect();
        assert_eq!(keys, ["g1"], "{j}");
        assert_eq!(
            (j["total"].clone(), j["free"].clone(), j["hidden"].clone(), j["rule"].clone()),
            (json!(1), json!(10), json!([]), json!(1)),
            "{j}"
        );
        // A switched-off answer keeps its shape: no `free`, and "restoring" is there (S6c).
        let off = body(&Built::new(&json!({"enabled": false, "hidden": [], "total": 0}), &[]), &[]);
        assert_eq!(off, json!({"offset": 0, "refreshing": true, "groups": [], "hidden": [], "total": 0, "restoring": false, "enabled": false}));
    }

    fn g(access: u64) -> Gen {
        Gen([SCHEMA, 1, 1, access, 1, 0])
    }

    fn one() -> Arc<Built> {
        Arc::new(Built::new(&json!({"enabled": true}), &[]))
    }

    /// Review r895 round 3: an answer worked out from an older library, kept late, never replaces
    /// a newer one (compare-and-set on the generation).
    #[test]
    fn a_late_older_answer_never_replaces_a_newer_one() {
        let r = Path::new("/r");
        let mut all = HashMap::new();
        let t0 = Instant::now();
        let newer = Arc::new(Built::new(&json!({"enabled": true, "n": 2}), &[]));
        keep_in(&mut all, "a", r, Gen([SCHEMA, 1, 5, 1, 3, 0]), newer.clone(), t0);
        keep_in(&mut all, "a", r, Gen([SCHEMA, 1, 4, 1, 3, 0]), one(), t0);
        let (g, b) = all["a"].kept.clone().unwrap();
        assert_eq!(g, Gen([SCHEMA, 1, 5, 1, 3, 0]));
        assert!(Arc::ptr_eq(&b, &newer), "the newer answer stays");
        assert!(!all["a"].running);
    }

    /// A who-may-see-what change drops every older answer on that server folder (not another
    /// folder's); a 9th person while all 8 are in use never pushes one out, and is the first to
    /// go at the next keep (no thrashing); idle answers go least recently used first.
    #[test]
    fn keep_drops_answers_from_before_an_access_change_and_never_thrashes() {
        let (r, other) = (Path::new("/r"), Path::new("/other"));
        let mut all = HashMap::new();
        let t0 = Instant::now();
        keep_in(&mut all, "x@other", other, g(0), one(), t0);
        keep_in(&mut all, "a", r, g(1), one(), t0);
        keep_in(&mut all, "b", r, g(2), one(), t0);
        assert!(all["a"].kept.is_none(), "a's answer from before the change is dropped");
        assert!(all["x@other"].kept.is_some(), "another server folder's count is its own");
        let mut all = HashMap::new();
        for i in 0..8 {
            keep_in(&mut all, &format!("p{i}"), r, g(1), one(), t0 + Duration::from_secs(i));
        }
        keep_in(&mut all, "p8", r, g(1), one(), t0 + Duration::from_secs(9));
        assert_eq!(all.values().filter(|s| s.kept.is_some()).count(), 9, "all 8 in use: none pushed out");
        assert!(all["p8"].over);
        keep_in(&mut all, "p0", r, g(1), one(), t0 + Duration::from_secs(10));
        assert!(all["p8"].kept.is_none(), "the over-limit answer goes first");
        assert_eq!(all.values().filter(|s| s.kept.is_some()).count(), 8);
        // Once idle, the least recently used goes for a newcomer.
        keep_in(&mut all, "p9", r, g(1), one(), t0 + IN_USE + Duration::from_secs(5));
        assert!(all["p1"].kept.is_none(), "p1 was used least recently");
        assert!(!all["p9"].over && all["p9"].kept.is_some());
    }
}
