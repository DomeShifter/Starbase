//! Card 344 slice 2: the timer fold of the journals (`fold_if_due`, every few seconds) read,
//! merged and flushed index.json (2 MB in a big library) and changed.json (3 MB) while holding
//! the store lock and the changed.json lock. Now each file is folded into its own temp
//! (`<file>.fold`) and flushed WITHOUT them; under them only "did anything write this file or a
//! line to it since?", the rename and the journal clean-up. Crash-safety table: PR notes.

use super::index_unlocked_tests::ON_SYNC;
use super::rewalk_unlocked_tests::{in_time, leaked_lock, new_store};
use super::*;
use crate::lockstat::TimedMutex;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

type FoldHook = Box<dyn FnMut(&Path)>;

thread_local! {
    /// Runs in [`Store::fold_if_due_with`] after a file's fold was flushed to its temp, before
    /// the locks are taken (a request landing in that gap).
    static MID_FOLD: RefCell<Option<FoldHook>> = const { RefCell::new(None) };
    /// Tests: the fold's rename fails (as a crash right at the rename leaves things).
    pub(super) static FAIL_RENAME: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn mid_fold(path: &Path) {
    let hook = MID_FOLD.with(|h| h.borrow_mut().take());
    if let Some(mut f) = hook {
        f(path);
        MID_FOLD.with(|h| *h.borrow_mut() = Some(f));
    }
}

fn clear() {
    MID_FOLD.with(|h| *h.borrow_mut() = None);
    ON_SYNC.with(|h| *h.borrow_mut() = None);
    FAIL_RENAME.with(|f| f.set(false));
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(false));
}

fn changed(store: &Store) -> PathBuf {
    store.meta().join("changed.json")
}

fn fold_temp(path: &Path) -> PathBuf {
    beside(path, ".fold")
}

/// A map file as a fresh start reads it (nothing kept in memory).
fn read_back(store: &Store, path: &Path) -> Map<String, Value> {
    snap::forget(path);
    store.load_json(path)
}

/// One journal line in index.json (an upload) and one in changed.json ("changed by"), as a
/// running server has them, under the locks their writers hold.
fn add_lines(store: &Store, lock: &TimedMutex, key: &str) {
    {
        let _g = lock.lock().unwrap();
        store.append_json(&store.index_path(), key, &json!(format!("{key}.xlsx"))).unwrap();
    }
    crate::spaces::note_changed(store, key, "ann").unwrap();
}

/// A store whose index.json and changed.json both have a journal line waiting to be folded.
fn journaled_store(tag: &str, lock: &TimedMutex) -> (PathBuf, Arc<Store>) {
    let (dir, store) = new_store(tag);
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_index().unwrap();
    add_lines(&store, lock, "e0e0e0e0");
    for p in [store.index_path(), changed(&store)] {
        assert!(side_gen(&p).is_some() && !journals(&p).is_empty(), "{} has journal lines", p.display());
    }
    (dir, store)
}

