//! Card 312 (slice S0): how long each request WAITS for the server-wide store lock and how long
//! it HOLDS it. The lock is one process-wide mutex (store::LOCK); every caller goes through
//! [`TimedMutex::lock`], so the numbers come from one place. Only `Instant::now` is added on the
//! lock path; nothing here changes who gets the lock or when.
//!
//! A request's numbers are added up in an [`Acc`] that travels with it: set by `handle` for the
//! request task, and carried onto the blocking thread by [`spawn_blocking`] (and `blocking()`).
//! The request logs ONE line when it ends (main.rs `handle`; the Photos list adds the numbers to
//! its own line). A lock taken with no request behind it (background jobs) logs one line only
//! when it was held longer than [`BG_HOLD_MS`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LockResult, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// A background job logs its lock only when it held it longer than this.
pub const BG_HOLD_MS: u64 = 100;

/// One request's lock numbers (microseconds, so many short holds still add up).
#[derive(Default)]
pub struct Acc {
    wait_us: AtomicU64,
    hold_us: AtomicU64,
    takes: AtomicU64,
    logged: std::sync::atomic::AtomicBool,
    /// Card 312 S2b: the longest single hold and the code that took it (file:line).
    longest: Mutex<(u64, Option<&'static Location<'static>>)>,
    /// Card 514: records files this request could not read (store/failed_reads.rs).
    failed_reads: Mutex<BTreeSet<PathBuf>>,
}

impl Acc {
    pub fn note_failed_read(&self, path: &Path) {
        self.failed_reads.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf());
    }
    pub fn forgive_failed_read(&self, path: &Path) {
        self.failed_reads.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
    }
    pub fn had_failed_read(&self, path: &Path) -> bool {
        self.failed_reads.lock().unwrap_or_else(|e| e.into_inner()).contains(path)
    }
    pub fn wait_ms(&self) -> u64 {
        self.wait_us.load(Relaxed) / 1000
    }
    pub fn hold_ms(&self) -> u64 {
        self.hold_us.load(Relaxed) / 1000
    }
    pub fn takes(&self) -> u64 {
        self.takes.load(Relaxed)
    }
    /// The request already logged its numbers on a line of its own (Photos list).
    pub fn mark_logged(&self) {
        self.logged.store(true, Relaxed);
    }
    pub fn was_logged(&self) -> bool {
        self.logged.load(Relaxed)
    }
    /// Where the longest single hold was taken (`photos/people.rs:122`), if any.
    pub fn longest_at(&self) -> Option<String> {
        self.longest.lock().unwrap_or_else(|e| e.into_inner()).1.map(site)
    }
    fn note_hold(&self, hold_us: u64, at: &'static Location<'static>) {
        let mut l = self.longest.lock().unwrap_or_else(|e| e.into_inner());
        if l.1.is_none() || hold_us > l.0 {
            *l = (hold_us, Some(at));
        }
    }
}

/// `file:line` of a lock take, from `src/` on (never a user's file name: code places only).
pub fn site(at: &'static Location<'static>) -> String {
    let f = at.file();
    let f = f.rsplit_once("/src/").map_or(f.strip_prefix("src/").unwrap_or(f), |(_, rest)| rest);
    format!("{f}:{}", at.line())
}

tokio::task_local! {
    static REQ: Arc<Acc>;
}

thread_local! {
    static CUR: RefCell<Option<Arc<Acc>>> = const { RefCell::new(None) };
}

/// The numbers of the request this code runs for (on its task or its blocking thread), if any.
pub fn current() -> Option<Arc<Acc>> {
    CUR.with(|c| c.borrow().clone()).or_else(|| REQ.try_with(Arc::clone).ok())
}

/// Runs a request with its own numbers; returns them with its answer.
pub async fn scope<F: std::future::Future>(f: F) -> (F::Output, Arc<Acc>) {
    let acc = Arc::new(Acc::default());
    let out = REQ.scope(acc.clone(), f).await;
    (out, acc)
}

/// `tokio::task::spawn_blocking`, with the request's numbers carried onto the blocking thread.
pub fn spawn_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> tokio::task::JoinHandle<T> {
    let acc = current();
    tokio::task::spawn_blocking(move || {
        let prev = CUR.with(|c| c.replace(acc));
        let out = f();
        CUR.with(|c| *c.borrow_mut() = prev);
        out
    })
}

/// Tests: runs `f` as one request of its own, on this thread.
#[cfg(test)]
pub fn as_request<T>(f: impl FnOnce() -> T) -> T {
    let prev = CUR.with(|c| c.replace(Some(Arc::default())));
    let out = f();
    CUR.with(|c| *c.borrow_mut() = prev);
    out
}

