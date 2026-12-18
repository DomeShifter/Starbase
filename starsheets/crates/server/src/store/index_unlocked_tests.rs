//! Card 344 slice 1b: the background walk's new index.json is written to its own temp file and
//! flushed to disk WITHOUT the store lock (one such save took 2.7 s under the lock while the disk
//! was busy). Under the lock only: "did any id write land meanwhile?" (`ids_gen`), the bytes
//! checked to be exactly what a save would write now, the rename. Crash-safety table: PR notes.

use super::rewalk_unlocked_tests::{MID_MERGE, clear_hooks, id_of, in_time, leaked_lock, new_store, user_move};
use super::*;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

type SyncHook = Box<dyn Fn(&Path)>;

thread_local! {
    /// Runs on every [`write_synced`] (a file's data flushed to disk) in this test thread.
    pub(super) static ON_SYNC: RefCell<Option<SyncHook>> = const { RefCell::new(None) };
}

pub(super) fn on_sync(path: &Path) {
    ON_SYNC.with(|h| {
        if let Some(f) = h.borrow().as_ref() {
            f(path)
        }
    });
}

/// The walk's own temp file beside index.json.
fn walk_temp(store: &Store) -> PathBuf {
    beside(&store.index_path(), ".walk")
}

/// index.json as a fresh start reads it (nothing kept in memory).
fn read_back(store: &Store) -> Index {
    snap::forget(&store.index_path());
    store.load_index()
}

/// (1) Lock meter: the walk adds a hand-added file's id and the index's data (2 MB in a big
/// library) is flushed to disk while the store lock is NOT held, both for a plain index.json and
/// for one with journal lines beside it (a running server after an upload). On main the flush ran
/// under the lock.
#[test]
fn the_index_is_flushed_outside_the_store_lock() {
    for journaled in [false, true] {
        let (dir, store) = new_store("1b-a");
        fs::write(dir.join("a.xlsx"), b"a").unwrap();
        let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
        if journaled {
            fs::write(dir.join("b.xlsx"), b"b").unwrap();
            store.append_json(&store.index_path(), "e0e0e0e0", &json!("b.xlsx")).unwrap();
            assert!(side_gen(&store.index_path()).is_some(), "index.json has journal lines");
        }
        fs::write(dir.join("new.xlsx"), b"n").unwrap();
        let lock = leaked_lock();
        let (all, under) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        {
            let (all, under, ix) = (all.clone(), under.clone(), store.index_path());
            let data = [beside(&ix, ".tmp"), beside(&ix, ".walk")];
            ON_SYNC.with(|h| {
                *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                    if data.iter().any(|d| d == p) {
                        all.fetch_add(1, SeqCst);
                        if lock.is_held() {
                            under.fetch_add(1, SeqCst);
                        }
                    }
                }))
            });
        }
        let changed = store.rewalk_unlocked(lock);
        ON_SYNC.with(|h| *h.borrow_mut() = None);
        assert!(changed.unwrap(), "the merge changed the ids");
        // Meter self-check: the index's data was flushed once, and counted.
        assert_eq!(all.load(SeqCst), 1, "index data flushes counted (journaled {journaled})");
        assert_eq!(under.load(SeqCst), 0, "index data flushed while holding the store lock (journaled {journaled})");
        let ix = read_back(&store);
        assert!(id_of(&ix, "new.xlsx").is_some(), "hand-added file has its id on disk");
        assert_eq!(ix.get(&a).map(String::as_str), Some("a.xlsx"));
        if journaled {
            assert_eq!(ix.get("e0e0e0e0").map(String::as_str), Some("b.xlsx"), "the journal line is in the new file");
        }
        assert!(!walk_temp(&store).exists(), "no temp left behind");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// (2) Race: a user's move lands AFTER the walk flushed its temp and before the rename. Renaming
/// that temp would put the id back at the old place. `ids_gen` moved, so the temp is dropped and
/// the merge redone: the move stands and the hand-added file still gets its id this round.
#[test]
fn a_move_after_the_walk_wrote_its_temp_survives() {
    in_time(move_race);
}

fn move_race() {
    let (dir, store) = new_store("1b-b");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_folders().unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    let first = Arc::new(std::sync::Mutex::new(None::<bool>));
    {
        let (store, a, first) = (store.clone(), a.clone(), first.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                let mut f = first.lock().unwrap();
                if f.is_none() {
                    *f = Some(walk_temp(&store).is_file());
                    user_move(&store, lock, &a, "Dest");
                }
            }))
        });
    }
    let changed = store.rewalk_unlocked(lock);
    clear_hooks();
    assert_eq!(*first.lock().unwrap(), Some(true), "the move landed after the walk's temp was flushed");
    assert!(changed.unwrap(), "the redone merge applied the new file");
    let ix = read_back(&store);
    assert_eq!(ix.get(&a).map(String::as_str), Some("Dest/a.xlsx"), "the user's move survived");
    assert_eq!(id_of(&ix, "a.xlsx"), None, "no id at the old place");
    assert!(id_of(&ix, "new.xlsx").is_some(), "hand-added file got its id");
    assert!(!walk_temp(&store).exists(), "no temp left behind");
    let _ = fs::remove_dir_all(&dir);
}

