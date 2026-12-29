//! Card 344 S1: the background walk's merge (`rewalk_merge`, every ~3 minutes) did every disk
//! check and the id-map write while holding the store lock: 1 to 4 s at 100k files, spikes up to
//! 113 s on a busy disk, and every request waited. Now the checks run WITHOUT the lock; under it
//! only "did any id write land meanwhile?" (`ids_gen`) is asked, and a merge that was overtaken
//! is planned again from scratch or dropped for this round: a stale merge is never applied.

use super::tests::{READ_DIR_FAILS, SLOW_WALK};
use super::*;
use crate::lockstat::TimedMutex;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

thread_local! {
    /// Runs on every [`Store::lstat`] in this test thread.
    static ON_STAT: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    /// Runs in [`Store::rewalk_unlocked`] after the merge is worked out, before the lock is taken
    /// to apply it (a user's request landing in that gap).
    pub(super) static MID_MERGE: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
}

pub(super) fn on_stat() {
    ON_STAT.with(|h| {
        if let Some(f) = h.borrow().as_ref() {
            f()
        }
    });
}

pub(super) fn mid_merge() {
    // Taken out while it runs: the hook itself may stat files (its own request).
    let hook = MID_MERGE.with(|h| h.borrow_mut().take());
    if let Some(mut f) = hook {
        f();
        MID_MERGE.with(|h| *h.borrow_mut() = Some(f));
    }
}

pub(super) fn clear_hooks() {
    ON_STAT.with(|h| *h.borrow_mut() = None);
    MID_MERGE.with(|h| *h.borrow_mut() = None);
}

/// Runs `body` with `hook` before each [`Store::lstat`] of this test thread.
pub(super) fn with_on_stat<T>(hook: impl Fn() + 'static, body: impl FnOnce() -> T) -> T {
    ON_STAT.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
    let out = body();
    clear_hooks();
    out
}

pub(super) fn id_of(ix: &Index, p: &str) -> Option<String> {
    ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone())
}

pub(super) fn new_store(tag: &str) -> (PathBuf, Arc<Store>) {
    let dir = crate::testapp::temp_folder(&format!("starsheets-344{tag}"));
    fs::create_dir_all(&dir).unwrap();
    (dir.clone(), Arc::new(Store { root: dir, keep: 3, spaces: false }))
}

/// Runs a race test on its own thread and fails it (instead of hanging the run) if it has not
/// finished in 60 s: a lock taken twice would otherwise wait forever (review r1 SHOULD).
pub(super) fn in_time(body: fn()) {
    let (tx, rx) = std::sync::mpsc::channel();
    let t = std::thread::spawn(move || {
        body();
        let _ = tx.send(());
    });
    match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(()) => t.join().unwrap(),
        // The body panicked (its assertion is the failure): pass it on.
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::panic::resume_unwind(t.join().unwrap_err()),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("race test did not finish in 60 s (a lock taken twice?)"),
    }
}

pub(super) fn leaked_lock() -> &'static TimedMutex {
    Box::leak(Box::new(TimedMutex::new()))
}

/// A move of file `id` into `folder`, as a user's request does it (under the store lock).
pub(super) fn user_move(store: &Store, lock: &TimedMutex, id: &str, folder: &str) {
    let _g = lock.lock().unwrap();
    let q: HashMap<String, String> = [("folder".to_string(), folder.to_string())].into();
    let p = ["files".to_string(), id.to_string(), "move".to_string()];
    assert!(store.route_said("POST", &p, &q, None, b"").is_ok(), "the move to {folder} works");
}