/// The store lock: a plain mutex that measures its callers.
pub struct TimedMutex(Mutex<()>);

impl TimedMutex {
    pub const fn new() -> Self {
        TimedMutex(Mutex::new(()))
    }

    /// Same contract as `Mutex::lock` (a poisoned lock still hands over its guard). The caller's
    /// file:line is kept, so the log names who held the lock (card 312 S2b).
    #[track_caller]
    pub fn lock(&self) -> LockResult<TimedGuard<'_>> {
        self.lock_at(Location::caller())
    }

    /// [`Self::lock`] for a wrapper (`blocking()`) that passes on its own caller's place.
    pub fn lock_at(&self, at: &'static Location<'static>) -> LockResult<TimedGuard<'_>> {
        let t0 = Instant::now();
        let (inner, poisoned) = match self.0.lock() {
            Ok(g) => (g, false),
            Err(e) => (e.into_inner(), true),
        };
        let got = Instant::now();
        crate::store::failed_reads::lock_taken();
        let guard = TimedGuard { _g: inner, got, wait_us: (got - t0).as_micros() as u64, acc: current(), at };
        if poisoned { Err(PoisonError::new(guard)) } else { Ok(guard) }
    }

    /// Tests (card 344): whether someone holds the lock right now (counts disk checks made
    /// while it is held).
    #[cfg(test)]
    pub fn is_held(&self) -> bool {
        matches!(self.0.try_lock(), Err(std::sync::TryLockError::WouldBlock))
    }
}

impl Default for TimedMutex {
    fn default() -> Self {
        Self::new()
    }
}

pub struct TimedGuard<'a> {
    _g: MutexGuard<'a, ()>,
    got: Instant,
    wait_us: u64,
    acc: Option<Arc<Acc>>,
    at: &'static Location<'static>,
}

impl Drop for TimedGuard<'_> {
    fn drop(&mut self) {
        // Runs before the inner guard is released (fields drop after this), so the hold covers
        // the whole time others were kept out.
        crate::store::failed_reads::lock_released();
        let hold_us = self.got.elapsed().as_micros() as u64;
        match &self.acc {
            Some(a) => {
                a.wait_us.fetch_add(self.wait_us, Relaxed);
                a.hold_us.fetch_add(hold_us, Relaxed);
                a.takes.fetch_add(1, Relaxed);
                a.note_hold(hold_us, self.at);
            }
            None if hold_us / 1000 > BG_HOLD_MS => {
                let t = std::thread::current();
                emit(format!(
                    "lock job={} at={} wait_ms={} hold_ms={}",
                    t.name().unwrap_or("worker"),
                    site(self.at),
                    self.wait_us / 1000,
                    hold_us / 1000
                ));
            }
            None => {}
        }
    }
}

/// `wait_ms=.. hold_ms=..` for a line that already has other fields; `at=` names the code that
/// held the lock longest for this request.
pub fn fields(a: &Acc) -> String {
    let at = a.longest_at().map(|s| format!(" at={s}")).unwrap_or_default();
    format!("wait_ms={} hold_ms={} locks={}{at}", a.wait_ms(), a.hold_ms(), a.takes())
}

/// The route's short name for the log: its first two path segments, never a file name. A Photos
/// route keeps its route word too (card 312 S2b): the word its row in the route table names
/// (card 336 S2), so it is never a file name or id.
pub fn route_label(method: &str, path: &str) -> String {
    let seg: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let a = seg.first().copied().unwrap_or("");
    let b = seg.get(1).copied().unwrap_or("");
    let p: Vec<String> = seg.iter().skip(1).map(|s| s.to_string()).collect();
    match crate::routes::log_word(method, &p) {
        Some(c) if a == "api" && seg.get(2) == Some(&c) => format!("{method} /{a}/{b}/{c}"),
        _ => format!("{method} /{a}/{b}"),
    }
}

/// The request's one line, written when it ends: only when it took the lock and did not already
/// log its numbers elsewhere.
pub fn finish(label: &str, acc: &Acc, total_ms: u128) {
    if acc.takes() > 0 && !acc.was_logged() {
        emit(format!("req {label} {} total_ms={total_ms}", fields(acc)));
    }
}

pub fn emit(line: String) {
    #[cfg(test)]
    TEST_LINES.lock().unwrap_or_else(|e| e.into_inner()).push(line.clone());
    eprintln!("{line}");
}

#[cfg(test)]
pub static TEST_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[cfg(test)]
#[path = "lockstat_tests.rs"]
mod tests;
