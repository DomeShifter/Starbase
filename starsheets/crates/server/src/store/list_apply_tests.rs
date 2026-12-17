//! Card 312 S5: the Drive's full file list brings the ids in line under the store lock only
//! when the walk found something new (or an id is held). A list whose walk matches the saved
//! ids does no tree-sized work under the lock, so Photos and everyone else's requests never
//! wait behind it. Positive controls show the meter (`tests::applied`) moves when work is due.

use super::tests::applied;
use super::*;
use crate::lockstat::TimedMutex;

fn id_of(ix: &Index, p: &str) -> Option<String> {
    ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone())
}

fn tree(tag: &str, spaces: bool) -> Store {
    let dir = std::env::temp_dir().join(format!("starsheets-s5{tag}-{}", random_hex(6)));
    fs::create_dir_all(dir.join("Work/Old")).unwrap();
    for f in ["a.xlsx", "Work/b.xlsx", "Work/Old/c.xlsx"] {
        fs::write(dir.join(f), b"x").unwrap();
    }
    Store { root: dir, keep: 3, spaces }
}

fn names(store: &Store, s: ListSnap) -> Vec<(String, String)> {
    let v = store.list_rows(s);
    let mut out: Vec<(String, String)> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["id"].as_str().unwrap_or("").to_string(), format!("{}/{}", r["folder"].as_str().unwrap_or(""), r["name"].as_str().unwrap_or(""))))
        .collect();
    out.sort();
    out
}

/// A second list with nothing new on disk does no tree work under the lock, and gives the same
/// rows (same ids) as the first, which did (positive control: the meter moved then).
#[test]
fn a_list_with_nothing_new_does_no_tree_work_under_the_lock() {
    for spaces in [false, true] {
        let store = tree("same", spaces);
        let lock = TimedMutex::new();
        let first = names(&store, store.list_snapshot_unlocked(&lock).unwrap());
        let after_first = applied(&store.root);
        assert!(after_first >= 3, "the first list gave the new files ids under the lock (meter self-check), spaces={spaces}");
        assert_eq!(first.len(), 3, "{first:?}");
        assert!(first.iter().all(|(id, _)| !id.is_empty()), "every row has an id: {first:?}");
        let second = names(&store, store.list_snapshot_unlocked(&lock).unwrap());
        assert_eq!(applied(&store.root), after_first, "nothing new: no tree work under the lock, spaces={spaces}");
        assert_eq!(second, first, "the same rows and ids");
        let _ = fs::remove_dir_all(&store.root);
    }
}

/// A file added since the last list still gets its id (the apply under the lock runs), and the
/// old ones keep theirs.
#[test]
fn a_new_file_still_gets_its_id_under_the_lock() {
    let store = tree("new", true);
    let lock = TimedMutex::new();
    store.list_snapshot_unlocked(&lock).unwrap();
    let a = id_of(&store.load_index(), "a.xlsx").expect("id for a");
    let before = applied(&store.root);
    fs::write(store.root.join("Work/d.xlsx"), b"d").unwrap();
    let rows = names(&store, store.list_snapshot_unlocked(&lock).unwrap());
    assert!(applied(&store.root) > before, "the new file was brought in line under the lock");
    assert!(id_of(&store.load_index(), "Work/d.xlsx").is_some(), "the new file has an id");
    assert!(rows.iter().any(|(id, p)| *id == a && p == "/a.xlsx"), "a keeps its id: {rows:?}");
    // A new empty folder (no file in it) still gets its folder id.
    let before = applied(&store.root);
    fs::create_dir_all(store.root.join("Empty")).unwrap();
    store.list_snapshot_unlocked(&lock).unwrap();
    assert!(applied(&store.root) > before, "a new folder is brought in line under the lock");
    assert!(id_of(&store.load_folders(), "Empty").is_some(), "the new folder has an id");
    // A file gone since: its id drops through the apply, as before.
    let before = applied(&store.root);
    fs::remove_file(store.root.join("Work/b.xlsx")).unwrap();
    store.list_snapshot_unlocked(&lock).unwrap();
    assert!(applied(&store.root) > before, "a gone file is brought in line under the lock");
    assert_eq!(id_of(&store.load_index(), "Work/b.xlsx"), None, "its id dropped");
    let _ = fs::remove_dir_all(&store.root);
}

