//! Card 364 slice 3: the full list's rows are structs written straight into the reply, and the
//! bytes are exactly the ones the old `json!` row per file gave (same keys, same order, same
//! numbers), with and without spaces, a notebook's count, odd names and folder ids.

use super::*;

/// The old `list_rows` (before card 364 slice 3), word for word: one `json!` value per file.
fn old_list_rows(s: &Store, snap: ListSnap) -> Value {
    let ListSnap { files, folders, ids, folder_ids, .. } = snap;
    let mut out = Vec::with_capacity(files.len());
    let mut kept_paths = Vec::with_capacity(files.len());
    for path in &files {
        let Ok(m) = fs::metadata(s.full(path)) else { continue };
        let (secs, ns) = mtime(&m);
        let version = format!("{ns:x}-{:x}", m.len());
        let mut row = json!({
            "id": ids.get(path).map(|s| s.as_str()).unwrap_or(""),
            "name": base_of(path), "folder": parent_of(path), "modified": secs,
            "size": m.len(), "version": version,
        });
        add_notebook_count(&mut row, path, &s.full(path), &version, m.len());
        out.push(row);
        kept_paths.push(path);
    }
    let now = s.index();
    let mut at = 0;
    out.retain(|row| {
        let path = kept_paths[at];
        at += 1;
        let id = row["id"].as_str().unwrap_or("");
        id.is_empty() || now.get(id).is_some_and(|p| p == path)
    });
    if let Some(ids) = folder_ids {
        let by_path: HashMap<String, String> = ids.into_iter().map(|(id, path)| (path, id)).collect();
        // Card 616 added the folders' own dates.
        return json!({"files": out, "folders": &folders, "folder_ids": by_path, "folder_dates": s.folder_dates(&folders)});
    }
    json!({"files": out, "folders": folders})
}

fn seeded(tag: &str, spaces: bool) -> Store {
    let dir = crate::testapp::temp_folder(&format!("starsheets-s364c-{tag}"));
    let s = Store { root: dir.clone(), keep: 3, spaces };
    fs::create_dir_all(s.meta()).unwrap();
    let files: &[(&str, &[u8])] = &[
        ("ann/a.xlsx", b"x"),
        ("ann/Work/b \"quoted\" \\ name.csv", b"a,b\n1,2\n"),
        ("ann/Work/Old/c\u{e9}\u{1f600}.txt", b"hello there"),
        ("ann/Notes/Book.notes", br#"{"format":1,"notes":[{},{"state":"archived"},{}]}"#),
        ("ann/Notes/Broken.notes", b"not a notebook"),
        ("bob/empty.txt", b""),
    ];
    for (f, body) in files {
        let full = s.full(f);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, body).unwrap();
    }
    fs::create_dir_all(s.full("ann/Empty folder")).unwrap();
    s
}

fn both(s: &Store) -> (Vec<u8>, Vec<u8>) {
    let new = s.list_rows(s.list_snapshot(&mut s.load_index()).unwrap()).to_bytes();
    let old = serde_json::to_vec(&old_list_rows(s, s.list_snapshot(&mut s.load_index()).unwrap())).unwrap();
    (old, new)
}

#[test]
fn the_rows_give_the_same_bytes_as_the_old_value_per_file() {
    for spaces in [true, false] {
        let s = seeded(&format!("same-{spaces}"), spaces);
        let (old, new) = both(&s);
        // Positive control: the list really has rows, the notebook count and (with spaces) folder ids.
        let v: Value = serde_json::from_slice(&new).unwrap();
        let files = v["files"].as_array().unwrap();
        assert_eq!(files.len(), 6, "spaces {spaces}: every file listed: {v}");
        let book = files.iter().find(|f| f["name"] == "Book.notes").unwrap();
        assert_eq!(book["notes"], json!(2), "the notebook's active-note count is in its row");
        assert!(files.iter().find(|f| f["name"] == "Broken.notes").unwrap().get("notes").is_none());
        assert_eq!(v.get("folder_ids").is_some(), spaces, "folder ids only with spaces: {v}");
        assert_eq!(String::from_utf8_lossy(&old), String::from_utf8_lossy(&new), "spaces {spaces}: the new rows must give the old bytes exactly");
        fs::remove_dir_all(&s.root).ok();
    }
}

#[test]
fn a_shared_files_row_gives_the_same_value_as_before() {
    let s = seeded("file-row", true);
    let path = "ann/Notes/Book.notes";
    let full = s.safe_file(path).unwrap();
    let m = fs::metadata(&full).unwrap();
    let (secs, ns) = mtime(&m);
    let version = format!("{ns:x}-{:x}", m.len());
    let mut old = json!({
        "id": "abc", "name": base_of(path), "folder": parent_of(path), "modified": secs,
        "size": m.len(), "version": version,
    });
    add_notebook_count(&mut old, path, &full, &version, m.len());
    let new = s.file_row("abc", path).unwrap();
    assert_eq!(serde_json::to_vec(&old).unwrap(), serde_json::to_vec(&new).unwrap());
    assert!(s.file_row("abc", "ann/Notes").is_none(), "a folder is not a file row");
    fs::remove_dir_all(&s.root).ok();
}

