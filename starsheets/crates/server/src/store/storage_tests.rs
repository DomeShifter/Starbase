//! Card 693: the storage total is measured beside the store lock, one measuring at a time, and what
//! can't be read is "not known", never 0.

use super::tests::{READ_DIR_FAILS, STAT_FAILS};
use super::*;
use crate::lockstat::TimedMutex;
use crate::tests::{cookie_of, owned, post, send};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Stores whose measuring a test watches: how many run now, the most at once, whether they may go on.
#[derive(Default)]
struct Watch {
    now: usize,
    most: usize,
    go: bool,
}
static WATCHED: Mutex<Vec<(PathBuf, Watch)>> = Mutex::new(Vec::new());

fn watch<T>(root: &Path, f: impl FnOnce(&mut Watch) -> T) -> Option<T> {
    let mut all = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    all.iter_mut().find(|(r, _)| r == root).map(|(_, w)| f(w))
}

pub(super) struct Running(PathBuf);

impl Drop for Running {
    fn drop(&mut self) {
        watch(&self.0, |w| w.now -= 1);
    }
}

/// Called where a measuring starts: a watched store's waits here until its test lets it go on.
pub(super) fn measuring(root: &Path) -> Option<Running> {
    watch(root, |w| {
        w.now += 1;
        w.most = w.most.max(w.now);
    })?;
    let t = Instant::now();
    while watch(root, |w| w.go) == Some(false) && t.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(5));
    }
    Some(Running(root.to_path_buf()))
}

