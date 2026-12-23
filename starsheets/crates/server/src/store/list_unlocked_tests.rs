//! Card 312 S1: the Drive's full file list walks the share WITHOUT the store lock, so a slow
//! network share no longer makes everyone else's requests wait; a walk overtaken by a write to
//! the ids is never applied (card 177 rules kept).

use super::tests::{READ_DIR_FAILS, SLOW_WALK};
use super::*;
use crate::lockstat::TimedMutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn slow_next_walk(root: &Path, ms: u64) {
    SLOW_WALK.lock().unwrap().push((root.to_path_buf(), Duration::from_millis(ms)));
}

fn id_of(ix: &Index, p: &str) -> Option<String> {
    ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone())
}

/// (a) Through the HTTP routes (rule 13h): while one person's file list waits 2 s on a slow
/// walk, another request (the photo list) answers at once. On main it waited for the walk.
#[tokio::test]
async fn a_slow_walk_does_not_hold_up_the_photo_list() {
    let (shared, ip, boss) = crate::tests::owned().await;
    // Its own lock, so no other test running at the same time can hold this one up.
    let app: crate::Shared = Arc::new(
        crate::App::for_test(Store { root: shared.store.root.clone(), keep: 3, spaces: true })
            .base(shared.base.clone())
            .lock(Box::leak(Box::new(TimedMutex::new())))
            .build(),
    );
    fs::write(app.store.full("boss/Plan.xlsx"), b"x").unwrap();
    let send = crate::tests::send;
    // What the photo list costs with no walk at all (the first call is cold: it builds the
    // photo record; the second is the warm baseline the timed call below is compared with).
    let t0 = Instant::now();
    send(&app, &ip, "GET", "/api/photos?all=1", &boss, &[], vec![]).await;
    let cold_ms = t0.elapsed().as_millis();
    let t0 = Instant::now();
    send(&app, &ip, "GET", "/api/photos?all=1", &boss, &[], vec![]).await;
    let warm_ms = t0.elapsed().as_millis();
    slow_next_walk(&app.store.root, 2000);
    let t = Instant::now();
    let slow = {
        let (app, ip, boss) = (app.clone(), ip.clone(), boss.clone());
        tokio::spawn(async move { send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await })
    };
    // Wait until the walk is under way (the slow walk entry is taken when it starts sleeping).
    while !SLOW_WALK.lock().unwrap().iter().all(|(r, _)| r != &app.store.root) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let t2 = Instant::now();
    let photos = send(&app, &ip, "GET", "/api/photos?all=1", &boss, &[], vec![]).await;
    let photo_ms = t2.elapsed().as_millis();
    let list = slow.await.unwrap();
    let list_ms = t.elapsed().as_millis();
    eprintln!("card312 s1: photo list {photo_ms} ms (no walk: cold {cold_ms} ms, warm {warm_ms} ms) while the file list took {list_ms} ms");
    assert_eq!(photos.status, 200, "{:?}", photos.json);
    assert!(list_ms >= 2000, "the slow walk really happened (meter self-check): {list_ms} ms");
    // Bar: 1000 ms. Blocked (main) it waits the rest of the 2 s walk: 3419 ms measured in the
    // review's fail-first run. Not blocked, it costs the route itself in a debug build on a
    // shared build box (184 ms measured there with no warm-up; see cold/warm above), so the old
    // 100 ms bar failed on route cost, not on waiting. 1000 ms is half the walk: still a clear
    // split between "waited for the walk" and "did not".
    assert!(photo_ms < 1000, "the photo list waited {photo_ms} ms for the file list's walk");
    assert_eq!(list.status, 200);
    let names: Vec<&str> = list.json["files"].as_array().unwrap().iter().filter_map(|r| r["name"].as_str()).collect();
    assert!(names.contains(&"Plan.xlsx"), "{names:?}");
    let _ = fs::remove_dir_all(&app.store.root);
}

