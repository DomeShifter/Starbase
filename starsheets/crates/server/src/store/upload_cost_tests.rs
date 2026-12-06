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
    // Killed between writing the whole list and removing the journal: the old journal stays.
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(true));
    store.save_index(&store.index()).unwrap();
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(false));
    assert!(j.exists(), "the simulated crash left the old journal");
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

/// The reviewer's case: upload X (journal X->A), move it to B (whole write X->B), crash before
/// the old journal is removed. The next load must not replay X->A over X->B.
#[test]
fn a_crash_after_a_whole_write_does_not_replay_old_lines_over_newer_values() {
    let dir = std::env::temp_dir().join(format!("starsheets-upgen-{}", random_hex(6)));
    let store = Store { root: dir.join("a"), keep: 3, spaces: true };
    let path = store.meta().join("changed.json");
    store.append_json(&path, "X", &json!("A")).unwrap();
    assert_eq!(store.load_json(&path)["X"], json!("A"));
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(true));
    store.save_json_unrelated(&path, &json!({"X": "B"})).unwrap();
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(false));
    assert!(journal_at(&path, 0).exists(), "the simulated crash left the old journal");
    let m = store.load_json(&path);
    assert_eq!(m["X"], json!("B"), "an old journal line was replayed over a newer value");
    assert!(!m.contains_key(GEN_KEY), "readers never see the generation");
    // Lines after the restart go on top; the next whole write removes every older journal.
    store.append_json(&path, "Y", &json!("C")).unwrap();
    let m = store.load_json(&path);
    assert_eq!((m["X"].clone(), m["Y"].clone()), (json!("B"), json!("C")));
    store.save_json_unrelated(&path, &Value::Object(m)).unwrap();
    assert!(!journal_at(&path, 0).exists() && !journal_at(&path, 1).exists());
    assert_eq!(store.load_json(&path).len(), 2);
    let _ = fs::remove_dir_all(dir);
}

/// A crash between starting the next generation and renaming the whole file loses no line.
#[test]
fn a_crash_before_the_rename_loses_no_line() {
    let dir = std::env::temp_dir().join(format!("starsheets-upgen-{}", random_hex(6)));
    let store = Store { root: dir.join("a"), keep: 3, spaces: true };
    let path = store.meta().join("changed.json");
    store.append_json(&path, "X", &json!("A")).unwrap();
    // As write_json does before its rename: the next generation starts, the file is still old.
    set_side_gen(&path, 1).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    let m = store.load_json(&path);
    assert_eq!((m["X"].clone(), m["Y"].clone()), (json!("A"), json!("B")));
    let _ = fs::remove_dir_all(dir);
}

/// A file written by main (no generation, no journal) loads unchanged and starts generation 0.
#[test]
fn a_file_from_main_loads_unchanged_and_upgrades() {
    let dir = std::env::temp_dir().join(format!("starsheets-upgen-{}", random_hex(6)));
    let store = Store { root: dir.join("a"), keep: 3, spaces: true };
    let path = store.meta().join("index.json");
    fs::create_dir_all(store.meta()).unwrap();
    let main = json!({"aa": "ann/x.txt", "bb": "ann/y.txt"});
    fs::write(&path, serde_json::to_vec_pretty(&main).unwrap()).unwrap();
    assert_eq!(Value::Object(store.load_json(&path)), main);
    // Never journaled: a whole write stays exactly main's format.
    store.save_json_unrelated(&path, &main).unwrap();
    assert_eq!(fs::read(&path).unwrap(), serde_json::to_vec_pretty(&main).unwrap());
    store.append_json(&path, "cc", &json!("ann/z.txt")).unwrap();
    assert_eq!(side_gen(&path), Some(0));
    let m = store.load_json(&path);
    assert_eq!(m.len(), 3);
    store.save_json_unrelated(&path, &Value::Object(m)).unwrap();
    assert_eq!(side_gen(&path), Some(1));
    assert!(!journal_at(&path, 0).exists());
    let raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw[GEN_KEY], json!(1));
    assert_eq!(store.load_json(&path).len(), 3);
    let _ = fs::remove_dir_all(dir);
}
