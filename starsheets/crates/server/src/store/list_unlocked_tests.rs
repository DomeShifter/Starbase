//! Card 312 S1: the Drive's full file list walks the share WITHOUT the store lock, so a slow
//! network share no longer makes everyone else's requests wait; a walk overtaken by a write to
//! the ids is never applied (card 177 rules kept).

use super::tests::{READ_DIR_FAILS, SLOW_WALK};
use super::*;
use std::sync::{Arc, Mutex};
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
    let app: crate::Shared = Arc::new(crate::App {
        store: Store { root: shared.store.root.clone(), keep: 3, spaces: true },
        base: shared.base.clone(),
        lock: Box::leak(Box::new(Mutex::new(()))),
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    fs::write(app.store.full("boss/Plan.xlsx"), b"x").unwrap();
    let send = crate::tests::send;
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
    eprintln!("card312 s1: photo list {photo_ms} ms while the file list took {list_ms} ms");
    assert_eq!(photos.status, 200, "{:?}", photos.json);
    assert!(list_ms >= 2000, "the slow walk really happened (meter self-check): {list_ms} ms");
    assert!(photo_ms < 100, "the photo list waited {photo_ms} ms for the file list's walk");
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
    let dir = std::env::temp_dir().join(format!("starsheets-s1move-{}", random_hex(6)));
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    let store = Arc::new(Store { root: dir.clone(), keep: 3, spaces: false });
    store.synced_folders().unwrap();
    let id = id_of(&store.synced_index().unwrap(), "a.xlsx").expect("id for a.xlsx");
    let lock: &'static Mutex<()> = Box::leak(Box::new(Mutex::new(())));
    slow_next_walk(&dir, 800);
    let list = {
        let store = store.clone();
        std::thread::spawn(move || store.list_snapshot_unlocked(lock).map(|s| store.list_rows(s)))
    };
    while SLOW_WALK.lock().unwrap().iter().any(|(r, _)| r == &dir) {
        std::thread::sleep(Duration::from_millis(10));
    }
    {
        let _g = lock.lock().unwrap();
        let q: HashMap<String, String> = [("folder".to_string(), "Dest".to_string())].into();
        let p = ["files".to_string(), id.clone(), "move".to_string()];
        assert!(store.route("POST", &p, &q, None, b"").is_ok(), "the move works");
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
    let dir = std::env::temp_dir().join(format!("starsheets-s1fail-{}", random_hex(6)));
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
    fs::write(dir.join("b.xlsx"), b"b").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let a = id_of(&store.synced_index().unwrap(), "Work/a.xlsx").expect("id for a");
    let lock = Mutex::new(());
    READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
    let snap = store.list_snapshot_unlocked(&lock);
    READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    assert!(snap.is_ok());
    assert_eq!(store.load_index().get(&a).map(String::as_str), Some("Work/a.xlsx"), "id kept after a read error");
    assert_eq!(id_of(&store.synced_index().unwrap(), "Work/a.xlsx"), Some(a), "same id once Work reads again");
    let _ = fs::remove_dir_all(&dir);
}
