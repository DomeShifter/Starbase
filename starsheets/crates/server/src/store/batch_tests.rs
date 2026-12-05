//! Card 189 slice 2: many files to the Bin as one job.

use super::*;

/// A library of `n` small pictures in ann's space; returns the store and every picture's id in
/// path order.
fn library(n: usize) -> (PathBuf, Store, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("starsheets-batch-{}", random_hex(6)));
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
    let index = store.synced_index().unwrap();
    let mut pics: Vec<(String, String)> = index.into_iter().filter(|(_, p)| p.starts_with("ann/Pics/")).map(|(id, p)| (p, id)).collect();
    pics.sort();
    assert_eq!(pics.len(), n);
    (dir, store, pics.into_iter().map(|(_, id)| id).collect())
}

fn job(store: &Store, id: &str) -> Value {
    store.load_batches().remove(id).unwrap()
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
    let r = store.route_bin("POST", &["bin".into(), "restore".into()], &q, &mut index);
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
        store.route_batch("POST", &path(&[&id, "cancel"]), &[("who".to_string(), "bob".to_string())].into(), b"").err().map(|b| b.code),
        Some(404),
        "only ann's"
    );
    assert!(store.route_batch("POST", &path(&[&id, "cancel"]), &q, b"").is_ok());
    assert!(!store.batch_step(&id).unwrap());
    let rec = job(&store, &id);
    assert_eq!(s(&rec, "state"), "cancelled");
    assert_eq!(store.batch_status(&id, &rec)["results"].as_array().unwrap().len(), BIN_CHUNK);
    assert_eq!(one_place_each(&store, &ids), (BIN_CHUNK, 600 - BIN_CHUNK));
    assert_eq!(store.route_batch("POST", &path(&[&id, "cancel"]), &q, b"").err().map(|b| b.code), Some(409));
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
    let mut rec = job(&store, &id);
    let paths: Vec<String> = ids[..BIN_CHUNK].iter().map(|i| store.load_index()[i].clone()).collect();
    let mut index = store.load_index();
    assert!(store.to_bin_many(&paths, &mut index).iter().all(Result::is_ok));
    rec["chunk"] = json!(true);
    store.save_batch(&id, &rec).unwrap();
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
