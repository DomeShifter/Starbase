use super::*;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A scratch folder removed afterwards.
struct Tmp(PathBuf);
impl Tmp {
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn tempdir() -> Tmp {
    let p = std::env::temp_dir().join(format!("cs-test-{}", crate::store::random_hex(8)));
    fs::create_dir_all(&p).unwrap();
    Tmp(fs::canonicalize(p).unwrap())
}

type Seen = Arc<Mutex<Vec<(usize, String)>>>;

fn quick() -> Config {
    Config { stable: Duration::from_millis(500), max_wait: Duration::from_secs(10) }
}

fn recorder() -> (Seen, OnChange) {
    let seen: Seen = Default::default();
    let s = seen.clone();
    (seen, Arc::new(move |i, f: &str| s.lock().unwrap().push((i, f.to_string()))))
}

fn spec(path: &Path, must_be_mount: bool) -> RootSpec {
    RootSpec { label: "test".into(), path: path.to_path_buf(), must_be_mount }
}

fn live(dir: &Path, on: OnChange) -> ChangeSource {
    let src = ChangeSource::start(vec![spec(dir, false)], quick(), |_| FsKind::Local, on);
    assert_eq!(src.status()[0].method, Method::Live);
    src
}

fn settle() {
    std::thread::sleep(Duration::from_millis(1500));
}

#[test]
fn create_rename_delete_reports_that_folder_once_after_the_quiet_time() {
    let tmp = tempdir();
    fs::create_dir_all(tmp.path().join("a")).unwrap();
    fs::create_dir_all(tmp.path().join("other")).unwrap();
    let (seen, on) = recorder();
    let src = live(tmp.path(), on);
    let a = tmp.path().join("a");
    fs::write(a.join("x.txt"), b"1").unwrap();
    fs::rename(a.join("x.txt"), a.join("y.txt")).unwrap();
    fs::remove_file(a.join("y.txt")).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert!(seen.lock().unwrap().is_empty(), "nothing before the folder has been quiet for the set time");
    settle();
    assert_eq!(*seen.lock().unwrap(), vec![(0, "a".to_string())], "exactly the changed folder, once");
    src.stop();
}

#[test]
fn a_burst_of_500_writes_is_one_report() {
    let tmp = tempdir();
    fs::create_dir_all(tmp.path().join("b")).unwrap();
    let (seen, on) = recorder();
    let src = live(tmp.path(), on);
    for n in 0..500 {
        fs::write(tmp.path().join("b").join(format!("f{}.txt", n % 50)), n.to_string()).unwrap();
    }
    settle();
    assert_eq!(*seen.lock().unwrap(), vec![(0, "b".to_string())]);
    src.stop();
}

#[test]
fn a_new_folder_is_watched_too_and_the_root_itself_is_folder_empty() {
    let tmp = tempdir();
    let (seen, on) = recorder();
    let src = live(tmp.path(), on);
    fs::create_dir_all(tmp.path().join("new")).unwrap();
    settle();
    assert_eq!(*seen.lock().unwrap(), vec![(0, String::new())]);
    fs::write(tmp.path().join("new").join("f.txt"), b"1").unwrap();
    settle();
    assert_eq!(seen.lock().unwrap().last(), Some(&(0, "new".to_string())));
    assert_eq!(seen.lock().unwrap().len(), 2);
    src.stop();
}

#[test]
fn the_servers_own_folder_is_never_reported() {
    let tmp = tempdir();
    fs::create_dir_all(tmp.path().join(".starsheets/thumbs")).unwrap();
    let (seen, on) = recorder();
    let src = live(tmp.path(), on);
    fs::write(tmp.path().join(".starsheets/thumbs/t.png"), b"1").unwrap();
    fs::write(tmp.path().join(".starsheets/index.json"), b"{}").unwrap();
    settle();
    assert!(seen.lock().unwrap().is_empty(), "{:?}", seen.lock().unwrap());
    src.stop();
}

#[test]
fn only_one_report_per_folder_at_a_time_and_a_change_during_it_comes_after() {
    let tmp = tempdir();
    let now = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let (n, m, c) = (now.clone(), most.clone(), calls.clone());
    let on: OnChange = Arc::new(move |_, _: &str| {
        let k = n.fetch_add(1, Ordering::SeqCst) + 1;
        m.fetch_max(k, Ordering::SeqCst);
        c.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(1500));
        n.fetch_sub(1, Ordering::SeqCst);
    });
    let src = live(tmp.path(), on);
    fs::write(tmp.path().join("one.txt"), b"1").unwrap();
    std::thread::sleep(Duration::from_millis(900)); // first report now running
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    fs::write(tmp.path().join("two.txt"), b"2").unwrap();
    std::thread::sleep(Duration::from_millis(900)); // quiet, but the first is still running
    assert_eq!(calls.load(Ordering::SeqCst), 1, "no second report while the first runs");
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(calls.load(Ordering::SeqCst), 2, "the change made during it is reported afterwards");
    assert_eq!(most.load(Ordering::SeqCst), 1);
    src.stop();
}

