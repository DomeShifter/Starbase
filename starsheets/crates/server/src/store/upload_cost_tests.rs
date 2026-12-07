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
    // FOLD_LINES lines at most, then one whole write that removes the journal.
    let ids: Vec<String> = (0..2_000).map(|i| upload(&store, &format!("g{i}.txt"))).collect();
    let lines = fs::read(journal_of(&store.index_path())).map_or(0, |b| b.iter().filter(|c| **c == b'\n').count());
    assert!(lines < FOLD_LINES, "{lines} lines in the journal");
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

fn fresh(tag: &str) -> (PathBuf, Store, PathBuf) {
    let dir = std::env::temp_dir().join(format!("starsheets-up{tag}-{}", random_hex(6)));
    let store = Store { root: dir.join("a"), keep: 3, spaces: true };
    let path = store.meta().join("changed.json");
    (dir, store, path)
}

/// Journal files beside `path` (any generation) and its `.gen`.
fn journal_files(path: &Path) -> Vec<String> {
    let name = path.file_name().unwrap().to_str().unwrap().to_string();
    let mut v: Vec<String> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|f| f.starts_with(&format!("{name}.add")) || *f == format!("{name}.gen"))
        .collect();
    v.sort();
    v
}

/// A line a crash cut off as the very last thing written is skipped; later lines still read.
#[test]
fn a_cut_off_last_line_is_skipped() {
    let (dir, store, path) = fresh("cut");
    store.append_json(&path, "a", &json!(1)).unwrap();
    store.append_json(&path, "b", &json!(2)).unwrap();
    let j = journal_of(&path);
    let mut bytes = fs::read(&j).unwrap();
    bytes.extend_from_slice(b"\n[\"c\",{\"by\":\"an");
    fs::write(&j, bytes).unwrap();
    let m = store.load_json(&path);
    assert_eq!(m.len(), 2, "the cut line must not count: {m:?}");
    assert_eq!((m["a"].clone(), m["b"].clone()), (json!(1), json!(2)));
    store.append_json(&path, "d", &json!(4)).unwrap();
    assert_eq!(store.load_json(&path).len(), 3);
    let _ = fs::remove_dir_all(dir);
}

/// Replaying the journal gives the same map as saving the whole file after every change, also
/// across whole writes the journal's size starts, overwrites of a key, and a fold.
#[test]
fn replay_gives_the_same_map_as_a_whole_file_save() {
    let (d1, journaled, p1) = fresh("rj");
    let (d2, whole, p2) = fresh("rw");
    let mut expect = Map::new();
    for i in 0..4_000u32 {
        // Every third change overwrites an earlier key.
        let k = if i % 3 == 2 { format!("k{}", i / 7) } else { format!("k{i}") };
        let v = json!({"by": format!("u{}", i % 5), "at": i});
        expect.insert(k.clone(), v.clone());
        if journaled.append_json(&p1, &k, &v).unwrap() {
            journaled.save_json_unrelated(&p1, &Value::Object(journaled.load_json(&p1))).unwrap();
        }
    }
    whole.save_json_unrelated(&p2, &Value::Object(expect.clone())).unwrap();
    assert!(side_gen(&p1).unwrap() >= 1, "the journal was folded at least once");
    assert_eq!(journaled.load_json(&p1), expect);
    assert_eq!(whole.load_json(&p2), expect);
    assert_eq!(journaled.fold_journals().unwrap(), 1);
    assert_eq!(journaled.load_json(&p1), expect);
    let _ = (fs::remove_dir_all(d1), fs::remove_dir_all(d2));
}

