//! Card 344 slice 3: the hourly Bin clean-up (`purge_bins`) read, tidied and wrote the Bin
//! records (bin.json) and deleted old version folders while holding the store lock. Now the
//! read, the plan and the flush of the new bin.json run WITHOUT it; under it only "did anything
//! write bin.json since my read?" (its write count), the item renames to tombstones and the
//! rename of the flushed temp. Crash-safety table: PR notes.

use super::index_unlocked_tests::ON_SYNC;
use super::rewalk_unlocked_tests::{in_time, leaked_lock};
use super::*;
use crate::lockstat::TimedMutex;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

const DAY: i64 = 86400;

type PointHook = Box<dyn FnMut(&str) -> bool>;

thread_local! {
    /// Runs at each named step of a clean-up batch in this thread; true = "crash" there (the
    /// run stops at once, as a power cut would leave things).
    static POINT: RefCell<Option<PointHook>> = const { RefCell::new(None) };
}

/// A named step of the clean-up ("planned": the plan flushed, no lock yet; "renamed": the items
/// are tombstones, bin.json not yet written; "written": bin.json written, nothing deleted yet).
pub(super) fn point(at: &str) -> bool {
    let hook = POINT.with(|h| h.borrow_mut().take());
    match hook {
        Some(mut f) => {
            let crash = f(at);
            POINT.with(|h| *h.borrow_mut() = Some(f));
            crash
        }
        None => false,
    }
}

fn set_point(f: impl FnMut(&str) -> bool + 'static) {
    POINT.with(|h| *h.borrow_mut() = Some(Box::new(f)));
}

fn clear() {
    POINT.with(|h| *h.borrow_mut() = None);
    ON_SYNC.with(|h| *h.borrow_mut() = None);
}

/// A store with spaces and ann's files `names` already in her Bin, each binned `days` ago.
fn binned(tag: &str, items: &[(&str, i64)], t: i64) -> (PathBuf, Arc<Store>) {
    let dir = std::env::temp_dir().join(format!("starsheets-344s3{tag}-{}", random_hex(6)));
    fs::create_dir_all(dir.join("ann")).unwrap();
    let store = Arc::new(Store { root: dir.clone(), keep: 3, spaces: true });
    for (n, _) in items {
        fs::write(dir.join("ann").join(n), format!("{n} bytes")).unwrap();
        store.to_bin(&format!("ann/{n}"), &mut store.synced_index().unwrap()).unwrap();
    }
    let mut bins = store.load_json(&store.bin_index_path());
    for (n, days) in items {
        bins[&format!("ann/{n}")]["deleted"] = json!(t - days * DAY);
    }
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    // The job has run an hour before (its first run ever only notes the time).
    assert!(store.purge_bins(t - 3600).first);
    (dir, store)
}

fn records(store: &Store) -> Map<String, Value> {
    snap::forget(&store.bin_index_path());
    store.load_json(&store.bin_index_path())
}

fn in_bin(dir: &Path, name: &str) -> bool {
    dir.join("ann/.bin").join(name).exists()
}

fn tombstones(dir: &Path) -> usize {
    fs::read_dir(dir.join("ann/.bin")).map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".purging-")).count()).unwrap_or(0)
}

fn purge_temp(store: &Store) -> PathBuf {
    beside(&store.bin_index_path(), ".purge")
}

/// The names ann's Bin page offers (each one can be put back).
fn bin_page(store: &Store) -> Vec<String> {
    let q: HashMap<String, String> = [("space".to_string(), "ann".to_string()), ("who".to_string(), "ann".to_string())].into();
    match store.route("GET", &["bin".to_string()], &q, None, b"") {
        Ok(Reply::Json(Value::Array(rows), 200)) => rows.iter().filter_map(|r| r["name"].as_str().map(str::to_string)).collect(),
        other => panic!("the Bin page answered {:?}", other.map(|r| matches!(r, Reply::Json(..)))),
    }
}

