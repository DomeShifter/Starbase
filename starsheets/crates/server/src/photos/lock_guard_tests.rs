//! Card 331 B6: taking the Photos index lock again on a thread that already holds it hung the
//! server (the 2026-12-04 outage). The lock now notices and panics with both places named.

use std::sync::mpsc;
use std::time::Duration;

use super::Photos;
use super::tests::tmp;
use crate::store::Store;

/// Runs `f` on its own thread and returns its panic message, or None if it didn't finish in
/// time (a hang: the thread is left behind holding the lock of its own service).
fn panic_of(f: impl FnOnce() + Send + 'static) -> Option<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        let msg = match r {
            Ok(()) => "no panic".to_string(),
            Err(e) => e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default(),
        };
        let _ = tx.send(msg);
    });
    rx.recv_timeout(Duration::from_secs(10)).ok()
}

fn service() -> std::sync::Arc<Photos> {
    let s = Store { root: tmp("lock-guard"), keep: 3, spaces: true };
    let cfg = super::Config { workers: 1, child_memory: super::decode::CHILD_MEMORY, rescan: None, cache: None, cache_cap: 1 << 30, watch: false };
    Photos::start(&s, cfg).unwrap()
}

#[test]
fn taking_the_index_lock_again_on_the_same_thread_panics_and_names_the_caller() {
    let svc = service();
    let held = svc.clone();
    let got = panic_of(move || {
        let _ix = held.db();
        // tags_model() takes the index lock itself: the 2026-12-04 hang.
        let _ = held.tags_model();
    });
    assert!(got.is_some(), "taking the index lock again hung instead of panicking");
    let msg = got.unwrap();
    assert!(msg.contains("Photos index lock taken again"), "unexpected panic: {msg}");
    assert!(msg.contains("tags.rs"), "the message names the caller that took it again: {msg}");
    assert!(msg.contains("lock_guard_tests.rs"), "the message names where it is already held: {msg}");
    // The lock is usable again afterwards (the panic released it).
    assert!(!svc.tags_model().is_empty());
    svc.stop();
}

#[test]
fn the_lock_taken_one_after_another_and_on_two_threads_is_fine() {
    let svc = service();
    for _ in 0..3 {
        let _ = svc.tags_model();
        let _ = svc.tags_on();
    }
    let other = svc.clone();
    let ix = svc.db();
    let t = std::thread::spawn(move || other.tags_model().len());
    std::thread::sleep(Duration::from_millis(50));
    drop(ix);
    assert!(t.join().unwrap() > 0, "another thread waits for the lock, then gets it");
    svc.stop();
}
