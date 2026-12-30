//! Card 189 slice 2: many files to the Bin as one job.

use super::*;

/// A library of `n` small pictures in ann's space; returns the store and every picture's id in
/// path order.
fn library(n: usize) -> (PathBuf, Store, Vec<String>) {
    let dir = crate::testapp::temp_folder("starsheets-batch");
    let root = dir.join("a");
    for i in 0..n {
        let folder = root.join(format!("ann/Pics/{:03}", i / 1000));
        if i % 1000 == 0 {
            fs::create_dir_all(&folder).unwrap();
        }
        fs::write(folder.join(format!("p{i}.jpg")), b"x").unwrap();
    }
    fs::create_dir_all(root.join("ann")).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    // A job works for an account that is there.
    crate::auth::add(&store, "ann", "Ann", "annpassword1").unwrap();
    let index = store.synced_index().unwrap();
    let mut pics: Vec<(String, String)> = index.into_iter().filter(|(_, p)| p.starts_with("ann/Pics/")).map(|(id, p)| (p, id)).collect();
    pics.sort();
    assert_eq!(pics.len(), n);
    (dir, store, pics.into_iter().map(|(_, id)| id).collect())
}

fn job(store: &Store, id: &str) -> Value {
    store.load_batches().remove(id).unwrap()
}

/// Card 586 (photocopy_tests.rs): the state on record, and the record as it is some time after its end.
pub(crate) fn job_state(store: &Store, id: &str) -> Value {
    store.load_batches().get(id).map_or(Value::Null, |r| r["state"].clone())
}
pub(crate) fn slim_job(store: &Store, id: &str) {
    let mut rec = job(store, id);
    assert!(slim(&mut rec));
    store.save_batch(id, &rec).unwrap();
}

