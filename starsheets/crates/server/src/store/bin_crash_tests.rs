//! Card 381 slice B: a crash in the middle of Delete forever or the hourly clean-up never leaves
//! a forgotten item's version folders behind for good, never drops a live file's history, and an
//! unreadable bin.json or index.json is never read as "empty".

use super::*;

const DAY: i64 = 86400;

struct Lib {
    dir: PathBuf,
    store: Store,
    /// ids of the binned folder's two files, and of a file that stays live.
    binned: Vec<String>,
    live: String,
}

/// ann's folder "Proj" (a.txt, b.txt) in her Bin, and her live file keep.txt; every file has a
/// kept version, so each id has a version folder.
fn lib() -> Lib {
    let dir = crate::testapp::temp_folder("starsheets-bincrash");
    fs::create_dir_all(dir.join("ann/Proj")).unwrap();
    for f in ["ann/Proj/a.txt", "ann/Proj/b.txt", "ann/keep.txt"] {
        fs::write(dir.join(f), b"one").unwrap();
    }
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let mut index = store.synced_index().unwrap();
    let id_of = |p: &str| index.iter().find(|(_, q)| q.as_str() == p).map(|(id, _)| id.clone()).unwrap();
    let binned = vec![id_of("ann/Proj/a.txt"), id_of("ann/Proj/b.txt")];
    let live = id_of("ann/keep.txt");
    for (id, f) in binned.iter().zip(["ann/Proj/a.txt", "ann/Proj/b.txt"]).chain([(&live, "ann/keep.txt")]) {
        store.keep_version(id, &dir.join(f)).unwrap();
        assert!(store.versions().join(id).is_dir());
    }
    store.to_bin("ann/Proj", &mut index).unwrap();
    Lib { dir, store, binned, live }
}

fn q(name: Option<&str>) -> HashMap<String, String> {
    let mut q: HashMap<String, String> = [("space".to_string(), "ann".to_string())].into();
    if let Some(n) = name {
        q.insert("name".into(), n.into());
    }
    q
}

fn delete_forever(store: &Store, name: &str) -> R<Reply> {
    store.route_bin("DELETE", &["bin".into()], &q(Some(name)), &mut store.load_index(), None)
}

/// Runs `f` with a crash injected at step `k`; true if it crashed.
fn crashed_at(k: usize, f: impl FnOnce()) -> bool {
    CRASH_AT.with(|c| c.set(k));
    let hit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err();
    CRASH_AT.with(|c| c.set(0));
    hit
}

fn version_dirs(l: &Lib) -> Vec<bool> {
    l.binned.iter().map(|id| l.store.versions().join(id).exists()).collect()
}

/// After recovery: either the forget never happened (item, record and every version kept, no
/// mark left) or it is complete (item, record and every version gone). The live file and its
/// history are always intact.
fn one_whole_state(l: &Lib, step: usize) -> bool {
    let bins = l.store.try_load_json(&l.store.bin_index_path()).unwrap();
    let rec = bins.get("ann/Proj");
    let item = l.dir.join("ann/.bin/Proj").exists();
    assert!(l.store.versions().join(&l.live).is_dir(), "step {step}: the live file's history was deleted");
    assert!(l.dir.join("ann/keep.txt").is_file(), "step {step}: live file touched");
    if item {
        assert!(rec.is_some_and(|r| r.get("forgetting").is_none()), "step {step}: kept item, record {rec:?}");
        assert_eq!(version_dirs(l), vec![true, true], "step {step}: a kept item lost a version folder");
    } else {
        assert!(rec.is_none(), "step {step}: record of a forgotten item left: {rec:?}");
        assert_eq!(version_dirs(l), vec![false, false], "step {step}: version folder of a forgotten item left behind");
    }
    item
}

/// Two hourly runs at `t` and `t + 1 h`; the second changes nothing (recovery is idempotent).
fn recover(l: &Lib, t: i64) {
    let _ = l.store.purge_bins(t - 3600);
    let _ = l.store.purge_bins(t);
    let once = (l.store.load_json(&l.store.bin_index_path()), version_dirs(l), l.dir.join("ann/.bin/Proj").exists());
    let _ = l.store.purge_bins(t + 3600);
    let twice = (l.store.load_json(&l.store.bin_index_path()), version_dirs(l), l.dir.join("ann/.bin/Proj").exists());
    assert_eq!(once, twice, "recovery is not idempotent");
}