#[test]
fn a_root_on_a_network_share_is_checking_and_has_no_watcher() {
    let tmp = tempdir();
    let dir = fs::canonicalize(tmp.path()).unwrap();
    crate::mounts::fake_mount_at(&dir, "cifs");
    assert!(matches!(probe(&spec(&dir, false)), FsKind::Network(_)), "the real probe reads the mount table");
    let (seen, on) = recorder();
    let src = ChangeSource::start(vec![spec(&dir, false)], quick(), probe, on);
    let st = src.status();
    assert_eq!(st[0].method, Method::Checking, "{st:?}");
    fs::write(dir.join("f.txt"), b"1").unwrap();
    settle();
    assert!(seen.lock().unwrap().is_empty(), "no watcher on a network share");
    src.stop();
}

#[test]
fn a_missing_root_or_mount_is_unavailable_never_empty() {
    let tmp = tempdir();
    let gone = tmp.path().join("not-there");
    let not_mounted = tmp.path().join("starbase-mounts/Share");
    fs::create_dir_all(&not_mounted).unwrap();
    let (seen, on) = recorder();
    let src = ChangeSource::start(vec![spec(&gone, false), spec(&not_mounted, true)], quick(), probe, on);
    let st = src.status();
    assert_eq!(st[0].method, Method::Unavailable, "{st:?}");
    assert_eq!(st[1].method, Method::Unavailable, "an empty folder where a mount should be: {st:?}");
    fs::write(not_mounted.join("f.txt"), b"1").unwrap();
    settle();
    assert!(seen.lock().unwrap().is_empty());
    src.stop();
}

#[test]
fn classify_and_folder_of() {
    assert_eq!(classify(true, false, false, Some(b"ext4"), Some(0xEF53)), FsKind::Local);
    assert!(matches!(classify(true, false, false, Some(b"cifs"), None), FsKind::Network(_)));
    assert!(matches!(classify(true, true, true, Some(b"fuse.rclone"), None), FsKind::Network(_)));
    assert!(matches!(classify(true, false, false, None, Some(0xFE534D42u32 as i64)), FsKind::Network(_)));
    assert!(matches!(classify(true, true, false, Some(b"ext4"), None), FsKind::Missing(_)));
    assert!(matches!(classify(false, false, false, None, None), FsKind::Missing(_)));
    let r = Path::new("/store");
    assert_eq!(folder_of(r, Path::new("/store/a/b.txt")).as_deref(), Some("a"));
    assert_eq!(folder_of(r, Path::new("/store/b.txt")).as_deref(), Some(""));
    assert_eq!(folder_of(r, Path::new("/store")).as_deref(), Some(""));
    assert_eq!(folder_of(r, Path::new("/elsewhere/b.txt")), None, "never outside the root");
    assert_eq!(folder_of(r, Path::new("/store/../etc/passwd")), None);
    assert_eq!(folder_of(r, Path::new("/store/.starsheets/index.json")), None);
}

#[test]
fn a_reported_change_drops_that_stores_kept_lists_only() {
    use std::collections::HashMap;
    let (a, b) = (Path::new("/cs-test/a"), Path::new("/cs-test/b"));
    let files = ["files".to_string()];
    let ka = crate::listcache::key(a, "ann", "GET", &files, &HashMap::new()).unwrap();
    let kb = crate::listcache::key(b, "ann", "GET", &files, &HashMap::new()).unwrap();
    let g = crate::listcache::start();
    crate::listcache::put(ka.clone(), g, axum::body::Bytes::from_static(b"a"));
    crate::listcache::put(kb.clone(), g, axum::body::Bytes::from_static(b"b"));
    crate::listcache::folder_changed(a, "x");
    assert!(crate::listcache::get_since(&ka, g).is_none(), "the changed store's list is gone");
    assert_ne!(crate::listcache::key(a, "ann", "GET", &files, &HashMap::new()).unwrap(), ka, "a build that raced the change is never found");
    assert_eq!(crate::listcache::key(b, "ann", "GET", &files, &HashMap::new()).unwrap(), kb);
}
