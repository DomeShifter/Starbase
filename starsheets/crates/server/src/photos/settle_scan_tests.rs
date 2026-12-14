//! Card 335: `settle` (photos::testkit) must see a scan in progress whichever way it was started.
//! The `scanning` flag is set only by the full rescan; a requested scan (the job leaves its queue
//! before it runs) and a watcher scan (the changed paths are taken before it runs) used to be
//! invisible to `busy` for the whole time they ran, so `settle` could return in the middle of one.
//! Each test pauses the scans of its own store (between the walk and applying it), so the scan is
//! provably running while it is looked at; the pause ends by itself after 10 s.

use super::counts_gen_tests::library;
use super::testkit::{busy, settle_async};
use super::tests::{pause_scans, resume_scans};
use super::*;
use crate::Shared;

/// A hang is never acceptable: the whole test must end in 60 s or it panics (a settle that never
/// reports the running scan used to spin here forever).
async fn bounded(body: impl std::future::Future<Output = ()>) {
    if tokio::time::timeout(Duration::from_secs(60), body).await.is_err() {
        panic!("settle never reported the running scan (test did not finish in 60 s)");
    }
}

const SCANNER: &str = "scanner (a scan is running)";

fn new_picture(app: &Shared, p: &str, w: u32) {
    let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::write(app.store.full(p), jpeg(&halves(w, 20))).unwrap();
}

/// Waits (blocking, short) until one scan is running; false after 10 s.
fn scan_started(svc: &Photos) -> bool {
    let t = Instant::now();
    while svc.scans_running.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        if t.elapsed() > Duration::from_secs(10) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

#[tokio::test]
async fn a_requested_scan_in_progress_makes_settle_wait() {
    bounded(async {
        let (app, svc) = library().await;
        settle_async(&svc).await;
        assert_eq!(busy(&svc), None, "settled before the test starts");
        new_picture(&app, "ann/Own/req.jpg", 33);
        pause_scans(&app.store.root);
        let ticket = svc.request_scan("ann/Own", true, true);
        let started = scan_started(&svc);
        let (queue_empty, shown) = (svc.scans.lock().unwrap().order.is_empty(), busy(&svc));
        let flag = svc.scanning.load(std::sync::atomic::Ordering::SeqCst);
        resume_scans(&app.store.root);
        assert!(started, "the scanner never took the requested scan");
        assert!(queue_empty, "the job left its queue: only the running scan can show it");
        assert!(!flag, "the full-scan flag is not what shows it");
        assert_eq!(shown.as_deref(), Some(SCANNER), "the testkit busy() reports a requested scan in progress");
        settle_async(&svc).await;
        assert!(svc.wait_scan(ticket, Duration::from_secs(5)), "settle returned only after the scan finished");
        assert_eq!(svc.scans_running.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(busy(&svc), None);
    })
    .await;
}

#[tokio::test]
async fn a_watcher_scan_in_progress_makes_settle_wait() {
    bounded(async {
        let (app, svc) = library().await;
        settle_async(&svc).await;
        new_picture(&app, "ann/Own/watch.jpg", 34);
        pause_scans(&app.store.root);
        svc.dirty.lock().unwrap().insert(app.store.full("ann/Own/watch.jpg"));
        // Either this thread or the scanner's own 2 s look takes the changed path; both count.
        let me = svc.clone();
        let t = std::thread::spawn(move || me.settle());
        let started = scan_started(&svc);
        let shown = busy(&svc);
        resume_scans(&app.store.root);
        t.join().unwrap();
        assert!(started, "no watcher scan started");
        // New inotify events may refill `dirty` while the scan is paused, so the reason is checked, not
        // just "busy": the scanner is listed before the watcher, and only the scan flag/counter names it.
        assert_eq!(shown.as_deref(), Some(SCANNER), "the testkit busy() reports a watcher scan in progress");
        settle_async(&svc).await;
        assert_eq!(svc.scans_running.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(busy(&svc), None);
    })
    .await;
}
