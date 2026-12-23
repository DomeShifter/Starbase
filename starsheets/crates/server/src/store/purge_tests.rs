//! The hourly Bin clean-up (card 148 step 0, spec section A, acceptance 4-8).

use super::*;

const DAY: i64 = 86400;

/// A store with spaces and ann's files `names` (each "x" bytes) already in her Bin.
fn binned(names: &[&str]) -> (PathBuf, Store) {
    let dir = crate::testapp::temp_folder("starsheets-purge");
    fs::create_dir_all(dir.join("ann")).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    for n in names {
        fs::write(dir.join("ann").join(n), b"x").unwrap();
    }
    for n in names {
        store.to_bin(&format!("ann/{n}"), &mut store.synced_index().unwrap()).unwrap();
    }
    (dir, store)
}

/// Sets when ann's Bin item `name` was binned to `days` ago (from `t`).
fn age(store: &Store, name: &str, t: i64, days: i64) {
    let mut bins = store.load_json(&store.bin_index_path());
    bins[&format!("ann/{name}")]["deleted"] = json!(t - days * DAY);
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
}

fn in_bin(dir: &Path, name: &str) -> bool {
    dir.join("ann/.bin").join(name).exists()
}

/// The job has run once an hour before `t` (its first run ever only notes the time).
fn warmed(store: &Store, t: i64) {
    assert!(store.purge_bins(t - 3600).first);
}