/// (1) Fail-first: no disk check (`lstat`) of the merge runs while the store lock is held. On
/// main every difference was checked again under the lock (300 here; 100k files on a NAS took
/// seconds). The merge still does its job: 300 hand-added files get ids, a hand-deleted one drops.
#[test]
fn no_disk_check_of_the_merge_runs_under_the_store_lock() {
    let (dir, store) = new_store("a");
    fs::create_dir_all(dir.join("Keep")).unwrap();
    fs::write(dir.join("Keep/k.xlsx"), b"k").unwrap();
    fs::write(dir.join("Keep/gone.xlsx"), b"g").unwrap();
    let ix = store.synced_index().unwrap();
    let (k, gone) = (id_of(&ix, "Keep/k.xlsx").unwrap(), id_of(&ix, "Keep/gone.xlsx").unwrap());
    fs::create_dir_all(dir.join("New")).unwrap();
    for i in 0..300 {
        fs::write(dir.join(format!("New/n{i}.xlsx")), b"n").unwrap();
    }
    fs::remove_file(dir.join("Keep/gone.xlsx")).unwrap();
    let lock = leaked_lock();
    let (all, under) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    {
        let (all, under) = (all.clone(), under.clone());
        ON_STAT.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                all.fetch_add(1, SeqCst);
                if lock.is_held() {
                    under.fetch_add(1, SeqCst);
                }
            }))
        });
    }
    let changed = store.rewalk_unlocked(lock);
    clear_hooks();
    assert!(changed.unwrap(), "the merge changed the ids");
    // Meter self-check: the checks really ran (the walk's own plus one per difference).
    assert!(all.load(SeqCst) > 300, "stats counted: {}", all.load(SeqCst));
    assert_eq!(under.load(SeqCst), 0, "disk checks made while holding the store lock");
    let ix = store.load_index();
    assert_eq!(ix.get(&k).map(String::as_str), Some("Keep/k.xlsx"), "kept file keeps its id");
    assert!(!ix.contains_key(&gone), "hand-deleted file's id dropped");
    assert_eq!((0..300).filter(|i| id_of(&ix, &format!("New/n{i}.xlsx")).is_some()).count(), 300, "every hand-added file has an id");
    let _ = fs::remove_dir_all(&dir);
}

/// (2) Lockstat (the real lock meter): a large walk whose 1,000 differences each take a slow
/// check (1 ms, a busy NAS) holds the store lock under 100 ms in total. On main the checks ran
/// under the lock: at least 1,000 ms. The 1,000 files were added by hand and taken away again
/// while the walk ran, so the merge finds nothing to apply (no write, no fsync, which a busy box
/// could slow down for reasons that have nothing to do with this card).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_large_walk_holds_the_store_lock_under_100_ms() {
    let (dir, store) = new_store("b");
    fs::write(dir.join("keep.xlsx"), b"k").unwrap();
    store.synced_index().unwrap();
    fs::create_dir_all(dir.join("Burst")).unwrap();
    for i in 0..1000 {
        fs::write(dir.join(format!("Burst/b{i}.xlsx")), b"b").unwrap();
    }
    let lock = leaked_lock();
    let stats = Arc::new(AtomicUsize::new(0));
    SLOW_WALK.lock().unwrap().push((dir.clone(), Duration::from_millis(600)));
    let remover = {
        let dir = dir.clone();
        std::thread::spawn(move || {
            while SLOW_WALK.lock().unwrap().iter().any(|(r, _)| r == &dir) {
                std::thread::sleep(Duration::from_millis(5));
            }
            fs::remove_dir_all(dir.join("Burst")).unwrap();
        })
    };
    let (changed, acc) = {
        let (store, stats) = (store.clone(), stats.clone());
        crate::lockstat::scope(async move {
            crate::lockstat::spawn_blocking(move || {
                ON_STAT.with(|h| {
                    *h.borrow_mut() = Some(Box::new(move || {
                        stats.fetch_add(1, SeqCst);
                        std::thread::sleep(Duration::from_millis(1));
                    }))
                });
                let r = store.rewalk_unlocked(lock);
                clear_hooks();
                r
            })
            .await
            .unwrap()
        })
        .await
    };
    remover.join().unwrap();
    eprintln!("card344 s1: lock held {} ms over {} takes, {} stats", acc.hold_ms(), acc.takes(), stats.load(SeqCst));
    assert!(!changed.unwrap(), "nothing to apply: the burst was gone again");
    assert!(stats.load(SeqCst) >= 2000, "meter self-check: walk + recheck stats ran ({})", stats.load(SeqCst));
    assert!(acc.takes() >= 1, "meter self-check: the lock was taken through the meter");
    assert!(acc.hold_ms() < 100, "store lock held {} ms in total", acc.hold_ms());
    let ix = store.load_index();
    assert!(!ix.values().any(|p| p.starts_with("Burst/")), "no id for a file that is gone");
    assert!(id_of(&ix, "keep.xlsx").is_some());
    let _ = fs::remove_dir_all(&dir);
}

/// (3) Race: a user's move lands after the merge was worked out and before it is applied. The
/// merge was planned from the id map BEFORE the move, so applying it would put the id back at
/// the old place (the move lost). It is thrown away and planned again: the move stands, the old
/// place gets no new id, and the hand-added file still gets its id in this same round.
#[test]
fn a_user_move_during_the_merge_survives() {
    in_time(user_move_race);
}