/// Start and a clean stop fold every journal in: the file is then exactly what a server without
/// journals reads (no generation key, no `.gen`, no `.add.*`), through tmp + rename.
#[test]
fn folding_leaves_the_plain_format_an_older_version_reads() {
    let (dir, store) = big(1_000);
    let ids: Vec<String> = (0..300).map(|i| upload(&store, &format!("f{i}.txt"))).collect();
    // One whole write too, so the file carries a generation inside.
    store.save_index(&store.index()).unwrap();
    let more: Vec<String> = (0..20).map(|i| upload(&store, &format!("m{i}.txt"))).collect();
    let before = store.load_json(&store.index_path());
    assert!(!journal_files(&store.index_path()).is_empty());
    let folded = store.fold_journals().unwrap();
    eprintln!("card 276: folded {folded} file(s)");
    assert!(folded >= 1);
    for path in [store.index_path(), store.meta().join("changed.json")] {
        assert_eq!(journal_files(&path), Vec::<String>::new(), "{path:?}");
        assert!(!beside(&path, ".tmp").exists());
        // An older version reads the file alone.
        let raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(raw.get(GEN_KEY).is_none());
        assert_eq!(raw.as_object().unwrap(), &store.load_json(&path));
    }
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(store.index_path()).unwrap()).unwrap();
    assert_eq!(raw, before);
    assert_eq!(raw.len(), 1_320);
    assert!(ids.iter().chain(&more).all(|id| raw.contains_key(id)));
    // Nothing left to do on the next start; uploads go on in a fresh generation 0.
    assert_eq!(store.fold_journals().unwrap(), 0);
    snap::forget(&store.index_path());
    let last = upload(&store, "after.txt");
    assert_eq!(side_gen(&store.index_path()), Some(0));
    assert_eq!(store.index().len(), 1_321);
    assert!(store.index().contains_key(&last));
    let _ = fs::remove_dir_all(dir);
}

/// A fold cut off between its rename and removing the journals: the file already holds every
/// line, the journals are older than it (unread), and the next upload never reuses them.
#[test]
fn a_crash_mid_fold_loses_nothing_and_replays_nothing_stale() {
    let (dir, store, path) = fresh("fold");
    store.append_json(&path, "X", &json!("A")).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(true));
    store.fold_journals().unwrap();
    CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.set(false));
    assert!(journal_at(&path, 0).exists(), "the simulated crash left the journal");
    assert_eq!(store.load_json(&path).len(), 2);
    // Someone changes X with a whole write (as a move does), then X's old line must not return.
    let mut m = store.load_json(&path);
    m.insert("X".into(), json!("C"));
    store.save_json_unrelated(&path, &Value::Object(m)).unwrap();
    store.fold_journals().unwrap();
    store.append_json(&path, "Z", &json!("D")).unwrap();
    let m = store.load_json(&path);
    assert_eq!((m["X"].clone(), m["Y"].clone(), m["Z"].clone()), (json!("C"), json!("B"), json!("D")));
    let _ = fs::remove_dir_all(dir);
}

/// James rolls back after a crash (no clean stop): the older version reads the file alone, so it
/// misses the journal's lines and writes the file whole later. Upgrading again, its newer file
/// wins: no old line is replayed over what the older version changed.
#[test]
fn a_rollback_after_a_crash_then_upgrade_replays_nothing_stale() {
    let (dir, store, path) = fresh("roll");
    store.append_json(&path, "X", &json!("A")).unwrap();
    store.save_json_unrelated(&path, &Value::Object(store.load_json(&path))).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    // The older version: plain parse (the generation key is a number, which its readers skip),
    // one change, whole write (no journal handling), a moment later than the last line.
    let mut old: Map<String, Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(!old.contains_key("Y"), "documented loss: the older version never sees a journal line");
    old.remove(GEN_KEY);
    old.insert("X".into(), json!("C"));
    fs::write(&path, serde_json::to_vec_pretty(&Value::Object(old)).unwrap()).unwrap();
    let later = fs::metadata(journal_at(&path, 1)).unwrap().modified().unwrap() + std::time::Duration::from_secs(2);
    fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
    // Upgraded again: start folds; the older version's file wins.
    store.fold_journals().unwrap();
    let m = store.load_json(&path);
    assert_eq!(m["X"], json!("C"));
    assert!(!m.contains_key("Y"));
    assert_eq!(journal_files(&path), Vec::<String>::new());
    // The journal that was not replayed is set aside, never deleted.
    assert_eq!(skipped(&path).len(), 1);
    let _ = fs::remove_dir_all(dir);
}

/// Count trigger: the 500th line folds the journal into the whole file (temp + rename), so a
/// rollback after a crash could miss at most 499 uploads.
#[test]
fn the_500th_line_folds_the_journal() {
    let (dir, store) = big(1_000);
    let path = store.index_path();
    let ids: Vec<String> = (0..FOLD_LINES - 1).map(|i| upload(&store, &format!("c{i}.txt"))).collect();
    assert_eq!(side_gen(&path), Some(0));
    assert!(journal_at(&path, 0).exists());
    let last = upload(&store, "c-last.txt");
    assert_eq!(side_gen(&path), Some(1), "the 500th line wrote the whole file");
    assert!(!journal_at(&path, 0).exists() && !journal_at(&path, 1).exists());
    assert!(!beside(&path, ".tmp").exists());
    // The file alone (as an older version reads it) holds every id.
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(ids.iter().chain([&last]).all(|id| raw.contains_key(id)));
    let _ = fs::remove_dir_all(dir);
}