#[test]
fn a_31_day_old_item_goes_without_anyone_opening_the_bin_and_a_29_day_one_stays() {
    let (dir, store) = binned(&["old.txt", "young.txt"]);
    let t = now() as i64;
    age(&store, "old.txt", t, 31);
    age(&store, "young.txt", t, 29);
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert_eq!(run.purged, vec!["ann/old.txt".to_string()], "{run:?}");
    assert!(run.failed.is_empty(), "{run:?}");
    assert!(!in_bin(&dir, "old.txt") && in_bin(&dir, "young.txt"));
    let bins = store.load_json(&store.bin_index_path());
    assert!(!bins.contains_key("ann/old.txt") && bins.contains_key("ann/young.txt"));
    // No tombstone left behind.
    assert_eq!(fs::read_dir(dir.join("ann/.bin")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".purging-")).count(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_first_run_ever_deletes_nothing() {
    let (dir, store) = binned(&["old.txt"]);
    let t = now() as i64;
    age(&store, "old.txt", t, 40);
    let run = store.purge_bins(t);
    assert!(run.first && run.purged.is_empty(), "{run:?}");
    assert!(in_bin(&dir, "old.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_item_with_no_record_and_a_two_year_old_mtime_gets_30_days_from_first_seen() {
    let (dir, store) = binned(&[]);
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    let stray = dir.join("ann/.bin/stray.txt");
    fs::write(&stray, b"s").unwrap();
    let two_years = SystemTime::now() - std::time::Duration::from_secs(730 * 86400);
    fs::File::options().write(true).open(&stray).unwrap().set_modified(two_years).unwrap();
    let t = now() as i64;
    warmed(&store, t);
    assert!(store.purge_bins(t).purged.is_empty());
    assert!(stray.exists(), "never dated by its modified time");
    let rec = store.load_json(&store.bin_index_path())["ann/stray.txt"].clone();
    assert_eq!((rec["deleted"].as_i64(), rec["first_seen"].as_bool()), (Some(t), Some(true)), "{rec}");
    // 29 days later (runs every day): still there; 31 days: gone.
    for d in 1..=29 {
        assert!(store.purge_bins(t + d * DAY).purged.is_empty(), "day {d}");
    }
    assert!(stray.exists());
    assert!(store.purge_bins(t + 30 * DAY).purged.is_empty(), "30 full days");
    assert_eq!(store.purge_bins(t + 31 * DAY).purged, vec!["ann/stray.txt".to_string()]);
    assert!(!stray.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_clock_jump_pauses_the_clean_up_until_the_owner_resumes_it() {
    let (dir, store) = binned(&["old.txt"]);
    let t = now() as i64;
    age(&store, "old.txt", t, 31);
    warmed(&store, t - 3 * DAY);
    // Forward 3 days since the last run: nothing deleted, paused.
    let run = store.purge_bins(t);
    assert!(run.paused && run.purged.is_empty(), "{run:?}");
    assert!(in_bin(&dir, "old.txt"));
    assert_eq!(store.purge_status().get("paused"), Some(&json!(true)));
    // Still paused an hour later, though the clock is steady again.
    assert!(store.purge_bins(t + 3600).paused);
    assert!(in_bin(&dir, "old.txt"));
    // Resume: the next run deletes normally.
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.resume_purge().unwrap();
    }
    let run = store.purge_bins(now() as i64 + 60);
    assert!(!run.paused && run.purged == vec!["ann/old.txt".to_string()], "{run:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_backward_jump_pauses_and_a_one_day_step_does_not() {
    let (dir, store) = binned(&["a.txt", "b.txt"]);
    let t = now() as i64;
    age(&store, "a.txt", t, 31);
    warmed(&store, t);
    // A one-day step: normal.
    let run = store.purge_bins(t + DAY);
    assert!(!run.paused && run.purged == vec!["ann/a.txt".to_string()], "{run:?}");
    age(&store, "b.txt", t, 40);
    // Back 3 days: paused.
    let run = store.purge_bins(t - 2 * DAY);
    assert!(run.paused && run.purged.is_empty(), "{run:?}");
    assert!(in_bin(&dir, "b.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_record_dated_by_a_clock_stuck_in_1970_is_redated_not_purged() {
    let (dir, store) = binned(&["early.txt"]);
    let mut bins = store.load_json(&store.bin_index_path());
    bins["ann/early.txt"]["deleted"] = json!(1000);
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    let t = now() as i64;
    warmed(&store, t);
    assert!(store.purge_bins(t).purged.is_empty());
    assert!(in_bin(&dir, "early.txt"));
    assert_eq!(store.load_json(&store.bin_index_path())["ann/early.txt"]["deleted"].as_i64(), Some(t));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_record_whose_item_never_moved_is_dropped_and_the_item_is_untouched() {
    // A crash between writing the record and the move: the file is still in its place.
    let (dir, store) = binned(&[]);
    fs::write(dir.join("ann/kept.txt"), b"k").unwrap();
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    let t = now() as i64;
    let mut bins = store.load_json(&store.bin_index_path());
    bins.insert("ann/kept.txt".into(), json!({"original": "ann/kept.txt", "deleted": t - 40 * DAY, "files": {}, "folders": {}, "bin": "ann/.bin"}));
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert!(run.purged.is_empty(), "{run:?}");
    assert_eq!(fs::read(dir.join("ann/kept.txt")).unwrap(), b"k");
    assert!(!store.load_json(&store.bin_index_path()).contains_key("ann/kept.txt"), "record and disk agree");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_item_being_put_back_is_skipped() {
    let (dir, store) = binned(&["busy.txt"]);
    let t = now() as i64;
    age(&store, "busy.txt", t, 40);
    let mut bins = store.load_json(&store.bin_index_path());
    bins["ann/busy.txt"]["restoring"] = json!(true);
    bins["ann/busy.txt"]["boot"] = json!(BOOT.as_str());
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    warmed(&store, t);
    assert!(store.purge_bins(t).purged.is_empty());
    assert!(in_bin(&dir, "busy.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_unmounted_server_folder_purges_nothing_and_keeps_its_records() {
    let dir = crate::testapp::temp_folder("starsheets-purge");
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("nas.txt"), b"n").unwrap();
    store.to_bin(&format!("ann/{}/Library/nas.txt", crate::mounts::DIRECTORY), &mut store.synced_index().unwrap()).unwrap();
    let t = now() as i64;
    age(&store, "nas.txt", t, 40);
    // The share is unmounted: its mount point is an empty folder.
    let away = dir.join("away");
    fs::rename(&library, &away).unwrap();
    fs::create_dir_all(&library).unwrap();
    warmed(&store, t);
    assert!(store.purge_bins(t).purged.is_empty());
    assert!(store.load_json(&store.bin_index_path()).contains_key("ann/nas.txt"), "record kept");
    // Mounted again: the 40-day-old item goes from the share's own Bin.
    fs::remove_dir(&library).unwrap();
    fs::rename(&away, &library).unwrap();
    assert_eq!(store.purge_bins(t + 3600).purged, vec!["ann/nas.txt".to_string()]);
    assert!(!library.join(SHARE_BIN).join("ann").join("nas.txt").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn many_old_items_go_in_batches() {
    let names: Vec<String> = (0..250).map(|i| format!("f{i}.txt")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (dir, store) = binned(&refs);
    let t = now() as i64;
    let mut bins = store.load_json(&store.bin_index_path());
    for n in &names {
        bins[&format!("ann/{n}")]["deleted"] = json!(t - 31 * DAY);
    }
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert_eq!(run.purged.len(), 250, "{:?}", run.failed);
    assert_eq!(fs::read_dir(dir.join("ann/.bin")).unwrap().count(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_item_that_cant_be_removed_stays_as_a_tombstone_and_is_retried() {
    // SAFETY: geteuid only reads the process's user id.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("skipped: root ignores folder permissions");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (dir, store) = binned(&["ok.txt"]);
    fs::create_dir_all(dir.join("ann/Stuck/locked")).unwrap();
    fs::write(dir.join("ann/Stuck/locked/f.txt"), b"f").unwrap();
    store.to_bin("ann/Stuck", &mut store.synced_index().unwrap()).unwrap();
    let t = now() as i64;
    age(&store, "ok.txt", t, 31);
    age(&store, "Stuck", t, 31);
    let locked = dir.join("ann/.bin/Stuck/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert!(run.purged.contains(&"ann/ok.txt".to_string()) && !in_bin(&dir, "ok.txt"), "others still go: {run:?}");
    assert!(!run.failed.is_empty(), "the failure is reported: {run:?}");
    let tomb: Vec<PathBuf> =
        fs::read_dir(dir.join("ann/.bin")).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains(".purging-")).collect();
    assert_eq!(tomb.len(), 1, "it stays as a .purging tombstone");
    // The Bin page still loads, and it can't be put back half-deleted.
    let p = |s: &str| s.split('/').map(str::to_string).collect::<Vec<_>>();
    let q = |s: &[(&str, &str)]| s.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
    assert!(store.route_said("GET", &p("bin"), &q(&[("space", "ann")]), None, b"").is_ok());
    let r = store.route_said("POST", &p("bin/restore"), &q(&[("space", "ann"), ("name", "Stuck")]), None, b"");
    assert!(r.is_err_and(|b| b.code == 404));
    // Fixed: the next run finishes it.
    fs::set_permissions(tomb[0].join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
    let run = store.purge_bins(t + 3600);
    assert!(run.failed.is_empty(), "{run:?}");
    assert!(!tomb[0].exists());
    let _ = fs::remove_dir_all(&dir);
}

/// A fresh store with spaces and an empty `ann` folder, plus a folder outside it.
fn bare() -> (PathBuf, Store, PathBuf) {
    let base = crate::testapp::temp_folder("starsheets-purge");
    let dir = base.join("root");
    fs::create_dir_all(dir.join("ann")).unwrap();
    fs::create_dir_all(base.join("outside")).unwrap();
    fs::write(base.join("outside").join("victim.txt"), b"v").unwrap();
    (dir.clone(), Store { root: dir, keep: 3, spaces: true }, base)
}

fn add_record(store: &Store, key: &str, deleted: i64) {
    let mut bins = store.load_json(&store.bin_index_path());
    bins.insert(key.into(), json!({"original": "victim.txt", "deleted": deleted, "files": {}, "folders": {}}));
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
}

#[test]
fn a_bin_or_space_that_is_a_link_is_never_followed() {
    let (dir, store, base) = bare();
    let outside = base.join("outside");
    std::os::unix::fs::symlink(&outside, dir.join("ann/.bin")).unwrap();
    // bob is a link to a folder whose .bin holds a file; bin.json names bob.
    fs::create_dir_all(base.join("bobreal/.bin")).unwrap();
    fs::write(base.join("bobreal/.bin/victim.txt"), b"v").unwrap();
    std::os::unix::fs::symlink(base.join("bobreal"), dir.join("bob")).unwrap();
    let t = now() as i64;
    add_record(&store, "bob/victim.txt", t - 40 * DAY);
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert!(run.purged.is_empty(), "{run:?}");
    assert!(!store.load_json(&store.bin_index_path()).contains_key("ann/victim.txt"), "nothing behind a linked .bin is recorded");
    // Even with an old record naming it, nothing behind the link is deleted.
    add_record(&store, "ann/victim.txt", t - 40 * DAY);
    let run = store.purge_bins(t + 3600);
    assert!(run.purged.is_empty(), "{run:?}");
    assert!(outside.join("victim.txt").exists() && base.join("bobreal/.bin/victim.txt").exists());
    // A leftover tombstone behind the link isn't touched either.
    fs::write(outside.join(".purging-old-1"), b"t").unwrap();
    store.purge_bins(t + 7200);
    assert!(outside.join(".purging-old-1").exists());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_bin_record_key_with_dot_dot_reaches_nothing_outside() {
    let (dir, store, base) = bare();
    fs::create_dir_all(base.join(".bin")).unwrap();
    fs::write(base.join(".bin/victim.txt"), b"v").unwrap();
    let t = now() as i64;
    add_record(&store, "../victim.txt", t - 40 * DAY);
    add_record(&store, ".hidden/victim.txt", t - 40 * DAY);
    add_record(&store, "/victim.txt", t - 40 * DAY);
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert!(run.purged.is_empty(), "{run:?}");
    assert!(base.join(".bin/victim.txt").exists(), "outside the store, untouched");
    let keys: Vec<String> = store.load_json(&store.bin_index_path()).keys().cloned().collect();
    assert!(keys.iter().all(|k| k == "../victim.txt" || k == ".hidden/victim.txt" || k == "/victim.txt"), "nothing new recorded: {keys:?}");
    let _ = fs::remove_dir(&dir);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_bin_that_cant_be_listed_is_unavailable_not_empty() {
    let (dir, store) = binned(&["a.txt"]);
    let t = now() as i64;
    age(&store, "a.txt", t, 40);
    warmed(&store, t);
    let own = dir.join("ann/.bin");
    UNLISTABLE.lock().unwrap().insert(own.clone());
    let run = store.purge_bins(t);
    UNLISTABLE.lock().unwrap().remove(&own);
    assert!(run.purged.is_empty(), "{run:?}");
    let bins = store.load_json(&store.bin_index_path());
    assert!(bins.contains_key("ann/a.txt"), "record kept while the bin can't be read");
    assert!(bins["ann/a.txt"].get("first_seen").is_none(), "its own date is kept");
    assert!(in_bin(&dir, "a.txt"));
    // Readable again: it goes on its own 40-day-old date.
    assert_eq!(store.purge_bins(t + 3600).purged, vec!["ann/a.txt".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_item_is_deleted_only_from_the_bin_its_record_names() {
    let dir = crate::testapp::temp_folder("starsheets-purge");
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("nas.txt"), b"n").unwrap();
    store.to_bin(&format!("ann/{}/Library/nas.txt", crate::mounts::DIRECTORY), &mut store.synced_index().unwrap()).unwrap();
    let t = now() as i64;
    age(&store, "nas.txt", t, 40);
    // Someone puts a different nas.txt straight into ann's own Bin (listed first).
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    fs::write(dir.join("ann/.bin/nas.txt"), b"other").unwrap();
    warmed(&store, t);
    let run = store.purge_bins(t);
    assert!(run.purged.is_empty(), "{run:?}");
    assert_eq!(fs::read(dir.join("ann/.bin/nas.txt")).unwrap(), b"other", "the hand-placed file stays");
    let _ = fs::remove_dir_all(&dir);
}

/// ann's server folder "Library" with `nas.txt` binned into its hidden Bin, 40 days ago.
fn share_binned() -> (PathBuf, Store, PathBuf, i64) {
    let dir = crate::testapp::temp_folder("starsheets-purge");
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("nas.txt"), b"n").unwrap();
    store.to_bin(&format!("ann/{}/Library/nas.txt", crate::mounts::DIRECTORY), &mut store.synced_index().unwrap()).unwrap();
    let t = now() as i64;
    age(&store, "nas.txt", t, 40);
    (dir, store, library.join(SHARE_BIN).join("ann"), t)
}

#[test]
fn a_hung_share_is_skipped_without_holding_the_store_lock() {
    let (dir, store, share_bin, t) = share_binned();
    // A record of an item missing from the hung share (its record must not be dropped either).
    let mut bins = store.load_json(&store.bin_index_path());
    let mut gone = bins["ann/nas.txt"].clone();
    gone["original"] = json!("gone.txt");
    bins.insert("ann/gone.txt".into(), gone);
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    // And an old item in ann's own Bin, which still goes.
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    fs::write(dir.join("ann/.bin/own.txt"), b"o").unwrap();
    let mut bins = store.load_json(&store.bin_index_path());
    bins.insert("ann/own.txt".into(), json!({"original": "own.txt", "deleted": t - 40 * DAY, "files": {}, "folders": {}}));
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    warmed(&store, t);
    crate::store::HANG_ENTERED.lock().unwrap().remove(&share_bin);
    crate::store::GAVE_UP.lock().unwrap().remove(&share_bin);
    HANGING.lock().unwrap().insert(share_bin.clone());
    // Card 384: no clock gives up on the share; the job gives up only when this test says so.
    crate::store::GIVE_UP_WHEN_TOLD.lock().unwrap().insert(share_bin.clone());
    let s2 = Store { root: dir.clone(), keep: 3, spaces: true };
    let job = std::thread::spawn(move || s2.purge_bins(t));
    // Wait for the job to be inside the hung share (an event, not a time), whatever the load.
    let waited = std::time::Instant::now();
    while !crate::store::HANG_ENTERED.lock().unwrap().contains(&share_bin) {
        assert!(waited.elapsed() < std::time::Duration::from_secs(120), "the job never reached the hung share");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The job is inside the hung listing and can't give up until told (both events). The store
    // lock comes to another thread only if the job holds none: a job holding it around the
    // listing keeps it until told, so the lock never comes (60 s deadline, failed below).
    let free = crate::store::lock_comes(&LOCK);
    let gave_up_first = crate::store::GAVE_UP.lock().unwrap().contains(&share_bin);
    crate::store::GIVE_UP_WHEN_TOLD.lock().unwrap().remove(&share_bin);
    // Told to give up, the job ends at once; a deadline turns a told-branch that stopped working into a
    // failed run instead of a hung one.
    let waited = std::time::Instant::now();
    while !job.is_finished() {
        assert!(waited.elapsed() < std::time::Duration::from_secs(120), "the job never gave up on the hung share although told to");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let run = job.join().unwrap();
    HANGING.lock().unwrap().remove(&share_bin);
    assert!(free, "the store lock never came while the job was inside the hung share: it held the lock while listing");
    assert!(!gave_up_first, "the job gave up on the share before the test told it to");
    assert!(crate::store::GAVE_UP.lock().unwrap().contains(&share_bin), "the job gave up on the share once told");
    assert_eq!(run.purged, vec!["ann/own.txt".to_string()], "{run:?}");
    assert!(run.failed.iter().any(|(w, why)| w.contains(SHARE_BIN) && why.contains("unavailable")), "{run:?}");
    assert!(share_bin.join("nas.txt").exists(), "nothing deleted from the hung share");
    let bins = store.load_json(&store.bin_index_path());
    assert!(bins.contains_key("ann/nas.txt") && bins.contains_key("ann/gone.txt"), "nothing forgotten: {bins:?}");
    // Answering again: the old item goes on its own date.
    // Wait for the old listing thread to return (an event: it leaves HUNG), not for a time.
    let waited = std::time::Instant::now();
    while crate::store::HUNG.lock().unwrap().contains(&share_bin) {
        assert!(waited.elapsed() < std::time::Duration::from_secs(120), "the old listing never returned");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(store.purge_bins(t + 3600).purged.contains(&"ann/nas.txt".to_string()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn records_go_only_for_a_bin_listed_this_run_never_a_linked_one() {
    let (dir, store, share_bin, t) = share_binned();
    // The share's Bin folder becomes a link to an empty folder elsewhere: a missing item there
    // must not count as "never arrived" (the record is the item's only restore place and file ids).
    let elsewhere = dir.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::rename(share_bin.join("nas.txt"), dir.join("kept-aside.txt")).unwrap();
    fs::remove_dir(&share_bin).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &share_bin).unwrap();
    warmed(&store, t);
    store.purge_bins(t);
    store.purge_bins(t + 3600);
    assert!(store.load_json(&store.bin_index_path()).contains_key("ann/nas.txt"), "record kept for a linked bin");
    // A bin that can't be listed keeps its records too.
    fs::remove_file(&share_bin).unwrap();
    fs::create_dir_all(&share_bin).unwrap();
    UNLISTABLE.lock().unwrap().insert(share_bin.clone());
    store.purge_bins(t + 7200);
    UNLISTABLE.lock().unwrap().remove(&share_bin);
    assert!(store.load_json(&store.bin_index_path()).contains_key("ann/nas.txt"), "record kept for an unreadable bin");
    // Listed without error and the item really missing: now the record goes.
    store.purge_bins(t + 10800);
    assert!(!store.load_json(&store.bin_index_path()).contains_key("ann/nas.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_item_swapped_or_put_back_after_the_listing_is_never_deleted() {
    let (dir, store, _share_bin, t) = share_binned();
    // Two old items in ann's own Bin, both due.
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    let own = dir.join("ann/.bin");
    let mut bins = store.load_json(&store.bin_index_path());
    for n in ["own.txt", "back.txt", "renamed.txt"] {
        fs::write(own.join(n), b"old").unwrap();
        bins.insert(format!("ann/{n}"), json!({"original": n, "deleted": t - 40 * DAY, "files": {}, "folders": {}}));
    }
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    warmed(&store, t);
    // The job is held by a gate between listing the Bins and its locked step (no sleep, no timeout:
    // it waits as long as the test needs), and the test releases it after the swaps.
    super::purge::PURGE_REACHED.lock().unwrap().remove(&dir);
    super::purge::PURGE_HELD.lock().unwrap().insert(dir.clone());
    let s2 = Store { root: dir.clone(), keep: 3, spaces: true };
    let job = std::thread::spawn(move || s2.purge_bins(t));
    while !super::purge::PURGE_REACHED.lock().unwrap().contains(&dir) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // Meanwhile: own.txt is replaced by a different item of the same name (a new inode, made
    // before the old one goes so the number can't be reused), back.txt is put back, and
    // renamed.txt is renamed away and something else takes its name.
    fs::write(own.join(".new"), b"new").unwrap();
    fs::rename(own.join(".new"), own.join("own.txt")).unwrap();
    fs::rename(own.join("back.txt"), dir.join("ann/back.txt")).unwrap();
    fs::rename(own.join("renamed.txt"), own.join("renamed-2.txt")).unwrap();
    fs::write(own.join(".new"), b"other").unwrap();
    fs::rename(own.join(".new"), own.join("renamed.txt")).unwrap();
    // Only now, after the swaps, let the job go on to its locked step.
    super::purge::PURGE_HELD.lock().unwrap().remove(&dir);
    let run = job.join().unwrap();
    super::purge::PURGE_REACHED.lock().unwrap().remove(&dir);
    // The share's own due item (nas.txt) may go: it was not touched. None of the swapped ones may.
    for n in ["ann/own.txt", "ann/back.txt", "ann/renamed.txt"] {
        assert!(!run.purged.iter().any(|p| p == n), "{n} must not be deleted: {run:?}");
    }
    assert_eq!(fs::read(own.join("own.txt")).unwrap(), b"new");
    assert_eq!(fs::read(dir.join("ann/back.txt")).unwrap(), b"old");
    assert_eq!(fs::read(own.join("renamed.txt")).unwrap(), b"other");
    assert_eq!(fs::read(own.join("renamed-2.txt")).unwrap(), b"old");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_listed_inode_is_lstats_so_a_share_item_still_matches_and_goes() {
    // A CIFS share without serverino reports a d_ino in listings that differs from lstat's
    // st_ino; the listing takes lstat's (the re-check's source), so both sides always agree.
    let (dir, store, share_bin, t) = share_binned();
    let listing = store.list_space_bins("ann");
    let (bin, ino) = listing.where_.get("nas.txt").cloned().expect("listed");
    assert_eq!(bin, share_bin);
    use std::os::unix::fs::MetadataExt;
    assert_eq!(ino, fs::symlink_metadata(share_bin.join("nas.txt")).unwrap().ino());
    assert_eq!(ino, crate::store::item_ino(&share_bin.join("nas.txt")));
    warmed(&store, t);
    assert_eq!(store.purge_bins(t).purged, vec!["ann/nas.txt".to_string()]);
    assert!(!share_bin.join("nas.txt").exists());
    let _ = fs::remove_dir_all(&dir);
}