/// ann puts `name` back from her Bin, as her request does (under the store lock).
fn put_back(store: &Store, lock: &TimedMutex, name: &str) {
    let _g = lock.lock().unwrap();
    let q: HashMap<String, String> = [("space", "ann"), ("name", name), ("who", "ann")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert!(store.route("POST", &["bin".to_string(), "restore".to_string()], &q, None, b"").is_ok(), "{name} put back");
}

/// ann bins `name` from her folder, as her request does (under the store lock).
fn bin_now(store: &Store, lock: &TimedMutex, name: &str) {
    let _g = lock.lock().unwrap();
    store.to_bin(&format!("ann/{name}"), &mut store.synced_index().unwrap()).unwrap();
}

/// (1) Lock meter: the new bin.json is written and flushed to disk while the store lock is NOT
/// held. On main it was written and flushed under it.
#[test]
fn the_clean_up_writes_the_bin_records_outside_the_store_lock() {
    let t = now() as i64;
    let (dir, store) = binned("-a", &[("old.txt", 40), ("young.txt", 3)], t);
    let lock = leaked_lock();
    let (all, under) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    {
        let (all, under) = (all.clone(), under.clone());
        let data = [beside(&store.bin_index_path(), ".tmp"), purge_temp(&store)];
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
    let run = store.purge_bins_with(t, lock);
    clear();
    assert_eq!(run.purged, vec!["ann/old.txt".to_string()], "{run:?}");
    // Meter self-check: the bin records were flushed (once), and counted.
    assert_eq!(all.load(SeqCst), 1, "bin.json flushes counted");
    assert_eq!(under.load(SeqCst), 0, "bin.json flushed while holding the store lock");
    let bins = records(&store);
    assert!(!bins.contains_key("ann/old.txt") && bins.contains_key("ann/young.txt"));
    assert!(!in_bin(&dir, "old.txt") && in_bin(&dir, "young.txt"));
    assert!(!purge_temp(&store).exists(), "no temp left behind");
    let _ = fs::remove_dir_all(&dir);
}

/// (2) Race: ann puts an expired item back and bins a new one AFTER the clean-up read and
/// planned bin.json, before its locked step. Writing that plan would bring back the put-back
/// item's record and drop the new item's record (its date and original place). The write count
/// moved, so the plan is dropped and made again: both survive, and the other old item still goes.
#[test]
fn a_bin_or_put_back_during_the_plan_survives() {
    in_time(bin_race);
}

fn bin_race() {
    let t = now() as i64;
    let (dir, store) = binned("-b", &[("old.txt", 40), ("back.txt", 40)], t);
    fs::write(dir.join("ann/fresh.txt"), b"fresh").unwrap();
    let lock = leaked_lock();
    let n = Arc::new(AtomicUsize::new(0));
    {
        let (store, n) = (store.clone(), n.clone());
        set_point(move |at| {
            if at == "planned" && n.fetch_add(1, SeqCst) == 0 {
                put_back(&store, lock, "back.txt");
                bin_now(&store, lock, "fresh.txt");
            }
            false
        });
    }
    let run = store.purge_bins_with(t, lock);
    clear();
    assert!(n.load(SeqCst) >= 1, "the requests ran in the gap");
    assert_eq!(run.purged, vec!["ann/old.txt".to_string()], "{run:?}");
    assert_eq!(fs::read(dir.join("ann/back.txt")).unwrap(), b"back.txt bytes", "the put-back item is in place");
    let bins = records(&store);
    assert!(!bins.contains_key("ann/back.txt"), "no record comes back for the put-back item: {bins:?}");
    let fresh = bins.get("ann/fresh.txt").expect("the new item's record survives");
    assert!(fresh["deleted"].as_i64().is_some_and(|d| d > t - DAY), "dated when binned: {fresh}");
    assert!(fresh.get("first_seen").is_none(), "its own record, not a re-made one: {fresh}");
    assert!(in_bin(&dir, "fresh.txt") && !in_bin(&dir, "old.txt"));
    assert!(!purge_temp(&store).exists(), "no temp left behind");
    let _ = fs::remove_dir_all(&dir);
}

/// (3) A plan overtaken on both tries: nothing is deleted this run, no record lost, the temp is
/// gone, and the next run deletes as usual.
#[test]
fn a_plan_overtaken_twice_drops_the_space() {
    in_time(overtaken_twice);
}

fn overtaken_twice() {
    let t = now() as i64;
    let (dir, store) = binned("-c", &[("old.txt", 40)], t);
    for i in 0..4 {
        fs::write(dir.join(format!("ann/new{i}.txt")), b"n").unwrap();
    }
    let lock = leaked_lock();
    let n = Arc::new(AtomicUsize::new(0));
    {
        let (store, n) = (store.clone(), n.clone());
        set_point(move |at| {
            if at == "planned" {
                let i = n.fetch_add(1, SeqCst);
                bin_now(&store, lock, &format!("new{i}.txt"));
            }
            false
        });
    }
    let run = store.purge_bins_with(t, lock);
    clear();
    assert_eq!(n.load(SeqCst), 2, "planned twice");
    assert!(run.purged.is_empty(), "nothing deleted on a stale plan: {run:?}");
    assert!(run.failed.iter().any(|(what, _)| what == "bin.json"), "the dropped round is reported: {run:?}");
    assert!(in_bin(&dir, "old.txt") && !purge_temp(&store).exists());
    let bins = records(&store);
    assert!(["ann/old.txt", "ann/new0.txt", "ann/new1.txt"].iter().all(|k| bins.contains_key(*k)), "no record lost: {bins:?}");
    let run = store.purge_bins_with(t + 60, lock);
    assert_eq!(run.purged, vec!["ann/old.txt".to_string()], "the next run deletes: {run:?}");
    assert!(records(&store).contains_key("ann/new1.txt"));
    let _ = fs::remove_dir_all(&dir);
}

/// (4) Crash table row 1: a crash after the plan was flushed, before the lock: nothing deleted,
/// no record lost; the next run deletes and overwrites the leftover temp.
#[test]
fn a_crash_before_the_lock_deletes_nothing_and_loses_no_record() {
    let t = now() as i64;
    let (dir, store) = binned("-d", &[("old.txt", 40), ("young.txt", 3)], t);
    let lock = leaked_lock();
    set_point(|at| at == "planned");
    let run = store.purge_bins_with(t, lock);
    clear();
    assert!(run.purged.is_empty(), "{run:?}");
    assert!(in_bin(&dir, "old.txt") && in_bin(&dir, "young.txt") && tombstones(&dir) == 0);
    let bins = records(&store);
    assert!(bins.contains_key("ann/old.txt") && bins.contains_key("ann/young.txt"));
    assert_eq!(bin_page(&store).len(), 2, "both still offered");
    let run = store.purge_bins_with(t + 60, lock);
    assert_eq!(run.purged, vec!["ann/old.txt".to_string()], "{run:?}");
    assert!(!purge_temp(&store).exists(), "the leftover temp is gone");
    assert_eq!(bin_page(&store), vec!["young.txt".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

/// (5) Crash table row 2: a crash after the expired item became a tombstone, before bin.json was
/// written. The young item's record is kept; the gone item is never offered for Put back; the
/// next run (after a restart) deletes the tombstone and drops the record of the item that is gone.
#[test]
fn a_crash_after_the_tombstones_keeps_young_records_and_lists_nothing_gone() {
    let t = now() as i64;
    let (dir, store) = binned("-e", &[("old.txt", 40), ("young.txt", 3)], t);
    let lock = leaked_lock();
    set_point(|at| at == "renamed");
    store.purge_bins_with(t, lock);
    clear();
    assert!(!in_bin(&dir, "old.txt") && tombstones(&dir) == 1, "old.txt is a tombstone");
    assert!(in_bin(&dir, "young.txt"));
    assert!(records(&store).contains_key("ann/young.txt"), "the young record is kept");
    assert_eq!(bin_page(&store), vec!["young.txt".to_string()], "the gone item is not offered");
    super::purge::unmark_under(&dir);
    store.purge_bins_with(t + 600, lock);
    let bins = records(&store);
    assert!(!bins.contains_key("ann/old.txt"), "the gone item's record is dropped: {bins:?}");
    assert!(bins.contains_key("ann/young.txt") && in_bin(&dir, "young.txt"), "the young item and record are kept");
    assert_eq!(tombstones(&dir), 0, "the tombstone is deleted");
    assert_eq!(bin_page(&store), vec!["young.txt".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

/// (6) Crash table row 3: a crash after bin.json was written, before the tombstone was deleted:
/// the record is gone, nothing is offered, and the next run frees the space.
#[test]
fn a_crash_after_the_index_write_frees_the_space_next_run() {
    let t = now() as i64;
    let (dir, store) = binned("-f", &[("old.txt", 40), ("young.txt", 3)], t);
    let lock = leaked_lock();
    set_point(|at| at == "written");
    store.purge_bins_with(t, lock);
    clear();
    assert_eq!(tombstones(&dir), 1, "the tombstone is still there");
    let bins = records(&store);
    assert!(!bins.contains_key("ann/old.txt") && bins.contains_key("ann/young.txt"));
    assert_eq!(bin_page(&store), vec!["young.txt".to_string()]);
    super::purge::unmark_under(&dir);
    store.purge_bins_with(t + 600, lock);
    assert_eq!(tombstones(&dir), 0, "the tombstone is deleted");
    assert!(in_bin(&dir, "young.txt") && records(&store).contains_key("ann/young.txt"));
    let _ = fs::remove_dir_all(&dir);
}

/// (7) bin.json that can't be read (not "missing"): planned from nothing it would re-date every
/// item and drop every record. This space is skipped: nothing deleted, nothing written.
#[test]
fn an_unreadable_bin_record_deletes_nothing() {
    let t = now() as i64;
    let (dir, store) = binned("-g", &[("old.txt", 40)], t);
    let path = store.bin_index_path();
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(&path).unwrap();
    snap::forget(&path);
    // Every flush of new bin records (the plan's temp or a save's), counted.
    let flushes = Arc::new(AtomicUsize::new(0));
    {
        let (flushes, data) = (flushes.clone(), [beside(&path, ".tmp"), purge_temp(&store)]);
        ON_SYNC.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |p: &Path| {
                if data.iter().any(|d| d == p) {
                    flushes.fetch_add(1, SeqCst);
                }
            }))
        });
    }
    let lock = leaked_lock();
    let run = store.purge_bins_with(t, lock);
    assert!(run.purged.is_empty(), "{run:?}");
    assert!(run.failed.iter().any(|(what, _)| what == "bin.json"), "reported: {run:?}");
    assert!(in_bin(&dir, "old.txt") && tombstones(&dir) == 0);
    assert!(path.is_dir() && fs::read_dir(&path).unwrap().next().is_none(), "nothing written over it");
    assert_eq!(flushes.load(SeqCst), 0, "no bin records planned from the unreadable file");
    // Positive control, same meter: readable again, the next run plans, flushes and deletes.
    fs::remove_dir(&path).unwrap();
    fs::write(&path, saved).unwrap();
    snap::forget(&path);
    let run = store.purge_bins_with(t + 60, lock);
    clear();
    assert_eq!(run.purged, vec!["ann/old.txt".to_string()], "{run:?}");
    assert!(flushes.load(SeqCst) >= 1, "the meter sees a planned flush");
    let _ = fs::remove_dir_all(&dir);
}

/// (8) Two clean-ups of one store at once never share the temp: the second waits until the
/// first is done (its plan, with one more item due, would otherwise overwrite the first's flushed
/// temp before the first renames it in).
#[test]
fn a_second_clean_up_waits_for_the_first() {
    in_time(two_runs);
}

fn two_runs() {
    let t = now() as i64;
    let (dir, store) = binned("-h", &[("old.txt", 40), ("mid.txt", 29)], t);
    let lock = leaked_lock();
    type Second = Arc<std::sync::Mutex<Option<std::thread::JoinHandle<super::purge::PurgeRun>>>>;
    let second: Second = Arc::default();
    let waited = Arc::new(std::sync::Mutex::new(None::<bool>));
    {
        let (store, second, waited) = (store.clone(), second.clone(), waited.clone());
        set_point(move |at| {
            if at == "planned" && second.lock().unwrap().is_none() {
                let bytes = fs::read(purge_temp(&store)).expect("the first run's temp is flushed");
                let s2 = store.clone();
                let h = std::thread::spawn(move || s2.purge_bins_with(t + 2 * DAY - 600, lock));
                std::thread::sleep(std::time::Duration::from_millis(300));
                *waited.lock().unwrap() = Some(!h.is_finished() && fs::read(purge_temp(&store)).ok() == Some(bytes));
                *second.lock().unwrap() = Some(h);
            }
            false
        });
    }
    let first = store.purge_bins_with(t, lock);
    clear();
    let later = second.lock().unwrap().take().expect("the second run started").join().unwrap();
    assert_eq!(*waited.lock().unwrap(), Some(true), "the second run waited and left the first's temp alone");
    assert_eq!(first.purged, vec!["ann/old.txt".to_string()], "{first:?}");
    assert_eq!(later.purged, vec!["ann/mid.txt".to_string()], "{later:?}");
    assert!(records(&store).is_empty() && !purge_temp(&store).exists());
    let _ = fs::remove_dir_all(&dir);
}

/// (9) Data review r1: a crash after the item became a tombstone and bin.json was written, before
/// the off-lock delete. Its record (the only thing naming its version folders) is gone, so the
/// versions were set aside as hidden tombstones under the lock: the next run frees them too.
#[test]
fn a_crash_before_the_delete_frees_the_old_versions_next_run() {
    let t = now() as i64;
    let (dir, store) = binned("-i", &[("old.txt", 40), ("young.txt", 3)], t);
    let id = "c3c3c3c3c3c3";
    let mut bins = records(&store);
    bins["ann/old.txt"]["files"] = json!({ "old.txt": id });
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    fs::create_dir_all(store.versions().join(id)).unwrap();
    fs::write(store.versions().join(id).join("1.xlsx"), b"v1").unwrap();
    let hidden = |store: &Store| {
        fs::read_dir(store.versions()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".purging-")).count()
    };
    let lock = leaked_lock();
    set_point(|at| at == "written");
    store.purge_bins_with(t, lock);
    clear();
    assert!(!records(&store).contains_key("ann/old.txt"), "its record is gone");
    assert!(!store.versions().join(id).exists(), "the versions are no longer under the file's id");
    assert_eq!(hidden(&store), 1, "they wait, set aside, for the delete");
    super::purge::unmark_under(&dir);
    store.purge_bins_with(t + 600, lock);
    assert_eq!(hidden(&store), 0, "the next run frees the old versions");
    assert_eq!(tombstones(&dir), 0, "and the item");
    assert!(in_bin(&dir, "young.txt") && records(&store).contains_key("ann/young.txt"));
    let _ = fs::remove_dir_all(&dir);
}