/// "files" lands where a sorted map puts it, whatever other keys the reply has.
#[test]
fn files_sits_where_a_sorted_map_puts_it() {
    let rest: Map<String, Value> = [("admin", json!(true)), ("folders", json!(["a"])), ("extra_folders", json!([])), ("people", json!([]))]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let list = FileList { files: Vec::new(), rest: rest.clone() };
    let mut want = rest;
    want.insert("files".into(), json!([]));
    assert_eq!(list.to_bytes(), serde_json::to_vec(&Value::Object(want)).unwrap());
    let only = FileList { files: Vec::new(), rest: Map::new() };
    assert_eq!(only.to_bytes(), b"{\"files\":[]}");
}

/// Sets a folder's own date (seconds since 1970, also before it).
pub(crate) fn date_folder(full: &std::path::Path, secs: i64) {
    let by = std::time::Duration::from_secs(secs.unsigned_abs());
    let at = if secs < 0 { UNIX_EPOCH - by } else { UNIX_EPOCH + by };
    fs::File::open(full).unwrap().set_modified(at).unwrap();
}

/// Card 616: a folder whose date can't be read has none (never 0), and the list still comes.
#[test]
fn a_folder_that_cannot_be_read_has_no_date_and_the_list_still_comes() {
    let s = seeded("folder-dates", true);
    date_folder(&s.full("ann/Empty folder"), 1_700_000_000);
    date_folder(&s.full("ann/Work"), 1_600_000_000);
    date_folder(&s.full("ann/Notes"), -86_400);
    fs::create_dir_all(s.full("ann/Going")).unwrap();
    let snap = s.list_snapshot(&mut s.load_index()).unwrap();
    // Between the walk and the dates: one folder goes, one can't be read for a moment.
    fs::remove_dir(s.full("ann/Going")).unwrap();
    tests::STAT_FAILS.with(|f| f.borrow_mut().push("ann/Work".into()));
    let v = s.list_rows(snap).to_value();
    tests::STAT_FAILS.with(|f| f.borrow_mut().clear());
    let dates = v["folder_dates"].as_object().unwrap();
    assert_eq!(dates.get("ann/Empty folder"), Some(&json!(1_700_000_000)));
    for none in ["ann/Work", "ann/Going", "ann/Notes"] {
        assert!(v["folders"].as_array().unwrap().contains(&json!(none)), "{none} is in the list");
        assert_eq!(dates.get(none), None, "{none}: unknown is left out");
    }
    assert_eq!(v["files"].as_array().unwrap().len(), 6, "every file is listed all the same");
    fs::remove_dir_all(&s.root).ok();
}

/// What the folders' dates add to making the list (card 616). Not a check: run by hand with
/// `--release -- --ignored --nocapture`; old and new by turns.
#[test]
#[ignore]
fn bench_folder_dates() {
    for (folders, files) in [(1_000, 10_000), (5_000, 20_000), (20_000, 20_000)] {
        let s = seeded(&format!("bench-{folders}"), true);
        for i in 0..folders {
            fs::create_dir_all(s.full(&format!("ann/Year {}/Folder {i}", i % 50))).unwrap();
        }
        for i in 0..files {
            fs::write(s.full(&format!("ann/Year {}/Folder {}/File {i}.txt", (i % folders) % 50, i % folders)), b"x").unwrap();
        }
        let mut ms: [Vec<f64>; 2] = Default::default();
        for turn in 0..42 {
            let t = std::time::Instant::now();
            let snap = s.list_snapshot(&mut s.load_index()).unwrap();
            let all = snap.folders.clone();
            let mut list = s.list_rows(snap);
            let whole = t.elapsed();
            // The old way: the same work less the dates (read, and put in the reply).
            let t = std::time::Instant::now();
            let dates = json!(s.folder_dates(&all));
            let added = t.elapsed();
            assert_eq!(list.rest.remove("folder_dates"), Some(dates));
            if turn > 1 {
                ms[0].push((whole - added).as_secs_f64() * 1000.0);
                ms[1].push(whole.as_secs_f64() * 1000.0);
            }
        }
        for (what, mut all) in ["before", "after"].into_iter().zip(ms) {
            all.sort_by(f64::total_cmp);
            let at = |q: usize| all[all.len() * q / 4];
            eprintln!("BENCH {folders} folders, {files} files | {what}: {:.1} ms ({:.1}-{:.1}) N={}", at(2), at(1), at(3), all.len());
        }
        fs::remove_dir_all(&s.root).ok();
    }
}
