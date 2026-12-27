//! Card 640: looking up where a file is ([`Store::path_of`]) writes the index only for a caller that holds
//! the store lock. Without it the walk's index could go over a newer one somebody else just saved.

use super::rewalk_unlocked_tests::{id_of, leaked_lock, new_store, user_move};
use super::tests::SLOW_WALK;
use super::*;
use std::time::Duration;

#[test]
fn without_the_lock_a_look_up_writes_no_index_over_a_newer_one() {
    let (dir, store) = new_store("p1");
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    let lock = leaked_lock();
    {
        let _g = lock.lock().unwrap();
        store.route_said("DELETE", &["files".to_string(), a.clone()], &HashMap::new(), None, b"").unwrap();
    }
    // Also a file nobody listed yet: a walk would write the index for it.
    fs::write(dir.join("by hand.xlsx"), b"h").unwrap();
    SLOW_WALK.lock().unwrap().push((dir.clone(), Duration::from_millis(700)));
    let looking = {
        let (store, a) = (store.clone(), a.clone());
        std::thread::spawn(move || store.path_of(&a).unwrap())
    };
    std::thread::sleep(Duration::from_millis(250));
    // Somebody adds a file meanwhile, under the lock.
    fs::write(dir.join("b.xlsx"), b"b").unwrap();
    let b = "00000000000000bb".to_string();
    {
        let _g = lock.lock().unwrap();
        let mut index = store.load_index();
        index.insert(b.clone(), "b.xlsx".into());
        store.save_index(&index).unwrap();
    }
    let before = store.load_index();
    assert_eq!(looking.join().unwrap(), None, "in the Bin");
    assert_eq!(store.load_index(), before, "the look-up wrote the index");
    assert_eq!(store.path_of(&b).unwrap().as_deref(), Some("b.xlsx"), "the added file keeps its id");
    SLOW_WALK.lock().unwrap().retain(|(r, _)| r != &dir);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn with_the_lock_a_file_moved_by_hand_is_listed_again() {
    let (dir, store) = new_store("p2");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_folders().unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    let lock = leaked_lock();
    user_move(&store, lock, &a, "Dest");
    assert_eq!(store.path_of(&a).unwrap().as_deref(), Some("Dest/a.xlsx"), "moved in Starbase: found, with or without the lock");
    fs::rename(dir.join("Dest/a.xlsx"), dir.join("a.xlsx")).unwrap();
    let _g = lock.lock().unwrap();
    assert_eq!(store.path_of(&a).unwrap(), None, "a move by hand ends the old id");
    assert!(id_of(&store.load_index(), "a.xlsx").is_some_and(|new| new != a), "and lists the file at its new place");
    drop(_g);
    let _ = fs::remove_dir_all(dir);
}

/// Card 640: the folder for a copy of a file that is not there: its own while it shows something, else the
/// nearest above that does, never out of the account or the server folder it belongs to.
#[test]
fn a_copy_of_a_missing_file_stays_in_its_account_and_server_folder() {
    let root = crate::testapp::temp_folder("starsheets-folder-left");
    let s = Store { root: root.clone(), keep: 2, spaces: true };
    let share = format!("ann/{}/nas", crate::mounts::DIRECTORY);
    for d in ["ann/Up/Old", &format!("{share}/Deep"), "bob"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("bob/b.csv"), "b").unwrap();
    let left = |p: &str| s.folder_left(p);
    // Nothing to see but folders' hidden things: like a network folder that dropped out.
    fs::write(root.join("ann/Up/Old/.hidden"), "h").unwrap();
    assert_eq!(left("ann/Up/Old/t.csv").as_deref(), Some("ann/Up"), "Up shows Old");
    fs::write(root.join("ann/Up/Old/k.csv"), "k").unwrap();
    assert_eq!(left("ann/Up/Old/t.csv").as_deref(), Some("ann/Up/Old"));
    assert_eq!(left("ann/Up/Gone/More/t.csv").as_deref(), Some("ann/Up"), "folders that went too");
    assert_eq!(left(&format!("{share}/Deep/t.csv")), Some(share.clone()), "the server folder shows Deep");
    fs::remove_dir(root.join(&share).join("Deep")).unwrap();
    assert_eq!(left(&format!("{share}/Deep/t.csv")), None, "never above an empty server folder, into the account");
    fs::remove_dir_all(root.join("ann")).unwrap();
    fs::create_dir_all(root.join("ann")).unwrap();
    assert_eq!(left("ann/Up/t.csv"), None, "never beside the accounts");
    let _ = fs::remove_dir_all(root);
}