/// (1) Lock meter: the fold's data (the whole index.json and changed.json) is flushed to disk
/// while the store lock is NOT held. On main both were written and flushed under it.
#[test]
fn the_fold_flushes_outside_the_store_lock() {
    let lock = leaked_lock();
    let (dir, store) = journaled_store("2-a", lock);
    let (all, under) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    {
        let (all, under) = (all.clone(), under.clone());
        let data: Vec<PathBuf> = [store.index_path(), changed(&store)].iter().flat_map(|p| [beside(p, ".tmp"), fold_temp(p)]).collect();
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
    let folded = store.fold_if_due_with(Duration::ZERO, lock);
    clear();
    assert_eq!(folded.unwrap(), 2, "both files folded");
    // Meter self-check: each file's data was flushed once, and counted.
    assert_eq!(all.load(SeqCst), 2, "fold data flushes counted");
    assert_eq!(under.load(SeqCst), 0, "fold data flushed while holding the store lock");
    for p in [store.index_path(), changed(&store)] {
        assert!(read_back(&store, &p).contains_key("e0e0e0e0"), "{}: the line is in the file", p.display());
        assert!(journals(&p).is_empty() && !beside(&p, ".gen").exists(), "{}: folded (no journal, no .gen)", p.display());
        assert!(!fold_temp(&p).exists(), "{}: no temp left behind", p.display());
    }
    let _ = fs::remove_dir_all(&dir);
}

/// (2) Race: an upload's id line and a "changed by" line land AFTER the fold flushed its temp
/// and before the rename. Renaming that temp and removing the journals would lose them. The
/// file's write count moved, so the temp is dropped and the fold redone: both lines are kept,
/// and the redone fold still folds this round.
#[test]
fn a_line_added_after_the_fold_read_is_not_lost() {
    in_time(line_race);
}

fn line_race() {
    let lock = leaked_lock();
    let (dir, store) = journaled_store("2-b", lock);
    let seen = Arc::new(std::sync::Mutex::new(BTreeMap::<PathBuf, bool>::new()));
    {
        let (store, seen) = (store.clone(), seen.clone());
        MID_FOLD.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                let mut s = seen.lock().unwrap();
                if s.contains_key(p) {
                    return;
                }
                s.insert(p.to_path_buf(), fold_temp(p).is_file());
                if *p == store.index_path() {
                    let _g = lock.lock().unwrap();
                    store.append_json(p, "e9e9e9e9", &json!("e9e9e9e9.xlsx")).unwrap();
                } else {
                    crate::spaces::note_changed(&store, "e9e9e9e9", "bob").unwrap();
                }
            }))
        });
    }
    let folded = store.fold_if_due_with(Duration::ZERO, lock);
    clear();
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2, "a line landed mid-fold in each file");
    assert!(seen.values().all(|t| *t), "each line landed after the fold's temp was flushed");
    assert_eq!(folded.unwrap(), 2, "the redone folds went through");
    for p in [store.index_path(), changed(&store)] {
        let m = read_back(&store, &p);
        assert!(m.contains_key("e0e0e0e0") && m.contains_key("e9e9e9e9"), "{}: no line lost", p.display());
        assert!(journals(&p).is_empty(), "{}: folded", p.display());
        assert!(!fold_temp(&p).exists(), "{}: no temp left behind", p.display());
    }
    assert_eq!(read_back(&store, &changed(&store))["e9e9e9e9"]["by"], "bob");
    let _ = fs::remove_dir_all(&dir);
}

/// (3) A fold overtaken on both tries is dropped for this round: nothing renamed, every line
/// still read from the journal, and the next tick folds it.
#[test]
fn a_fold_overtaken_twice_drops_the_round() {
    in_time(overtaken_twice);
}

fn overtaken_twice() {
    let lock = leaked_lock();
    let (dir, store) = new_store("2-c");
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_index().unwrap();
    let ix = store.index_path();
    {
        let _g = lock.lock().unwrap();
        store.append_json(&ix, "e0e0e0e0", &json!("b.xlsx")).unwrap();
    }
    let n = Arc::new(AtomicUsize::new(0));
    {
        let (store, n) = (store.clone(), n.clone());
        MID_FOLD.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                let i = n.fetch_add(1, SeqCst);
                assert!(fold_temp(p).is_file(), "the temp was flushed before the line");
                let _g = lock.lock().unwrap();
                store.append_json(p, &format!("f{i}f{i}f{i}f{i}"), &json!("x.xlsx")).unwrap();
            }))
        });
    }
    let folded = store.fold_if_due_with(Duration::ZERO, lock);
    clear();
    assert_eq!(n.load(SeqCst), 2, "tried twice");
    assert_eq!(folded.unwrap(), 0, "the round was dropped");
    assert!(!journals(&ix).is_empty() && !fold_temp(&ix).exists(), "journal kept, temp gone");
    let m = read_back(&store, &ix);
    assert!(["e0e0e0e0", "f0f0f0f0", "f1f1f1f1"].iter().all(|k| m.contains_key(*k)), "every line still read");
    assert_eq!(store.fold_if_due_with(Duration::ZERO, lock).unwrap(), 1, "the next tick folds");
    let m = read_back(&store, &ix);
    assert!(["e0e0e0e0", "f0f0f0f0", "f1f1f1f1"].iter().all(|k| m.contains_key(*k)), "every line in the file");
    assert!(journals(&ix).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// (4) Crash: the power goes after the fold's temp was flushed, before the locks. The next start
/// reads the old complete file and its journal (never the temp), the start-up fold writes it in.
#[test]
fn a_crash_before_the_rename_keeps_every_line() {
    let lock = leaked_lock();
    let (dir, store) = journaled_store("2-d", lock);
    MID_FOLD.with(|h| {
        *h.borrow_mut() = Some(Box::new(|p: &Path| {
            if p.ends_with("index.json") {
                panic!("crash point: after the fold's temp, before the locks")
            }
        }))
    });
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.fold_if_due_with(Duration::ZERO, lock)));
    clear();
    assert!(r.is_err(), "the crash point was reached");
    let ix = store.index_path();
    assert!(fold_temp(&ix).is_file(), "the fold's temp was on disk at the crash");
    // Make the leftover temp differ from what a fold writes: it must never be read.
    fs::write(fold_temp(&ix), b"{\"d0d0d0d0\": \"never.xlsx\"}").unwrap();
    for when in ["after the crash", "after the start-up fold"] {
        let m = read_back(&store, &ix);
        assert!(m.contains_key("e0e0e0e0"), "{when}: journal line kept");
        assert!(id_of_path(&m, "a.xlsx"), "{when}: the old file's id kept");
        assert!(!m.contains_key("d0d0d0d0"), "{when}: the temp is never read");
        store.fold_journals().unwrap();
    }
    let _ = fs::remove_dir_all(&dir);
}