/// Time trigger: a line waits no longer than FOLD_AGE; the server's timer calls fold_if_due.
#[test]
fn a_line_older_than_the_fold_age_is_folded_by_the_timer() {
    let (dir, store) = big(1_000);
    let path = store.index_path();
    let id = upload(&store, "t.txt");
    assert_eq!(FOLD_AGE, std::time::Duration::from_secs(60));
    assert_eq!(store.fold_if_due(FOLD_AGE).unwrap(), 0, "a fresh line waits");
    assert!(journal_at(&path, 0).exists());
    // As the timer sees it once the line is FOLD_AGE old.
    assert!(store.fold_if_due(std::time::Duration::ZERO).unwrap() >= 1);
    assert_eq!(journal_files(&path), Vec::<String>::new());
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(raw.contains_key(&id) && raw.get(GEN_KEY).is_none());
    // Nothing pending: the timer does nothing.
    assert_eq!(store.fold_if_due(std::time::Duration::ZERO).unwrap(), 0);
    let _ = fs::remove_dir_all(dir);
}

/// Journals set aside (not replayed) beside `path`.
fn skipped(path: &Path) -> Vec<PathBuf> {
    let name = format!("{}.skipped.", path.file_name().unwrap().to_str().unwrap());
    fs::read_dir(path.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_str().unwrap().starts_with(&name)).map(|e| e.path()).collect()
}

fn set_mtime(p: &Path, t: std::time::SystemTime) {
    fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
}

/// Review HIGH 1: a reader without the store lock (a sharing view, a public link) stamps and
/// reads the id map, an upload's line and put land, then the reader stores its older copy. The
/// next whole write must still keep the uploaded id (and so its journal must not go unread).
#[test]
fn a_stale_reader_copy_stored_after_an_upload_does_not_drop_its_id() {
    let (dir, store) = big(1_000);
    let path = store.index_path();
    let old = (*store.index()).clone();
    snap::forget(&path);
    let mut id = String::new();
    let got = snap::get(&path, || {
        // Between the reader's stamp and its insert: the upload, complete.
        id = upload(&store, "race.txt");
        old.clone()
    });
    assert!(!got.contains_key(&id), "the reader's own copy is the old one");
    // A whole write of the id map (as a move does) starts from what memory says.
    store.save_index(&store.load_index()).unwrap();
    snap::forget(&path);
    assert!(store.index().contains_key(&id), "the whole write dropped the uploaded id");
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(raw.contains_key(&id));
    let _ = fs::remove_dir_all(dir);
}

/// Review MEDIUM 2: the clock stepped back, so the journal looks older than its file. Lines are
/// replayed by content (the file `.gen` vouches for), not by time.
#[test]
fn a_journal_older_than_its_file_by_the_clock_is_still_replayed() {
    let (dir, store, path) = fresh("skew");
    store.append_json(&path, "X", &json!("A")).unwrap();
    store.save_json_unrelated(&path, &Value::Object(store.load_json(&path))).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    let file_t = fs::metadata(&path).unwrap().modified().unwrap();
    set_mtime(&journal_of(&path), file_t - std::time::Duration::from_secs(3600));
    let m = store.load_json(&path);
    assert_eq!((m["X"].clone(), m["Y"].clone()), (json!("A"), json!("B")));
    store.fold_journals().unwrap();
    assert_eq!(store.load_json(&path).len(), 2);
    assert!(skipped(&path).is_empty());
    let _ = fs::remove_dir_all(dir);
}