/// (3) Crash: the power goes after the walk's temp was flushed, before the rename. The next start
/// reads the old complete index.json and its journal line, never the temp; the next walk saves as
/// usual and the leftover temp goes.
#[test]
fn a_crash_before_the_rename_leaves_the_old_complete_file() {
    let (dir, store) = new_store("1b-c");
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    fs::write(dir.join("b.xlsx"), b"b").unwrap();
    store.append_json(&store.index_path(), "e1e1e1e1", &json!("b.xlsx")).unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    MID_MERGE.with(|h| *h.borrow_mut() = Some(Box::new(|| panic!("crash point: after the walk's temp, before the lock"))));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.rewalk_unlocked(lock)));
    clear_hooks();
    assert!(r.is_err(), "the crash point was reached");
    assert!(walk_temp(&store).is_file(), "the walk's temp was on disk at the crash");
    for when in ["after the crash", "after the start-up fold"] {
        let ix = read_back(&store);
        assert_eq!(ix.get(&a).map(String::as_str), Some("a.xlsx"), "{when}: old id kept");
        assert_eq!(ix.get("e1e1e1e1").map(String::as_str), Some("b.xlsx"), "{when}: journal line kept");
        assert!(id_of(&ix, "new.xlsx").is_none(), "{when}: the temp that was never renamed is not read");
        store.fold_journals().unwrap();
    }
    assert!(store.rewalk_unlocked(lock).unwrap(), "the next round saves");
    let ix = read_back(&store);
    assert!(id_of(&ix, "new.xlsx").is_some() && ix.contains_key(&a) && ix.contains_key("e1e1e1e1"));
    assert!(!walk_temp(&store).exists(), "the leftover temp is gone");
    let _ = fs::remove_dir_all(&dir);
}

/// (4) Stale journal number: a timer fold (which does not move `ids_gen`) lands between the
/// walk's temp and the rename and leaves index.json without journals. The temp carries the old
/// generation, so it is NOT renamed: the file is written as a save would write it now (no
/// generation inside, no `.gen`), with every id.
#[test]
fn a_fold_between_the_write_and_the_rename_is_not_overwritten() {
    let (dir, store) = new_store("1b-d");
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    fs::write(dir.join("b.xlsx"), b"b").unwrap();
    store.append_json(&store.index_path(), "e2e2e2e2", &json!("b.xlsx")).unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    let folded = Arc::new(AtomicUsize::new(0));
    {
        let (store, folded) = (store.clone(), folded.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                if folded.fetch_add(1, SeqCst) == 0 {
                    store.fold_journals().unwrap();
                }
            }))
        });
    }
    let changed = store.rewalk_unlocked(lock);
    clear_hooks();
    assert!(folded.load(SeqCst) >= 1, "the fold landed mid-merge");
    assert!(changed.unwrap());
    let ixp = store.index_path();
    assert!(!beside(&ixp, ".gen").exists(), "no journal record after the fold");
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(&ixp).unwrap()).unwrap();
    assert!(!raw.contains_key(GEN_KEY), "written as a file without journals: no generation inside");
    let ix = read_back(&store);
    assert!(id_of(&ix, "new.xlsx").is_some(), "hand-added file got its id");
    assert_eq!(ix.get(&a).map(String::as_str), Some("a.xlsx"));
    assert_eq!(ix.get("e2e2e2e2").map(String::as_str), Some("b.xlsx"));
    assert!(!walk_temp(&store).exists(), "no temp left behind");
    let _ = fs::remove_dir_all(&dir);
}

/// (5) Two writers, one temp name: a second walk starts while the first holds its flushed temp.
/// It waits for the first to finish (one walk's temp at a time), so the temp the first renames is
/// the one it flushed; then it runs and adds what it found.
#[test]
fn a_second_walk_never_writes_over_the_first_walks_temp() {
    in_time(two_walks);
}

fn two_walks() {
    let (dir, store) = new_store("1b-e");
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_index().unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    let same = Arc::new(std::sync::Mutex::new(None::<bool>));
    let second = Arc::new(std::sync::Mutex::new(None::<std::thread::JoinHandle<io::Result<bool>>>));
    {
        let (store, dir, same, second) = (store.clone(), dir.clone(), same.clone(), second.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                let mut s = same.lock().unwrap();
                if s.is_some() {
                    return;
                }
                let before = fs::read(walk_temp(&store)).unwrap();
                fs::write(dir.join("new2.xlsx"), b"m").unwrap();
                let other = store.clone();
                *second.lock().unwrap() = Some(std::thread::spawn(move || other.rewalk_unlocked(lock)));
                std::thread::sleep(std::time::Duration::from_millis(500));
                *s = Some(fs::read(walk_temp(&store)).ok() == Some(before));
            }))
        });
    }
    let first = store.rewalk_unlocked(lock);
    clear_hooks();
    let second = second.lock().unwrap().take().expect("the second walk started").join().unwrap();
    assert_eq!(*same.lock().unwrap(), Some(true), "the first walk's temp was left alone while it waited for the lock");
    assert!(first.unwrap() && second.unwrap(), "each walk applied what it found");
    let ix = read_back(&store);
    assert!(["a.xlsx", "new.xlsx", "new2.xlsx"].iter().all(|p| id_of(&ix, p).is_some()), "every file has an id");
    assert!(!walk_temp(&store).exists(), "no temp left behind");
    let _ = fs::remove_dir_all(&dir);
}