fn user_move_race() {
    let (dir, store) = new_store("c");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_folders().unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    let calls = Arc::new(AtomicUsize::new(0));
    {
        let (store, a, calls) = (store.clone(), a.clone(), calls.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                if calls.fetch_add(1, SeqCst) == 0 {
                    user_move(&store, lock, &a, "Dest");
                }
            }))
        });
    }
    let changed = store.rewalk_unlocked(lock);
    clear_hooks();
    assert!(calls.load(SeqCst) >= 1, "the move landed mid-merge");
    assert!(changed.unwrap(), "the redone merge applied the new file");
    let ix = store.load_index();
    assert_eq!(ix.get(&a).map(String::as_str), Some("Dest/a.xlsx"), "the user's move survived");
    assert_eq!(id_of(&ix, "a.xlsx"), None, "no id at the old place");
    assert!(id_of(&ix, "new.xlsx").is_some(), "hand-added file got its id");
    assert!(dir.join("Dest/a.xlsx").is_file());
    let _ = fs::remove_dir_all(&dir);
}

/// (4) Overtaken every time: the round is dropped (nothing of it applied, `Ok(false)`), every
/// user write stands, and the next round, left alone, does the work.
#[test]
fn a_merge_overtaken_on_every_try_is_dropped_for_this_round() {
    in_time(overtaken_every_try);
}

fn overtaken_every_try() {
    let (dir, store) = new_store("d");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::create_dir_all(dir.join("B")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_folders().unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    let calls = Arc::new(AtomicUsize::new(0));
    {
        let (store, a, calls) = (store.clone(), a.clone(), calls.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                let n = calls.fetch_add(1, SeqCst);
                user_move(&store, lock, &a, if n.is_multiple_of(2) { "Dest" } else { "B" });
            }))
        });
    }
    let changed = store.rewalk_unlocked(lock);
    let n = calls.load(SeqCst);
    MID_MERGE.with(|h| *h.borrow_mut() = None);
    assert!(n >= 2, "tried more than once ({n})");
    assert!(!changed.unwrap(), "the round was dropped");
    let ix = store.load_index();
    let last = if (n - 1).is_multiple_of(2) { "Dest/a.xlsx" } else { "B/a.xlsx" };
    assert_eq!(ix.get(&a).map(String::as_str), Some(last), "the last user move stands");
    assert_eq!(id_of(&ix, "new.xlsx"), None, "nothing of the dropped round was applied");
    // Next round, nobody writing: it applies.
    assert!(store.rewalk_unlocked(lock).unwrap());
    let ix = store.load_index();
    assert!(id_of(&ix, "new.xlsx").is_some(), "next round gives the new file its id");
    assert_eq!(ix.get(&a).map(String::as_str), Some(last));
    let _ = fs::remove_dir_all(&dir);
}

/// (5) Card 177 rules through the new path: a folder the NAS cannot list keeps its files' ids,
/// and after such a partial walk nothing drops (not even a file deleted by hand elsewhere).
#[test]
fn a_partial_walk_drops_no_id_on_the_unlocked_path() {
    let (dir, store) = new_store("e");
    fs::create_dir_all(dir.join("Work")).unwrap();
    fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
    fs::write(dir.join("b.xlsx"), b"b").unwrap();
    let ix = store.synced_index().unwrap();
    let (a, b) = (id_of(&ix, "Work/a.xlsx").unwrap(), id_of(&ix, "b.xlsx").unwrap());
    fs::remove_file(dir.join("b.xlsx")).unwrap();
    let lock = leaked_lock();
    READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
    let r = store.rewalk_unlocked(lock);
    READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    assert!(r.is_ok());
    let ix = store.load_index();
    assert_eq!(ix.get(&a).map(String::as_str), Some("Work/a.xlsx"), "id kept after a read error");
    assert!(ix.contains_key(&b), "a partial walk drops nothing");
    // Positive control: a full walk does drop the deleted file.
    assert!(store.rewalk_unlocked(lock).unwrap());
    assert!(!store.load_index().contains_key(&b), "full walk drops the deleted file");
    assert!(store.load_index().contains_key(&a));
    let _ = fs::remove_dir_all(&dir);
}

/// (6) Review r1 MUST: an account removal (`spaces::retire`) lands mid-merge. It moves the
/// person's folder and rewrites the id maps straight through `save_json` (`save_rewritten`),
/// which never moved the count: the stale merge was applied and the person's ids went back to
/// the old place (versions, shares and comments lost). Every id-map write now moves the count.
/// A file added and taken away again by hand gives the merge something to save, while the
/// removal's own `synced_index` finds nothing new (so only `save_rewritten` writes the ids).
#[test]
fn an_account_removal_during_the_merge_keeps_every_id() {
    in_time(retire_race);
}