/// Review MEDIUM 2: a restore of the whole meta folder that loses modified times (the journal
/// copied before its file, every time new) replays every line.
#[test]
fn a_restore_that_loses_modified_times_replays_every_line() {
    let (dir, store) = big(1_000);
    let ids: Vec<String> = (0..30).map(|i| upload(&store, &format!("r{i}.txt"))).collect();
    let (dir2, copy, _) = fresh("restore");
    fs::create_dir_all(copy.meta()).unwrap();
    let mut names: Vec<_> = fs::read_dir(store.meta()).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name()).collect();
    // Journals first, then the files: each journal ends up older than its file.
    names.sort_by_key(|n| !n.to_str().unwrap().contains(".add."));
    let base = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    for (i, n) in names.iter().enumerate() {
        let to = copy.meta().join(n);
        fs::copy(store.meta().join(n), &to).unwrap();
        set_mtime(&to, base + std::time::Duration::from_secs(i as u64 * 60));
    }
    let index = copy.load_json(&copy.index_path());
    assert!(ids.iter().all(|id| index.contains_key(id)), "a restored line was dropped");
    assert!(copy.fold_journals().unwrap() >= 1);
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(copy.index_path()).unwrap()).unwrap();
    assert!(ids.iter().all(|id| raw.contains_key(id)));
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(dir2));
}

/// Review MEDIUM 3: the whole file is flushed before its rename, and the rename is flushed
/// before any journal is removed.
#[test]
fn a_whole_write_flushes_before_the_rename_and_before_journals_go() {
    let (dir, store, path) = fresh("sync");
    store.append_json(&path, "X", &json!("A")).unwrap();
    EVENTS.with(|v| v.borrow_mut().clear());
    store.save_json_unrelated(&path, &Value::Object(store.load_json(&path))).unwrap();
    let ev = EVENTS.with(|v| v.borrow().clone());
    let at = |e: &str| ev.iter().position(|x| *x == e).unwrap_or_else(|| panic!("no {e} in {ev:?}"));
    assert!(at("sync tmp") < at("rename"), "{ev:?}");
    assert!(at("rename") < at("sync dir") && at("sync dir") < at("remove journals"), "{ev:?}");
    assert!(!journal_at(&path, 0).exists());
    let _ = fs::remove_dir_all(dir);
}

/// Review MEDIUM 3: a file a power cut left empty (or cut off) is read from its flushed `.tmp`.
#[test]
fn an_empty_file_is_read_from_its_tmp_with_its_journal() {
    let (dir, store, path) = fresh("tmp");
    store.append_json(&path, "X", &json!("A")).unwrap();
    store.save_json_unrelated(&path, &Value::Object(store.load_json(&path))).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    fs::copy(&path, beside(&path, ".tmp")).unwrap();
    fs::write(&path, b"").unwrap();
    let m = store.load_json(&path);
    assert_eq!((m.get("X"), m.get("Y")), (Some(&json!("A")), Some(&json!("B"))));
    let _ = fs::remove_dir_all(dir);
}

/// Review MEDIUM 3: damaged with journals beside it and no `.tmp`: refused (logged), never read
/// as an empty map that a whole write or a fold then makes permanent.
#[test]
fn a_damaged_file_with_journals_is_refused_not_emptied() {
    let (dir, store, path) = fresh("bad");
    store.append_json(&path, "X", &json!("A")).unwrap();
    store.save_json_unrelated(&path, &Value::Object(store.load_json(&path))).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    for broken in [&b""[..], &b"{\"cut"[..]] {
        fs::write(&path, broken).unwrap();
        let _ = store.load_json(&path);
        assert!(store.save_json_unrelated(&path, &json!({"Z": 1})).is_err(), "a whole write went over a damaged file");
        assert!(store.append_json(&path, "Z", &json!(1)).is_err());
        assert_eq!(store.fold_journals().unwrap(), 0);
        assert_eq!(fs::read(&path).unwrap(), broken, "the damaged file was overwritten");
        assert!(journal_of(&path).exists(), "the journal was removed");
    }
    // Mended by hand: it works again.
    fs::write(&path, br#"{"X": "A"}"#).unwrap();
    store.save_json_unrelated(&path, &json!({"X": "A"})).unwrap();
    let _ = fs::remove_dir_all(dir);
}

/// Review LOW 4: `.gen` unreadable: the next line folds first, so lines the journals hold are
/// kept; `.gen` missing: journals nobody vouches for are set aside, not deleted.
#[test]
fn a_missing_or_damaged_gen_never_deletes_journal_lines() {
    let (dir, store, path) = fresh("gen");
    store.append_json(&path, "X", &json!("A")).unwrap();
    store.save_json_unrelated(&path, &Value::Object(store.load_json(&path))).unwrap();
    store.append_json(&path, "Y", &json!("B")).unwrap();
    fs::write(beside(&path, ".gen"), b"garbage").unwrap();
    store.append_json(&path, "Z", &json!("C")).unwrap();
    let m = store.load_json(&path);
    assert_eq!((m.get("X"), m.get("Y"), m.get("Z")), (Some(&json!("A")), Some(&json!("B")), Some(&json!("C"))));
    // `.gen` gone: the journal holding W is kept aside.
    store.append_json(&path, "W", &json!("D")).unwrap();
    let held = fs::read(journal_of(&path)).unwrap();
    fs::remove_file(beside(&path, ".gen")).unwrap();
    store.append_json(&path, "V", &json!("E")).unwrap();
    let kept = skipped(&path);
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(&kept[0]).unwrap(), held);
    assert_eq!(store.load_json(&path).get("V"), Some(&json!("E")));
    let _ = fs::remove_dir_all(dir);
}