/// POST bin/batch with op "forget" (the Bin page's "Delete forever" on picked items).
fn forget_batch(store: &Store, name: &str) -> R<Reply> {
    let body = serde_json::to_vec(&json!({"op": "forget", "names": [name]})).unwrap();
    store.route_bin_with("POST", &["bin".into(), "batch".into()], &q(None), &mut store.load_index(), None, &body)
}

#[test]
fn a_delete_forever_crash_after_every_step_leaves_one_whole_state() {
    crash_table(delete_forever);
}

/// Data review MUST 4: the batch call's forget is journalled the same way.
#[test]
fn a_batch_forget_crash_after_every_step_leaves_one_whole_state() {
    crash_table(forget_batch);
}

fn crash_table(forget: fn(&Store, &str) -> R<Reply>) {
    let mut steps = 0;
    for k in 1..20 {
        let l = lib();
        let hit = crashed_at(k, || {
            let _ = forget(&l.store, "Proj");
        });
        if !hit {
            assert!(!one_whole_state(&l, k), "no crash: the forget completed");
            let _ = fs::remove_dir_all(&l.dir);
            break;
        }
        steps += 1;
        recover(&l, now() as i64 + 600);
        one_whole_state(&l, k);
        let _ = fs::remove_dir_all(&l.dir);
    }
    assert!(steps >= 3, "the crash points were never reached ({steps})");
}

#[test]
fn an_hourly_clean_up_crash_after_every_step_leaves_one_whole_state() {
    let mut steps = 0;
    for k in 1..20 {
        let l = lib();
        let t = now() as i64;
        let mut bins = l.store.load_json(&l.store.bin_index_path());
        bins["ann/Proj"]["deleted"] = json!(t - 31 * DAY);
        l.store.save_json(&l.store.bin_index_path(), &Value::Object(bins)).unwrap();
        let _ = l.store.purge_bins(t - 3600);
        let hit = crashed_at(k, || {
            let _ = l.store.purge_bins(t);
        });
        if !hit {
            let _ = fs::remove_dir_all(&l.dir);
            break;
        }
        steps += 1;
        recover(&l, t + 7200);
        // Expired: the clean-up finishes it after the crash.
        assert!(!one_whole_state(&l, k), "step {k}: an expired item was never deleted after the crash");
        let _ = fs::remove_dir_all(&l.dir);
    }
    assert!(steps >= 3, "the crash points were never reached ({steps})");
}

/// A record whose item never arrived (crash between the record and the move): the file is still
/// live and keeps its history when the record goes.
#[test]
fn a_stale_record_of_a_live_file_never_sweeps_its_history() {
    let l = lib();
    let mut index = l.store.load_index();
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    let _ = l.store.to_bin("ann/keep.txt", &mut index);
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    assert!(l.store.load_json(&l.store.bin_index_path()).contains_key("ann/keep.txt"), "positive control: the record was written");
    recover(&l, now() as i64 + 3600);
    assert!(!l.store.load_json(&l.store.bin_index_path()).contains_key("ann/keep.txt"), "stale record kept");
    assert!(l.store.versions().join(&l.live).is_dir(), "a live file's history was deleted");
    let _ = fs::remove_dir_all(&l.dir);
}