/// A server with boss and vic, a store lock no other test waits for, and its measuring held.
/// First the server they signed in to: its folder goes when it does.
async fn held() -> (crate::Shared, crate::Shared, String, String, String) {
    let (shared, ip, boss) = owned().await;
    let vic = post(&shared, &ip, "/api/users", &boss, json!({"username": "vic", "name": "Vic", "password": "vicpassword"})).await;
    assert_eq!(vic.status, 200);
    let vic = cookie_of(&post(&shared, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let app: crate::Shared = Arc::new(
        crate::App::for_test(Store { root: shared.store.root.clone(), keep: 3, spaces: true })
            .base(shared.base.clone())
            .lock(Box::leak(Box::new(TimedMutex::new())))
            .build(),
    );
    fs::create_dir_all(app.store.full("boss")).unwrap();
    fs::write(app.store.full("boss/Plan.txt"), [0u8; 100]).unwrap();
    WATCHED.lock().unwrap().push((app.store.root.clone(), Watch::default()));
    (shared, app, ip, boss, vic)
}

fn ask(app: &crate::Shared, ip: &str, who: &str, uri: &'static str) -> tokio::task::JoinHandle<crate::tests::Got> {
    let (app, ip, who) = (app.clone(), ip.to_string(), who.to_string());
    tokio::spawn(async move { send(&app, &ip, "GET", uri, &who, &[], vec![]).await })
}

async fn until_measuring(root: &Path, asked: &mut tokio::task::JoinHandle<crate::tests::Got>) {
    for _ in 0..6000 {
        if watch(root, |w| w.now) > Some(0) {
            return;
        }
        if asked.is_finished() {
            let got = asked.await.unwrap();
            panic!("answered without measuring: {} {:?}", got.status, got.json);
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("nothing was ever measured");
}

/// While boss's storage is being measured, vic saves; the measuring goes on only afterwards.
#[tokio::test]
async fn another_person_saves_while_storage_is_measured() {
    let (_folder, app, ip, boss, vic) = held().await;
    let mut usage = ask(&app, &ip, &boss, "/api/usage");
    until_measuring(&app.store.root, &mut usage).await;
    let save = send(&app, &ip, "POST", "/api/files?name=Mine.xlsx", &vic, &[], b"one".to_vec());
    let saved = tokio::time::timeout(Duration::from_secs(15), save).await;
    watch(&app.store.root, |w| w.go = true);
    let usage = usage.await.unwrap();
    assert_eq!(saved.map(|r| r.status).ok(), Some(201), "the save waited for the measuring");
    assert_eq!((usage.status, usage.json["used"].as_u64(), usage.json["files"].as_u64()), (200, Some(100), Some(1)), "{:?}", usage.json);
    let _ = fs::remove_dir_all(&app.store.root);
}

/// Two people, and one of them in two ways at once: one measuring at a time for the whole store.
#[tokio::test]
async fn storage_is_never_measured_side_by_side() {
    let (_folder, app, ip, boss, vic) = held().await;
    let mut asked = [ask(&app, &ip, &boss, "/api/usage"), ask(&app, &ip, &vic, "/api/usage"), ask(&app, &ip, &boss, "/api/usage?again=1")];
    until_measuring(&app.store.root, &mut asked[0]).await;
    tokio::time::sleep(Duration::from_millis(700)).await; // the others have come by now
    watch(&app.store.root, |w| w.go = true);
    let mut used = Vec::new();
    for a in asked {
        used.push(a.await.unwrap().json["used"].as_u64());
    }
    assert_eq!(used, [Some(100), Some(0), Some(100)], "each their own");
    assert_eq!(watch(&app.store.root, |w| w.most), Some(1), "measured side by side");
    let _ = fs::remove_dir_all(&app.store.root);
}

fn usage(store: &Store, space: &str) -> Value {
    let by = Caller { space: space.into(), ..Default::default() };
    match store.storage(&by) {
        Ok(Reply::Json(v, 200)) => v,
        _ => panic!("no storage answer"),
    }
}

/// A store with everything the count leaves out or takes in, for `ann`.
fn full_store(name: &str) -> Store {
    let dir = crate::testapp::temp_folder(name);
    for d in ["ann/docs/deep", "ann/.hidden", "ann/.bin/Old/.x", "ann/starbase-mounts/Work", "ann/docs/starbase-mounts", "bob"] {
        fs::create_dir_all(dir.join(d)).unwrap();
    }
    let sizes = [
        ("ann/a.xlsx", 100),
        ("ann/.dot", 1000),
        ("ann/docs/b.bin", 50),
        ("ann/docs/deep/c", 7),
        ("ann/docs/starbase-mounts/d", 3),
        ("ann/.hidden/e", 1000),
        ("ann/starbase-mounts/Work/f", 1000),
        ("ann/.bin/Old/g", 20),
        ("ann/.bin/Old/.x/h", 5),
        ("ann/.bin/.i", 2),
        ("bob/j", 1000),
    ];
    for (p, n) in sizes {
        fs::write(dir.join(p), vec![0u8; n]).unwrap();
    }
    std::os::unix::fs::symlink(dir.join("bob"), dir.join("ann/link")).unwrap();
    std::os::unix::fs::symlink(dir.join("bob/j"), dir.join("ann/.bin/link")).unwrap();
    Store { root: dir, keep: 3, spaces: true }
}

/// The number is the one the old way gave (its own lines, kept here), with and without accounts.
#[test]
fn the_storage_number_is_the_same_as_before() {
    let mut store = full_store("starsheets-storsame");
    for (spaces, space) in [(true, "ann"), (true, "bob"), (true, "nobody"), (false, "")] {
        store.spaces = spaces;
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        store.walk_dir(space, &Default::default(), &mut files, &mut folders, &mut Vec::new());
        let used: u64 = files.iter().filter_map(|f| fs::symlink_metadata(store.full(f)).ok()).map(|m| m.len()).sum();
        let v = usage(&store, space);
        let want = json!([used, files.len(), dir_bytes(&store.bin(space), 0)]);
        assert_eq!(json!([v["used"], v["files"], v["bin"]]), want, "{space:?}: {v}");
        assert!(v["free"].is_u64() && v["total"].is_u64(), "{v}");
    }
    store.spaces = true;
    let v = usage(&store, "ann");
    assert_eq!((v["used"].as_u64(), v["files"].as_u64(), v["bin"].as_u64()), (Some(160), Some(4), Some(27)), "{v}");
    let _ = fs::remove_dir_all(&store.root);
}

/// Something the disk can't read makes that number "not known" (null), and only that one.
#[test]
fn what_cannot_be_read_is_not_known_never_zero() {
    let store = full_store("starsheets-storunread");
    for (folder, used, bin) in
        [("ann", None, Some(27)), ("ann/docs", None, Some(27)), ("ann/.bin", Some(160), None), ("ann/.bin/Old", Some(160), None)]
    {
        READ_DIR_FAILS.with(|f| f.borrow_mut().push(folder.into()));
        let v = usage(&store, "ann");
        READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        assert_eq!((v["used"].as_u64(), v["bin"].as_u64()), (used, bin), "{folder}: {v}");
        assert_eq!(v["files"].is_null(), used.is_none(), "{folder}: {v}");
    }
    STAT_FAILS.with(|f| f.borrow_mut().push("ann/docs/b.bin".into()));
    let v = usage(&store, "ann");
    STAT_FAILS.with(|f| f.borrow_mut().clear());
    assert!(v["used"].is_null(), "a file whose size can't be read: {v}");
    let gone = Store { root: store.root.join("not mounted"), keep: 3, spaces: true };
    let v = usage(&gone, "ann");
    assert!(v["used"].is_null() && v["bin"].is_null(), "the whole store is away: {v}");
    let _ = fs::remove_dir_all(&store.root);
}

/// Files and folders that go, grow or come between being listed and being measured.
#[test]
fn what_goes_or_changes_while_it_is_measured_is_no_error() {
    let dir = crate::testapp::temp_folder("starsheets-storgone");
    for d in ["ann/docs/p", "ann/docs/q"] {
        fs::create_dir_all(dir.join(d)).unwrap();
        fs::write(dir.join(d).join("x"), b"x").unwrap();
    }
    fs::write(dir.join("ann/a"), [0u8; 100]).unwrap();
    fs::write(dir.join("ann/b"), [0u8; 50]).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let looks = std::rc::Rc::new(std::cell::Cell::new(0));
    let (root, n) = (dir.clone(), looks.clone());
    // Runs before each look at a size: a, b and docs (1 to 3), p and q (4, 5), then the first x.
    let hook = move || {
        n.set(n.get() + 1);
        if n.get() == 1 {
            fs::write(root.join("ann/a"), [0u8; 300]).unwrap();
            fs::remove_file(root.join("ann/b")).unwrap();
        }
        if n.get() == 6 {
            fs::remove_dir_all(root.join("ann/docs/p")).unwrap();
            fs::remove_dir_all(root.join("ann/docs/q")).unwrap();
            fs::write(root.join("ann/late"), b"late").unwrap();
        }
    };
    let v = rewalk_unlocked_tests::with_on_stat(hook, || usage(&store, "ann"));
    assert_eq!(looks.get(), 6, "both changes came in the middle");
    assert_eq!((v["used"].as_u64(), v["files"].as_u64()), (Some(300), Some(1)), "{v}");
    let v = usage(&store, "ann");
    assert_eq!((v["used"].as_u64(), v["files"].as_u64()), (Some(304), Some(2)), "{v}");
    let _ = fs::remove_dir_all(&dir);
}