/// Review LOW 5: after the last fold on a clean stop, a background writer's line (live edits,
/// photo exports) is written whole: the folder stays in the plain format.
#[test]
fn a_line_after_the_stop_fold_is_written_whole() {
    let (dir, store) = big(100);
    let id = upload(&store, "s.txt");
    assert!(store.fold_journals_at_stop().unwrap() >= 1);
    crate::spaces::note_changed(&store, &id, "ann").unwrap();
    let path = store.meta().join("changed.json");
    assert_eq!(journal_files(&path), Vec::<String>::new());
    let raw: Map<String, Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(raw.contains_key(&id) && raw.get(GEN_KEY).is_none());
    let _ = fs::remove_dir_all(dir);
}

/// Re-review N1: one read of the id list fails (a network share blip). The empty map it gave is
/// not kept, and a whole write built on it (a move, a rename) is refused: every id survives.
#[test]
fn a_failed_read_of_the_id_list_never_replaces_it_with_an_empty_one() {
    let (dir, store) = big(1_000);
    let path = store.index_path();
    let ids: Vec<String> = (0..20).map(|i| upload(&store, &format!("n{i}.txt"))).collect();
    snap::forget(&path);
    FAIL_READ.with(|f| *f.borrow_mut() = Some(path.clone()));
    assert!(store.index().is_empty(), "the injected failure reads as nothing");
    // The empty copy was not kept: the next read is the real list.
    assert_eq!(store.index().len(), 1_020);
    // A whole write built on the failed read is refused.
    FAIL_READ.with(|f| *f.borrow_mut() = Some(path.clone()));
    let empty = store.load_index();
    assert!(store.save_index(&empty).is_err(), "an empty map went over the id list");
    // A rename right after a failed read: refused or done, never losing ids.
    FAIL_READ.with(|f| *f.borrow_mut() = Some(path.clone()));
    let q: HashMap<String, String> = [("name".to_string(), "renamed.txt".to_string())].into();
    let _ = store.route("POST", &["files".into(), ids[0].clone(), "rename".into()], &q, None, b"");
    snap::forget(&path);
    let all = store.index();
    assert!(all.len() >= 1_020 && ids.iter().all(|id| all.contains_key(id)), "ids lost: {}", all.len());
    // Once the list reads again, a rename works.
    let r = store.route("POST", &["files".into(), ids[1].clone(), "rename".into()], &q, None, b"");
    assert!(r.is_ok(), "rename after the blip: {:?}", r.map(|_| ()));
    snap::forget(&path);
    assert!(store.index().len() >= 1_020);
    let raw = store.load_json(&path);
    assert!(ids.iter().all(|id| raw.contains_key(id)));
    let _ = fs::remove_dir_all(dir);
}

/// Re-review N2: a whole write that fails after its `.tmp` was written leaves no `.tmp`.
#[test]
fn a_failed_whole_write_leaves_no_tmp() {
    let (dir, store, path) = fresh("n2");
    store.append_json(&path, "X", &json!("A")).unwrap();
    // The rename fails: a folder with something in it sits where the file goes.
    fs::create_dir_all(path.join("x")).unwrap();
    assert!(store.save_json_unrelated(&path, &json!({"X": "B"})).is_err());
    assert!(!beside(&path, ".tmp").exists(), "a .tmp was left behind");
    assert!(store.fold_journals().is_err() || !beside(&path, ".tmp").exists());
    assert!(!beside(&path, ".tmp").exists());
    let _ = fs::remove_dir_all(dir);
}
