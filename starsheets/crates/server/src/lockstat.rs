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
}

impl Acc {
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

/// The store lock: a plain mutex that measures its callers.
pub struct TimedMutex(Mutex<()>);

impl TimedMutex {
    pub const fn new() -> Self {
        TimedMutex(Mutex::new(()))
    }

    /// Same contract as `Mutex::lock` (a poisoned lock still hands over its guard).
    pub fn lock(&self) -> LockResult<TimedGuard<'_>> {
        let t0 = Instant::now();
        let (inner, poisoned) = match self.0.lock() {
            Ok(g) => (g, false),
            Err(e) => (e.into_inner(), true),
        };
        let got = Instant::now();
        let guard = TimedGuard { _g: inner, got, wait_us: (got - t0).as_micros() as u64, acc: current() };
        if poisoned { Err(PoisonError::new(guard)) } else { Ok(guard) }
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
}

impl Drop for TimedGuard<'_> {
    fn drop(&mut self) {
        // Runs before the inner guard is released (fields drop after this), so the hold covers
        // the whole time others were kept out.
        let hold_us = self.got.elapsed().as_micros() as u64;
        match &self.acc {
            Some(a) => {
                a.wait_us.fetch_add(self.wait_us, Relaxed);
                a.hold_us.fetch_add(hold_us, Relaxed);
                a.takes.fetch_add(1, Relaxed);
            }
            None if hold_us / 1000 > BG_HOLD_MS => {
                let t = std::thread::current();
                emit(format!("lock job={} wait_ms={} hold_ms={}", t.name().unwrap_or("worker"), self.wait_us / 1000, hold_us / 1000));
            }
            None => {}
        }
    }
}

/// `wait_ms=.. hold_ms=..` for a line that already has other fields.
pub fn fields(a: &Acc) -> String {
    format!("wait_ms={} hold_ms={} locks={}", a.wait_ms(), a.hold_ms(), a.takes())
}

/// The route's short name for the log: its first two path segments, never a file name.
pub fn route_label(method: &str, path: &str) -> String {
    let mut seg = path.split('/').filter(|s| !s.is_empty());
    let a = seg.next().unwrap_or("");
    let b = seg.next().unwrap_or("");
    format!("{method} /{a}/{b}")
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
