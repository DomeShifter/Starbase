//! Card 344 S4: the first All photos list after a change (`build`) reads who may see what and
//! checks every picture WITHOUT the store lock, so a big library no longer stalls everyone's
//! saves for its build. The permission number is read BEFORE that read: a change racing the build
//! leaves the list under the old number, and the next list is built again (never a stale one).
//! Each person's list stays exactly their library.
//!
//! Each test runs on its own store and its own lock (no other test's holds are counted).

use super::*;
use crate::lockstat::TimedMutex;
use crate::photos::testkit::settle;
use crate::photos::tests::{halves, jpeg, tmp};
use crate::store::Store;
use std::collections::BTreeSet;

/// The size of the big library: 20,000 pictures in 40 folders (the build checks each one; the
/// test runs in a few seconds, most of it writing the files).
const BIG: usize = 20_000;
const DIRS: usize = 40;

fn own_lock(s: Store) -> Shared {
    Arc::new(App::for_test(s).lock(Box::leak(Box::new(TimedMutex::new()))).build())
}

fn user(app: &App, who: &str) -> auth::User {
    auth::users(&app.store).into_iter().find(|u| u.username == who).unwrap_or_else(|| panic!("no user {who}"))
}

fn list(app: &App, svc: &Arc<Photos>, who: &str) -> (Reply, bool) {
    let me = user(app, who);
    let (r, _, hit) = answer(app, svc, Some(&me), HashSet::new(), ("taken", true), None, &Filter::default()).expect("the index read");
    (r, hit)
}

/// The `folder/name` of every picture in a full reply.
fn paths(r: &Reply) -> BTreeSet<String> {
    let Reply::Full { photos, .. } = r else { panic!("not a full list") };
    let v: Value = serde_json::from_str(photos.get()).unwrap();
    v.as_array().unwrap().iter().map(|p| format!("{}/{}", p["folder"].as_str().unwrap_or(""), p["name"].as_str().unwrap_or(""))).collect()
}

fn set(a: &[&str]) -> BTreeSet<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// boss owns the server; ann has Photos on for `ann/Own` and `ann/Shared` (shared with bob by
/// name, so it is in no library of bob's: card 316 decision 4); bob for `bob/Mine`.
fn world(what: &str) -> (Shared, Arc<Photos>) {
    let s = Store { root: tmp(what), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, w) in [("ann/Shared/a.jpg", 40), ("ann/Shared/b.jpg", 30), ("ann/Own/c.jpg", 20), ("bob/Mine/m.jpg", 50)] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 20))).unwrap();
    }
    s.synced_index().unwrap();
    let id = s.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Shared").unwrap().0.clone();
    sharing::update(&s, sharing::Item::Folder(&id), "ann/Shared", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    let app = own_lock(s);
    let svc = service(&app.store).unwrap();
    for (f, u) in [("ann/Own", "ann"), ("ann/Shared", "ann"), ("bob/Mine", "bob")] {
        svc.enable(f, u).unwrap();
    }
    settle(&svc);
    (app, svc)
}

