//! One shared way for Photos tests to wait for the background workers (card 342).
//!
//! The scanner, the photo worker, the tag worker and the file watcher all write to the index on
//! their own threads, so a test that reads or edits the index while one of them still holds a
//! picture races it (a flake in 1 run of 16 or 30). `settle` waits until every queue is empty and
//! the service's counters have not moved for a few polls, and gives up after 30 s naming the
//! queue that was still busy. Tests call this and nothing else to "let the workers finish".

use std::time::{Duration, Instant};

use super::Photos;

/// The longest a settle waits.
pub(super) const LIMIT: Duration = Duration::from_secs(30);
/// How often it looks.
const POLL: Duration = Duration::from_millis(20);
/// How many looks in a row must see nothing busy and nothing changed.
const STABLE_POLLS: u32 = 3;

/// Which queue is still busy, in words (None when all are empty).
pub(super) fn busy(svc: &Photos) -> Option<String> {
    let (waiting, working) = svc.queued();
    if (waiting, working) != (0, 0) {
        return Some(format!("photo queue ({waiting} waiting, {working} being read)"));
    }
    if svc.scan_busy() {
        return Some("scanner (a scan is running)".into());
    }
    let requested = svc.scans.lock().unwrap_or_else(|e| e.into_inner()).order.len();
    if requested > 0 {
        return Some(format!("scan requests ({requested} waiting)"));
    }
    // What the file watcher saw is looked at every 2 s; a test that holds the index back on
    // purpose (`hold_index_lag`) leaves it unread, which is not busy.
    let dirty = svc.dirty.lock().unwrap_or_else(|e| e.into_inner()).len();
    if dirty > 0 && !super::tests::lagging(&svc.store.root) {
        return Some(format!("file watcher ({dirty} changed paths not scanned yet)"));
    }
    let (pending, _hidden) = svc.not_read();
    if pending > 0 {
        return Some(format!("pictures not read yet ({pending})"));
    }
    if svc.tags_waiting() {
        return Some("tag worker (pictures due for tags)".into());
    }
    None
}

/// What changes while the workers make progress: scans finished, pictures made, the rows by
/// state, and the sharing counter.
fn generation(svc: &Photos) -> (u64, u64, [u64; 4], u64) {
    use std::sync::atomic::Ordering::SeqCst;
    (svc.scans_finished.load(SeqCst), svc.made.load(SeqCst), svc.db().counts().unwrap_or_default(), crate::sharing::access_gen(&svc.store.root))
}

/// One look: Some(why) while not settled yet.
struct Look {
    last: Option<(u64, u64, [u64; 4], u64)>,
    calm: u32,
}

impl Look {
    fn new() -> Look {
        Look { last: None, calm: 0 }
    }

    /// Whether the service is settled now (`STABLE_POLLS` calm looks in a row), or what is busy.
    fn step(&mut self, svc: &Photos) -> Result<bool, String> {
        let now = generation(svc);
        let moved = self.last != Some(now);
        self.last = Some(now);
        if let Some(why) = busy(svc) {
            self.calm = 0;
            return Err(why);
        }
        self.calm = if moved { 0 } else { self.calm + 1 };
        Ok(self.calm >= STABLE_POLLS)
    }
}

fn give_up(svc: &Photos, why: &str) -> ! {
    panic!("Photos did not settle within {}s: still busy: {why}; status {:?}", LIMIT.as_secs(), svc.status())
}

/// With the file watcher off (the test default, card 335) nothing notices files a test wrote
/// straight to disk, so the first look asks for the same scan the watcher would have caused. Not
/// for a store held back on purpose (`hold_index_lag`).
fn catch_up(svc: &Photos) {
    if svc.watching_now() == "off" && !super::tests::lagging(&svc.store.root) {
        svc.request_scan("", true, true);
    }
}

/// Waits (blocking) until every Photos worker queue is empty and the generation is stable.
pub(super) fn settle(svc: &Photos) {
    catch_up(svc);
    let (t, mut look) = (Instant::now(), Look::new());
    let mut why = String::from("generation still changing");
    loop {
        match look.step(svc) {
            Ok(true) => return,
            Ok(false) => {}
            Err(w) => why = w,
        }
        if t.elapsed() >= LIMIT {
            give_up(svc, &why);
        }
        std::thread::sleep(POLL);
    }
}

/// [`settle`] for async tests (sleeps on the runtime, so other tasks keep running).
pub(super) async fn settle_async(svc: &Photos) {
    catch_up(svc);
    let (t, mut look) = (Instant::now(), Look::new());
    let mut why = String::from("generation still changing");
    loop {
        match look.step(svc) {
            Ok(true) => return,
            Ok(false) => {}
            Err(w) => why = w,
        }
        if t.elapsed() >= LIMIT {
            give_up(svc, &why);
        }
        tokio::time::sleep(POLL).await;
    }
}