fn id_of_path(m: &Map<String, Value>, p: &str) -> bool {
    m.values().any(|v| v == p)
}

/// (5) The rename fails (a crash right at it): the journals must still be there, since the file
/// holding their lines never landed. The temp goes, the error is returned, nothing is lost.
#[test]
fn a_failed_rename_keeps_the_journal() {
    let lock = leaked_lock();
    let (dir, store) = journaled_store("2-e", lock);
    FAIL_RENAME.with(|f| f.set(true));
    let r = store.fold_if_due_with(Duration::ZERO, lock);
    clear();
    assert!(r.is_err(), "the failed rename is reported");
    let ix = store.index_path();
    assert!(!journals(&ix).is_empty(), "the journal is kept");
    assert!(!fold_temp(&ix).exists(), "no temp left behind");
    let m = read_back(&store, &ix);
    assert!(m.contains_key("e0e0e0e0") && id_of_path(&m, "a.xlsx"), "no line lost");
    assert_eq!(store.fold_if_due_with(Duration::ZERO, lock).unwrap(), 2, "the next tick folds");
    assert!(read_back(&store, &ix).contains_key("e0e0e0e0"));
    let _ = fs::remove_dir_all(&dir);
}

/// (6) Crash after the rename, before the journals go: every line is in the new file, and the
/// journal is never replayed over it, not even over a value changed afterwards.
#[test]
fn a_crash_after_the_rename_reads_each_line_once() {
    let lock = leaked_lock();
    let (dir, store) = journaled_store("2-f", lock);
    let ix = store.index_path();
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(true));
    let r = store.fold_if_due_with(Duration::ZERO, lock);
    clear();
    r.unwrap();
    assert!(!journals(&ix).is_empty(), "the crash left the journal");
    assert!(!fold_temp(&ix).exists(), "the temp was renamed in");
    let mut m = read_back(&store, &ix);
    assert_eq!(m["e0e0e0e0"], "e0e0e0e0.xlsx", "the line is in the new file");
    // A change after the crash: the old journal line must not come back over it.
    m.insert("e0e0e0e0".into(), json!("moved/e0e0e0e0.xlsx"));
    {
        let _g = lock.lock().unwrap();
        store.save_json(&ix, &Value::Object(m)).unwrap();
    }
    for when in ["after the change", "after the start-up fold"] {
        assert_eq!(read_back(&store, &ix)["e0e0e0e0"], "moved/e0e0e0e0.xlsx", "{when}: the journal was not replayed again");
        store.fold_journals().unwrap();
    }
    let _ = fs::remove_dir_all(&dir);
}

/// (7) Two folds, one temp name: a second fold starts while the first holds its flushed temp.
/// It waits (one fold's temp at a time), so the temp the first renames is the one it flushed.
#[test]
fn a_second_fold_waits_for_the_first() {
    in_time(two_folds);
}

