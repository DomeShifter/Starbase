//! Card 364 slice 3: the full list's rows are structs written straight into the reply, and the
//! bytes are exactly the ones the old `json!` row per file gave (same keys, same order, same
//! numbers), with and without spaces, a notebook's count, odd names and folder ids.

use super::*;

/// The old `list_rows` (before card 364 slice 3), word for word: one `json!` value per file.
fn old_list_rows(s: &Store, snap: ListSnap) -> Value {
    let ListSnap { files, folders, ids, folder_ids } = snap;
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
        return json!({"files": out, "folders": folders, "folder_ids": by_path});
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
        assert_eq!(
            String::from_utf8_lossy(&old),
            String::from_utf8_lossy(&new),
            "spaces {spaces}: the new rows must give the old bytes exactly"
        );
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
