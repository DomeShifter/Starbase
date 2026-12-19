//! Card 381 slice A: the hourly Bin clean-up wrote its status file (bin-purge.json) and finished
//! shared-drive deletes (listing the tombstones, checking each drive folder, listing the Activity
//! feeds) while holding the store lock. On a slow NAS (18 Dec 16:08) those holds lasted 6.7 s and
//! 11.4 s and froze every screen. Now the status file has its own lock, and the drive check runs
//! without the store lock; only when a drive is really gone is the lock taken, each id checked
//! again (a drive back meanwhile keeps everything), and the records dropped.

use super::index_unlocked_tests::ON_SYNC;
use super::*;
use crate::lockstat::TimedMutex;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

type DiskHook = Box<dyn FnMut(&str) -> bool>;

thread_local! {
    /// Runs at each disk step of the drive check in this thread ("tombstones", "feeds",
    /// "stat <id>", "listed"); true at a "stat <id>" = that drive folder can't be read.
    static DISK: RefCell<Option<DiskHook>> = const { RefCell::new(None) };
}

/// A disk step of the drive check (see [`DISK`]).
pub(crate) fn disk(at: &str) -> bool {
    let hook = DISK.with(|h| h.borrow_mut().take());
    match hook {
        Some(mut f) => {
            let r = f(at);
            DISK.with(|h| *h.borrow_mut() = Some(f));
            r
        }
        None => false,
    }
}

fn set_disk(f: impl FnMut(&str) -> bool + 'static) {
    DISK.with(|h| *h.borrow_mut() = Some(Box::new(f)));
}

fn clear() {
    DISK.with(|h| *h.borrow_mut() = None);
    ON_SYNC.with(|h| *h.borrow_mut() = None);
}

/// A store with spaces whose clean-up has run once an hour before `t` (first run: time noted).
fn fresh(tag: &str, t: i64) -> (PathBuf, Store, &'static TimedMutex) {
    let dir = crate::testapp::temp_folder(&format!("starsheets-381a{tag}"));
    fs::create_dir_all(&dir).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let lock: &'static TimedMutex = Box::leak(Box::new(TimedMutex::new()));
    assert!(store.purge_bins_with(t - 3600, lock).first);
    (dir, store, lock)
}

/// Drive `id` deleted at `t`: its tombstone, no `+<id>` folder, a Bin record and an Activity feed
/// left behind (as a crash between the rename and the tidy leaves them).
fn deleted_drive(store: &Store, id: &str, t: i64) {
    fs::create_dir_all(store.root.join(format!("{}{id}-{t}", crate::drives::DELETED_PREFIX))).unwrap();
    let path = store.bin_index_path();
    let mut bins = store.load_json(&path);
    bins.insert(format!("+{id}/Gone.txt"), json!({"original": format!("+{id}/Gone.txt"), "deleted": t}));
    store.save_json(&path, &Value::Object(bins)).unwrap();
    crate::drive_activity::note_at(store, id, t * 1000, json!({"by": "ann", "kind": "left"}));
}

fn records(store: &Store) -> Map<String, Value> {
    snap::forget(&store.bin_index_path());
    store.try_load_json(&store.bin_index_path()).expect("bin.json reads")
}

fn has_records(store: &Store, id: &str) -> bool {
    records(store).keys().any(|k| k.starts_with(&format!("+{id}/")))
}

fn feed(store: &Store, id: &str) -> bool {
    let p = store.meta().join("drive-activity").join(format!("{id}.jsonl"));
    match fs::symlink_metadata(&p) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => panic!("can't read {}: {e}", p.display()),
    }
}