/// A forget journalled for an id the live index holds again: the version folder stays.
#[test]
fn a_journalled_id_that_is_live_keeps_its_version_folder() {
    let l = lib();
    let t = now() as i64;
    let mut bins = l.store.load_json(&l.store.bin_index_path());
    bins.insert(
        "ann/Gone".into(),
        json!({"original": "ann/Gone", "deleted": t, "files": {"x": l.live, "y": l.binned[0]}, "folders": {}, "bin": "ann/.bin", "forgetting": "old"}),
    );
    l.store.save_json(&l.store.bin_index_path(), &Value::Object(bins)).unwrap();
    recover(&l, t + 600);
    assert!(l.store.versions().join(&l.live).is_dir(), "a live file's history was deleted");
    // Data review MUST 3: binned[0] is named by "ann/Proj", still in the Bin (restorable): kept too.
    assert_eq!(version_dirs(&l), vec![true, true], "an id another Bin record names was swept");
    assert!(l.store.load_json(&l.store.bin_index_path()).contains_key("ann/Proj"), "the restorable record went");
    assert!(!l.store.load_json(&l.store.bin_index_path()).contains_key("ann/Gone"), "journal record kept");
    let _ = fs::remove_dir_all(&l.dir);
}

/// index.json unreadable: nothing can be shown not live, so a journalled forget sweeps nothing.
#[test]
fn an_unreadable_index_sweeps_nothing() {
    let l = lib();
    let t = now() as i64;
    let mut bins = l.store.load_json(&l.store.bin_index_path());
    bins["ann/Proj"]["forgetting"] = json!("old");
    l.store.save_json(&l.store.bin_index_path(), &Value::Object(bins)).unwrap();
    fs::remove_dir_all(l.dir.join("ann/.bin/Proj")).unwrap();
    let index = l.store.index_path();
    fs::remove_file(&index).unwrap();
    fs::create_dir_all(&index).unwrap();
    let _ = l.store.purge_bins(t - 3600);
    let _ = l.store.purge_bins(t + 600);
    assert_eq!(version_dirs(&l), vec![true, true], "swept with an unreadable index");
    assert!(l.store.try_load_json(&l.store.bin_index_path()).unwrap().contains_key("ann/Proj"), "journal record dropped");
    // Positive control: readable again, the same run sweeps them.
    fs::remove_dir_all(&index).unwrap();
    l.store.synced_index().unwrap();
    let _ = l.store.purge_bins(t + 4200);
    assert_eq!(version_dirs(&l), vec![false, false], "never swept once readable");
    let _ = fs::remove_dir_all(&l.dir);
}

/// bin.json unreadable: the Bin page, a delete and Delete forever refuse; nothing written over it.
#[test]
fn an_unreadable_bin_json_is_refused_never_read_as_empty() {
    let l = lib();
    let path = l.store.bin_index_path();
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(&path).unwrap();
    assert!(l.store.route_bin("GET", &["bin".into()], &q(None), &mut l.store.load_index(), None).is_err(), "Bin page from an empty map");
    assert!(delete_forever(&l.store, "Proj").is_err(), "Delete forever from an empty map");
    assert!(l.dir.join("ann/.bin/Proj").exists(), "item deleted on an unreadable bin.json");
    let mut index = l.store.load_index();
    assert!(l.store.to_bin("ann/keep.txt", &mut index).is_err(), "binned over an unreadable bin.json");
    assert!(l.dir.join("ann/keep.txt").is_file());
    fs::remove_dir_all(&path).unwrap();
    fs::write(&path, saved).unwrap();
    assert!(delete_forever(&l.store, "Proj").is_ok(), "positive control");
    assert!(!l.dir.join("ann/.bin/Proj").exists());
    let _ = fs::remove_dir_all(&l.dir);
}

