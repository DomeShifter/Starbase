//! Card 185: a test App (and a server that lets go of its store) must not leave its Photos file
//! watcher behind. Each leaked watcher kept an inotify instance for the life of the process, and
//! the runner ran out ("Too many open files", then "rescans only (inotify: ...)").

use crate::photos;
use crate::tests::app;

/// How many inotify instances this process holds right now.
fn inotify_fds() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .flatten()
        .filter(|e| std::fs::read_link(e.path()).is_ok_and(|l| l.to_string_lossy().contains("anon_inode:inotify")))
        .count()
}

#[test]
fn dropping_an_app_releases_its_photos_watcher() {
    let before = inotify_fds();
    for _ in 0..50 {
        let a = app(false);
        let svc = photos::service(&a.store).expect("photos starts");
        assert!(svc.watching_now().starts_with("inotify") || !svc.watching_now().is_empty());
        drop(svc);
        let root = a.store.root.clone();
        drop(a);
        assert!(!photos::is_running(&root), "the service of a dropped App is forgotten");
    }
    let after = inotify_fds();
    // Other tests run at the same time and hold a few of their own; a leak here is 50.
    assert!(after < before + 20, "inotify instances grew from {before} to {after} over 50 dropped Apps");
}