/// (b) A move that lands while the list walks (the walk saw the file at its old place): the
/// stale walk is thrown away and walked again, so the moved file keeps its id, shows at its new
/// place, and no new id is made for the old place.
#[test]
fn a_move_during_the_walk_is_not_undone_by_the_stale_walk() {
    let dir = crate::testapp::temp_folder("starsheets-s1move");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    let store = Arc::new(Store { root: dir.clone(), keep: 3, spaces: false });
    store.synced_folders().unwrap();
    let id = id_of(&store.synced_index().unwrap(), "a.xlsx").expect("id for a.xlsx");
    let lock: &'static TimedMutex = Box::leak(Box::new(TimedMutex::new()));
    slow_next_walk(&dir, 800);
    let list = {
        let store = store.clone();
        std::thread::spawn(move || store.list_snapshot_unlocked(lock).map(|s| store.list_rows(s).to_value()))
    };
    while SLOW_WALK.lock().unwrap().iter().any(|(r, _)| r == &dir) {
        std::thread::sleep(Duration::from_millis(10));
    }
    {
        let _g = lock.lock().unwrap();
        let q: HashMap<String, String> = [("folder".to_string(), "Dest".to_string())].into();
        let p = ["files".to_string(), id.clone(), "move".to_string()];
        assert!(store.route_said("POST", &p, &q, None, b"").is_ok(), "the move works");
    }
    let rows = list.join().unwrap().unwrap();
    let rows = rows["files"].as_array().unwrap();
    let row = rows.iter().find(|r| r["name"] == "a.xlsx").expect("a.xlsx in the list");
    assert_eq!(row["folder"], "Dest", "the list shows the file where the move put it: {rows:?}");
    assert_eq!(row["id"], json!(id), "with its own id");
    let ix = store.load_index();
    assert_eq!(ix.get(&id).map(String::as_str), Some("Dest/a.xlsx"), "the id follows the move");
    assert_eq!(id_of(&ix, "a.xlsx"), None, "no new id for the old place (the stale walk was not applied)");
    let _ = fs::remove_dir_all(&dir);
}

/// (c) Card 177 through the new path: a folder the NAS cannot read during the list's walk
/// keeps its files' ids (a partial walk drops nothing).
#[test]
fn an_unreadable_folder_during_the_unlocked_list_drops_no_id() {
    let dir = crate::testapp::temp_folder("starsheets-s1fail");
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
    fs::write(dir.join("b.xlsx"), b"b").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let a = id_of(&store.synced_index().unwrap(), "Work/a.xlsx").expect("id for a");
    let lock = TimedMutex::new();
    READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
    let snap = store.list_snapshot_unlocked(&lock);
    READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    assert!(snap.is_ok());
    assert_eq!(store.load_index().get(&a).map(String::as_str), Some("Work/a.xlsx"), "id kept after a read error");
    assert_eq!(id_of(&store.synced_index().unwrap(), "Work/a.xlsx"), Some(a), "same id once Work reads again");
    let _ = fs::remove_dir_all(&dir);
}

/// Moves `id` from `from` to `to` the way a big Move's finish does (store/transfer.rs): in ONE
/// hold of the store lock the id map is written first (the count bumps), then, after `mid` has
/// run and a pause, the disk changes. Review r1 must-fix 1.
fn move_in_one_hold(store: &Store, lock: &TimedMutex, id: &str, from: &str, to: &str, mid: impl FnOnce()) {
    let _g = lock.lock().unwrap();
    let mut ix = store.load_index();
    ix.insert(id.to_string(), to.to_string());
    store.save_index(&ix).unwrap();
    mid();
    std::thread::sleep(Duration::from_millis(300));
    fs::rename(store.root.join(from), store.root.join(to)).unwrap();
}

fn list_now(store: &Arc<Store>, lock: &'static TimedMutex) -> std::thread::JoinHandle<R<ListSnap>> {
    let store = store.clone();
    std::thread::spawn(move || store.list_snapshot_unlocked(lock))
}

/// Every path has exactly one id, and `id` is at `at` (card 177: one path never has two ids).
fn one_id_each(store: &Store, id: &str, at: &str, gone: &str, when: &str) {
    let ix = store.load_index();
    assert_eq!(ix.get(id).map(String::as_str), Some(at), "{when}: the id is where the move put it: {ix:?}");
    assert_eq!(id_of(&ix, gone), None, "{when}: no new id for the old place: {ix:?}");
    let mut paths: Vec<&String> = ix.values().collect();
    let n = paths.len();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), n, "{when}: a path has two ids: {ix:?}");
}

