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
