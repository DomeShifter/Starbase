//! Card 312 S0: a request's one log line says how long it waited for the store lock (real route).

use super::tests::owned;
use super::tests::send;
use super::*;
use std::time::Duration;

/// A request that arrives while someone else holds the lock logs a wait at least as long as the
/// part of the hold it sat through, and the hold it took itself.
#[tokio::test]
async fn a_request_behind_a_held_lock_logs_wait_ms_at_least_the_hold() {
    let (app, ip, boss) = owned().await;
    let holder = std::thread::spawn(|| {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::thread::sleep(Duration::from_millis(400));
    });
    std::thread::sleep(Duration::from_millis(60));
    let got = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    holder.join().unwrap();
    assert_eq!(got.status, 200);
    let lines = lockstat::TEST_LINES.lock().unwrap().clone();
    let waits: Vec<u64> = lines
        .iter()
        .filter(|l| l.starts_with("req GET /api/files "))
        .filter_map(|l| l.split("wait_ms=").nth(1)?.split(' ').next()?.parse().ok())
        .collect();
    assert!(waits.iter().any(|w| *w >= 300), "no request line shows the wait: {lines:?}");
    assert!(lines.iter().all(|l| !l.contains("plan.xlsx")), "a line names a file");
}