/// Data review MUST 1/2 (class 3): Delete forever cut off at step 1 (journal saved, nothing renamed),
/// then the item is put back and that is cut off after its move (one put-back, and a restore-many
/// chunk): the hourly job never takes the put-back item for a forgotten one.
#[test]
fn a_put_back_after_a_crash_at_step_1_keeps_the_history() {
    for many in [false, true] {
        let l = lib();
        assert!(crashed_at(1, || {
            let _ = delete_forever(&l.store, "Proj");
        }));
        let bins = l.store.load_json(&l.store.bin_index_path());
        assert!(bins["ann/Proj"].get("forgetting").is_some(), "positive control: the journal was saved");
        assert!(l.dir.join("ann/.bin/Proj").exists(), "positive control: nothing renamed yet");
        if many {
            let id = l.store.create_restore("ann", "ann", &[("Proj".to_string(), "ann/Proj".to_string())]).unwrap();
            CRASH_AFTER_RECORD.with(|c| c.set(true));
            assert!(!l.store.batch_step(&id).unwrap());
            CRASH_AFTER_RECORD.with(|c| c.set(false));
        } else {
            assert!(crashed_at(1, || {
                let _ = l.store.route_bin("POST", &["bin".into(), "restore".into()], &q(Some("Proj")), &mut l.store.load_index(), None);
            }));
        }
        assert!(l.dir.join("ann/Proj/a.txt").is_file() && !l.dir.join("ann/.bin/Proj").exists(), "many={many}: not moved back");
        recover(&l, now() as i64 + 600);
        assert_eq!(version_dirs(&l), vec![true, true], "many={many}: a put-back item's history was deleted");
        assert!(l.store.versions().join(&l.live).is_dir());
        let _ = fs::remove_dir_all(&l.dir);
    }
}

/// Data review r2 MUST: bin.json unreadable when a restore-many chunk runs: nothing moves (an
/// empty read would let the leftover mark through, the ids never reach index.json, and the
/// sweep would later delete the put-back files' history). A store without spaces: there an
/// empty record still finds the item's place, so the move would go ahead.
#[test]
fn a_restore_many_on_an_unreadable_bin_json_moves_nothing() {
    let dir = crate::testapp::temp_folder("starsheets-bincrash-r2");
    fs::create_dir_all(dir.join("Proj")).unwrap();
    for f in ["Proj/a.txt", "Proj/b.txt"] {
        fs::write(dir.join(f), b"one").unwrap();
    }
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let mut index = store.synced_index().unwrap();
    let ids: Vec<String> =
        ["Proj/a.txt", "Proj/b.txt"].iter().map(|p| index.iter().find(|(_, q)| q.as_str() == *p).map(|(id, _)| id.clone()).unwrap()).collect();
    for (id, f) in ids.iter().zip(["Proj/a.txt", "Proj/b.txt"]) {
        store.keep_version(id, &dir.join(f)).unwrap();
    }
    store.to_bin("Proj", &mut index).unwrap();
    let kept = || ids.iter().map(|id| store.versions().join(id).is_dir()).collect::<Vec<_>>();
    assert_eq!(kept(), vec![true, true]);
    assert!(crashed_at(1, || {
        let _ = delete_forever(&store, "Proj");
    }));
    assert!(store.load_json(&store.bin_index_path())["Proj"].get("forgetting").is_some(), "positive control: journal saved");
    let id = store.create_restore("ann", "", &[("Proj".to_string(), "Proj".to_string())]).unwrap();
    let path = store.bin_index_path();
    let saved = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(&path).unwrap();
    let _ = store.batch_step(&id);
    let moved = dir.join("Proj").exists();
    fs::remove_dir_all(&path).unwrap();
    fs::write(&path, saved).unwrap();
    let t = now() as i64 + 600;
    for at in [t - 3600, t, t + 3600] {
        let _ = store.purge_bins(at);
    }
    assert_eq!(kept(), vec![true, true], "a put-back item's history was deleted (moved back: {moved})");
    assert!(!moved && store.bin("").join("Proj").exists(), "moved back on an unreadable bin.json");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 446: a delete that fails says so (it used to answer ok and only log it).
#[test]
fn card446_a_failed_delete_forever_is_an_error() {
    for name in [Some("Proj"), None] {
        let l = lib();
        // The item goes from the disk right after the Bin was listed: the rename then fails.
        let listing = l.store.list_space_bins("ann");
        fs::rename(l.dir.join("ann/.bin/Proj"), l.dir.join("elsewhere")).unwrap();
        let r = l.store.route_bin("DELETE", &["bin".into()], &q(name), &mut l.store.load_index(), Some(listing));
        assert_eq!(r.err().map(|b| b.code), Some(500), "{name:?}");
        assert!(l.dir.join("elsewhere/a.txt").is_file());
        assert_eq!(version_dirs(&l), vec![true, true], "{name:?}: nothing of it was deleted");
        let _ = fs::remove_dir_all(&l.dir);
    }
}