/// The first list of a 20,000-picture library does not hold the store lock across its slow part
/// (it held it for the whole permission read and every picture's check). Card 384: no ms bar (19 Dec
/// a loaded box held it 162 ms against 100). The build's test hook (end of the slow part) sleeps
/// 1,000 ms; the takes and that sleep follow one another inside the list, so without overlap
/// wait + hold + 1,000 fits in the time of the whole list on any box, however slow its takes. A
/// lock held across the slow part puts the sleep in the hold, and the sum overshoots. Positive
/// control: the build really checked all 20,000 (the kept list's "may see" set), and the hook ran.
#[tokio::test]
async fn the_first_list_of_a_big_library_holds_the_store_lock_not_across_its_slow_part() {
    // Not in parallel with the big kept-list tests (library_cache_tests, card 364 slice 2).
    let _turn = super::TIMED_TURN.lock().await;
    let s = Store { root: tmp("s344e-big"), keep: 3, spaces: true };
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    std::fs::create_dir_all(s.full("ann/Pics")).unwrap();
    let app = own_lock(s);
    let svc = service(&app.store).unwrap();
    // On while the folder is empty: no scan reads the 20,000 files written next (no watcher in tests).
    svc.enable("ann/Pics", "ann").unwrap();
    settle(&svc);
    for i in 0..BIG {
        let p = app.store.full(&format!("ann/Pics/d{:02}/p{i}.jpg", i % DIRS));
        if i < DIRS {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        std::fs::write(p, b"x").unwrap();
    }
    app.store.synced_index().unwrap();
    let ann = user(&app, "ann");
    let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let r2 = ran.clone();
    MID_BUILD.lock().unwrap().push((
        app.store.root.clone(),
        Box::new(move || {
            std::thread::sleep(Duration::from_millis(1000));
            r2.store(true, std::sync::atomic::Ordering::SeqCst);
        }),
    ));
    let (a, sv, me) = (app.clone(), svc.clone(), ann.clone());
    let ((took, t, hit), acc) = crate::lockstat::scope(async move {
        crate::lockstat::spawn_blocking(move || {
            let t0 = Instant::now();
            let (_, t, hit) = answer(&a, &sv, Some(&me), HashSet::new(), ("taken", true), None, &Filter::default()).expect("the index read");
            (t0.elapsed(), t, hit)
        })
        .await
        .unwrap()
    })
    .await;
    let seen = kept().get(&key_of(&svc, Some(&ann))).map(|e| e.lock().unwrap().seen.len());
    eprintln!(
        "card344 s4: list of {BIG} took {took:?} (access {} ms, checks {} ms); store lock held {} ms in {} takes, longest at {:?}",
        t.access_ms,
        t.seen_ms,
        acc.hold_ms(),
        acc.takes(),
        acc.longest_at()
    );
    assert!(!hit, "the first list is a build");
    assert_eq!(seen, Some(BIG), "positive control: the build checked every picture");
    assert!(ran.load(std::sync::atomic::Ordering::SeqCst), "positive control: the end-of-slow-part hook ran");
    let (hold, wait, took_ms) = (acc.hold_ms(), acc.wait_ms(), took.as_millis() as u64);
    assert!(
        hold + wait + 1000 <= took_ms,
        "the slow part ran under the store lock: hold {hold} ms + wait {wait} ms + 1000 ms > {took_ms} ms in all (longest hold at {:?})",
        acc.longest_at()
    );
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// The work that grows with the library (who may see what, every picture's check) runs with
/// the store lock FREE: measured on a 100k test server (card 344 S4) it held the lock 103-231 ms
/// per first list, more than the 20,000-picture timing above can show on a fast disk. The check
/// is made at the end of that work (the build's test hook); positive control: the same read
/// sees the lock when it is held.
#[test]
fn the_picture_checks_run_with_the_store_lock_free() {
    let (app, svc) = world("s344e-held");
    let lock = app.lock;
    {
        let _g = lock.lock().unwrap();
        assert!(lock.is_held(), "positive control: a held lock reads as held");
    }
    let held = Arc::new(std::sync::Mutex::new(None));
    let h2 = held.clone();
    MID_BUILD.lock().unwrap().push((app.store.root.clone(), Box::new(move || *h2.lock().unwrap() = Some(lock.is_held()))));
    let (r, hit) = list(&app, &svc, "ann");
    assert!(!hit, "the first list is a build");
    assert_eq!(paths(&r).len(), 3, "positive control: the build listed ann's pictures");
    assert_eq!(*held.lock().unwrap(), Some(false), "the picture checks ran while the store lock was held (None = the hook never ran)");
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// A picture moved into Locked while ann's list is being built (after who may see what was
/// read): the list answered by that build may still show it (asked before the change), but the
/// NEXT list never does. A list kept under the number read after the build would be taken as
/// current and keep showing it.
#[test]
fn a_picture_locked_during_the_build_is_gone_from_the_next_list() {
    let (app, svc) = world("s344e-race");
    let c = app.store.synced_index().unwrap().iter().find(|(_, p)| *p == "ann/Own/c.jpg").unwrap().0.clone();
    let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (root, r2) = (app.store.root.clone(), ran.clone());
    MID_BUILD.lock().unwrap().push((
        app.store.root.clone(),
        Box::new(move || {
            // What `POST api/photos/locked/add` saves: a pure permission change (no row moves).
            let s = Store { root, keep: 3, spaces: true };
            s.save_json(&s.meta().join("locked.json"), &json!({ "files": { c: "ann" } })).unwrap();
            r2.store(true, std::sync::atomic::Ordering::SeqCst);
        }),
    ));
    let all = set(&["ann/Own/c.jpg", "ann/Shared/a.jpg", "ann/Shared/b.jpg"]);
    let (first, hit) = list(&app, &svc, "ann");
    assert!(!hit, "the first list is a build");
    assert!(ran.load(std::sync::atomic::Ordering::SeqCst), "positive control: the change landed during the build");
    assert_eq!(paths(&first), all, "positive control: the build read who may see what before the change");
    let (next, _) = list(&app, &svc, "ann");
    assert_eq!(paths(&next), set(&["ann/Shared/a.jpg", "ann/Shared/b.jpg"]), "the locked picture is gone from the next list");
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Built outside the lock, each person's list is exactly their library: ann's own two folders
/// (not bob's), bob only his own (never ann's folder shared with him by name, card 316 decision
/// 4).
#[test]
fn each_persons_list_is_exactly_their_library() {
    let (app, svc) = world("s344e-who");
    assert_eq!(paths(&list(&app, &svc, "ann").0), set(&["ann/Own/c.jpg", "ann/Shared/a.jpg", "ann/Shared/b.jpg"]));
    assert_eq!(paths(&list(&app, &svc, "bob").0), set(&["bob/Mine/m.jpg"]));
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}