/// Waits (up to 60 s) for a job's thread to close it.
fn wait_closed(store: &Store, id: &str) -> Value {
    let t = std::time::Instant::now();
    loop {
        let rec = job(store, id);
        if s(&rec, "state") != "running" {
            return rec;
        }
        assert!(t.elapsed().as_secs() < 60, "job still running: next {}", rec["next"]);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Each id ends in exactly one place: in the Bin (one record) or still in the index at a file
/// that exists. Returns (in the Bin, in place).
fn one_place_each(store: &Store, ids: &[String]) -> (usize, usize) {
    let index = store.load_index();
    let bins = store.load_json(&store.bin_index_path());
    let (mut binned, mut in_place) = (0, 0);
    for id in ids {
        let records = bins.values().filter(|v| v["files"][""] == json!(id)).count();
        let here = index.get(id).is_some_and(|p| store.full(p).is_file());
        assert!(records <= 1, "{id} has {records} Bin records");
        assert!(records + usize::from(here) == 1, "{id}: {records} Bin records, in place {here}");
        if here { in_place += 1 } else { binned += 1 }
    }
    // Every Bin record's item really is in the Bin (none lost, none written twice).
    let files_in_bin =
        fs::read_dir(store.bin("ann")).map_or(0, |d| d.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).count());
    assert_eq!(files_in_bin, binned, "files in the Bin folder");
    (binned, in_place)
}

#[test]
fn five_thousand_of_fifty_thousand_go_in_25_chunks_of_three_saves() {
    let (dir, store, ids) = library(50_000);
    let pick: Vec<String> = ids.iter().step_by(10).cloned().collect();
    assert_eq!(pick.len(), 5_000);
    let id = store.create_batch("ann", &pick, &Map::new()).unwrap();
    SAVES.with(|c| c.set(0));
    let mut steps = 0;
    while store.batch_step(&id).unwrap() {
        steps += 1;
    }
    // One chunk per 200 ids, and per chunk bin.json, index.json and folders.json once each
    // (the job record is a save that decides nobody's view, so it is not counted).
    assert_eq!(steps, 25);
    assert_eq!(SAVES.with(std::cell::Cell::get), 3 * 25);
    let rec = job(&store, &id);
    assert_eq!(s(&rec, "state"), "done");
    let status = store.batch_status(&id, &rec);
    assert_eq!((status["done"].as_u64(), status["binned"].as_u64()), (Some(5_000), Some(5_000)));
    assert_eq!(status["failed"], json!([]));
    assert_eq!(one_place_each(&store, &pick), (5_000, 0));
    // Each picture its own Bin record: one comes back on its own, with its id.
    let first = &status["results"][0];
    let (fid, bin) = (first["id"].as_str().unwrap(), first["bin"].as_str().unwrap());
    let q: HashMap<String, String> = [("space".to_string(), "ann".to_string()), ("name".to_string(), bin.to_string())].into();
    let mut index = store.load_index();
    let r = store.route_bin_said("POST", &["bin".into(), "restore".into()], &q, &mut index, None);
    assert!(r.is_ok(), "restore one: {:?}", r.err().map(|b| b.msg));
    assert_eq!(store.load_index().get(fid).map(String::as_str), Some(first["original"].as_str().unwrap()));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_refused_or_missing_id_fails_alone() {
    let (dir, store, ids) = library(300);
    let mut asked = ids.clone();
    asked.push("nosuchid".into());
    let refused: Map<String, Value> = [(ids[7].clone(), json!("You can only view that."))].into_iter().collect();
    let id = store.create_batch("ann", &asked, &refused).unwrap();
    while store.batch_step(&id).unwrap() {}
    let status = store.batch_status(&id, &job(&store, &id));
    assert_eq!(status["binned"].as_u64(), Some(299));
    let failed = status["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2);
    assert!(failed.contains(&json!({"id": ids[7], "why": "You can only view that."})));
    assert!(failed.contains(&json!({"id": "nosuchid", "why": "It is no longer there."})));
    assert_eq!(one_place_each(&store, &ids), (299, 1));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cancel_half_way_keeps_what_is_done_in_the_bin() {
    let (dir, store, ids) = library(600);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    assert!(store.batch_step(&id).unwrap());
    let q: HashMap<String, String> = [("who".to_string(), "ann".to_string())].into();
    let path = |rest: &[&str]| -> Vec<String> { ["files", "batch"].iter().chain(rest).map(|s| s.to_string()).collect() };
    assert_eq!(
        store.route_batch("POST", &path(&[&id, "cancel"]), &Caller { who: "bob".into(), ..Default::default() }, b"").err().map(|b| b.code),
        Some(404),
        "only ann's"
    );
    assert!(store.route_batch("POST", &path(&[&id, "cancel"]), &Caller::said(&q), b"").is_ok());
    assert!(!store.batch_step(&id).unwrap());
    let rec = job(&store, &id);
    assert_eq!(s(&rec, "state"), "cancelled");
    assert_eq!(store.batch_status(&id, &rec)["results"].as_array().unwrap().len(), BIN_CHUNK);
    assert_eq!(one_place_each(&store, &ids), (BIN_CHUNK, 600 - BIN_CHUNK));
    assert_eq!(store.route_batch("POST", &path(&[&id, "cancel"]), &Caller::said(&q), b"").err().map(|b| b.code), Some(409));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_job_stopped_between_chunks_finishes_after_a_restart() {
    let (dir, store, ids) = library(1_000);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    STOP_AFTER.with(|c| c.set(Some(2)));
    store.spawn_batch(&id);
    STOP_AFTER.with(|c| c.set(None));
    let t = std::time::Instant::now();
    while job(&store, &id)["next"] != json!(2 * BIN_CHUNK) {
        assert!(t.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(s(&job(&store, &id), "state"), "running", "stopped dead, as a killed server");
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    let rec = wait_closed(&store, &id);
    assert_eq!(s(&rec, "state"), "done");
    assert_eq!(store.batch_status(&id, &rec)["binned"].as_u64(), Some(1_000));
    assert_eq!(one_place_each(&store, &ids), (1_000, 0));
    let _ = fs::remove_dir_all(dir);
}

/// How many of `ids` have exactly one "trashed" Activity entry (as a single DELETE writes).
fn trashed_once(store: &Store, ids: &[String]) -> usize {
    ids.iter()
        .filter(|i| {
            let all = crate::activity::list(store, i);
            all["activity"].as_array().unwrap().iter().filter(|e| e["kind"] == json!("trashed") && e["by"] == json!("ann")).count() == 1
        })
        .count()
}

#[test]
fn a_job_cut_off_inside_a_chunk_neither_loses_nor_doubles() {
    // Cut off after the chunk's Bin records were saved, before any rename.
    let (dir, store, ids) = library(500);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    assert!(store.batch_step(&id).unwrap());
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    store.batch_step(&id).unwrap();
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    assert_eq!(job(&store, &id)["chunk"], json!(true));
    assert_eq!(store.load_json(&store.bin_index_path()).len(), 2 * BIN_CHUNK, "records written before the renames");
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    let rec = wait_closed(&store, &id);
    assert_eq!(store.batch_status(&id, &rec)["binned"].as_u64(), Some(500));
    assert_eq!(store.load_json(&store.bin_index_path()).len(), 500, "no stale record left");
    assert_eq!(one_place_each(&store, &ids), (500, 0));
    assert_eq!(trashed_once(&store, &ids), 500, "one Activity entry per item, never two");

    // Cut off after the renames, before the job record: those items count as done once.
    let (dir2, store, ids) = library(300);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    STOP_AFTER_RENAMES.set(true);
    store.batch_step(&id).unwrap();
    STOP_AFTER_RENAMES.set(false);
    assert_eq!(job(&store, &id)["chunk"], json!(true));
    assert_eq!(one_place_each(&store, &ids), (BIN_CHUNK, 300 - BIN_CHUNK), "control: renamed");
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    let rec = wait_closed(&store, &id);
    let status = store.batch_status(&id, &rec);
    assert_eq!((status["binned"].as_u64(), status["failed"].clone()), (Some(300), json!([])));
    assert_eq!(one_place_each(&store, &ids), (300, 0));
    assert_eq!(trashed_once(&store, &ids), 300, "the cut-off chunk's items get theirs too");
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(dir2);
}

// ---------------------------------------------------------------- slice 3: restore many

/// Bins `ids` with a batch job (stepped here); returns the job's items for a restore-many,
/// (name in the Bin, original), in id order.
fn bin_by_batch(store: &Store, ids: &[String]) -> Vec<(String, String)> {
    let id = store.create_batch("ann", ids, &Map::new()).unwrap();
    while store.batch_step(&id).unwrap() {}
    let status = store.batch_status(&id, &job(store, &id));
    assert_eq!(status["binned"].as_u64(), Some(ids.len() as u64));
    status["results"].as_array().unwrap().iter().map(|r| (s(r, "bin").to_string(), s(r, "original").to_string())).collect()
}

fn restore_job(store: &Store, items: &[(String, String)]) -> String {
    store.create_restore("ann", "ann", items).unwrap()
}

/// Steps a job to its end here; returns how many chunks it took.
fn run(store: &Store, id: &str) -> usize {
    let mut steps = 0;
    while store.batch_step(id).unwrap() {
        steps += 1;
    }
    steps
}

#[test]
fn five_thousand_binned_come_back_with_the_same_ids_at_the_same_paths() {
    let (dir, store, ids) = library(10_000);
    let pick: Vec<String> = ids.iter().step_by(2).cloned().collect();
    let before = store.load_index();
    let items = bin_by_batch(&store, &pick);
    assert_eq!(one_place_each(&store, &pick), (5_000, 0));
    let id = restore_job(&store, &items);
    SAVES.with(|c| c.set(0));
    // One chunk per 200 items; per chunk bin.json, index.json and folders.json once each.
    assert_eq!(run(&store, &id), 25);
    assert_eq!(SAVES.with(std::cell::Cell::get), 3 * 25);
    let rec = job(&store, &id);
    let status = store.batch_status(&id, &rec);
    assert_eq!((s(&rec, "state"), status["restored"].as_u64(), status["failed"].clone()), ("done", Some(5_000), json!([])));
    assert_eq!(one_place_each(&store, &pick), (0, 5_000));
    let after = store.load_index();
    for fid in &pick {
        assert_eq!(after.get(fid), before.get(fid), "{fid} back at the same path");
    }
    assert_eq!(status["results"][0]["path"], json!(before[&pick[0]]));
    assert!(store.load_json(&store.bin_index_path()).is_empty(), "no Bin record left");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_taken_name_gets_the_numbered_name_and_refusals_fail_alone() {
    let (dir, store, ids) = library(10);
    let solo = store.root.join("ann/Solo");
    fs::create_dir_all(&solo).unwrap();
    fs::write(solo.join("s.jpg"), b"y").unwrap();
    let index = store.synced_index().unwrap();
    let solo_id = index.iter().find(|(_, p)| *p == "ann/Solo/s.jpg").map(|(i, _)| i.clone()).unwrap();
    let mut pick = ids[..4].to_vec();
    pick.push(solo_id.clone());
    let mut items = bin_by_batch(&store, &pick);
    // Someone made a new p0.jpg meanwhile; the Solo folder went; one item is claimed elsewhere.
    let p0 = store.load_index().get(&ids[0]).cloned();
    assert!(p0.is_none());
    let first = items[0].1.clone();
    fs::write(store.full(&first), b"new").unwrap();
    fs::remove_dir_all(&solo).unwrap();
    items[2].1 = "ann/Elsewhere/x.jpg".into();
    items.push(("not-in-the-bin.jpg".into(), String::new()));
    let id = restore_job(&store, &items);
    run(&store, &id);
    let status = store.batch_status(&id, &job(&store, &id));
    assert_eq!(status["restored"].as_u64(), Some(3));
    let failed: HashMap<String, String> =
        status["failed"].as_array().unwrap().iter().map(|f| (s(f, "bin").to_string(), s(f, "why").to_string())).collect();
    assert_eq!(failed.len(), 3, "{failed:?}");
    assert!(failed[&items[2].0].contains("isn't in the bin"), "{failed:?}");
    assert!(failed["not-in-the-bin.jpg"].contains("no longer in the Bin"), "{failed:?}");
    assert!(failed[&items[4].0].contains("isn't there any more"), "{failed:?}");
    // The new p0.jpg is untouched; the restored one is p0 (2).jpg with its old id.
    assert_eq!(fs::read(store.full(&first)).unwrap(), b"new");
    let numbered = first.replace("p0.jpg", "p0 (2).jpg");
    assert_eq!(store.load_index().get(&ids[0]), Some(&numbered));
    assert_eq!(fs::read(store.full(&numbered)).unwrap(), b"x");
    // The refused ones are still in the Bin, each still restorable on its own.
    let q: HashMap<String, String> = [("space".to_string(), "ann".to_string()), ("name".to_string(), items[2].0.clone())].into();
    let mut index = store.load_index();
    let r = store.route_bin_said("POST", &["bin".into(), "restore".into()], &q, &mut index, None);
    assert!(r.is_ok(), "restore one alone: {:?}", r.err().map(|b| b.msg));
    assert_eq!(store.load_index().get(&ids[2]).map(String::as_str), Some("ann/Pics/000/p2.jpg"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn restore_many_cancel_and_restarts_leave_each_item_in_one_place() {
    // Cancel after one chunk: those are back, the rest still in the Bin.
    let (dir, store, ids) = library(600);
    let items = bin_by_batch(&store, &ids);
    let id = restore_job(&store, &items);
    assert!(store.batch_step(&id).unwrap());
    let q: HashMap<String, String> = [("who".to_string(), "ann".to_string())].into();
    let path: Vec<String> = ["files", "batch", &id, "cancel"].iter().map(|s| s.to_string()).collect();
    assert!(store.route_batch("POST", &path, &Caller::said(&q), b"").is_ok());
    assert!(!store.batch_step(&id).unwrap());
    assert_eq!(s(&job(&store, &id), "state"), "cancelled");
    assert_eq!(one_place_each(&store, &ids), (600 - BIN_CHUNK, BIN_CHUNK));

    // Stopped between chunks, then a restart: it finishes.
    let rest: Vec<(String, String)> = items[BIN_CHUNK..].to_vec();
    let id = restore_job(&store, &rest);
    STOP_AFTER.with(|c| c.set(Some(1)));
    store.spawn_batch(&id);
    STOP_AFTER.with(|c| c.set(None));
    let t = std::time::Instant::now();
    while job(&store, &id)["next"] != json!(BIN_CHUNK) {
        assert!(t.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    assert_eq!(s(&wait_closed(&store, &id), "state"), "done");
    assert_eq!(one_place_each(&store, &ids), (0, 600));
    let before = store.load_index();

    // Cut off inside a chunk, after the moves and before the records: finished at the restart,
    // and the names reserved for moves that never happened are freed.
    let items = bin_by_batch(&store, &ids[..300]);
    let id = restore_job(&store, &items);
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    assert!(!store.batch_step(&id).unwrap());
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    assert_eq!(job(&store, &id)["chunk"], json!(true));
    // A move the stop cut off: its item is put back in the Bin by hand, its empty name stays.
    let (name, original) = items[1].clone();
    fs::rename(store.full(&original), store.bin("ann").join(&name)).unwrap();
    fs::write(store.full(&original), b"").unwrap();
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    let rec = wait_closed(&store, &id);
    let status = store.batch_status(&id, &rec);
    assert_eq!((status["restored"].as_u64(), status["failed"].clone()), (Some(300), json!([])));
    assert_eq!(one_place_each(&store, &ids), (0, 600));
    assert_eq!(store.load_index().get(&ids[1]), before.get(&ids[1]), "same name, the empty one was freed");
    assert!(store.load_json(&store.bin_index_path()).is_empty());
    let _ = fs::remove_dir_all(dir);
}

/// Card 514: at a start the Bin can't be listed, or isn't there (its share away): which items are
/// back is not known, so the job stays as it is, and the next start finishes it.
#[test]
fn a_put_back_cut_off_waits_for_its_bin() {
    let (dir, store, ids) = library(3);
    let items = bin_by_batch(&store, &ids);
    let id = restore_job(&store, &items);
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    assert!(!store.batch_step(&id).unwrap());
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    // One of the moves never happened: its item is in the Bin, its empty name stays.
    let (name, original) = items[1].clone();
    let bin = store.bin("ann");
    fs::rename(store.full(&original), bin.join(&name)).unwrap();
    fs::write(store.full(&original), b"").unwrap();
    let start = || {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    };
    let records = || (job(&store, &id), store.load_index(), store.load_json(&store.bin_index_path()));
    let before = records();
    crate::store::UNLISTABLE.lock().unwrap().insert(bin.clone());
    start();
    crate::store::UNLISTABLE.lock().unwrap().remove(&bin);
    assert!(records() == before, "the Bin couldn't be listed");
    let away = store.full("ann/.away");
    fs::rename(&bin, &away).unwrap();
    start();
    assert!(records() == before, "the Bin wasn't there");
    fs::rename(&away, &bin).unwrap();
    start();
    assert_eq!(s(&wait_closed(&store, &id), "state"), "done");
    assert_eq!(one_place_each(&store, &ids), (0, 3));
    let _ = fs::remove_dir_all(dir);
}

/// Card 586: a put-back over several Bins, cut off inside a chunk, as a server that knows only one Bin per job
/// (0.5.0) finishes it: what moved has its ids again, what did not is still in the Bin and its reserved name is
/// free, and nothing else goes back, since that server asks nobody's rights.
#[test]
fn an_older_server_finishes_a_chunk_of_another_persons_bin() {
    let (dir, store, _) = library(0);
    crate::auth::add(&store, "bea", "Bea", "beapassword1").unwrap();
    let before = {
        fs::create_dir_all(store.full("bea/Pics")).unwrap();
        for n in 0..4 {
            fs::write(store.full(&format!("bea/Pics/p{n}.jpg")), format!("bea {n}")).unwrap();
        }
        store.synced_index().unwrap()
    };
    let ids: Vec<String> = (0..4).map(|n| before.iter().find(|(_, p)| **p == format!("bea/Pics/p{n}.jpg")).unwrap().0.clone()).collect();
    let binned = store.create_batch("bea", &ids, &Map::new()).unwrap();
    run(&store, &binned);
    let gone = store.batch_status(&binned, &job(&store, &binned));
    let items: Vec<(String, String)> =
        gone["results"].as_array().unwrap().iter().map(|r| (s(r, "bin").to_string(), s(r, "original").to_string())).collect();
    assert_eq!(items.len(), 4, "{gone}");
    let (bin, at) = (store.bin("bea"), |n: usize| store.full(&items[n].1));
    let keys: Vec<String> = items.iter().map(|(name, _)| format!("bea/{name}")).collect();
    // Chunk of p0 and p1, stopped when only p0 had moved; p2 and p3 are still to do.
    let id = store.create_restore("ann", "ann", &items).unwrap();
    let mut rec = job(&store, &id);
    for (k, v) in [
        ("ids", json!(keys)),
        ("home", json!("ann")),
        ("space", json!("bea")),
        ("chunk", json!(true)),
        ("pending", json!({&items[0].0: &items[0].1, &items[1].0: &items[1].1})),
        ("expect", json!({&keys[0]: &items[0].1, &keys[1]: &items[1].1, &keys[2]: &items[2].1, &keys[3]: &items[3].1})),
    ] {
        rec[k] = v;
    }
    store.save_batch(&id, &rec).unwrap();
    fs::rename(bin.join(&items[0].0), at(0)).unwrap();
    fs::write(at(1), b"").unwrap();
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    let rec = wait_closed(&store, &id);
    let index = store.load_index();
    assert_eq!(index.get(&ids[0]), Some(&items[0].1), "its id is back: {rec}");
    assert_eq!(fs::read(at(0)).unwrap(), b"bea 0");
    let bins = store.load_json(&store.bin_index_path());
    assert!(!bins.contains_key(&keys[0]), "no record of what is back");
    for n in 1..4 {
        assert!(bin.join(&items[n].0).is_file() && bins.contains_key(&keys[n]), "p{n} is in the Bin");
        assert!(!at(n).exists() && !index.contains_key(&ids[n]), "p{n}: nothing at its place");
        assert_eq!(rec["failed"][&keys[n]], json!("It is no longer in the Bin."), "p{n}");
    }
    let _ = fs::remove_dir_all(dir);
}

/// Card 514: a look at the ids fails after the plan was made and before the first move: nothing
/// moves, no reserved name stays, and the next step does it all.
#[test]
fn a_failed_look_after_planning_moves_nothing() {
    let (dir, store, ids) = library(3);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    let names = |folder: &str| {
        let mut all: Vec<_> = fs::read_dir(store.full(folder)).unwrap().map(|e| e.unwrap().file_name()).collect();
        all.sort();
        all
    };
    let failing_step = |id: &str| {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        AFTER_PLANNING.set(Some(|store| {
            crate::store::fail_next_read(&store.index_path());
            store.load_json(&store.index_path());
        }));
        store.batch_step(id).unwrap_err()
    };
    let start = store.load_index();
    let homes: Vec<String> = ids.iter().map(|id| start[id].rsplit_once('/').unwrap().0.to_string()).collect();
    let seen =
        || (homes.iter().map(|f| names(f)).collect::<Vec<_>>(), names("ann/Box"), store.load_index(), store.load_json(&store.bin_index_path()));

    let id = move_job(&store, &ids, "ann/Box");
    let before = seen();
    {
        // The list of jobs can't be read: an error, never "no such job", which ends it unsaid.
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::store::forget_kept(&store.batches_path());
        crate::store::fail_next_read(&store.batches_path());
        store.batch_step(&id).unwrap_err();
    }
    failing_step(&id);
    assert!(seen() == before, "the move: {:?}", seen().1);
    assert!(store.batch_step(&id).unwrap());
    assert!(ids.iter().all(|f| store.load_index()[f].starts_with("ann/Box/")));

    let items = bin_by_batch(&store, &ids);
    let id = restore_job(&store, &items);
    let before = (seen(), names("ann/.bin"));
    failing_step(&id);
    assert!((seen(), names("ann/.bin")) == before, "the put-back: {:?}", seen().1);
    assert!(store.batch_step(&id).unwrap());
    let index = store.load_index();
    assert!(ids.iter().all(|f| store.full(&index[f]).is_file() && index[f].starts_with("ann/Box/")));
    let _ = fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- slice 4: move many

fn move_job(store: &Store, ids: &[String], folder: &str) -> String {
    let moves: Map<String, Value> = ids.iter().map(|i| (i.clone(), json!({"folder": folder}))).collect();
    store.create_move("ann", ids, moves, &Map::new()).unwrap()
}

/// One Move the way the Drive sends it (POST files/<id>/move?folder=…).
fn move_one(store: &Store, fid: &str, folder: &str) -> u16 {
    let p: Vec<String> = ["files", fid, "move"].iter().map(|s| s.to_string()).collect();
    let q: HashMap<String, String> = [("folder".to_string(), folder.to_string())].into();
    match store.route_said("POST", &p, &q, None, b"") {
        Ok(_) => 200,
        Err(b) => b.code,
    }
}

/// Every file under `ann/` (path, size), sorted: what a listing shows.
fn listing(store: &Store) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = store.load_index().values().map(|p| (p.clone(), store.full(p).metadata().map_or(0, |m| m.len()))).collect();
    out.sort();
    out
}

#[test]
fn five_thousand_moved_within_a_disk_in_25_chunks_of_one_save() {
    let (dir, store, ids) = library(50_000);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    let pick: Vec<String> = ids.iter().step_by(10).cloned().collect();
    let before = store.load_index();
    let id = move_job(&store, &pick, "ann/Box");
    SAVES.with(|c| c.set(0));
    let t = std::time::Instant::now();
    let steps = run(&store, &id);
    eprintln!("moved 5,000 of 50,000 in {:?}", t.elapsed());
    assert_eq!((steps, SAVES.with(std::cell::Cell::get)), (25, 25), "one index.json save per chunk");
    let rec = job(&store, &id);
    let status = store.batch_status(&id, &rec);
    assert_eq!((s(&rec, "state"), status["moved"].as_u64(), status["failed"].clone()), ("done", Some(5_000), json!([])));
    let index = store.load_index();
    for fid in &pick {
        let p = &index[fid];
        assert_eq!(p, &format!("ann/Box/{}", before[fid].rsplit('/').next().unwrap()));
        assert!(store.full(p).is_file());
    }
    assert_eq!(index.len(), 50_000, "no id lost or added");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_move_job_lists_the_same_as_moving_one_by_one() {
    let (dir_a, one, ids) = library(600);
    let (dir_b, many, _) = library(600);
    for st in [&one, &many] {
        fs::create_dir_all(st.full("ann/Box")).unwrap();
        // A name already there: both ways give the next numbered name.
        fs::write(st.full("ann/Box/p0.jpg"), b"old").unwrap();
    }
    let ids_many: Vec<String> = {
        let index = many.load_index();
        let mut v: Vec<(String, String)> = index.into_iter().filter(|(_, p)| p.starts_with("ann/Pics/")).map(|(i, p)| (p, i)).collect();
        v.sort();
        v.into_iter().map(|(_, i)| i).step_by(2).collect()
    };
    for fid in ids.iter().step_by(2) {
        assert_eq!(move_one(&one, fid, "ann/Box"), 200, "single Move still works");
    }
    let id = move_job(&many, &ids_many, "ann/Box");
    run(&many, &id);
    assert_eq!(listing(&one), listing(&many));
    assert!(many.full("ann/Box/p0 (2).jpg").is_file());
    let _ = fs::remove_dir_all(dir_a);
    let _ = fs::remove_dir_all(dir_b);
}

#[test]
fn a_refused_id_or_folder_fails_alone_and_undo_puts_every_item_back() {
    let (dir, store, ids) = library(450);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    let before = store.load_index();
    let mut moves: Map<String, Value> = ids.iter().map(|i| (i.clone(), json!({"folder": "ann/Box"}))).collect();
    moves.insert(ids[1].clone(), json!({"folder": "ann/Nowhere"}));
    moves.insert(ids[2].clone(), json!({"folder": "ann/Box", "from": "ann/Pics/000/elsewhere.jpg"}));
    let mut all = ids.clone();
    all.push("not-an-id".into());
    moves.insert("not-an-id".into(), json!({"folder": "ann/Box"}));
    let refused: Map<String, Value> = [(ids[0].clone(), json!("You can only view that."))].into_iter().collect();
    let id = store.create_move("ann", &all, moves, &refused).unwrap();
    run(&store, &id);
    let status = store.batch_status(&id, &job(&store, &id));
    let why = |f: &str| status["failed"].as_array().unwrap().iter().find(|x| x["id"] == f).map(|x| s(x, "why").to_string());
    assert_eq!(why(&ids[0]).as_deref(), Some("You can only view that."));
    assert_eq!(why(&ids[1]).as_deref(), Some("no such folder"));
    assert!(why(&ids[2]).unwrap().contains("has been moved or renamed since"));
    assert_eq!(why("not-an-id").as_deref(), Some("It is no longer there."));
    assert_eq!(status["moved"].as_u64(), Some(447), "450 + 1 ids, 4 refused");
    for f in &ids[..3] {
        assert_eq!(store.load_index()[f], before[f], "a failed item stays where it was");
    }
    // Undo: the results' own undo items, as one move job.
    let undo: Vec<Value> = status["results"].as_array().unwrap().iter().map(|r| r["undo"].clone()).collect();
    let (back_ids, back) = moves::move_items(&json!({"items": undo}));
    // Someone used one old name meanwhile: that item fails alone, the rest go back.
    let taken = &back_ids[5];
    fs::write(store.full(&before[taken]), b"new").unwrap();
    let id = store.create_move("ann", &back_ids, back, &Map::new()).unwrap();
    run(&store, &id);
    let status = store.batch_status(&id, &job(&store, &id));
    assert_eq!(status["moved"].as_u64(), Some(446), "447 back, 1 name taken");
    assert!(status["failed"][0]["why"].as_str().unwrap().contains("is there now"));
    let index = store.load_index();
    for f in ids.iter().filter(|f| *f != taken) {
        assert_eq!(index[f], before[f], "back at its exact old place and name");
        assert!(store.full(&index[f]).is_file());
    }
    assert_eq!(fs::read_dir(store.full("ann/Box")).unwrap().count(), 1, "only the item whose name was taken");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_move_job_cut_off_inside_a_chunk_finishes_after_a_restart() {
    let (dir, store, ids) = library(500);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    let id = move_job(&store, &ids, "ann/Box");
    assert!(store.batch_step(&id).unwrap());
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    store.batch_step(&id).unwrap();
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    let rec = job(&store, &id);
    assert_eq!((rec["chunk"].clone(), rec["pending"].as_object().map(Map::len)), (json!(true), Some(BIN_CHUNK)));
    // One of the cut-off chunk's renames never happened: its claimed name is freed.
    let (fid, p) = rec["pending"].as_object().unwrap().iter().next().map(|(k, v)| (k.clone(), v.clone())).unwrap();
    fs::rename(store.full(p[1].as_str().unwrap()), store.full(p[0].as_str().unwrap())).unwrap();
    fs::write(store.full(p[1].as_str().unwrap()), b"").unwrap();
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.recover_batches();
    }
    let rec = wait_closed(&store, &id);
    let status = store.batch_status(&id, &rec);
    assert_eq!((status["moved"].as_u64(), status["failed"].clone()), (Some(500), json!([])));
    let index = store.load_index();
    for f in &ids {
        assert!(index[f].starts_with("ann/Box/") && store.full(&index[f]).is_file(), "{f} at {}", index[f]);
    }
    assert!(index[&fid].starts_with("ann/Box/p"));
    assert_eq!(fs::read_dir(store.full("ann/Box")).unwrap().count(), 500, "no stray claimed names");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cross_disk_items_become_transfer_jobs_two_at_a_time() {
    let (dir, store, ids) = library(5);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    let id = move_job(&store, &ids, "ann/Box");
    FORCE_CROSS.with(|c| c.set(true));
    let t = std::time::Instant::now();
    let mut most = 0;
    // Under the store lock, as the worker runs it: a transfer's Finish takes the same lock.
    let step = || {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.batch_step(&id).unwrap()
    };
    while step() {
        let rec = job(&store, &id);
        let open = store.job_open_transfers(rec["results"].as_object().unwrap());
        most = most.max(open);
        assert!(t.elapsed().as_secs() < 60, "still waiting");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    FORCE_CROSS.with(|c| c.set(false));
    assert!(most <= transfer::MAX_RUNNING, "never more than two of this job's transfers at once ({most})");
    let rec = job(&store, &id);
    let results = rec["results"].as_object().unwrap();
    assert!(results.values().all(|r| r["transfer"].is_string()), "each item handed to a transfer job");
    while store.job_open_transfers(results) > 0 {
        assert!(t.elapsed().as_secs() < 60, "transfers still running");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let index = store.load_index();
    for f in &ids {
        assert!(
            index[f].starts_with("ann/Box/") && store.full(&index[f]).is_file(),
            "{f} landed at {}; job {}; transfers {}",
            index[f],
            job(&store, &id),
            Value::Object(store.load_transfers())
        );
    }
    let _ = fs::remove_dir_all(dir);
}

/// Card 552: a link took the place of a known file, and its id is still there. A move of many files to another
/// disk neither follows nor moves it: that file is said not to have moved, no empty file stays behind.
#[test]
fn a_link_in_the_place_of_a_file_is_not_followed_across_disks() {
    let (dir, store, ids) = library(3);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    let outside = crate::testapp::temp_folder("starsheets-552move").join("secret.xlsx");
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    fs::write(&outside, b"secret").unwrap();
    let was = store.load_index()[&ids[1]].clone();
    fs::remove_file(store.full(&was)).unwrap();
    std::os::unix::fs::symlink(&outside, store.full(&was)).unwrap();
    let id = move_job(&store, &ids, "ann/Box");
    FORCE_CROSS.with(|c| c.set(true));
    let t = std::time::Instant::now();
    while {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.batch_step(&id).unwrap()
    } {
        assert!(t.elapsed().as_secs() < 60, "the job never ends");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    FORCE_CROSS.with(|c| c.set(false));
    while store.load_transfers().values().any(|r| r["state"] != json!("closed")) {
        assert!(t.elapsed().as_secs() < 60, "transfers still running");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let mut rec = job(&store, &id);
    store.settle_moves(&mut rec);
    assert!(rec["failed"][&ids[1]].is_string() && rec["results"].get(&ids[1]).is_none(), "{rec}");
    assert_eq!(store.load_index()[&ids[1]], was, "its place is as before");
    assert!(fs::symlink_metadata(store.full(&was)).unwrap().is_symlink());
    assert_eq!(fs::read(&outside).unwrap(), b"secret");
    let there: Vec<_> = fs::read_dir(store.full("ann/Box")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(there.len(), 2, "{there:?}");
    assert!(there.iter().all(|p| fs::read(p).unwrap() != b"secret"));
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(outside.parent().unwrap());
}

/// Card 189: the server ran out of memory on a 6000-file job because every chunk and every status
/// poll parsed the whole job file (all jobs' ids and results) again. Now it is read once and kept.
#[test]
fn a_big_job_reads_its_job_file_once_not_per_chunk_or_poll() {
    let (dir, store, ids) = library(2_000);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    snap::DOC_READS.with(|c| c.set(0));
    let q: HashMap<String, String> = [("who".to_string(), "ann".to_string())].into();
    let path = ["files".to_string(), "batch".to_string(), id.clone()];
    let mut steps = 0;
    loop {
        // A status poll between chunks, as the app's job bar makes.
        assert!(store.route_batch("GET", &path, &Caller::said(&q), b"").is_ok());
        if !store.batch_step(&id).unwrap() {
            break;
        }
        steps += 1;
    }
    assert_eq!(steps, 10);
    assert_eq!(snap::DOC_READS.with(std::cell::Cell::get), 0, "the job file was parsed again during the job");
    // A file written by anything else is still read again (no stale copy).
    let before = job(&store, &id);
    assert_eq!(s(&before, "state"), "done");
    let mut all = store.load_json(&store.batches_path());
    all[&id]["message"] = json!("from outside");
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(store.batches_path(), serde_json::to_vec(&Value::Object(all)).unwrap()).unwrap();
    assert_eq!(job(&store, &id)["message"], json!("from outside"));
    assert_eq!(snap::DOC_READS.with(std::cell::Cell::get), 1);
    let _ = fs::remove_dir_all(dir);
}

/// Card 189: the job file was pruned only at server start, so it grew with every job (3.8 MB on a
/// test server). A new job now drops closed jobs older than KEEP_CLOSED; running and recent stay.
#[test]
fn a_new_job_drops_old_closed_jobs_from_the_job_file() {
    let (dir, store, ids) = library(3);
    let old = now() as i64 - KEEP_CLOSED - 60;
    let mut all = Map::new();
    all.insert("old-done".into(), json!({"state": "done", "ended": old, "ids": ["x"]}));
    all.insert("old-cancelled".into(), json!({"state": "cancelled", "ended": old}));
    all.insert("recent-done".into(), json!({"state": "done", "ended": now() as i64 - 30}));
    all.insert("old-running".into(), json!({"state": "running", "started": old}));
    fs::write(store.batches_path(), serde_json::to_vec(&Value::Object(all)).unwrap()).unwrap();
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    let mut kept: Vec<String> = store.load_json(&store.batches_path()).keys().cloned().collect();
    kept.sort();
    let mut want = vec![id, "old-running".to_string(), "recent-done".to_string()];
    want.sort();
    assert_eq!(kept, want);
    let _ = fs::remove_dir_all(dir);
}

/// Moves every closed job's end back past the unread window, as the job threads' sweep would
/// find it KEEP_UNREAD seconds later.
fn age_closed_jobs(store: &Store) {
    let mut all = store.load_batches();
    for r in all.values_mut().filter(|r| s(r, "state") != "running") {
        r["ended"] = json!(now() as i64 - KEEP_UNREAD - 1);
    }
    store.save_json_unrelated(&store.batches_path(), &Value::Object(all)).unwrap();
}

/// Card 271: three big Bin jobs, each undone, in one server run. Every finished job kept all its
/// ids and results (in the job file and in memory) for a day, so memory climbed job after job.
/// Once a job's detail window has passed, only a summary stays, and its status still adds up.
#[test]
fn three_big_jobs_leave_only_small_summaries_behind() {
    let (dir, store, ids) = library(1500);
    let empty = fs::metadata(store.batches_path()).map_or(0, |m| m.len());
    let mut jobs = Vec::new();
    for _ in 0..3 {
        let items = bin_by_batch(&store, &ids);
        let back = restore_job(&store, &items);
        run(&store, &back);
        jobs.push(back);
    }
    let full = fs::metadata(store.batches_path()).unwrap().len();
    assert!(full > 300_000, "six 1,500-item records: {full} bytes");
    age_closed_jobs(&store);
    store.sweep_closed();
    let all = store.load_batches();
    assert_eq!(all.len(), 6);
    for r in all.values() {
        // Only the refused items (none here) stay beside the counts.
        let o = r.as_object().unwrap();
        assert!(o.iter().all(|(k, v)| k == "failed" || (!v.is_array() && !v.is_object())), "detail kept: {r}");
        assert_eq!(o.get("failed").and_then(Value::as_object).map_or(0, Map::len), 0, "{r}");
    }
    let small = fs::metadata(store.batches_path()).unwrap().len();
    assert!(small < empty + 3_000, "job file after the sweep: {small} bytes (was {full})");
    let last = store.batch_status(&jobs[2], &all[&jobs[2]]);
    assert_eq!(
        (last["state"].as_str(), last["total"].as_u64(), last["restored"].as_u64(), last["done"].as_u64()),
        (Some("done"), Some(1500), Some(1500), Some(1500)),
        "{last}"
    );
    assert_eq!(last["results"].as_array().map(Vec::len), Some(0));
    assert_eq!(last["summary"], json!(true), "{last}");
    // Everything is back where it was.
    assert_eq!(one_place_each(&store, &ids), (0, 1500));
    let _ = fs::remove_dir_all(dir);
}

/// A job that closed moments ago keeps its detail: the watching tab's last poll reads it.
#[test]
fn a_just_closed_job_keeps_its_detail_through_a_sweep() {
    let (dir, store, ids) = library(30);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    run(&store, &id);
    store.sweep_closed();
    let st = store.batch_status(&id, &job(&store, &id));
    assert_eq!((st["binned"].as_u64(), st["results"].as_array().map(Vec::len)), (Some(30), Some(30)), "{st}");
    let _ = fs::remove_dir_all(dir);
}

/// Card 271: a closed job keeps its detail until its tab has read the closed status (and
/// KEEP_DETAIL has passed since): a tab left in the background still gets its Undo later.
#[test]
fn a_closed_job_keeps_its_detail_until_its_tab_has_read_it() {
    let (dir, store, ids) = library(40);
    let id = store.create_batch("ann", &ids, &Map::new()).unwrap();
    run(&store, &id);
    let mut all = store.load_batches();
    all.get_mut(&id).unwrap()["ended"] = json!(now() as i64 - KEEP_DETAIL - 5);
    store.save_json_unrelated(&store.batches_path(), &Value::Object(all)).unwrap();
    assert!(!store.sweep_closed(), "unread: detail stays");
    assert_eq!(job(&store, &id)["ids"].as_array().map(Vec::len), Some(40));
    // Read just now: still kept for KEEP_DETAIL.
    mark_read(&id, now() as i64);
    store.sweep_closed();
    assert_eq!(job(&store, &id)["ids"].as_array().map(Vec::len), Some(40));
    let _ = fs::remove_dir_all(dir);
}

/// Card 271: Undo of a big Bin after the record was slimmed. The tab's Undo step holds the items
/// it read in the closed status, so it puts back every file; a tab that never read the detail
/// gets no results (its bar offers no Undo), never a partial list. Refused items survive the slim.
#[test]
fn undo_after_the_slim_puts_back_everything_or_is_not_offered() {
    let (dir, store, ids) = library(1500);
    let refused: Map<String, Value> = [(ids[0].clone(), json!("You can only view that."))].into_iter().collect();
    let id = store.create_batch("ann", &ids, &refused).unwrap();
    run(&store, &id);
    let read = store.batch_status(&id, &job(&store, &id));
    mark_read(&id, now() as i64 - KEEP_DETAIL - 1);
    let items: Vec<(String, String)> =
        read["results"].as_array().unwrap().iter().map(|r| (s(r, "bin").to_string(), s(r, "original").to_string())).collect();
    assert_eq!(items.len(), 1499);
    assert!(store.sweep_closed());
    let slim = job(&store, &id);
    assert!(slim.get("ids").is_none() && slim.get("results").is_none(), "{slim}");
    let late = store.batch_status(&id, &slim);
    assert_eq!(late["results"].as_array().map(Vec::len), Some(0), "a late reader gets no Undo items");
    assert_eq!(
        (&late["failed"], late["total"].as_u64(), late["binned"].as_u64()),
        (&read["failed"], read["total"].as_u64(), read["binned"].as_u64()),
        "{late}"
    );
    let back = restore_job(&store, &items);
    run(&store, &back);
    assert_eq!(job(&store, &back)["failed"].as_object().map_or(0, Map::len), 0);
    assert_eq!(one_place_each(&store, &ids), (0, 1500));
    let _ = fs::remove_dir_all(dir);
}

/// Card 535: many moved at once to where files were removed outside Starbase: those that land keep their own
/// id only; at the place of one that could not be moved the earlier id is as it was.
#[test]
fn many_moved_take_no_id_and_give_back_where_nothing_came() {
    let (dir, store, ids) = library(3);
    fs::create_dir_all(store.full("ann/Box")).unwrap();
    for n in 0..3 {
        fs::write(store.full(&format!("ann/Box/p{n}.jpg")), b"earlier").unwrap();
    }
    let index = store.synced_index().unwrap();
    let earlier: Vec<String> = (0..3).map(|n| index.iter().find(|(_, p)| **p == format!("ann/Box/p{n}.jpg")).unwrap().0.clone()).collect();
    for n in 0..3 {
        fs::remove_file(store.full(&format!("ann/Box/p{n}.jpg"))).unwrap();
    }
    let gone = store.full("ann/Pics/000/p1.jpg");
    super::super::tests::next_meanwhile(move || fs::remove_file(gone).unwrap());
    let id = move_job(&store, &ids, "ann/Box");
    run(&store, &id);
    let rec = job(&store, &id);
    assert_eq!(rec["failed"].as_object().unwrap().keys().collect::<Vec<_>>(), [&ids[1]], "control: {rec}");
    let index = store.load_index();
    for n in [0, 2] {
        assert_eq!(index.get(&ids[n]), Some(&format!("ann/Box/p{n}.jpg")));
        assert!(!index.contains_key(&earlier[n]), "p{n}: the earlier file's id");
    }
    assert_eq!(index.get(&earlier[1]).map(String::as_str), Some("ann/Box/p1.jpg"), "nothing came there");
    assert!(!store.full("ann/Box/p1.jpg").exists());
    let _ = fs::remove_dir_all(dir);
}

/// Card 535: three pictures in the Bin (the first without a recorded id), and at each one's place the id of
/// a later file that was removed outside Starbase. Returns the Bin's items and the later ids.
#[allow(clippy::type_complexity)]
fn binned_with_later_ids() -> (PathBuf, Store, Vec<String>, Vec<(String, String)>, Vec<String>) {
    let (dir, store, ids) = library(3);
    let items = bin_by_batch(&store, &ids);
    let mut bins = store.load_json(&store.bin_index_path());
    bins[&format!("ann/{}", items[0].0)]["files"] = json!({});
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    for (_, at) in &items {
        fs::write(store.full(at), b"later").unwrap();
    }
    let index = store.synced_index().unwrap();
    let later: Vec<String> = items.iter().map(|(_, at)| index.iter().find(|(_, p)| *p == at).unwrap().0.clone()).collect();
    assert!(later.iter().all(|l| !ids.contains(l)), "control");
    for (_, at) in &items {
        fs::remove_file(store.full(at)).unwrap();
    }
    (dir, store, ids, items, later)
}

/// Card 535: put back one by one or many at once, nothing has the id of what stood there later, and the ids
/// recorded in the Bin come back.
#[test]
fn what_is_put_back_takes_no_id_of_a_later_file() {
    for many in [true, false] {
        let (dir, store, ids, items, later) = binned_with_later_ids();
        if many {
            let id = restore_job(&store, &items);
            run(&store, &id);
        } else {
            for (name, at) in &items {
                let q: HashMap<String, String> =
                    [("space", "ann"), ("name", name), ("expect", at), ("exact", "1")].map(|(k, v)| (k.to_string(), v.to_string())).into();
                assert!(store.route_said("POST", &["bin".into(), "restore".into()], &q, None, b"").is_ok(), "{name}");
            }
        }
        let index = store.load_index();
        for (n, (_, at)) in items.iter().enumerate() {
            assert_eq!(fs::read(store.full(at)).unwrap(), b"x", "control: many {many}: {at} is back");
            assert!(!index.contains_key(&later[n]), "many {many}: the later file's id at {at}");
            assert_eq!(index.get(&ids[n]), (n > 0).then_some(at), "many {many}: its own id, when it was recorded");
        }
        let _ = fs::remove_dir_all(dir);
    }
}

/// Card 535: one thing could not be put back: the id of what stood at its place later is as it was. The
/// others are back without.
#[test]
fn a_put_back_that_did_not_happen_gives_the_ids_back() {
    for many in [true, false] {
        let (dir, store, ids, items, later) = binned_with_later_ids();
        let gone = store.bin("ann").join(&items[1].0);
        assert!(gone.is_file(), "control");
        super::super::tests::next_meanwhile(move || fs::remove_file(gone).unwrap());
        if many {
            let id = restore_job(&store, &items);
            run(&store, &id);
        } else {
            let q: HashMap<String, String> = [("space", "ann"), ("name", items[1].0.as_str())].map(|(k, v)| (k.to_string(), v.to_string())).into();
            assert!(store.route_said("POST", &["bin".into(), "restore".into()], &q, None, b"").is_err(), "refused");
        }
        let index = store.load_index();
        assert_eq!(index.get(&later[1]), Some(&items[1].1), "many {many}: nothing came there");
        assert!(!store.full(&items[1].1).exists(), "many {many}: no empty file stays behind");
        assert_eq!(index.contains_key(&later[2]), !many, "many {many}");
        assert_eq!(index.get(&ids[2]), many.then_some(&items[2].1), "many {many}");
        let _ = fs::remove_dir_all(dir);
    }
}

/// Card 586: the pictures went back, and then the job's own record couldn't be saved. What it counts is too little, so
/// its status says that it isn't sure, also long after its end. One that broke off before it moved anything is sure.
#[test]
fn a_restore_whose_record_cant_be_saved_isnt_sure() {
    for moved in [true, false] {
        let (dir, store, ids) = library(3);
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let items = bin_by_batch(&store, &ids);
        let id = restore_job(&store, &items);
        let block = store.meta().join("batches.json.tmp");
        let full = block.join("x");
        if moved {
            super::super::tests::next_meanwhile(move || fs::create_dir_all(full).unwrap());
        } else {
            fs::create_dir_all(full).unwrap();
        }
        let e = store.batch_step(&id).unwrap_err();
        fs::remove_dir_all(&block).unwrap(); // and has room again
        assert_eq!(one_place_each(&store, &ids), if moved { (0, 3) } else { (3, 0) }, "control");
        assert!(!store.stop_batch(&id, job(&store, &id), &e.to_string()));
        let sure = |when: &str| {
            let v = store.batch_status(&id, &job(&store, &id));
            assert_eq!((&v["state"], &v["restored"], v["unsure"] == json!(true)), (&json!("failed"), &json!(0), moved), "{when}: {v}");
        };
        sure("at its end");
        slim_job(&store, &id);
        sure("long after");
        store.recover_batches();
        sure("after a restart");
        let _ = fs::remove_dir_all(dir);
    }
}