/// (1) Lock meter with a slow NAS: every disk step of the status write and of the drive check
/// takes 150 ms here; none of them may run while the store lock is held (on main all of them did).
#[test]
fn the_status_write_and_the_drive_check_run_outside_the_store_lock() {
    let t = now() as i64;
    let (dir, store, lock) = fresh("-lock", t);
    // A tombstone whose drive folder is still there and a feed of a drive that is there: both
    // are listed and checked, nothing is gone, so the store lock is never needed for them.
    fs::create_dir_all(dir.join("+abc111")).unwrap();
    fs::create_dir_all(dir.join(format!("{}abc111-{t}", crate::drives::DELETED_PREFIX))).unwrap();
    fs::create_dir_all(dir.join("+abc222")).unwrap();
    crate::drive_activity::note_at(&store, "abc222", t * 1000, json!({"by": "ann", "kind": "left"}));
    let slow = std::time::Duration::from_millis(150);
    let (all, under, steps) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    {
        let (all, under) = (all.clone(), under.clone());
        let status = beside(&store.meta().join("bin-purge.json"), ".tmp");
        ON_SYNC.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                if p == status {
                    all.fetch_add(1, SeqCst);
                    if lock.is_held() {
                        under.fetch_add(1, SeqCst);
                    }
                    std::thread::sleep(slow);
                }
            }))
        });
    }
    {
        let (steps, under) = (steps.clone(), under.clone());
        set_disk(move |_at| {
            steps.fetch_add(1, SeqCst);
            if lock.is_held() {
                under.fetch_add(1, SeqCst);
            }
            std::thread::sleep(slow);
            false
        });
    }
    let started = std::time::Instant::now();
    let run = store.purge_bins_with(t, lock);
    let took = started.elapsed();
    clear();
    assert!(!run.paused && !run.first, "{run:?}");
    // Meter self-check: the status file was flushed once and the drive check's steps were seen
    // (the tombstone list, the drive folder's check, the feed list), and the run did wait on them.
    assert_eq!(all.load(SeqCst), 1, "status flushes counted");
    assert!(steps.load(SeqCst) >= 3, "drive check steps counted: {}", steps.load(SeqCst));
    assert!(took >= slow * 4, "the slow steps ran ({took:?})");
    assert_eq!(under.load(SeqCst), 0, "slow disk steps run while holding the store lock");
    assert!(dir.join("+abc111").is_dir() && feed(&store, "abc222"), "nothing of a drive that is there goes");
    let _ = fs::remove_dir_all(&dir);
}

/// (2) Race: a drive comes back (its folder is there again) after the unlocked check found it
/// gone, before the lock is taken. The check under the lock sees it: its Bin records and its
/// Activity stay. The other deleted drive (still gone) is tidied in the same run (control).
#[test]
fn a_drive_back_between_the_check_and_the_lock_keeps_its_records() {
    let t = now() as i64;
    let (dir, store, lock) = fresh("-race", t);
    deleted_drive(&store, "abc333", t);
    deleted_drive(&store, "abc444", t);
    // Two Activity feeds with neither a drive nor a tombstone: abc999's drive appears meanwhile
    // (its feed stays), abc998's does not (control: its feed goes).
    for id in ["abc998", "abc999"] {
        crate::drive_activity::note_at(&store, id, t * 1000, json!({"by": "ann", "kind": "left"}));
    }
    let stone = dir.join(format!("{}abc333-{t}", crate::drives::DELETED_PREFIX));
    let (back, new) = (dir.join("+abc333"), dir.join("+abc999"));
    let fired = Arc::new(AtomicUsize::new(0));
    {
        let fired = fired.clone();
        set_disk(move |at| {
            if at == "listed" && fired.fetch_add(1, SeqCst) == 0 {
                fs::rename(&stone, &back).unwrap();
                fs::create_dir_all(&new).unwrap();
            }
            false
        });
    }
    let run = store.purge_bins_with(t, lock);
    clear();
    assert!(!run.paused, "{run:?}");
    assert_eq!(fired.load(SeqCst), 1, "the drive came back between the check and the lock");
    assert!(!has_records(&store, "abc444") && !feed(&store, "abc444"), "control: the gone drive is tidied");
    assert!(has_records(&store, "abc333"), "the drive that came back lost its Bin records");
    assert!(feed(&store, "abc333"), "the drive that came back lost its Activity");
    assert!(!feed(&store, "abc998"), "control: an orphan feed goes");
    assert!(feed(&store, "abc999"), "a feed whose drive appeared meanwhile was removed");
    let _ = fs::remove_dir_all(&dir);
}