fn retire_race() {
    let dir = crate::testapp::temp_folder("starsheets-344f");
    fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store { root: dir.clone(), keep: 3, spaces: true });
    crate::auth::add(&store, "boss", "Boss", "bosspassword").unwrap();
    crate::auth::add(&store, "ann", "Ann", "annpassword").unwrap();
    crate::spaces::migrate(&store).unwrap();
    fs::create_dir_all(dir.join("ann/Team")).unwrap();
    fs::write(dir.join("ann/Team/Plan.xlsx"), b"p").unwrap();
    fs::create_dir_all(dir.join("boss")).unwrap();
    store.synced_folders().unwrap();
    let plan = id_of(&store.synced_index().unwrap(), "ann/Team/Plan.xlsx").unwrap();
    let team = id_of(&store.synced_folders().unwrap(), "ann/Team").unwrap();
    fs::write(dir.join("boss/blip.xlsx"), b"b").unwrap();
    let lock = leaked_lock();
    let calls = Arc::new(AtomicUsize::new(0));
    {
        let (store, calls, dir) = (store.clone(), calls.clone(), dir.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                if calls.fetch_add(1, SeqCst) == 0 {
                    fs::remove_file(dir.join("boss/blip.xlsx")).unwrap();
                    let _g = lock.lock().unwrap();
                    crate::auth::remove(&store, "ann").unwrap();
                    assert_eq!(crate::spaces::retire(&store, "ann").unwrap().as_deref(), Some("boss/Removed – ann"));
                }
            }))
        });
    }
    let r = store.rewalk_unlocked(lock);
    clear_hooks();
    assert!(r.is_ok(), "{r:?}");
    assert!(calls.load(SeqCst) >= 1, "the removal landed mid-merge");
    let moved = "boss/Removed – ann/Team/Plan.xlsx";
    assert!(dir.join(moved).is_file(), "positive control: the removal moved the file");
    let ix = store.load_index();
    assert_eq!(ix.get(&plan).map(String::as_str), Some(moved), "the file keeps its id at its new place");
    assert_eq!(id_of(&ix, "ann/Team/Plan.xlsx"), None, "no id left at the old place");
    assert_eq!(store.load_folders().get(&team).map(String::as_str), Some("boss/Removed – ann/Team"), "the folder keeps its id");
    let _ = fs::remove_dir_all(&dir);
}

/// (7) Review r1 SHOULD: ids written all the time drop round after round; after
/// REWALK_MAX_DROPS dropped rounds the next one runs under the lock and applies.
#[test]
fn after_three_dropped_rounds_the_next_one_merges_under_the_lock() {
    in_time(three_drops);
}

fn three_drops() {
    let (dir, store) = new_store("g");
    fs::create_dir_all(dir.join("Dest")).unwrap();
    fs::create_dir_all(dir.join("B")).unwrap();
    fs::write(dir.join("a.xlsx"), b"a").unwrap();
    store.synced_folders().unwrap();
    let a = id_of(&store.synced_index().unwrap(), "a.xlsx").unwrap();
    fs::write(dir.join("new.xlsx"), b"n").unwrap();
    let lock = leaked_lock();
    let calls = Arc::new(AtomicUsize::new(0));
    {
        let (store, a, calls) = (store.clone(), a.clone(), calls.clone());
        MID_MERGE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                let n = calls.fetch_add(1, SeqCst);
                user_move(&store, lock, &a, if n.is_multiple_of(2) { "Dest" } else { "B" });
            }))
        });
    }
    for round in 1..=REWALK_MAX_DROPS {
        assert!(!store.rewalk_unlocked(lock).unwrap(), "round {round} dropped");
        assert_eq!(id_of(&store.load_index(), "new.xlsx"), None);
    }
    let before = calls.load(SeqCst);
    assert!(store.rewalk_unlocked(lock).unwrap(), "the round after the drops applies");
    clear_hooks();
    assert_eq!(calls.load(SeqCst), before, "that round ran under the lock (no write could land)");
    let ix = store.load_index();
    assert!(id_of(&ix, "new.xlsx").is_some(), "the new file got its id");
    assert_eq!(ix.get(&a).map(String::as_str), Some("B/a.xlsx"), "the last user move stands (6 moves, last to B)");
    let _ = fs::remove_dir_all(&dir);
}