/// (d) Review r1 must-fix 1: a list interleaved with a move and its Undo at every point of the
/// writer's hold (count bumped, disk not yet changed): the walk is never applied stale, so the
/// moved file keeps its one id and no path ever gets two. On the branch's first head (count read
/// without the lock) point 1 failed: the walk began after the bump, saw the old place and made a
/// new id there.
#[test]
fn a_list_interleaved_with_a_move_and_its_undo_never_makes_a_second_id() {
    let dir = crate::testapp::temp_folder("starsheets-s1hold");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    let store = Arc::new(Store { root: dir.clone(), keep: 3, spaces: false });
    store.synced_folders().unwrap();
    let id = id_of(&store.synced_index().unwrap(), "a.xlsx").expect("id for a.xlsx");
    let lock: &'static TimedMutex = Box::leak(Box::new(TimedMutex::new()));

    // Point 1: the list starts inside the move's hold, after the bump, before the disk change.
    let mut list = None;
    move_in_one_hold(&store, lock, &id, "a.xlsx", "Dest/a.xlsx", || {
        list = Some(list_now(&store, lock));
        std::thread::sleep(Duration::from_millis(100));
    });
    list.unwrap().join().unwrap().unwrap();
    one_id_each(&store, &id, "Dest/a.xlsx", "a.xlsx", "list started mid-move");

    // Point 2: the Undo (move back) runs whole while the list's walk is under way.
    slow_next_walk(&dir, 800);
    let list = list_now(&store, lock);
    while SLOW_WALK.lock().unwrap().iter().any(|(r, _)| r == &dir) {
        std::thread::sleep(Duration::from_millis(10));
    }
    move_in_one_hold(&store, lock, &id, "Dest/a.xlsx", "a.xlsx", || {});
    list.join().unwrap().unwrap();
    one_id_each(&store, &id, "a.xlsx", "Dest/a.xlsx", "undo during the walk");

    // Point 3: move again, then a list that starts mid-hold of the Undo (bump done, disk not
    // yet moved back).
    move_in_one_hold(&store, lock, &id, "a.xlsx", "Dest/a.xlsx", || {});
    let mut list = None;
    move_in_one_hold(&store, lock, &id, "Dest/a.xlsx", "a.xlsx", || {
        list = Some(list_now(&store, lock));
        std::thread::sleep(Duration::from_millis(100));
    });
    list.unwrap().join().unwrap().unwrap();
    one_id_each(&store, &id, "a.xlsx", "Dest/a.xlsx", "list started mid-undo");

    // Point 4: the walk reads the tree, then a whole move lands before it applies.
    slow_next_walk(&dir, 800);
    let list = list_now(&store, lock);
    while SLOW_WALK.lock().unwrap().iter().any(|(r, _)| r == &dir) {
        std::thread::sleep(Duration::from_millis(10));
    }
    move_in_one_hold(&store, lock, &id, "a.xlsx", "Dest/a.xlsx", || {});
    list.join().unwrap().unwrap();
    one_id_each(&store, &id, "Dest/a.xlsx", "a.xlsx", "move during the walk");
    let _ = fs::remove_dir_all(&dir);
}

/// (e) Round 3, with #868's timed lock: the slow walk is neither lock wait nor lock hold in the
/// request's numbers; the two short holds (count read, apply) are each measured as a take.
#[tokio::test]
async fn the_off_lock_walk_is_not_counted_as_lock_hold() {
    let dir = crate::testapp::temp_folder("starsheets-s1stat");
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
    let store = Arc::new(Store { root: dir.clone(), keep: 3, spaces: false });
    store.synced_folders().unwrap();
    // Ids already in line, so the apply hold only reads: with a new id to save it fsyncs the
    // index under the lock, and a parallel test's disk writes once made that fsync alone take
    // 2.7 s (card 344 chain3), which this test then reported as "the walk counted as hold".
    store.synced_index().unwrap();
    let lock: &'static TimedMutex = Box::leak(Box::new(TimedMutex::new()));
    // Card 384: no time bar. The walk sleeps 2000 ms, and the two takes (each wait + hold) and the
    // walk follow one another inside `took`, so without overlap wait + hold + 2000 fits in `took`
    // on any box, however slow its holds (all clocks truncate, so the sum can only come out
    // smaller). A walk counted as wait or hold puts its 2000 ms in twice, and the sum overshoots.
    slow_next_walk(&dir, 2000);
    let ((ok, took), acc) = crate::lockstat::scope(async {
        let store = store.clone();
        crate::lockstat::spawn_blocking(move || {
            let t = Instant::now();
            (store.list_snapshot_unlocked(lock).is_ok(), t.elapsed())
        })
        .await
        .unwrap()
    })
    .await;
    assert!(ok);
    assert!(took >= Duration::from_millis(2000), "the slow walk ran: {took:?}");
    let (hold, wait, took_ms) = (acc.hold_ms(), acc.wait_ms(), took.as_millis() as u64);
    assert!(
        hold + wait + 2000 <= took_ms,
        "the walk counted as lock hold or wait: hold {hold} ms + wait {wait} ms + walk 2000 ms > {took_ms} ms in all"
    );
    assert_eq!(acc.takes(), 2, "count read + apply, each timed");
    let _ = fs::remove_dir_all(&dir);
}