/// (3) A drive folder that can't be read (NAS hiccup) is not "gone": nothing of it is dropped.
/// The same run drops a plainly gone one (control).
#[test]
fn an_unreadable_drive_folder_keeps_its_records() {
    let t = now() as i64;
    let (dir, store, lock) = fresh("-unread", t);
    deleted_drive(&store, "abc555", t);
    deleted_drive(&store, "abc666", t);
    set_disk(|at| at == "stat abc555");
    let run = store.purge_bins_with(t, lock);
    clear();
    assert!(!run.paused, "{run:?}");
    assert!(!has_records(&store, "abc666") && !feed(&store, "abc666"), "control: the gone drive is tidied");
    assert!(has_records(&store, "abc555") && feed(&store, "abc555"), "an unreadable drive folder counted as gone");
    let _ = fs::remove_dir_all(&dir);
}

/// (4) The status file can't be saved: the run stays paused and deletes nothing (without a saved
/// time the clock guard can't work next run). Once it saves again, the run goes on (control).
#[test]
fn a_failed_status_save_keeps_the_clean_up_paused() {
    let t = now() as i64;
    let (dir, store, lock) = fresh("-save", t);
    deleted_drive(&store, "abc777", t);
    let blocker = beside(&store.meta().join("bin-purge.json"), ".tmp");
    fs::create_dir_all(&blocker).unwrap();
    let run = store.purge_bins_with(t, lock);
    assert!(run.paused, "{run:?}");
    assert!(run.failed.iter().any(|(w, _)| w == "bin-purge.json"), "{run:?}");
    assert!(has_records(&store, "abc777"), "a paused run tidied the drive's records");
    fs::remove_dir(&blocker).unwrap();
    let run = store.purge_bins_with(t + 60, lock);
    assert!(!run.paused, "{run:?}");
    assert!(!has_records(&store, "abc777"), "control: the next run tidies it");
    let _ = fs::remove_dir_all(&dir);
}

/// (5) The status file can't be read (here: a folder in its place): the run is paused, never
/// taken for a first run, and nothing is tidied.
#[test]
fn an_unreadable_status_file_pauses_the_clean_up() {
    let t = now() as i64;
    let (dir, store, lock) = fresh("-read", t);
    deleted_drive(&store, "abc888", t);
    let status = store.meta().join("bin-purge.json");
    fs::remove_file(&status).unwrap();
    fs::create_dir_all(&status).unwrap();
    let run = store.purge_bins_with(t, lock);
    assert!(run.paused && !run.first, "{run:?}");
    assert!(has_records(&store, "abc888"), "an unreadable status file let the run tidy");
    assert!(status.is_dir(), "the unreadable status file was written over");
    let _ = fs::remove_dir_all(&dir);
}

/// Runs the drive check while another thread holds the store lock; true = it finished within
/// 2 s, so it never needed the lock. Afterwards the lock is released and the check let finish.
fn ran_without_the_lock(store: &Arc<Store>, lock: &'static TimedMutex) -> bool {
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _g = lock.lock().unwrap();
        held_tx.send(()).unwrap();
        let _ = go_rx.recv();
    });
    held_rx.recv().unwrap();
    assert!(lock.is_held(), "meter: the other thread holds the store lock");
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let s = store.clone();
    let check = std::thread::spawn(move || {
        crate::drives::finish_deletes_with(&s, lock);
        let _ = done_tx.send(());
    });
    let free = done_rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok();
    go_tx.send(()).unwrap();
    holder.join().unwrap();
    check.join().unwrap();
    free
}

/// (6) Data review r1 (#1254): a deleted drive stays a tombstone for 30 days. Once its records
/// and feed are tidied, the hourly check must not take the store lock at all. Control: a
/// deleted drive with records left does wait for the lock (and is tidied once it gets it).
#[test]
fn a_tidied_deleted_drive_never_takes_the_store_lock() {
    let t = now() as i64;
    let (dir, store, lock) = fresh("-tidied", t);
    let store = Arc::new(store);
    deleted_drive(&store, "abcaa1", t);
    assert!(!ran_without_the_lock(&store, lock), "control: records left = the check needs the lock");
    assert!(!has_records(&store, "abcaa1") && !feed(&store, "abcaa1"), "control: tidied once it got the lock");
    assert!(dir.join(format!("{}abcaa1-{t}", crate::drives::DELETED_PREFIX)).is_dir(), "the tombstone stays (30 days)");
    assert!(ran_without_the_lock(&store, lock), "an already tidied drive took the store lock");
    let _ = fs::remove_dir_all(&dir);
}
