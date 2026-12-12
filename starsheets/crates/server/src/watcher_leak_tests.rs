//! Card 185: a test App (and a server that lets go of its store) must not leave its Photos file
//! watcher behind. Each leaked watcher kept an inotify instance for the life of the process, and
//! the runner ran out ("Too many open files", then "rescans only (inotify: ...)").

use crate::photos;
use crate::testapp::TestApp;

/// These tests are about the watcher, so they ask for the background work a test App leaves off.
fn app(auth: bool) -> crate::Shared {
    TestApp::new().named("main").auth(auth).background(true).build()
}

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

/// Review r902: clones of the live App (per-request router state, spawn_blocking, tasks, threads)
/// come and go while the server runs; dropping them must NOT stop Photos. Only the last owner may.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_clones_keeps_photos_watching() {
    use crate::photos::index::State;
    use std::time::{Duration, Instant};
    let a = app(false);
    let root = a.store.root.clone();
    std::fs::create_dir_all(a.store.full("Camera")).unwrap();
    let svc = photos::service(&a.store).expect("photos starts");
    svc.enable("Camera", "").unwrap();
    let t = svc.request_scan("", true, true);
    assert!(svc.wait_scan(t, Duration::from_secs(30)));
    drop(svc);
    for i in 0..20 {
        let g = crate::tests::send(&a, "10.9.9.9", "GET", "/api/photos/status", "", &[], Vec::new()).await;
        assert!(g.status < 500, "status route {i}: {}", g.status);
        let c = a.clone();
        tokio::task::spawn_blocking(move || drop(c)).await.unwrap();
        let c = a.clone();
        tokio::spawn(async move { drop(c) }).await.unwrap();
        let c = a.clone();
        std::thread::spawn(move || drop(c)).join().unwrap();
    }
    assert!(photos::is_running(&root), "clones dropped: the service must still be registered");
    let svc = photos::service(&a.store).unwrap();
    assert!(svc.watching_now().starts_with("inotify"), "still watching: {}", svc.watching_now());
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&image::RgbImage::new(20, 10)).unwrap();
    std::fs::write(a.store.full("Camera/new.jpg"), out).unwrap();
    let t = Instant::now();
    while svc.row("Camera/new.jpg").is_none_or(|r| r.state != State::Ready) {
        assert!(t.elapsed() < Duration::from_secs(15), "new picture not indexed after clones were dropped");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    drop(svc);
    // The last owner going does stop it, and inside an async context without blocking or panicking.
    tokio::task::spawn_blocking(|| ()).await.unwrap();
    drop(a);
    assert!(!photos::is_running(&root), "last owner gone: released");
    let _ = std::fs::remove_dir_all(&root);
}