fn two_folds() {
    let lock = leaked_lock();
    let (dir, store) = journaled_store("2-g", lock);
    let same = Arc::new(std::sync::Mutex::new(None::<bool>));
    let second = Arc::new(std::sync::Mutex::new(None::<std::thread::JoinHandle<io::Result<usize>>>));
    {
        let (store, same, second) = (store.clone(), same.clone(), second.clone());
        MID_FOLD.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                let mut s = same.lock().unwrap();
                if s.is_some() {
                    return;
                }
                let before = fs::read(fold_temp(p)).unwrap();
                // A new line, so a second fold's temp would differ from the first's.
                {
                    let _g = lock.lock().unwrap();
                    store.append_json(p, "e8e8e8e8", &json!("e8e8e8e8.xlsx")).unwrap();
                }
                let other = store.clone();
                *second.lock().unwrap() = Some(std::thread::spawn(move || other.fold_if_due_with(Duration::ZERO, lock)));
                std::thread::sleep(Duration::from_millis(500));
                *s = Some(fs::read(fold_temp(p)).ok() == Some(before));
            }))
        });
    }
    let first = store.fold_if_due_with(Duration::ZERO, lock);
    clear();
    let second = second.lock().unwrap().take().expect("the second fold started").join().unwrap();
    assert_eq!(*same.lock().unwrap(), Some(true), "the first fold's temp was left alone");
    assert_eq!(first.unwrap(), 2, "the first fold folded both files");
    second.unwrap();
    for p in [store.index_path(), changed(&store)] {
        assert!(read_back(&store, &p).contains_key("e0e0e0e0"), "{}: no line lost", p.display());
        assert!(journals(&p).is_empty() && !fold_temp(&p).exists());
    }
    assert!([store.index_path(), changed(&store)].iter().any(|p| read_back(&store, p).contains_key("e8e8e8e8")), "the line added meanwhile was kept");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 344 S3 (carried from the #1205 review): a file written to all the time drops every
/// timer fold. After 3 dropped rounds in a row the next round folds it under the locks, the old
/// way, so its journal does not grow for ever; then the count starts again.
#[test]
fn a_fold_dropped_three_rounds_runs_under_the_lock_next() {
    in_time(dropped_three_rounds);
}

fn dropped_three_rounds() {
    let lock = leaked_lock();
    let (dir, store) = new_store("3-f");
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_index().unwrap();
    let ix = store.index_path();
    {
        let _g = lock.lock().unwrap();
        store.append_json(&ix, "e0e0e0e0", &json!("b.xlsx")).unwrap();
    }
    let n = Arc::new(AtomicUsize::new(0));
    {
        let (store, n) = (store.clone(), n.clone());
        MID_FOLD.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                let i = n.fetch_add(1, SeqCst);
                let _g = lock.lock().unwrap();
                store.append_json(p, &format!("{:08x}", 0xa000 + i), &json!("x.xlsx")).unwrap();
            }))
        });
    }
    for round in 0..3 {
        assert_eq!(store.fold_if_due_with(Duration::ZERO, lock).unwrap(), 0, "round {round} dropped");
    }
    assert_eq!(n.load(SeqCst), 6, "two tries per dropped round");
    let folded = store.fold_if_due_with(Duration::ZERO, lock);
    assert_eq!(folded.unwrap(), 1, "the fourth round folds under the lock");
    assert_eq!(n.load(SeqCst), 6, "no off-lock try in that round");
    assert!(journals(&ix).is_empty() && !fold_temp(&ix).exists(), "journal folded, no temp");
    let m = read_back(&store, &ix);
    assert!(m.contains_key("e0e0e0e0") && (0..6).all(|i| m.contains_key(&format!("{:08x}", 0xa000 + i))), "every line in the file");
    // The count starts again: the next busy round is tried off the lock first.
    {
        let _g = lock.lock().unwrap();
        store.append_json(&ix, "e1e1e1e1", &json!("c.xlsx")).unwrap();
    }
    assert_eq!(store.fold_if_due_with(Duration::ZERO, lock).unwrap(), 0, "dropped again, off the lock");
    clear();
    let _ = fs::remove_dir_all(&dir);
}
