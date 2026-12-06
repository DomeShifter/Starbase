//! Card 276: an upload costs the same in a big library (one journal line, not a rewrite of the
//! whole id list and changed.json), and a crash mid-burst loses no id and lists none twice.

use super::*;

/// A store whose id list and changed.json already hold `n` entries (as a big library has).
fn big(n: usize) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("starsheets-upcost-{}", random_hex(6)));
    let root = dir.join("a");
    fs::create_dir_all(root.join("ann/Up")).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let ids: Index = (0..n).map(|i| (format!("{i:08x}"), format!("ann/Pics/{:03}/p{i}.jpg", i / 1000))).collect();
    store.save_index(&ids).unwrap();
    let changed: Map<String, Value> = ids.keys().map(|k| (k.clone(), json!({"by": "ann", "at": 1}))).collect();
    store.save_json_unrelated(&store.meta().join("changed.json"), &Value::Object(changed)).unwrap();
    (dir, store)
}

fn upload(store: &Store, name: &str) -> String {
    let q: HashMap<String, String> = [("folder", "ann/Up"), ("name", name), ("as_is", "1")].map(|(k, v)| (k.to_string(), v.to_string())).into();
    match store.route("POST", &["files".into()], &q, None, name.as_bytes()) {
        Ok(Reply::Json(v, 201)) => v["id"].as_str().unwrap().to_string(),
        other => panic!("upload {name}: {:?}", other.map(|_| ())),
    }
}

/// Bytes the meta files take now (what a burst wrote shows as their growth or rewrites).
fn meta_bytes(store: &Store) -> u64 {
    fs::read_dir(store.meta()).unwrap().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// Uploads `k` files into a library of `n`; returns (µs per upload, index rewrites, bytes the
/// whole-file writes would have cost).
fn burst(n: usize, k: usize) -> (u128, usize, Store, PathBuf, Vec<String>) {
    let (dir, store) = big(n);
    let index_mtime = fs::metadata(store.index_path()).unwrap().modified().unwrap();
    let changed = store.meta().join("changed.json");
    let changed_mtime = fs::metadata(&changed).unwrap().modified().unwrap();
    let gen0 = crate::sharing::access_gen(&store.root);
    let t = std::time::Instant::now();
    let mut ids = Vec::new();
    for i in 0..k {
        let id = upload(&store, &format!("f{i}.txt"));
        crate::spaces::note_changed(&store, &id, "ann").unwrap();
        ids.push(id);
    }
    let per = t.elapsed().as_micros() / k as u128;
    let rewrites = usize::from(fs::metadata(store.index_path()).unwrap().modified().unwrap() != index_mtime)
        + usize::from(fs::metadata(&changed).unwrap().modified().unwrap() != changed_mtime);
    // Who changed a file decides nobody's access: the kept permission views stay valid.
    assert_eq!(crate::sharing::access_gen(&store.root), gen0, "an upload threw away the permission views");
    (per, rewrites, store, dir, ids)
}

#[test]
fn an_upload_writes_a_line_not_the_whole_lists() {
    let before_small = meta_bytes(&big(1_000).1);
    let (small_us, small_rw, small, d1, _) = burst(1_000, 200);
    let small_bytes = meta_bytes(&small) - before_small;
    let (big_us, big_rw, store, d2, ids) = burst(46_000, 200);
    let big_bytes = meta_bytes(&store) - meta_bytes(&big(46_000).1);
    let (small_per, big_per) = (small_bytes / 200, big_bytes / 200);
    eprintln!("card 276: per upload {small_us} us at 1k, {big_us} us at 46k; bytes written per upload {small_per} at 1k, {big_per} at 46k");
    // No whole rewrite of the 2 MB id list or 3 MB changed.json in a 200-file burst.
    assert_eq!((small_rw, big_rw), (0, 0));
    assert!(big_bytes / 200 < 200, "each upload should add one short line, added {} bytes", big_bytes / 200);
    // Every new id is there for a fresh read (memory dropped: as after a restart) and in memory.
    snap::forget(&store.index_path());
    let index = store.index();
    assert_eq!(index.len(), 46_200);
    assert!(ids.iter().all(|id| index.get(id).is_some_and(|p| p.starts_with("ann/Up/f"))));
    assert_eq!(crate::spaces::last_change(&store, &ids[7]).map(|c| c.0), Some("ann".to_string()));
    let _ = (fs::remove_dir_all(d1), fs::remove_dir_all(d2));
}

#[test]
fn the_journal_is_folded_in_once_it_grows() {
    let (dir, store) = big(100);
    // 64 KiB of lines at most, then one whole write that removes the journal.
    let ids: Vec<String> = (0..2_000).map(|i| upload(&store, &format!("g{i}.txt"))).collect();
    assert!(fs::metadata(journal_of(&store.index_path())).map_or(0, |m| m.len()) <= 64 * 1024 + 100);
    snap::forget(&store.index_path());
    let index = store.index();
    assert_eq!(index.len(), 2_100);
    assert!(ids.iter().all(|id| index.contains_key(id)));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_crash_mid_burst_loses_no_id_and_lists_none_twice() {
    let (dir, store) = big(1_000);
    let first: Vec<String> = (0..50).map(|i| upload(&store, &format!("a{i}.txt"))).collect();
    // Killed while writing a line: half a line is left at the end of the journal.
    let j = journal_of(&store.index_path());
    let mut bytes = fs::read(&j).unwrap();
    bytes.extend_from_slice(b"\n[\"deadbeef\",\"ann/Up/hal");
    fs::write(&j, bytes).unwrap();
    // Restarted: memory is gone; uploads go on after the cut line.
    snap::forget(&store.index_path());
    let more: Vec<String> = (0..50).map(|i| upload(&store, &format!("b{i}.txt"))).collect();
    // Killed between writing the whole list and removing the journal: its lines are read again.
    let journal = fs::read(&j).unwrap();
    store.save_index(&store.index()).unwrap();
    fs::write(&j, journal).unwrap();
    snap::forget(&store.index_path());
    let index = store.index();
    assert_eq!(index.len(), 1_100, "the cut line must not count");
    for id in first.iter().chain(&more) {
        assert!(index.contains_key(id), "lost {id}");
    }
    // Each uploaded file is listed once.
    let up: Vec<&String> = index.values().filter(|p| p.starts_with("ann/Up/")).collect();
    let unique: BTreeSet<&&String> = up.iter().collect();
    assert_eq!((up.len(), unique.len()), (100, 100));
    let _ = fs::remove_dir_all(dir);
}