/// Something in missing.json (a held id, card 177): the list takes the full apply under the
/// lock even though the walk matches the saved ids. Same for a missing.json that cannot be read
/// (fail closed: the apply refuses as before, never a quick answer).
#[test]
fn a_held_id_or_an_unreadable_missing_record_takes_the_full_apply() {
    let store = tree("held", true);
    let lock = TimedMutex::new();
    store.list_snapshot_unlocked(&lock).unwrap();
    let before = applied(&store.root);
    fs::write(store.missing_path(), br#"{"f:0123abcd": 1.0}"#).unwrap();
    store.list_snapshot_unlocked(&lock).unwrap();
    assert!(applied(&store.root) > before, "a missing.json entry sends the list through the apply");
    // Cleared by that apply (no such id): the next list is the quick one again.
    let before = applied(&store.root);
    store.list_snapshot_unlocked(&lock).unwrap();
    assert_eq!(applied(&store.root), before, "nothing held any more: no tree work");
    // Unreadable: a folder where the file should be.
    let _ = fs::remove_file(store.missing_path());
    fs::create_dir_all(store.missing_path()).unwrap();
    let r = store.list_snapshot_unlocked(&lock);
    assert!(applied(&store.root) > before, "an unreadable missing.json sends the list through the apply");
    assert!(r.is_err(), "and the apply refuses as it did before");
    let _ = fs::remove_dir_all(&store.root);
}

/// Through the HTTP route: the second full list (cache dropped in between) does no tree work
/// under the lock, and gives the same files.
#[tokio::test]
async fn the_files_route_second_list_does_no_tree_work_under_the_lock() {
    let (app, ip, boss) = crate::tests::owned().await;
    fs::write(app.store.full("boss/Plan.xlsx"), b"x").unwrap();
    let send = crate::tests::send;
    let one = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert_eq!(one.status, 200);
    let after_first = applied(&app.store.root);
    assert!(after_first >= 1, "the first list brought Plan.xlsx in line (meter self-check)");
    crate::listcache::changed();
    let two = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    assert_eq!(two.status, 200);
    assert_eq!(applied(&app.store.root), after_first, "the second list did no tree work under the lock");
    let ids = |v: &serde_json::Value| {
        let mut x: Vec<String> = v["files"].as_array().unwrap().iter().map(|r| format!("{}={}", r["id"], r["name"])).collect();
        x.sort();
        x
    };
    assert_eq!(ids(&two.json), ids(&one.json));
    assert!(ids(&two.json).iter().any(|r| r.ends_with("\"Plan.xlsx\"")), "{:?}", ids(&two.json));
    let _ = fs::remove_dir_all(&app.store.root);
}

/// Data review #1139: when the quick answer is refused (an id held), the full apply gets the
/// walk exactly as walked, never one already cut down (non-spaces cuts extra-folder paths only
/// on the quick answer).
#[test]
fn the_fallback_apply_gets_the_walk_as_walked() {
    let store = tree("whole", false);
    fs::create_dir_all(store.root.join("ada/starbase-mounts/nas")).unwrap();
    fs::write(store.root.join("ada/starbase-mounts/nas/x.xlsx"), b"x").unwrap();
    let lock = TimedMutex::new();
    store.list_snapshot_unlocked(&lock).unwrap();
    fs::write(store.missing_path(), br#"{"f:0123abcd": 1.0}"#).unwrap();
    let before = applied(&store.root);
    store.list_snapshot_unlocked(&lock).unwrap();
    let walked = store.walk_checked().0.len();
    assert!(walked >= 3, "meter self-check: the walk sees the tree");
    assert_eq!(applied(&store.root) - before, walked, "the apply got every walked file");
    let _ = fs::remove_dir_all(&store.root);
}
