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
//!   working-out starts (never two at once per person) and the request waits for it up to
//!   [`WAIT`]; past that it gets the kept answer with `"refreshing": true`.
//! - Keep never trusts this: it re-checks the files and the stamp live (card 319 S4), and an
//!   answer worked out since makes a page's older stamp a 409.
//! - Memory: at most [`MAX_ENTRIES`] people and [`CAP_BYTES`] in all (least recently used go
//!   first; the newest answer is always kept).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Response;

use crate::{Shared, auth};

/// Bump when the answer's shape changes, so no older answer is served.
const SCHEMA: u64 = 1;
/// How long a request whose kept answer is out of date waits for the new one.
#[cfg(not(test))]
const WAIT: Duration = Duration::from_millis(500);
/// Tests wait for the new answer (as before card 312), unless a test sets its own ([`set_wait`]).
#[cfg(test)]
const WAIT: Duration = Duration::from_secs(60);
const MAX_ENTRIES: usize = 8;
const CAP_BYTES: usize = 96 << 20;

/// The whole answer for one person, before paging: the fields as one JSON object without
/// `offset`, `refreshing` and `groups`, and each group as JSON text.
pub struct Built {
    head: String,
    groups: Vec<String>,
}

impl Built {
    /// `head` must be a JSON object with at least one field.
    pub fn new(head: &serde_json::Value, groups: &[serde_json::Value]) -> Built {
        Built { head: head.to_string(), groups: groups.iter().map(|g| g.to_string()).collect() }
    }

    fn bytes(&self) -> usize {
        self.head.len() + self.groups.iter().map(|g| g.len() + 24).sum::<usize>()
    }

    /// One page from `offset`, as the route sends it.
    fn page(&self, offset: usize, refreshing: bool) -> Response<Body> {
        let groups: Vec<&str> = self.groups.iter().skip(offset).take(super::routes::PAGE).map(String::as_str).collect();
        let body = format!("{{\"offset\":{offset},\"refreshing\":{refreshing},\"groups\":[{}],{}", groups.join(","), &self.head[1..]);
        Response::builder()
            .status(200)
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap_or_else(|_| crate::error(500, "server error"))
    }
}

/// What the answer was worked out from (see the module notes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gen([u64; 5]);

static REQUESTS: LazyLock<Mutex<HashMap<PathBuf, u64>>> = LazyLock::new(Default::default);

/// A non-GET API request on the server folder `root` has finished (main.rs `handle_paths`).
pub fn changed(root: &Path) {
    *REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).entry(root.to_path_buf()).or_insert(0) += 1;
}

fn gen_now(app: &Shared) -> Option<Gen> {
    let svc = super::service(&app.store)?;
    let j = svc.journal();
    let reqs = REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).get(&app.store.root).copied().unwrap_or(0);
    Some(Gen([SCHEMA, j.boot(), j.looks(), crate::sharing::access_gen(&app.store.root), reqs]))
}

#[derive(Default)]
struct Slot {
    kept: Option<(Gen, Arc<Built>)>,
    /// A working-out is under way (at most one per person).
    running: bool,
    used: Option<Instant>,
    computes: u64,
}

static SLOTS: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(Default::default);
static WAITS: LazyLock<Mutex<HashMap<PathBuf, Duration>>> = LazyLock::new(Default::default);

fn slots() -> std::sync::MutexGuard<'static, HashMap<String, Slot>> {
    SLOTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// How many answers were worked out for `owner` ([`super::lookalike_keep::owner`]); tests.
#[cfg_attr(not(test), allow(dead_code))]
pub fn computes(owner: &str) -> u64 {
    slots().get(owner).map_or(0, |s| s.computes)
}

/// Tests: how long requests on server folder `root` wait for a new answer.
#[cfg_attr(not(test), allow(dead_code))]
pub fn set_wait(root: &Path, wait: Duration) {
    WAITS.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf(), wait);
}

fn wait_for(root: &Path) -> Duration {
    WAITS.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or(WAIT)
}

/// Keeps `built` for `owner` (builds for one person never overlap, so the last is the newest),
/// then drops the least recently used other answers past the limits. Never takes the store lock.
fn keep(owner: &str, generation: Gen, built: Arc<Built>) {
    let mut all = slots();
    let s = all.entry(owner.to_string()).or_default();
    s.running = false;
    s.kept = Some((generation, built));
    s.used = Some(Instant::now());
    loop {
        let held: Vec<(&String, usize, Option<Instant>)> =
            all.iter().filter_map(|(k, s)| s.kept.as_ref().map(|(_, b)| (k, b.bytes(), s.used))).collect();
        let total: usize = held.iter().map(|h| h.1).sum();
        if held.len() <= MAX_ENTRIES && total <= CAP_BYTES {
            break;
        }
        let Some(oldest) = held.iter().filter(|h| h.0 != owner).min_by_key(|h| h.2).map(|h| h.0.clone()) else { break };
        if let Some(s) = all.get_mut(&oldest) {
            s.kept = None;
        }
    }
}

/// Starts one working-out for `owner` under `generation`, off the async threads and off the
/// store lock (the build takes it only for its own short library read, as before).
fn start(app: &Shared, me: Option<auth::User>, owner: String, generation: Gen) {
    let (app, rt) = (app.clone(), tokio::runtime::Handle::current());
    tokio::task::spawn_blocking(move || {
        let t = Instant::now();
        // A panic must not leave `running` set (every later request would wait for nothing).
        let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rt.block_on(super::lookalike_route::build(&app, me))));
        let ms = t.elapsed().as_millis();
        match got {
            Ok(Some(b)) => {
                eprintln!("lookalikes built groups={} bytes={} ms={ms}", b.groups.len(), b.bytes());
                keep(&owner, generation, Arc::new(b));
            }
            _ => {
                if let Some(s) = slots().get_mut(&owner) {
                    s.running = false;
                }
            }
        }
    });
}

/// `GET /api/photos/lookalikes?offset=N`: the kept answer when it is current, else see above.
pub async fn serve(app: &Shared, me: Option<auth::User>, offset: usize) -> Response<Body> {
    let Some(generation) = gen_now(app) else { return crate::error(503, super::NOT_SET_UP) };
    let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let owner = super::lookalike_keep::owner(&app.store.root, &user);
    let until = Instant::now() + wait_for(&app.store.root);
    let mut started = false;
    loop {
        {
            let mut all = slots();
            let s = all.entry(owner.clone()).or_default();
            if let Some((g, b)) = &s.kept
                && *g == generation
            {
                s.used = Some(Instant::now());
                return b.page(offset, false);
            }
            if !s.running {
                if started {
                    // Ours ended without a current answer: it failed (500), or a newer one won.
                    return match &s.kept {
                        Some((_, b)) => b.page(offset, true),
                        None => crate::error(500, "server error"),
                    };
                }
                (s.running, started) = (true, true);
                s.computes += 1;
                start(app, me.clone(), owner.clone(), generation);
            }
            if Instant::now() >= until
                && let Some((_, b)) = &s.kept
            {
                return b.page(offset, true);
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
