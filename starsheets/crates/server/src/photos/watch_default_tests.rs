//! Card 335: in a test build `service()` starts a store's Photos WITHOUT the file watcher unless
//! the test opts in (`watcher_for`); the shipped server keeps the watcher on (`Config::from_env`).

use super::*;

fn fresh() -> Store {
    let root = tmp("watchdef");
    let s = Store { root, keep: 3, spaces: false };
    std::fs::create_dir_all(s.meta()).unwrap();
    s
}

#[test]
fn a_fresh_store_gets_photos_without_the_watcher() {
    let s = fresh();
    let svc = service(&s).expect("photos starts");
    assert_eq!(svc.watching_now(), "off");
    svc.stop();
    let _ = std::fs::remove_dir_all(&s.root);
}

#[test]
fn a_test_that_opts_in_gets_the_real_watcher() {
    let s = fresh();
    watcher_for(&s.root);
    let svc = service(&s).expect("photos starts");
    assert!(svc.watching_now().starts_with("inotify") || svc.watching_now().starts_with("rescans only"), "{}", svc.watching_now());
    assert_ne!(svc.watching_now(), "off");
    svc.stop();
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The test-only default must not leak into the shipped server: the config a real run starts from
/// has the watcher on (the `cfg(test)` override lives only in `service`).
#[test]
fn the_shipped_config_keeps_the_watcher_on() {
    assert!(Config::from_env().watch);
}
