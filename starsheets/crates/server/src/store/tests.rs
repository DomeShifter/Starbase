use super::*;

/// Card 312 S1: store folders whose next walk (in any thread) takes this long after reading
/// the tree, as a slow network share does; each entry is used once.
pub(crate) static SLOW_WALK: std::sync::Mutex<Vec<(PathBuf, std::time::Duration)>> = std::sync::Mutex::new(Vec::new());

/// Card 312 S5: per store folder, how many walked files the full list has brought in line
/// UNDER the store lock (`list_apply`); a list whose walk matches the saved ids adds none.
pub(crate) static APPLIED: std::sync::Mutex<Vec<(PathBuf, usize)>> = std::sync::Mutex::new(Vec::new());

pub(super) fn note_apply(root: &Path, files: usize) {
    APPLIED.lock().unwrap_or_else(|e| e.into_inner()).push((root.to_path_buf(), files));
}

/// Walked files brought in line under the lock so far for store folder `root`.
pub(crate) fn applied(root: &Path) -> usize {
    APPLIED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(r, _)| r == root).map(|(_, n)| n).sum()
}

/// Card 364: the store folder of every reading of the whole tree made while that thread held a store
/// lock (everybody's saves wait for it).
static WALKED_LOCKED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// How many of those there were so far for store folder `root`.
pub(crate) fn walks_under_lock(root: &Path) -> usize {
    WALKED_LOCKED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| *r == root).count()
}

pub(super) fn slow_walk(root: &Path) {
    if failed_reads::lock_held() {
        WALKED_LOCKED.lock().unwrap_or_else(|e| e.into_inner()).push(root.to_path_buf());
    }
    let wait = {
        let mut all = SLOW_WALK.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().position(|(r, _)| r == root).map(|i| all.remove(i).1)
    };
    if let Some(d) = wait {
        std::thread::sleep(d);
    }
}

#[test]
fn card125_notebook_count_is_active_notes_and_follows_the_file_version() {
    let book = br#"{"format":1,"notes":[{"id":"a","text":"long body"},{"id":"b","state":"active"},{"id":"c","state":"archived"},{"id":"d","state":"binned"}]}"#;
    assert_eq!(count_active_notes(book), Some(2), "archived and binned notes are not counted");
    assert_eq!(count_active_notes(br#"{"format":1}"#), Some(0));
    assert_eq!(count_active_notes(br#"{"format":0,"notes":[]}"#), None, "not a notebook");
    assert_eq!(count_active_notes(b"not json"), None);
    assert!(is_notebook("ada/Home.notes") && is_notebook("ada/Home.NOTES") && !is_notebook("ada/notes.txt"));
    let dir = crate::testapp::temp_folder("card125-count");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Home.notes");
    fs::write(&file, book).unwrap();
    assert_eq!(notebook_count(&file, "v1", book.len() as u64), Some(2));
    fs::write(&file, br#"{"format":1,"notes":[]}"#).unwrap();
    assert_eq!(notebook_count(&file, "v1", 1), Some(2), "same version: the remembered count");
    assert_eq!(notebook_count(&file, "v2", 1), Some(0), "a new version is counted again");
    assert_eq!(notebook_count(&file, "v3", NOTEBOOK_MAX + 1), None, "too big to open: no count");
    fs::remove_dir_all(&dir).ok();
}

/// Card 273 follow-up: the list reads sizes after the lock is let go. A file renamed, and another
/// uploaded under the old name, between the walk and that read must not give the old id the new
/// file's size and version.
#[test]
fn list_rows_skips_a_row_whose_id_moved_since_the_walk() {
    let dir = crate::testapp::temp_folder("card273b-rows");
    let s = Store { root: dir.clone(), keep: 2, spaces: true };
    fs::create_dir_all(s.meta()).unwrap();
    fs::create_dir_all(s.full("ann")).unwrap();
    fs::write(s.full("ann/a.txt"), "old").unwrap();
    fs::write(s.full("ann/keep.txt"), "k").unwrap();
    let snap = s.list_snapshot(&mut s.load_index()).unwrap();
    let old_id = s.load_index().iter().find(|(_, p)| *p == "ann/a.txt").map(|(k, _)| k.clone()).unwrap();
    // After the walk: a.txt is renamed to b.txt, and a new a.txt is uploaded.
    fs::rename(s.full("ann/a.txt"), s.full("ann/b.txt")).unwrap();
    fs::write(s.full("ann/a.txt"), "a much longer new file").unwrap();
    let mut idx = s.load_index();
    idx.insert(old_id.clone(), "ann/b.txt".into());
    idx.insert("newid".into(), "ann/a.txt".into());
    s.save_index(&idx).unwrap();
    let rows = s.list_rows(snap).to_value();
    let files = rows["files"].as_array().unwrap();
    assert!(!files.iter().any(|f| f["id"] == old_id.as_str() && f["name"] == "a.txt"), "the old id must not be paired with the new a.txt: {files:?}");
    assert!(files.iter().any(|f| f["name"] == "keep.txt"), "untouched files stay: {files:?}");
    fs::remove_dir_all(&dir).ok();
}

/// Calls POST files with a body, as an upload does.
fn post_file(store: &Store, folder: &str, name: &str, body: &[u8]) -> (u16, Value) {
    let q: HashMap<String, String> = [("folder", folder), ("name", name), ("as_is", "1")].map(|(k, v)| (k.to_string(), v.to_string())).into();
    match store.route_said("POST", &["files".into()], &q, None, body) {
        Ok(Reply::Json(v, code)) => (code, v),
        Err(b) => panic!("upload {name:?} refused: {} {}", b.code, b.msg),
        Ok(_) => panic!("upload {name:?}: not a JSON reply"),
    }
}

#[test]
fn card293_long_names_keep_their_ending() {
    for ext in [".docx", ".xlsx", ".pptx", ".jpeg", ".md"] {
        let long = format!("{}{ext}", "n".repeat(260));
        let got = clean_name(Some(&long));
        assert_eq!(got.chars().count(), 200, "{ext}");
        assert!(got.ends_with(ext), "{ext}: {got}");
        assert!(got.starts_with("nnn"));
    }
    // Short names, and names of exactly 200, are untouched.
    let exact = format!("{}.docx", "a".repeat(195));
    assert_eq!(clean_name(Some(&exact)), exact);
    assert_eq!(clean_name(Some("a.docx")), "a.docx");
    // No ending, a dot that is not an ending, a hidden name: still cut to 200.
    assert_eq!(clean_name(Some(&"x".repeat(260))).chars().count(), 200);
    let odd = format!("{}.{}", "x".repeat(150), "y".repeat(150));
    assert_eq!(clean_name(Some(&odd)).chars().count(), 200);
    let hidden = format!(".{}", "h".repeat(260));
    assert_eq!(clean_name(Some(&hidden)).chars().count(), 200);
    // A cut never leaves a trailing space or dot before the ending or at the end.
    let spaced = format!("{} {}.docx", "a".repeat(194), "b".repeat(10));
    let got = clean_name(Some(&spaced));
    assert!(got.ends_with(".docx") && !got.contains(" .docx") && !got.contains("..docx"), "{got}");
    let dots = format!("{}. {}", "a".repeat(198), "b".repeat(5));
    assert!(!clean_name(Some(&dots)).ends_with(['.', ' ']));
}

#[test]
fn card293_multibyte_names_are_cut_whole() {
    for unit in ["é", "日", "😀", "e\u{301}"] {
        let long = format!("{}.docx", unit.repeat(200));
        let got = clean_name(Some(&long));
        assert!(got.ends_with(".docx"), "{unit}");
        assert!(got.chars().count() <= 200 && got.len() <= 240, "{unit}: {} bytes", got.len());
        let stem = got.strip_suffix(".docx").unwrap();
        assert!(stem.chars().all(|c| unit.contains(c)), "no broken character: {unit}");
        let plain = clean_name(Some(&unit.repeat(200)));
        assert!(plain.chars().count() <= 200 && plain.len() <= 240 && plain.chars().count() >= 50, "{unit}");
    }
    // An ending made of multi-byte characters is kept whole too.
    let long = format!("{}.日本語", "a".repeat(200));
    assert!(clean_name(Some(&long)).ends_with(".日本語"));
}

#[test]
fn card293_long_names_through_the_routes_keep_their_ending_and_never_overwrite() {
    let dir = crate::testapp::temp_folder("starsheets-293");
    fs::create_dir_all(&dir).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let long = format!("{}.docx", "L".repeat(260));
    let (code, first) = post_file(&store, "", &long, b"first");
    assert_eq!(code, 201);
    let name = first["name"].as_str().unwrap().to_string();
    assert!(name.ends_with(".docx") && name.chars().count() == 200, "{name}");
    // Same long name again: a numbered twin, the first file keeps its bytes.
    let (code, second) = post_file(&store, "", &long, b"second");
    assert_eq!(code, 201);
    let twin = second["name"].as_str().unwrap().to_string();
    assert_ne!(twin, name);
    assert!(twin.ends_with(" (2).docx"), "{twin}");
    assert_eq!(fs::read(dir.join(&name)).unwrap(), b"first");
    assert_eq!(fs::read(dir.join(&twin)).unwrap(), b"second");
    // Multi-byte long name through the route.
    let (code, mb) = post_file(&store, "", &format!("{}.xlsx", "日".repeat(200)), b"m");
    assert_eq!(code, 201);
    assert!(mb["name"].as_str().unwrap().ends_with(".xlsx"));
    // Rename: typed long names keep the ending, and a taken name is refused (exact) or numbered.
    let (_, other) = post_file(&store, "", "short.docx", b"other");
    let id = other["id"].as_str().unwrap().to_string();
    let q: HashMap<String, String> = [("name", long.as_str())].map(|(k, v)| (k.to_string(), v.to_string())).into();
    let r = store.route_said("POST", &["files".into(), id.clone(), "rename".into()], &q, None, b"");
    let Ok(Reply::Json(v, 200)) = r else { panic!("rename failed") };
    let renamed_to = v["name"].as_str().unwrap().to_string();
    assert!(renamed_to.ends_with(" (2).docx") || renamed_to.ends_with(" (3).docx"), "{renamed_to}");
    assert_eq!(fs::read(dir.join(&name)).unwrap(), b"first", "the first file is never replaced");
    // A renamed picture keeps its own ending too.
    let (_, pic) = post_file(&store, "", "pic.jpg", b"p");
    let pid = pic["id"].as_str().unwrap().to_string();
    let q: HashMap<String, String> = [("name", format!("{}.jpg", "P".repeat(260)))].map(|(k, v)| (k.to_string(), v)).into();
    let Ok(Reply::Json(v, 200)) = store.route_said("POST", &["files".into(), pid, "rename".into()], &q, None, b"") else { panic!("rename pic") };
    assert!(v["name"].as_str().unwrap().ends_with(".jpg") && v["name"].as_str().unwrap().chars().count() <= 200);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn card293_write_file_leaves_no_temp_file_and_keeps_the_old_one_on_failure() {
    let dir = crate::testapp::temp_folder("starsheets-293w");
    fs::create_dir_all(&dir).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let path = dir.join("a.docx");
    store.write_file(&path, b"one").unwrap();
    store.write_file(&path, b"two").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"two");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no temp file left");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn names() {
    assert_eq!(clean_name(Some("  a/b:c?.xlsx. ")), "a-b-c-.xlsx");
    assert_eq!(clean_name(None), "Untitled spreadsheet");
    assert_eq!(clean_name(Some(" ... ")), "Untitled spreadsheet");
    assert_eq!(split_name("Budget.XLSX"), ("Budget".into(), ".XLSX".into()));
    assert_eq!(split_name("notes.txt"), ("notes.txt".into(), ".xlsx".into()));
    assert_eq!(split_name("Letter.docx"), ("Letter".into(), ".docx".into()));
    assert!(is_doc("a/Letter.DOCX") && is_doc("b.odt") && !is_doc("c.xlsx"));
    assert!(is_doc("Talk.pptx") && is_sheet_ext(".PPTX"), "presentations are kept, not as sheets");
    assert_eq!(split_name(".xlsx"), (".xlsx".into(), ".xlsx".into()));
    assert_eq!(split_existing("photo.JPG"), ("photo".into(), ".JPG".into()));
    assert_eq!(split_existing("README"), ("README".into(), String::new()));
    assert_eq!(renamed("photo.jpg", "Trip"), ("Trip".into(), ".jpg".into()));
    assert_eq!(renamed("photo.jpg", "Trip.JPG"), ("Trip".into(), ".jpg".into()));
    assert_eq!(renamed("README", "NOTES"), ("NOTES".into(), String::new()));
    assert_eq!(renamed("Budget.xlsx", "Plan.txt"), ("Plan.txt".into(), ".xlsx".into()));
    assert!(is_editable("a.CSV") && is_editable("b.docx") && !is_editable("c.png"));
    assert_eq!(clean_name(Some("photo\u{202E}gpj.exe")), "photogpj.exe", "no direction marks");
    assert_eq!(clean_name(Some("\u{2066}a\u{2069}\u{200E}\u{200F}.png")), "a.png");
    assert_eq!(splitext("a.b.csv"), ("a.b".into(), ".csv".into()));
    assert!(rel(Some("a/../b")).is_err());
    assert_eq!(rel(Some("\\a//b/")).unwrap(), "a/b");
    assert_eq!(parent_of("a/b/c.xlsx"), "a/b");
    assert_eq!(base_of("c.xlsx"), "c.xlsx");
    assert_eq!(stamp().len(), 15);
}

/// Google-like thinning: all of the last day, one an hour for a week, one a day before
/// that; named versions stay; past the cap the most crowded go first.
#[test]
fn versions_are_thinned_like_google_docs() {
    let dir = crate::testapp::temp_folder("starsheets-thin");
    fs::create_dir_all(&dir).unwrap();
    let now = 100 * DAY;
    let mut meta = Map::new();
    // (age in seconds, named): name order is age order, oldest first.
    let ages: [(i64, bool); 10] = [
        (20 * DAY - 50, false), // 20 days ago: two in one day → the newer kept
        (20 * DAY - 100, false),
        (10 * DAY, true), // named: always kept
        (10 * DAY - 60, false),
        (3 * DAY + 120, false), // 3 days ago, same hour as the next → the newer kept
        (3 * DAY + 60, false),
        (3 * DAY - 7200, false),
        (3600, false), // the last day: all kept
        (3500, false),
        (60, false),
    ];
    for (i, (age, named)) in ages.iter().enumerate() {
        let n = format!("v{i:02}.docx");
        fs::write(dir.join(&n), b"x").unwrap();
        let mut e = json!({"saved": now - age});
        if *named {
            e["name"] = json!("Draft");
        }
        meta.insert(n, e);
    }
    meta.insert("current".into(), json!({"name": "Now"}));
    thin(&dir, &mut meta, 100, now).unwrap();
    let left = version_names(&dir);
    assert_eq!(left, ["v01.docx", "v02.docx", "v03.docx", "v05.docx", "v06.docx", "v07.docx", "v08.docx", "v09.docx"]);
    assert!(meta.contains_key("current") && !meta.contains_key("v00.docx"));
    // A cap of 3 unnamed: the crowded last hour loses the most; the named one stays.
    thin(&dir, &mut meta, 3, now).unwrap();
    let left = version_names(&dir);
    assert!(left.contains(&"v02.docx".to_string()), "named kept: {left:?}");
    assert!(left.contains(&"v09.docx".to_string()) && left.contains(&"v01.docx".to_string()), "newest and oldest kept: {left:?}");
    assert_eq!(left.len(), 4, "{left:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn thin_drops_the_oldest_of_a_burst_across_a_second_boundary() {
    // Seven saves in about a second, the clock ticking over after the third (parity.py's
    // "version order" check, which failed now and then in CI): the newest two stay.
    let dir = crate::testapp::temp_folder("starsheets-burst");
    fs::create_dir_all(&dir).unwrap();
    let now = 100 * DAY;
    let mut meta = Map::new();
    for i in 0..7 {
        let n = format!("v{i}.xlsx");
        fs::write(dir.join(&n), b"x").unwrap();
        meta.insert(n, json!({"saved": now - if i < 3 { 1 } else { 0 }}));
    }
    thin(&dir, &mut meta, 2, now).unwrap();
    assert_eq!(version_names(&dir), ["v5.xlsx", "v6.xlsx"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn keep_version_names_docx_versions_and_carries_the_current_name() {
    let dir = crate::testapp::temp_folder("starsheets-keep");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Letter.docx"), b"one").unwrap();
    let store = Store { root: dir.clone(), keep: 5, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    store.name_version(&id, "current", "  First draft\n").unwrap();
    store.keep_version(&id, &dir.join("Letter.docx")).unwrap();
    let list = store.version_list(&id).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0]["v"].as_str().unwrap().ends_with(".docx"));
    assert_eq!(list[0]["name"], "First draft");
    // The name moved with the version: the file as it is now has none.
    assert!(store.load_json(&store.versions().join(&id).join(VERSIONS_META)).get("current").is_none());
    assert!(store.name_version(&id, "nope.docx", "x").is_err());
    let _ = fs::remove_dir_all(&dir);
}

/// Card 151: a kept version says what that save changed since the version before it; the
/// first one, and formats without a summary, say nothing.
#[test]
fn keep_version_notes_what_changed() {
    use std::io::Write;
    let doc = |ps: &str| {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        w.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(format!("<document><body>{ps}</body></document>").as_bytes()).unwrap();
        w.finish().unwrap().into_inner()
    };
    let dir = crate::testapp::temp_folder("starsheets-sum");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("Letter.docx");
    fs::write(&f, doc("<p><t>One</t></p>")).unwrap();
    let store = Store { root: dir.clone(), keep: 5, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    store.keep_version(&id, &f).unwrap();
    fs::write(&f, doc("<p><t>One</t></p><p><t>Two</t></p>")).unwrap();
    store.keep_version(&id, &f).unwrap();
    change_line::work_off(&store);
    let list = store.version_list(&id).unwrap();
    assert_eq!((list[0]["summary"].as_str(), list[1]["summary"].as_str()), (Some("Changed 1 paragraph"), Some("")), "{list:?}");
    let _ = fs::remove_dir_all(&dir);
}

fn numbers(store: &Store, id: &str) -> Vec<u64> {
    store.version_list(id).unwrap().iter().filter_map(|v| v["number"].as_u64()).collect()
}

/// Card 690: when the names are there but damaged, the versions there are kept, whoever writes the names next.
#[test]
fn damaged_names_clear_no_version_away() {
    for name_first in [false, true] {
        let dir = crate::testapp::temp_folder("starsheets-damaged-names");
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.csv");
        fs::write(&f, b"came").unwrap();
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        store.keep_version(&id, &f).unwrap();
        fs::write(&f, b"mine").unwrap();
        store.keep_version(&id, &f).unwrap();
        let folder = store.versions().join(&id);
        let then = SystemTime::now() - std::time::Duration::from_secs(9 * 86_400);
        for v in version_names(&folder) {
            fs::File::options().write(true).open(folder.join(v)).unwrap().set_modified(then).unwrap();
        }
        fs::write(folder.join(VERSIONS_META), b"{\"next\": 3, \"2026").unwrap();
        if name_first {
            store.name_version(&id, "current", "Mine").unwrap();
        }
        for text in ["two", "three", "four", "five", "six"] {
            store.keep_version(&id, &f).unwrap();
            fs::write(&f, text).unwrap();
        }
        let held: Vec<Vec<u8>> = version_names(&folder).iter().map(|v| fs::read(folder.join(v)).unwrap()).collect();
        assert!(held.contains(&b"came".to_vec()), "named first: {name_first}, {} left", held.len());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Card 690: a file as Starbase left it (its size and time) is not read again to know whose it is; one with
/// another time is, and the same contents are still ours.
#[test]
fn our_own_list_is_known_by_its_size_and_time() {
    let dir = crate::testapp::temp_folder("starsheets-wrote");
    let store = Store { root: dir.clone(), keep: 9, spaces: false };
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.csv");
    fs::write(&f, b"ours").unwrap();
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    let names = || store.version_list(&id).unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // The note says other contents, so only size and time can tell.
    store.note_wrote(&id, &f, b"else");
    store.keep_version(&id, &f).unwrap();
    assert_eq!(names(), [""]);
    store.note_wrote(&id, &f, b"ours");
    fs::File::options().write(true).open(&f).unwrap().set_modified(SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    store.keep_version(&id, &f).unwrap();
    assert_eq!(names(), ["", ""]);
    fs::write(&f, b"others").unwrap();
    store.keep_version(&id, &f).unwrap();
    assert_eq!(names(), [AS_IT_CAME, "", ""]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn version_numbers_only_go_up_after_pruning_restore_and_moves() {
    let dir = crate::testapp::temp_folder("starsheets-num");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.xlsx");
    fs::write(&f, b"0").unwrap();
    let store = Store { root: dir.clone(), keep: 2, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    for i in 1..=5 {
        store.keep_version(&id, &f).unwrap();
        fs::write(&f, format!("{i}")).unwrap();
    }
    // keep = 2: older ones were pruned, yet the newest keeps rising and nothing repeats. The first came
    // from outside: it has a name, so it stays and doesn't count (card 690).
    assert_eq!(numbers(&store, &id), [5, 4, 1], "newest first");
    assert_eq!(store.version_list(&id).unwrap()[2]["name"], AS_IT_CAME);
    // Restore keeps the current file as a new, higher number.
    let v = store.version_list(&id).unwrap()[0]["v"].as_str().unwrap().to_string();
    let vdir = store.versions().join(&id);
    fs::copy(vdir.join(&v), &f).unwrap();
    store.keep_version(&id, &f).unwrap();
    assert_eq!(numbers(&store, &id)[0], 6);
    // A moved file keeps its id, so its counter.
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::rename(&f, dir.join("sub/a.xlsx")).unwrap();
    store.keep_version(&id, &dir.join("sub/a.xlsx")).unwrap();
    assert_eq!(numbers(&store, &id)[0], 7);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn version_numbers_start_after_the_highest_for_files_from_before_numbering() {
    let dir = crate::testapp::temp_folder("starsheets-mig");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.xlsx");
    fs::write(&f, b"x").unwrap();
    let store = Store { root: dir.clone(), keep: 10, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    let vdir = store.versions().join(&id);
    fs::create_dir_all(&vdir).unwrap();
    for n in ["20260101-000000-0000.xlsx", "20260102-000000-0000.xlsx"] {
        fs::write(vdir.join(n), b"old").unwrap();
    }
    store.keep_version(&id, &f).unwrap();
    assert_eq!(numbers(&store, &id), vec![3, 2, 1]);
    store.keep_version(&id, &f).unwrap();
    assert_eq!(numbers(&store, &id)[0], 4);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn path_of_follows_a_file_moved_outside_starsheets() {
    let dir = crate::testapp::temp_folder("starsheets-store");
    fs::create_dir_all(dir.join("old")).unwrap();
    fs::write(dir.join("old/a.xlsx"), b"x").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    assert_eq!(store.path_of(&id).unwrap().as_deref(), Some("old/a.xlsx"));
    // Moved over the file share: the index is out of date, so the tree is listed again.
    fs::create_dir_all(dir.join("new")).unwrap();
    fs::rename(dir.join("old/a.xlsx"), dir.join("new/a.xlsx")).unwrap();
    let moved = store.path_of(&id).unwrap();
    assert!(moved.is_none() || moved.as_deref() == Some("new/a.xlsx"), "{moved:?}");
    // Deleted: gone.
    let _ = fs::remove_file(dir.join("new/a.xlsx"));
    assert_eq!(store.path_of(&id).unwrap(), None);
    let _ = fs::remove_dir_all(&dir);
}

/// Calls the API the way the Drive does: "GET files/x?a=1".
fn call(store: &Store, method: &str, url: &str) -> (u16, Value) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let p: Vec<String> = path.split('/').map(str::to_string).collect();
    let q: HashMap<String, String> = query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    match store.route_said(method, &p, &q, None, b"") {
        Ok(Reply::Json(v, code)) => (code, v),
        Ok(Reply::List(list, code)) => (code, list.to_value()),
        Ok(Reply::File { .. }) => (200, Value::Null),
        Err(b) => (b.code, json!({"error": b.msg})),
    }
}

fn undo_store() -> (PathBuf, Store, String) {
    let dir = crate::testapp::temp_folder("starsheets-undo");
    fs::create_dir_all(dir.join("A")).unwrap();
    fs::create_dir_all(dir.join("B")).unwrap();
    fs::write(dir.join("A/a.xlsx"), b"x").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    (dir, store, id)
}

#[test]
fn card125_full_file_list_carries_the_notebook_count() {
    // The Notes side menu reads the full "GET files" list (not the lazy folder one): measured
    // 2026-12-03, the count only reached the lazy list, so every notebook showed none.
    let dir = crate::testapp::temp_folder("card125-list");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Home.notes"), br#"{"format":1,"notes":[{"id":"a"},{"id":"b","state":"archived"},{"id":"c"}]}"#).unwrap();
    fs::write(dir.join("a.xlsx"), b"x").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let (code, v) = call(&store, "GET", "files");
    assert_eq!(code, 200, "{v}");
    let rows = v["files"].as_array().unwrap();
    let row = |n: &str| rows.iter().find(|r| r["name"] == n).unwrap_or_else(|| panic!("no {n} in {v}")).clone();
    assert_eq!(row("Home.notes")["notes"], json!(2), "{v}");
    assert!(row("a.xlsx").get("notes").is_none(), "only notebooks get a count");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn storage_counts_own_files_and_the_bin_separately() {
    let dir = crate::testapp::temp_folder("starsheets-stor");
    fs::create_dir_all(dir.join("ann/docs")).unwrap();
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    fs::create_dir_all(dir.join("bob")).unwrap();
    fs::write(dir.join("ann/a.xlsx"), vec![0u8; 100]).unwrap();
    fs::write(dir.join("ann/docs/b.bin"), vec![0u8; 50]).unwrap();
    fs::write(dir.join("ann/.bin/old.xlsx"), vec![0u8; 7]).unwrap();
    fs::write(dir.join("bob/c.xlsx"), vec![0u8; 1000]).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let (code, v) = call(&store, "GET", "usage?space=ann");
    assert_eq!((code, v["used"].as_u64(), v["bin"].as_u64(), v["files"].as_u64()), (200, Some(150), Some(7), Some(2)), "{v}");
    assert!(v["free"].as_u64().is_some());
    assert_eq!(call(&store, "GET", "usage").0, 400, "no space named");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn atomic_file_write_uses_the_destination_filesystem() {
    use std::os::unix::fs::MetadataExt as _;

    let root = std::env::temp_dir();
    let other = Path::new("/dev/shm");
    let base = match (fs::metadata(&root), fs::metadata(other)) {
        (Ok(root_meta), Ok(other_meta)) if root_meta.dev() != other_meta.dev() => other,
        _ => root.as_path(),
    };
    let dir = base.join(format!("starsheets-write-{}", random_hex(6)));
    fs::create_dir(&dir).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let path = dir.join("Photo.jpg");
    fs::write(&path, b"original").unwrap();
    store.write_file(&path, b"replacement").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"replacement");

    let occupied = dir.join("folder");
    fs::create_dir(&occupied).unwrap();
    assert!(store.write_file(&occupied, b"fails to replace a directory").is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn private_bin_restore_waits_for_the_original_mount() {
    let dir = crate::testapp::temp_folder("starsheets-private-bin");
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("Photo.jpg"), b"fixture").unwrap();
    let file = format!("ann/{}/Library/Photo.jpg", crate::mounts::DIRECTORY);
    let name = store.to_bin(&file, &mut store.synced_index().unwrap()).unwrap();

    // Not granted (no mount): it stays in the share's own Bin.
    assert_eq!(call(&store, "POST", &format!("bin/restore?space=ann&name={name}")).0, 409);
    assert!(library.join(SHARE_BIN).join("ann").join(&name).is_file());
    assert!(!dir.join("ann/Photo.jpg").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// A store with ann's server folder "Library" holding folder "Big" (300 files).
fn share_store() -> (PathBuf, Store, PathBuf, String) {
    let dir = crate::testapp::temp_folder("starsheets-share-bin");
    let store = Store { root: dir.clone(), keep: 3, spaces: true };
    let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
    fs::create_dir_all(library.join("Big/sub")).unwrap();
    for i in 0..300 {
        fs::write(library.join(format!("Big/sub/f{i}.txt")), b"data").unwrap();
    }
    (dir, store, library, format!("ann/{}/Library/Big", crate::mounts::DIRECTORY))
}

fn ino(p: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(p).unwrap().ino()
}

#[test]
fn a_server_folder_bins_into_its_own_share_by_rename_and_comes_back() {
    let (dir, store, library, big) = share_store();
    let before = ino(&library.join("Big"));
    let name = store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap();
    // Renamed into the share's hidden Bin: the same folder (inode), nothing copied to the server.
    assert_eq!(ino(&library.join(SHARE_BIN).join("ann").join(&name)), before);
    assert!(!dir.join("ann/.bin").join(&name).exists() && !library.join("Big").exists());
    let (code, v) = call(&store, "GET", "bin?space=ann");
    assert_eq!(
        (code, v[0]["name"].as_str(), v[0]["original"].as_str(), v[0]["folder"].as_bool()),
        (200, Some("Big"), Some(big.as_str()), Some(true))
    );
    // Names are unique across ann's bins: another "Big" in her own bin is "Big (2)".
    fs::create_dir_all(dir.join("ann/Big")).unwrap();
    assert_eq!(store.to_bin("ann/Big", &mut store.synced_index().unwrap()).unwrap(), "Big (2)");
    GRANT_MOUNTS.with(|g| g.set(true));
    let (code, v) = call(&store, "POST", &format!("bin/restore?space=ann&name={name}&expect={big}&exact=1"));
    GRANT_MOUNTS.with(|g| g.set(false));
    assert_eq!((code, v["path"].as_str(), v.get("copying")), (200, Some(big.as_str()), None), "{v}");
    assert_eq!(ino(&library.join("Big")), before);
    assert_eq!(fs::read_dir(library.join("Big/sub")).unwrap().count(), 300);
    assert!(!store.load_json(&store.bin_index_path()).contains_key(&format!("ann/{name}")));
    let _ = fs::remove_dir_all(&dir);
}

/// ann's files a0..a{n-1} in Pics, a folder Pics/Sub with a file, and Other/a0.txt (same
/// name: its Bin name gets " (2)"), ids given; then the same store copied (same ids).
fn twin_stores(n: usize) -> (PathBuf, Store, Store, Vec<String>) {
    let dir = crate::testapp::temp_folder("starsheets-bin-many");
    let a = dir.join("a");
    fs::create_dir_all(a.join("ann/Pics/Sub")).unwrap();
    fs::create_dir_all(a.join("ann/Other")).unwrap();
    let mut paths: Vec<String> = (0..n).map(|i| format!("ann/Pics/a{i}.txt")).collect();
    paths.push("ann/Pics/Sub".into());
    paths.push("ann/Other/a0.txt".into());
    for p in &paths[..n] {
        fs::write(a.join(p), b"x").unwrap();
    }
    fs::write(a.join("ann/Pics/Sub/s.txt"), b"s").unwrap();
    fs::write(a.join("ann/Other/a0.txt"), b"o").unwrap();
    fs::write(a.join("ann/keep.txt"), b"k").unwrap();
    let one = Store { root: a.clone(), keep: 3, spaces: true };
    one.synced_index().unwrap();
    assert!(one.index().len() > n);
    let ok = std::process::Command::new("cp").arg("-a").arg(&a).arg(dir.join("b")).status().unwrap();
    assert!(ok.success());
    (dir.clone(), one, Store { root: dir.join("b"), keep: 3, spaces: true }, paths)
}

/// bin.json without the times, which differ by when each was binned.
fn bin_records(store: &Store) -> Value {
    let mut bins = store.load_json(&store.bin_index_path());
    for v in bins.values_mut() {
        v.as_object_mut().unwrap().remove("deleted");
    }
    Value::Object(bins)
}

#[test]
fn binning_many_at_once_matches_one_by_one_with_three_saves_per_chunk() {
    // 198 files + a folder + a same-named file = 200 items = one chunk.
    let (dir, one, many, paths) = twin_stores(198);
    assert_eq!(paths.len(), BIN_CHUNK);
    SAVES.with(|c| c.set(0));
    let names_one: Vec<String> = paths.iter().map(|p| one.to_bin(p, &mut one.load_index()).unwrap()).collect();
    let saves_one = SAVES.with(std::cell::Cell::get);
    SAVES.with(|c| c.set(0));
    let names_many: Vec<String> = many.to_bin_many(&paths, &mut many.load_index()).into_iter().map(Result::unwrap).collect();
    let saves_many = SAVES.with(std::cell::Cell::get);
    // Before: 3 saves (bin, ids, folder ids) per item; now 3 for the whole chunk.
    assert_eq!((saves_one, saves_many), (3 * BIN_CHUNK, 3));
    assert_eq!(names_one, names_many);
    assert_eq!(names_many[BIN_CHUNK - 1], "a0 (2).txt");
    assert_eq!(bin_records(&one), bin_records(&many));
    assert_eq!(bin_records(&many).as_object().unwrap().len(), BIN_CHUNK);
    assert_eq!(*one.index(), *many.index());
    assert_eq!(*one.folder_index(), *many.folder_index());
    assert_eq!(many.index().values().collect::<Vec<_>>(), ["ann/keep.txt"]);
    assert_eq!(fs::read(one.index_path()).unwrap(), fs::read(many.index_path()).unwrap());
    assert_eq!(fs::read(one.folders_path()).unwrap(), fs::read(many.folders_path()).unwrap());
    // Each item has its own record: one picture comes back on its own, with its id.
    let id = bin_records(&many)["ann/a5.txt"]["files"][""].as_str().unwrap().to_string();
    let (code, v) = call(&many, "POST", "bin/restore?space=ann&name=a5.txt&expect=ann/Pics/a5.txt&exact=1");
    assert_eq!(code, 200, "{v}");
    assert_eq!(many.index().get(&id).map(String::as_str), Some("ann/Pics/a5.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn binning_more_than_a_chunk_saves_once_per_chunk_and_skips_items_inside_others() {
    let (dir, _, many, mut paths) = twin_stores(BIN_CHUNK + 48);
    paths.push("ann/Pics/Sub/s.txt".into());
    paths.push("ann/Pics/a1.txt".into());
    SAVES.with(|c| c.set(0));
    let r = many.to_bin_many(&paths, &mut many.load_index());
    assert_eq!(SAVES.with(std::cell::Cell::get), 6);
    assert_eq!(r.iter().filter(|r| r.is_ok()).count(), BIN_CHUNK + 50);
    assert!(r[r.len() - 2].is_err() && r[r.len() - 1].is_err(), "inside a binned folder / listed twice");
    assert_eq!(many.index().values().collect::<Vec<_>>(), ["ann/keep.txt"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn many_bin_records_are_written_before_any_move() {
    let (dir, _, many, paths) = twin_stores(3);
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    let r = many.to_bin_many(&paths, &mut many.load_index());
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    assert!(r.iter().all(Result::is_err));
    assert_eq!(many.load_json(&many.bin_index_path()).len(), paths.len());
    assert!(paths.iter().all(|p| many.full(p).exists()), "nothing moved");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ancestors_are_nearest_first() {
    assert_eq!(ancestors("a/b/c").collect::<Vec<_>>(), ["a/b", "a"]);
    assert_eq!(ancestors("a").count(), 0);
}

#[test]
fn the_bin_record_is_written_before_the_move() {
    let (dir, store, library, big) = share_store();
    // A crash right after the record: the item is untouched, the stray record is harmless.
    CRASH_AFTER_RECORD.with(|c| c.set(true));
    assert!(store.to_bin(&big, &mut store.synced_index().unwrap()).is_err());
    CRASH_AFTER_RECORD.with(|c| c.set(false));
    assert!(store.load_json(&store.bin_index_path()).contains_key("ann/Big"));
    assert!(library.join("Big/sub/f0.txt").is_file());
    assert_eq!(call(&store, "GET", "bin?space=ann").1, json!([]));
    // Binning again works (the stray record keeps its name until it is dropped).
    assert_eq!(store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap(), "Big (2)");
    assert_eq!(call(&store, "GET", "bin?space=ann").1.as_array().map(Vec::len), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_bin_move_across_disks_is_refused_never_copied() {
    let (dir, store, library, big) = share_store();
    FORCE_CROSS.with(|c| c.set(true));
    let r = store.to_bin(&big, &mut store.synced_index().unwrap());
    FORCE_CROSS.with(|c| c.set(false));
    assert!(r.is_err());
    assert!(library.join("Big/sub/f299.txt").is_file());
    assert!(!library.join(SHARE_BIN).join("ann").join("Big").exists() && !dir.join("ann/.bin/Big").exists(), "no half copy");
    assert!(!store.load_json(&store.bin_index_path()).contains_key("ann/Big"), "no record left");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn purge_and_empty_bin_reach_the_share_bin() {
    let (dir, store, library, big) = share_store();
    store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap();
    fs::create_dir_all(library.join("Old")).unwrap();
    store.to_bin(&format!("ann/{}/Library/Old", crate::mounts::DIRECTORY), &mut store.synced_index().unwrap()).unwrap();
    // An item with no record and an old modified time counts from first seen: not purged.
    fs::write(library.join(SHARE_BIN).join("ann").join("stray.txt"), b"s").unwrap();
    let old = SystemTime::now() - std::time::Duration::from_secs(400 * 86400);
    fs::File::options().write(true).open(library.join(SHARE_BIN).join("ann").join("stray.txt")).unwrap().set_modified(old).unwrap();
    let mut bins = store.load_json(&store.bin_index_path());
    bins["ann/Old"]["deleted"] = json!(now() as i64 - (BIN_DAYS + 1) * 86400);
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    // Opening the Bin deletes nothing (card 148 step 0): the hourly job does.
    assert_eq!(call(&store, "GET", "bin?space=ann").0, 200);
    assert!(library.join(SHARE_BIN).join("ann").join("Old").exists(), "listing never deletes");
    let t = now() as i64;
    assert!(store.purge_bins(t - 3600).first);
    assert_eq!(store.purge_bins(t).purged, vec!["ann/Old".to_string()]);
    let (_, v) = call(&store, "GET", "bin?space=ann");
    let names: Vec<&str> = v.as_array().unwrap().iter().filter_map(|i| i["name"].as_str()).collect();
    assert_eq!((names.len(), names.contains(&"Big"), names.contains(&"stray.txt")), (2, true, true), "{v}");
    assert!(!library.join(SHARE_BIN).join("ann").join("Old").exists(), "30 days: gone from the share");
    assert_eq!(call(&store, "DELETE", "bin?space=ann").0, 200);
    assert_eq!(
        fs::read_dir(library.join(SHARE_BIN).join("ann"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .count(),
        0
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cross_disk_put_back_copies_without_the_store_lock() {
    let (dir, store, library, _) = share_store();
    // An item binned before shares had their own Bin: in ann's own bin, on another disk.
    let mut index = store.synced_index().unwrap();
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    fs::rename(library.join("Big"), dir.join("ann/.bin/Big")).unwrap();
    let original = format!("ann/{}/Library/Big", crate::mounts::DIRECTORY);
    let mut bins = Map::new();
    bins.insert("ann/Big".into(), json!({"original": original, "deleted": now() as i64, "files": {}, "folders": {}}));
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    index.clear();
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    GRANT_MOUNTS.with(|g| g.set(true));
    FORCE_CROSS.with(|c| c.set(true));
    let (code, v) = call(&store, "POST", "bin/restore?space=ann&name=Big&who=ann");
    FORCE_CROSS.with(|c| c.set(false));
    GRANT_MOUNTS.with(|g| g.set(false));
    assert_eq!((code, v["path"].as_str(), v["copying"].as_bool()), (200, Some(original.as_str()), Some(true)), "{v}");
    // A job like Move/Copy (verify run 2: it had no id and was missing from the list).
    let job = v["job"].as_str().expect("a job id").to_string();
    let (code, list) = call(&store, "GET", "transfers?who=ann");
    let mine: Vec<&Value> = list.as_array().unwrap().iter().filter(|j| j["job"] == json!(job)).collect();
    assert_eq!((code, mine.len()), (200, 1), "{list}");
    assert_eq!((mine[0]["kind"].as_str(), mine[0]["path"].as_str()), (Some("putback"), Some(original.as_str())));
    assert_eq!(call(&store, "GET", &format!("transfers/{job}?who=bob")).0, 404, "only ann's");
    assert_eq!(call(&store, "POST", "bin/restore?space=ann&name=Big").0, 409, "already being put back");
    // The whole copy happens while the store lock is held elsewhere (here).
    let staged =
        || fs::read_dir(&library).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with(".starbase-restoring-")).map(|e| e.path());
    // Each file is synced to disk, so with many tests (and a build) writing at once 300 files
    // can take minutes (card 262: 79 files after 40 s, still copying). So no wait here caps the
    // whole copy: each fails only once nothing has moved for transfer::tests::STALL. 10 files
    // copied while this test holds the lock prove the copy never takes it, without holding the
    // one process-wide lock (and every other test's finishing step) for the whole copy.
    use super::transfer::tests::{jobs_report, progress, until_stalled};
    let count = || staged().map_or(0, |s| fs::read_dir(s.join("sub")).map_or(0, Iterator::count));
    until_stalled(
        || if count() >= 10 { Ok(()) } else { Err((count(), progress(&job))) },
        || format!("the copy waited for the lock: {}", jobs_report()),
    );
    assert!(!library.join("Big").exists(), "finished only under the lock");
    drop(guard);
    until_stalled(
        || if library.join("Big").exists() && !dir.join("ann/.bin/Big").exists() { Ok(()) } else { Err(progress(&job)) },
        || format!("never finished: {}", jobs_report()),
    );
    assert_eq!(fs::read_dir(library.join("Big/sub")).unwrap().count(), 300);
    let state = || call(&store, "GET", &format!("transfers/{job}?who=ann")).1;
    until_stalled(
        || {
            if !store.load_json(&store.bin_index_path()).contains_key("ann/Big") && state()["state"] == json!("done") {
                Ok(())
            } else {
                Err(progress(&job))
            }
        },
        || format!("{}", state()),
    );
    assert!(call(&store, "GET", &format!("transfers/{job}?who=ann")).1["files"].as_u64().is_some_and(|n| n >= 300));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_put_back_cut_off_by_a_restart_is_tidied() {
    use std::os::unix::fs::MetadataExt;
    let (dir, store, _library, _) = share_store();
    fs::create_dir_all(dir.join("ann/.bin/Old")).unwrap();
    let stage = format!("ann/{}/Library/.starbase-restoring-x", crate::mounts::DIRECTORY);
    fs::create_dir_all(store.full(&stage)).unwrap();
    let target = format!("ann/{}/Library/Old", crate::mounts::DIRECTORY);
    fs::write(store.full(&target), b"").unwrap();
    let ino = fs::metadata(store.full(&target)).unwrap().ino();
    let mut bins = Map::new();
    bins.insert(
        "ann/Old".into(),
        json!({"original": target, "deleted": now() as i64, "restoring": target, "boot": "earlier", "stage": stage, "claim": ino}),
    );
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    let (_, v) = call(&store, "GET", "bin?space=ann");
    assert_eq!((v[0]["name"].as_str(), v[0]["restoring"].as_bool()), (Some("Old"), None), "{v}");
    assert!(!store.full(&target).exists(), "the empty claim goes");
    assert!(store.load_json(&store.bin_index_path())["ann/Old"].get("restoring").is_none());
    let t0 = std::time::Instant::now();
    while store.full(&stage).exists() {
        assert!(t0.elapsed().as_secs() < 10, "the staging copy stays");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_put_back_keeps_a_file_saved_meanwhile_and_empty_bin_waits_for_it() {
    let (dir, store, library, _) = share_store();
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    fs::write(dir.join("ann/.bin/Note.txt"), b"old words").unwrap();
    let original = format!("ann/{}/Library/Note.txt", crate::mounts::DIRECTORY);
    let mut bins = Map::new();
    bins.insert("ann/Note.txt".into(), json!({"original": original, "deleted": now() as i64, "files": {}, "folders": {}}));
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    GRANT_MOUNTS.with(|g| g.set(true));
    FORCE_CROSS.with(|c| c.set(true));
    let (code, v) = call(&store, "POST", "bin/restore?space=ann&name=Note.txt");
    FORCE_CROSS.with(|c| c.set(false));
    GRANT_MOUNTS.with(|g| g.set(false));
    assert_eq!((code, v["copying"].as_bool()), (200, Some(true)), "{v}");
    assert_eq!(call(&store, "GET", "bin?space=ann").1[0]["restoring"].as_bool(), Some(true));
    // Card 446: all it holds is being put back, so nothing is deleted and it says so.
    assert_eq!(call(&store, "DELETE", "bin?space=ann").0, 409);
    assert!(dir.join("ann/.bin/Note.txt").is_file(), "Empty Bin skips what is being put back");
    // Someone saves a file under the reserved name meanwhile: both are kept.
    fs::write(library.join("Note.txt"), b"new words").unwrap();
    drop(guard);
    let t0 = std::time::Instant::now();
    while store.load_json(&store.bin_index_path()).contains_key("ann/Note.txt") {
        assert!(t0.elapsed().as_secs() < 10, "never finished: {}", super::transfer::tests::jobs_report());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(fs::read(library.join("Note.txt")).unwrap(), b"new words");
    assert_eq!(fs::read(library.join("Note (restored).txt")).unwrap(), b"old words");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_unmounted_share_keeps_its_bin_records_and_lost_records_go() {
    let (dir, store, library, big) = share_store();
    store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap();
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    let mut bins = store.load_json(&store.bin_index_path());
    bins["ann/Big"]["deleted"] = json!(now() as i64 - 600);
    // A record whose item never arrived, in a bin that is there: dropped after a few minutes.
    bins.insert("ann/Lost".into(), json!({"original": "ann/Lost", "deleted": now() as i64 - 600, "bin": "ann/.bin"}));
    store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
    // The share goes away (unmounted: an empty folder is left).
    let away = dir.join("away");
    fs::rename(&library, &away).unwrap();
    fs::create_dir(&library).unwrap();
    assert_eq!(call(&store, "GET", "bin?space=ann").1, json!([]));
    let bins = store.load_json(&store.bin_index_path());
    assert!(bins.contains_key("ann/Big") && !bins.contains_key("ann/Lost"));
    // Mounted again: listed with its own days.
    fs::remove_dir(&library).unwrap();
    fs::rename(&away, &library).unwrap();
    let (_, v) = call(&store, "GET", "bin?space=ann");
    assert_eq!((v[0]["name"].as_str(), v[0]["original"].as_str()), (Some("Big"), Some(big.as_str())), "{v}");
    assert!(v[0]["deleted"].as_i64().unwrap() < now() as i64 - 500);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_of_a_move_puts_the_file_back_where_it_was() {
    let (dir, store, id) = undo_store();
    let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=B"));
    assert_eq!((code, v["name"].as_str(), v["id"].as_str()), (200, Some("a.xlsx"), Some(id.as_str())));
    // The Drive's Undo: back to A under its old name, checked to be still in B.
    let (code, _) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=a.xlsx"));
    assert_eq!(code, 200);
    assert!(dir.join("A/a.xlsx").is_file() && !dir.join("B/a.xlsx").exists());
    assert_eq!(store.path_of(&id).unwrap().as_deref(), Some("A/a.xlsx"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_of_a_moved_photo_brings_its_sidecar_back_too() {
    let (dir, store, _) = undo_store();
    fs::write(dir.join("A/p.jpg"), b"pic").unwrap();
    fs::write(dir.join("A/p.jpg.xmp"), b"edits").unwrap();
    let id = store.synced_index().unwrap().iter().find(|(_, v)| v.as_str() == "A/p.jpg").unwrap().0.clone();
    let (code, _) = call(&store, "POST", &format!("files/{id}/move?folder=B"));
    assert_eq!(code, 200);
    assert!(dir.join("B/p.jpg.xmp").is_file() && !dir.join("A/p.jpg.xmp").exists());
    let (code, _) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/p.jpg&as=p.jpg"));
    assert_eq!(code, 200);
    assert!(dir.join("A/p.jpg").is_file() && !dir.join("B/p.jpg").exists());
    assert_eq!(fs::read(dir.join("A/p.jpg.xmp")).unwrap(), b"edits");
    assert!(!dir.join("B/p.jpg.xmp").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_of_a_move_is_refused_after_it_moved_again_or_the_name_was_taken() {
    let (dir, store, id) = undo_store();
    fs::create_dir_all(dir.join("C")).unwrap();
    assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
    // Someone else moves it on to C: the Undo of our move must not drag it back from there.
    assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=C")).0, 200);
    let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=a.xlsx"));
    assert_eq!(code, 409, "{v}");
    assert!(v["error"].as_str().unwrap().contains("moved or renamed since"));
    assert!(dir.join("C/a.xlsx").is_file(), "left where it is");
    // Back in B, but a new a.xlsx now sits in A: refused rather than putting back "a (2).xlsx".
    assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
    fs::write(dir.join("A/a.xlsx"), b"new").unwrap();
    let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=a.xlsx"));
    assert_eq!(code, 409, "{v}");
    assert!(dir.join("B/a.xlsx").is_file() && !dir.join("A/a (2).xlsx").exists());
    assert_eq!(fs::read(dir.join("A/a.xlsx")).unwrap(), b"new", "the other file is untouched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_of_renames_folder_moves_new_folders_and_the_bin() {
    let (dir, store, id) = undo_store();
    // A file's rename, undone exactly; refused when the old name was taken meanwhile.
    assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=Plan")).0, 200);
    assert!(dir.join("A/Plan.xlsx").is_file());
    assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=a.xlsx&from=A/Plan.xlsx&exact=1")).0, 200);
    assert!(dir.join("A/a.xlsx").is_file());
    assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=Plan")).0, 200);
    fs::write(dir.join("A/a.xlsx"), b"other").unwrap();
    assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=a.xlsx&from=A/Plan.xlsx&exact=1")).0, 409);
    fs::remove_file(dir.join("A/a.xlsx")).unwrap();
    // A folder moved into B and back under its own name; refused once one of that name is there.
    assert_eq!(call(&store, "POST", "folders/move?path=A&to=B").1["path"], "B/A");
    assert_eq!(call(&store, "POST", "folders/move?path=B/A&to=&as=A").1["path"], "A");
    assert_eq!(call(&store, "POST", "folders/move?path=A&to=B").1["path"], "B/A");
    fs::create_dir(dir.join("A")).unwrap();
    assert_eq!(call(&store, "POST", "folders/move?path=B/A&to=&as=A").0, 409);
    assert!(dir.join("B/A/Plan.xlsx").is_file());
    // A new folder's Undo only bins it while it is empty.
    let (_, v) = call(&store, "POST", "folders?path=B&name=New");
    assert_eq!(v["path"], "B/New");
    fs::write(dir.join("B/New/x.txt"), b"x").unwrap();
    assert_eq!(call(&store, "DELETE", "folders?path=B/New&if_empty=1").0, 409);
    fs::remove_file(dir.join("B/New/x.txt")).unwrap();
    assert_eq!(call(&store, "DELETE", "folders?path=B/New&if_empty=1").0, 200);
    // Binned, then put back by its Undo: same place, same id.
    let (code, v) = call(&store, "DELETE", &format!("files/{id}"));
    assert_eq!((code, v["bin"].as_str()), (200, Some("Plan.xlsx")));
    assert_eq!(call(&store, "POST", "bin/restore?name=Plan.xlsx&expect=B/A/Wrong.xlsx&exact=1").0, 409);
    let (code, v) = call(&store, "POST", "bin/restore?name=Plan.xlsx&expect=B/A/Plan.xlsx&exact=1");
    assert_eq!((code, v["path"].as_str()), (200, Some("B/A/Plan.xlsx")));
    assert_eq!(store.path_of(&id).unwrap().as_deref(), Some("B/A/Plan.xlsx"));
    // Its folder gone meanwhile: refused (a plain Restore would put it at the top).
    call(&store, "DELETE", &format!("files/{id}"));
    fs::remove_dir_all(dir.join("B/A")).unwrap();
    assert_eq!(call(&store, "POST", "bin/restore?name=Plan.xlsx&expect=B/A/Plan.xlsx&exact=1").0, 409);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_move_back_keeps_the_files_own_extension() {
    let (dir, store, id) = undo_store();
    assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
    // `as=` names it as a rename would: never a new extension (report.xlsx -> report.html).
    let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=evil.html"));
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["name"], "evil.html.xlsx");
    assert!(!dir.join("A/evil.html").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_undo_refuses_another_folder_that_took_its_place() {
    let (dir, store, _) = undo_store();
    let (code, v) = call(&store, "POST", "folders/move?path=A&to=B");
    assert_eq!(code, 200);
    let fid = v["id"].as_str().unwrap().to_string();
    assert!(!fid.is_empty());
    // Someone renames ours away and makes a different "A" in B.
    assert_eq!(call(&store, "POST", "folders/rename?path=B/A&name=Mine").1["path"], "B/Mine");
    fs::create_dir(dir.join("B/A")).unwrap();
    let (code, v) = call(&store, "POST", &format!("folders/move?path=B/A&to=&as=A&id={fid}"));
    assert_eq!(code, 409, "{v}");
    assert!(dir.join("B/A").is_dir() && !dir.join("A").exists(), "the other folder is left alone");
    // Ours, with its id: moved back. A rename answers with the id too.
    let (code, v) = call(&store, "POST", &format!("folders/move?path=B/Mine&to=&as=A&id={fid}"));
    assert_eq!((code, v["path"].as_str()), (200, Some("A")), "{v}");
    let (_, v) = call(&store, "POST", "folders/rename?path=A&name=Z");
    assert_eq!(v["id"].as_str(), Some(fid.as_str()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sidecars_never_replace_or_follow_and_moves_are_all_or_nothing() {
    let dir = crate::testapp::temp_folder("starsheets-side");
    fs::create_dir_all(dir.join("to")).unwrap();
    let (pic, side) = (dir.join("a.jpg"), dir.join("a.jpg.xmp"));
    fs::write(&pic, b"picture").unwrap();
    fs::write(&side, b"ours").unwrap();
    // Someone else's file at the destination's sidecar name: refused (409), nothing moved,
    // their file untouched, the claimed placeholder gone.
    fs::write(dir.join("to/b.jpg.xmp"), b"theirs").unwrap();
    fs::write(dir.join("to/b.jpg"), b"").unwrap();
    let e = with_sidecar(&pic, &side, &dir.join("to/b.jpg"), false).unwrap_err();
    assert_eq!(e.code, 409);
    assert_eq!(fs::read(dir.join("to/b.jpg.xmp")).unwrap(), b"theirs");
    assert!(!dir.join("to/b.jpg").exists());
    assert_eq!((fs::read(&pic).unwrap(), fs::read(&side).unwrap()), (b"picture".to_vec(), b"ours".to_vec()));
    // A link at the sidecar name is neither followed nor replaced, by a copy or a move.
    let outside = dir.join("outside");
    fs::write(&outside, b"keep").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("to/c.jpg.xmp")).unwrap();
    assert!(with_sidecar(&pic, &side, &dir.join("to/c.jpg"), true).is_err());
    assert!(with_sidecar(&pic, &side, &dir.join("to/c.jpg"), false).is_err());
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
    assert!(copy_new(&side, &dir.join("to/c.jpg.xmp")).is_err() && move_new(&side, &dir.join("to/c.jpg.xmp")).is_err());
    // The picture can't follow (gone): the sidecar comes back.
    let e = with_sidecar(&dir.join("missing.jpg"), &side, &dir.join("to/d.jpg"), false);
    assert!(e.is_err() && side.exists() && !dir.join("to/d.jpg.xmp").exists());
    // The normal case: both arrive, and a copy leaves both behind.
    with_sidecar(&pic, &side, &dir.join("to/e.jpg"), true).unwrap();
    assert_eq!(fs::read(dir.join("to/e.jpg.xmp")).unwrap(), b"ours");
    with_sidecar(&pic, &side, &dir.join("to/f.jpg"), false).unwrap();
    assert!(!pic.exists() && !side.exists() && dir.join("to/f.jpg.xmp").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_name_whose_sidecar_exists_counts_as_taken() {
    let dir = crate::testapp::temp_folder("starsheets-claim");
    fs::create_dir_all(dir.join("f")).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    fs::write(dir.join("f/p.jpg.xmp"), b"theirs").unwrap();
    assert_eq!(store.claim_name("f", "p", ".jpg", None).unwrap(), "p (2).jpg");
    let _ = fs::remove_dir_all(&dir);
}

/// The kinds of folder listing a disk or a network share gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Listing {
    Real,
    /// The type is not in the listing: each entry is looked at.
    NoTypes,
    /// A link is listed as what it points to.
    LinksAsFiles,
}

/// Per store folder, what its listings say about their entries ([`Store::listed_type`]), in any thread:
/// a request walks on another one than its test.
static LISTINGS: std::sync::Mutex<Vec<(PathBuf, Listing)>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn set_listing(root: &Path, kind: Listing) {
    let mut all = LISTINGS.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(r, _)| r != root);
    all.push((root.to_path_buf(), kind));
}

pub(super) fn listing_of(root: &Path) -> Listing {
    LISTINGS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(r, _)| r == root).map_or(Listing::Real, |(_, k)| *k)
}

thread_local! {
    /// How many folder listings [`Store::listing`] read in this test thread (card 345 S2).
    pub(crate) static LISTED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// Seconds the listing cache's clock is moved on in this test thread (its max age).
    pub(crate) static LISTING_SKEW_SECS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// A watcher report made WHILE the next listing is read (the epoch race), then cleared.
    pub(crate) static REPORT_DURING_LISTING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Folders whose `read_dir` fails in this test thread (walk_dir's test seam).
    pub(crate) static READ_DIR_FAILS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Store paths whose `symlink_metadata` fails in this test thread ([`Store::lstat`]'s seam).
    pub(super) static STAT_FAILS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Folders the disk refuses to make in this test thread (New folder).
    pub(super) static MAKE_FAILS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// What happens outside Starbase between the look at a free place and the putting there.
    static MEANWHILE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// Folders whose `read_dir` succeeds but lists nothing in this test thread (a CIFS
    /// hiccup can serve a folder as empty while its files still stat fine).
    pub(super) static READ_DIR_EMPTY: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Record files whose stat AND read fail in this test thread ([`super::probe_path`]).
    pub(super) static UNREACHABLE: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Runs once inside [`Store::held_keys`], after its read and before the cache insert
    /// (review r3 MUST 2: another thread's good read lands there).
    pub(super) static AFTER_MISSING_READ: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// Runs once inside `save_missing`, after the `.bak` and before missing.json itself (card 598).
    pub(super) static BETWEEN_MISSING_WRITES: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// Runs once inside `load_missing`, before a repair writes the record (card 598).
    pub(super) static BEFORE_MISSING_REPAIR_SAVE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// The time [`super::clock`] gives in this test thread (None = the real clock).
    pub(crate) static CLOCK: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Data review S3 (investigation, fails on main): one folder that can't be read for a moment
/// (a NAS hiccup) must not cost the files under it their ids. `path_of` for a file whose
/// indexed path is unreachable falls back on `synced_index`, which walks, skips the
/// unreadable folder without a word, drops every id under it and SAVES the index; when the
/// folder is back the same files get NEW ids, orphaning stars, shares, links and comments.
#[test]
fn unreadable_folder_during_a_sync_keeps_ids_beneath_it() {
    let dir = crate::testapp::temp_folder("starsheets-walkfail");
    fs::create_dir_all(dir.join("Work/Deep")).unwrap();
    fs::create_dir_all(dir.join("Other")).unwrap();
    fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
    fs::write(dir.join("Work/Deep/b.xlsx"), b"b").unwrap();
    fs::write(dir.join("Other/c.xlsx"), b"c").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let before = store.synced_index().unwrap();
    let id_of = |ix: &Index, p: &str| ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone());
    let a = id_of(&before, "Work/a.xlsx").expect("id for a");
    let b = id_of(&before, "Work/Deep/b.xlsx").expect("id for b");
    // The NAS drops "Work" for a moment; an open file elsewhere asks where it is now.
    READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
    let _ = store.path_of("no-such-id");
    READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    let saved = store.load_index();
    assert_eq!(saved.get(&a).map(String::as_str), Some("Work/a.xlsx"), "id of Work/a.xlsx survives an unreadable Work (saved index)");
    assert_eq!(saved.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "id of Work/Deep/b.xlsx survives");
    // Folder back: same ids, not new ones.
    let after = store.synced_index().unwrap();
    assert_eq!(id_of(&after, "Work/a.xlsx"), Some(a), "Work/a.xlsx keeps its id after the folder is back");
    assert_eq!(id_of(&after, "Work/Deep/b.xlsx"), Some(b), "Work/Deep/b.xlsx keeps its id");
    let _ = fs::remove_dir_all(&dir);
}

/// Work/a.xlsx, Work/Deep/b.xlsx, Other/c.xlsx with ids (and folder ids) from one full walk.
pub(super) fn meanwhile() {
    if let Some(act) = MEANWHILE.with(|m| m.borrow_mut().take()) {
        act();
    }
}

pub(super) fn next_meanwhile(act: impl FnOnce() + 'static) {
    MEANWHILE.with(|m| *m.borrow_mut() = Some(Box::new(act)));
}

fn walkfail_store() -> (PathBuf, Store, Index, Index) {
    let dir = crate::testapp::temp_folder("starsheets-walkfail");
    fs::create_dir_all(dir.join("Work/Deep")).unwrap();
    fs::create_dir_all(dir.join("Other")).unwrap();
    fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
    fs::write(dir.join("Work/Deep/b.xlsx"), b"b").unwrap();
    fs::write(dir.join("Other/c.xlsx"), b"c").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let files = store.synced_index().unwrap();
    let folders = store.synced_folders().unwrap();
    (dir, store, files, folders)
}

fn id_at(ix: &Index, p: &str) -> Option<String> {
    ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone())
}

/// No regression: a folder deleted for real (outside Starbase) still loses its ids, files
/// and folders, on the next full walk; nothing else does.
#[test]
fn a_truly_deleted_folder_still_drops_its_ids() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let c = id_at(&files, "Other/c.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    fs::remove_dir_all(dir.join("Work")).unwrap();
    {
        // As a request does it: only a look-up under the store lock lists the folders again (card 640).
        let lock = crate::lockstat::TimedMutex::new();
        let _g = lock.lock().unwrap();
        assert_eq!(store.path_of(&a).unwrap(), None, "a deleted file is not served");
    }
    let saved = store.load_index();
    assert!(!saved.contains_key(&a), "deleted file's id dropped");
    assert!(id_at(&saved, "Work/Deep/b.xlsx").is_none(), "deleted file's id dropped (deep)");
    assert_eq!(saved.get(&c).map(String::as_str), Some("Other/c.xlsx"), "the rest keeps its ids");
    assert!(!store.synced_folders().unwrap().contains_key(&deep), "deleted folder's id dropped");
    // The background walk agrees, and drops a hand-deleted file too (in a folder that still
    // lists something: a folder left empty holds its ids for 7 days, see below).
    fs::write(dir.join("Other/keep.xlsx"), b"k").unwrap();
    fs::remove_file(dir.join("Other/c.xlsx")).unwrap();
    let (f, d, complete) = store.walk_checked();
    assert!(complete);
    assert!(store.rewalk_merge(&f, &d, complete).unwrap());
    assert!(!store.load_index().contains_key(&c), "background walk drops a deleted file");
    let _ = fs::remove_dir_all(&dir);
}

/// Data review S3 through the HTTP route (rule 13h): the full Drive list made while "Work"
/// can't be read keeps Work's file and folder ids; once it can, the list shows the SAME ids
/// (so stars "f:<id>", shares, links and comments, all keyed by id, stay with the files).
#[test]
fn unreadable_then_readable_folder_keeps_the_same_ids_through_the_list() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let b = id_at(&files, "Work/Deep/b.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
    let (code, _) = call(&store, "GET", "files");
    let folders_now = store.synced_folders().unwrap();
    READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    assert_eq!(code, 200);
    let saved = store.load_index();
    assert_eq!(saved.get(&a).map(String::as_str), Some("Work/a.xlsx"), "kept while unreadable");
    assert_eq!(saved.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "kept while unreadable (deep)");
    assert_eq!(folders_now.get(&deep).map(String::as_str), Some("Work/Deep"), "folder id kept while unreadable");
    let (code, v) = call(&store, "GET", "files");
    assert_eq!(code, 200);
    let row_id = |name: &str| v["files"].as_array().unwrap().iter().find(|f| f["name"] == name).and_then(|f| f["id"].as_str()).map(str::to_string);
    assert_eq!(row_id("a.xlsx"), Some(a), "same id in the list once Work reads again");
    assert_eq!(row_id("b.xlsx"), Some(b), "same id (deep) once Work reads again");
    assert_eq!(id_at(&store.synced_folders().unwrap(), "Work/Deep"), Some(deep), "same folder id");
    let _ = fs::remove_dir_all(&dir);
}

/// Data review r1 must 1: a folder the NAS lists as EMPTY (no error) while its files still
/// stat fine loses no ids, in the saved index, `path_of`, the Drive list and folder ids.
#[test]
fn folder_listed_empty_while_its_files_stat_keeps_ids() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let b = id_at(&files, "Work/Deep/b.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    READ_DIR_EMPTY.with(|f| f.borrow_mut().push("Work".into()));
    let _ = store.path_of("no-such-id");
    let ix = store.synced_index().unwrap();
    let (code, _) = call(&store, "GET", "files");
    let fo = store.synced_folders().unwrap();
    let a_at = store.path_of(&a).unwrap();
    READ_DIR_EMPTY.with(|f| f.borrow_mut().clear());
    assert_eq!(code, 200);
    assert_eq!(ix.get(&a).map(String::as_str), Some("Work/a.xlsx"), "listed-empty folder keeps file id");
    assert_eq!(ix.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "keeps deep file id");
    assert_eq!(store.load_index().get(&a).map(String::as_str), Some("Work/a.xlsx"), "saved index keeps it");
    assert_eq!(fo.get(&deep).map(String::as_str), Some("Work/Deep"), "keeps folder id");
    assert_eq!(a_at.as_deref(), Some("Work/a.xlsx"), "path_of still finds it");
    assert_eq!(id_at(&store.synced_index().unwrap(), "Work/a.xlsx"), Some(a), "same id afterwards");
    let _ = fs::remove_dir_all(&dir);
}

/// Data review r1 must 2: a top level that lists nothing (share or dataset not mounted:
/// every path then stats "not found") or a root that is missing drops no id; when the files
/// are back they have the same ids.
#[test]
fn empty_or_missing_root_keeps_every_id() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let c = id_at(&files, "Other/c.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    // Unmounted: only the hidden .starsheets is left at the top.
    let away = dir.with_extension("away");
    fs::create_dir_all(&away).unwrap();
    fs::rename(dir.join("Work"), away.join("Work")).unwrap();
    fs::rename(dir.join("Other"), away.join("Other")).unwrap();
    let (_, _, complete) = store.walk_checked();
    let _ = store.path_of("no-such-id");
    let ix = store.synced_index().unwrap();
    let (code, _) = call(&store, "GET", "files");
    let fo = store.synced_folders().unwrap();
    let (f, d, cm) = store.walk_checked();
    store.rewalk_merge(&f, &d, cm).unwrap();
    fs::rename(away.join("Work"), dir.join("Work")).unwrap();
    fs::rename(away.join("Other"), dir.join("Other")).unwrap();
    assert!(!complete, "an empty top level is a partial walk");
    assert_eq!(code, 200);
    assert!(ix.contains_key(&a) && ix.contains_key(&c), "empty root drops no file id");
    assert!(fo.contains_key(&deep), "empty root drops no folder id");
    let saved = store.load_index();
    assert!(saved.contains_key(&a) && saved.contains_key(&c), "saved index keeps every id");
    // Root missing altogether: nothing is written, nothing drops.
    let gone = dir.with_extension("gone");
    fs::rename(&dir, &gone).unwrap();
    let _ = store.synced_index();
    let _ = store.synced_folders();
    let missing_root_recreated = dir.exists();
    fs::rename(&gone, &dir).unwrap();
    assert!(!missing_root_recreated, "a missing root is not recreated (no index written)");
    let after = store.synced_index().unwrap();
    assert_eq!(id_at(&after, "Work/a.xlsx"), Some(a), "same id once mounted again");
    assert_eq!(id_at(&after, "Other/c.xlsx"), Some(c), "same id once mounted again");
    assert_eq!(id_at(&store.synced_folders().unwrap(), "Work/Deep"), Some(deep), "same folder id");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&away);
}

/// Moves Work's contents away so Work lists EMPTY and everything below it says "not
/// found" (a child dataset not mounted, or locked, inside a mounted share). Returns where.
fn unmount_work(dir: &Path) -> PathBuf {
    let away = dir.with_extension("away");
    fs::create_dir_all(&away).unwrap();
    fs::rename(dir.join("Work/a.xlsx"), away.join("a.xlsx")).unwrap();
    fs::rename(dir.join("Work/Deep"), away.join("Deep")).unwrap();
    away
}

fn remount_work(dir: &Path, away: &Path) {
    fs::rename(away.join("a.xlsx"), dir.join("Work/a.xlsx")).unwrap();
    fs::rename(away.join("Deep"), dir.join("Work/Deep")).unwrap();
}

/// Lead rule (data review r2 must 1): a child folder that suddenly lists empty (unmounted
/// dataset) keeps the ids under it, hidden from the list and from `path_of`, through every
/// walk path (synced_index, GET files, synced_folders, the background walk); when it fills
/// again the same ids come back (stars, shares and links are kept by id).
#[test]
fn an_unmounted_child_folder_keeps_its_ids_hidden_until_it_comes_back() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let b = id_at(&files, "Work/Deep/b.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    let away = unmount_work(&dir);
    // Seen missing "an hour from now": the test's rename back (its remount) then sets a
    // ctime before missing-since, as a real remount (which changes no file) would.
    CLOCK.with(|c| c.set(Some(now() + 3600.0)));
    let (f, d, complete) = store.walk_checked();
    let ix = store.synced_index().unwrap();
    let (code, v) = call(&store, "GET", "files");
    let fo = store.synced_folders().unwrap();
    store.rewalk_merge(&f, &d, complete).unwrap();
    let a_at = store.path_of(&a).unwrap();
    let (saved, saved_folders) = (store.load_index(), store.load_folders());
    let names: Vec<String> = v["files"].as_array().unwrap().iter().filter_map(|r| r["name"].as_str().map(str::to_string)).collect();
    CLOCK.with(|c| c.set(None));
    remount_work(&dir, &away);
    assert!(complete, "the rest of the share lists fine: a full walk");
    assert_eq!(code, 200);
    assert_eq!(ix.get(&a).map(String::as_str), Some("Work/a.xlsx"), "file id under the empty folder is kept");
    assert_eq!(ix.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "deep file id is kept");
    assert_eq!(fo.get(&deep).map(String::as_str), Some("Work/Deep"), "folder id under it is kept");
    assert!(saved.contains_key(&a) && saved.contains_key(&b), "background walk keeps the file ids too");
    assert!(saved_folders.contains_key(&deep), "background walk keeps the folder id too");
    assert!(!names.iter().any(|n| n == "a.xlsx" || n == "b.xlsx"), "held files are not listed: {names:?}");
    assert_eq!(a_at, None, "a held file does not open (it is not on disk)");
    let after = store.synced_index().unwrap();
    assert_eq!(id_at(&after, "Work/a.xlsx"), Some(a), "same id once the folder fills again");
    assert_eq!(id_at(&after, "Work/Deep/b.xlsx"), Some(b), "same deep id once back");
    assert_eq!(id_at(&store.synced_folders().unwrap(), "Work/Deep"), Some(deep), "same folder id once back");
    assert!(store.load_json(&store.missing_path()).is_empty(), "missing-since records cleared once back");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&away);
}

/// Solo/a.txt (Solo's only file) and Top.txt with ids and a public link on a.txt; a.txt is
/// then deleted outside and a full walk holds its id (seen missing 10 s ago).
fn held_solo() -> (PathBuf, Store, String, String) {
    let dir = crate::testapp::temp_folder("starsheets-held");
    fs::create_dir_all(dir.join("Solo")).unwrap();
    fs::write(dir.join("Solo/a.txt"), b"old").unwrap();
    fs::write(dir.join("Top.txt"), b"t").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let a = id_at(&store.synced_index().unwrap(), "Solo/a.txt").unwrap();
    crate::publiclink::update(&store, &a, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&store, &a)["token"].as_str().unwrap().to_string();
    assert_eq!(crate::publiclink::serve(&store, &token, "download", "").code, 200, "the link works first");
    fs::remove_file(dir.join("Solo/a.txt")).unwrap();
    CLOCK.with(|c| c.set(Some(now() - 10.0)));
    let ix = store.synced_index().unwrap();
    CLOCK.with(|c| c.set(None));
    assert!(ix.contains_key(&a), "held: Solo lists empty");
    (dir, store, a, token)
}

/// Card 177 follow-up (r4 SHOULD 2/4): a missing.json that cannot be read must not let a
/// held id resolve again (the old link must not serve a file made at its path).
#[test]
fn a_corrupt_missing_list_never_unhides_a_held_id() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    fs::write(store.missing_path(), b"{ this is not json").unwrap();
    reaches_nothing(&store, &a, &token);
    damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, b"{ this is not json");
}

/// The damaged file is kept aside byte for byte, the id is held with an unknown
/// missing-since, and a complete walk gives the file at its path a NEW id.
fn damaged_record_kept_and_never_reattached(dir: &Path, store: &Store, a: &str, token: &str, bad: &[u8]) {
    let aside: Vec<_> = fs::read_dir(store.meta())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("missing.json.corrupt-"))
        .map(|e| fs::read(e.path()).unwrap())
        .collect();
    assert_eq!(aside, vec![bad.to_vec()], "the damaged file is kept aside, unchanged");
    assert_eq!(store.load_json(&store.missing_path()).get(&format!("f:{a}")), Some(&json!(MISSING_UNKNOWN)), "held, since unknown");
    let ix = store.synced_index().unwrap();
    let new = id_at(&ix, "Solo/a.txt");
    assert!(new.is_some() && new.as_deref() != Some(a), "a walk never re-attaches the old id: {new:?}");
    reaches_nothing(store, a, token);
    let _ = fs::remove_dir_all(dir);
}

/// A missing.json cut off half way (a damaged disk or copy): the held id stays hidden.
#[test]
fn a_half_written_missing_list_never_unhides_a_held_id() {
    let (dir, store, a, token) = held_solo();
    let whole = fs::read(store.missing_path()).unwrap();
    let half = whole[..whole.len() / 2].to_vec();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    fs::write(store.missing_path(), &half).unwrap();
    reaches_nothing(&store, &a, &token);
    damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, &half);
}

/// An empty missing.json: the held id stays hidden, even when the very same file comes
/// back (its missing-since is unknown, so it cannot be told from a new one).
#[test]
fn an_empty_missing_list_never_unhides_a_held_id() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"old").unwrap();
    fs::write(store.missing_path(), b"").unwrap();
    reaches_nothing(&store, &a, &token);
    damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, b"");
}

/// No readable copy names the held ids (missing.json and its .bak both damaged): every id
/// whose file is not there is held instead, so a file made at its path later is new.
#[test]
fn without_any_readable_record_an_id_with_no_file_is_held() {
    let (dir, store, a, token) = held_solo();
    fs::write(store.missing_path(), b"{ this is not json").unwrap();
    fs::write(store.missing_bak_path(), b"").unwrap();
    reaches_nothing(&store, &a, &token);
    assert!(!store.held('f', &id_at(&store.load_index(), "Top.txt").unwrap()), "a file that is there stays reachable");
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    reaches_nothing(&store, &a, &token);
    damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, b"{ this is not json");
}

/// Makes missing.json and its .bak unreadable by an I/O error (a directory in their place:
/// "Is a directory", as a NAS blip gives for both files in one folder). Returns the bytes.
fn break_missing_reads(store: &Store) -> (Vec<u8>, Vec<u8>) {
    let (main, bak) = (store.missing_path(), store.missing_bak_path());
    let saved = (fs::read(&main).unwrap_or_default(), fs::read(&bak).unwrap_or_default());
    for f in [&main, &bak] {
        let _ = fs::remove_file(f);
        fs::create_dir_all(f).unwrap();
    }
    saved
}

fn mend_missing_reads(store: &Store, saved: &(Vec<u8>, Vec<u8>)) {
    for (f, b) in [(store.missing_path(), &saved.0), (store.missing_bak_path(), &saved.1)] {
        fs::remove_dir_all(&f).unwrap();
        fs::write(&f, b).unwrap();
    }
}

/// Review r1 MUST 1: missing.json AND its .bak fail to read (I/O, not damage) while a NEW
/// file sits at a held path: the last good record in memory keeps the id held, nothing is
/// kept aside or written, no walk runs on that read; once it reads, the file gets a new id.
#[test]
fn an_unreadable_missing_list_and_bak_never_unhide_a_held_id() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    let saved = break_missing_reads(&store);
    reaches_nothing(&store, &a, &token);
    assert!(store.held('f', &a), "still held while both files fail to read");
    assert!(store.synced_index().is_err(), "no walk acts on an unreadable record");
    assert!(store.missing_path().is_dir() && store.missing_bak_path().is_dir(), "nothing written over them");
    reaches_nothing(&store, &a, &token);
    mend_missing_reads(&store, &saved);
    let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
    assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
    reaches_nothing(&store, &a, &token);
    assert!(
        !fs::read_dir(store.meta()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".corrupt-")),
        "an I/O error is not damage"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Review r1 MUST 1, just after start (no record in memory) with missing.json damaged and
/// its .bak unreadable by I/O: EVERY id is held (review r2 MUST 1), nothing is kept aside
/// or rewritten; after a good read the file there is reachable again and the file made at
/// the held path gets a new id.
#[test]
fn at_start_with_no_readable_missing_list_every_id_is_held() {
    let (dir, store, a, token) = held_solo();
    let saved = break_missing_reads(&store);
    fs::remove_dir_all(store.missing_path()).unwrap();
    fs::write(store.missing_path(), b"{ this is not json").unwrap();
    forget_missing(&store.missing_path());
    reaches_nothing(&store, &a, &token);
    let top = id_at(&store.load_index(), "Top.txt").unwrap();
    assert!(store.held('f', &top), "no id is proven safe until a good read");
    assert!(store.synced_index().is_err(), "no walk acts on an unreadable record");
    assert_eq!(fs::read(store.missing_path()).ok().as_deref(), Some(&b"{ this is not json"[..]), "not kept aside or rewritten on an I/O error");
    assert!(store.missing_bak_path().is_dir(), ".bak not written over");
    fs::remove_file(store.missing_path()).unwrap();
    fs::create_dir_all(store.missing_path()).unwrap();
    mend_missing_reads(&store, &saved);
    assert!(!store.held('f', &top), "a good read releases the file that is there");
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
    assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
    reaches_nothing(&store, &a, &token);
    let _ = fs::remove_dir_all(&dir);
}

/// Review r2 MUST 1: a server that just started (no record in memory) while missing.json
/// and its .bak fail to read, with a NEW file already at the held path: the old id is held
/// (no stat of the path decides it), a write that would drop a held id is refused, and the
/// first good read gives the new file a new id.
#[test]
fn at_start_an_unreadable_record_holds_a_held_id_whose_path_has_a_new_file() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    let saved = break_missing_reads(&store);
    forget_missing(&store.missing_path());
    reaches_nothing(&store, &a, &token);
    let mut index = (*store.raw_index()).clone();
    index.insert("newid1".into(), "Top.txt".into());
    assert!(store.add_index_entry(&mut index, "newid1", "Top.txt").is_err(), "a write that would drop a held id is refused");
    assert!(store.raw_index().contains_key(&a), "nothing dropped meanwhile");
    mend_missing_reads(&store, &saved);
    let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
    assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
    reaches_nothing(&store, &a, &token);
    let _ = fs::remove_dir_all(&dir);
}

/// Review r2 MUST 2: missing.json gone (a crash between the .bak and the file, or deleted)
/// while the .bak cannot be checked (a real error: a link loop, ELOOP, which `exists()`
/// reads as "not there"): never "nothing held".
#[cfg(unix)]
#[test]
fn a_missing_list_gone_with_an_unreachable_bak_never_unhides_a_held_id() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    fs::remove_file(store.missing_path()).unwrap();
    let bak = store.missing_bak_path();
    let good = fs::read(&bak).unwrap();
    fs::remove_file(&bak).unwrap();
    std::os::unix::fs::symlink(&bak, &bak).unwrap();
    reaches_nothing(&store, &a, &token);
    assert!(store.synced_index().is_err(), "no walk acts on it");
    fs::remove_file(&bak).unwrap();
    fs::write(&bak, good).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

/// Review r3 MUST 1: a folder replaced by a FILE of the same name (folder A deleted over
/// SMB, a file "A" made): stat of "A/B" says ENOTDIR, which is "not there", not a blip.
/// The walk goes on (new files get ids) and the id under A drops as for any delete.
#[cfg(unix)]
#[test]
fn a_folder_replaced_by_a_file_never_stalls_the_walk() {
    let dir = crate::testapp::temp_folder("starsheets-notdir");
    fs::create_dir_all(dir.join("A/B")).unwrap();
    fs::write(dir.join("A/B/c.txt"), b"c").unwrap();
    fs::write(dir.join("Top.txt"), b"t").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let c = id_at(&store.synced_index().unwrap(), "A/B/c.txt").unwrap();
    fs::remove_dir_all(dir.join("A")).unwrap();
    fs::write(dir.join("A"), b"now a file").unwrap();
    fs::write(dir.join("New.txt"), b"n").unwrap();
    let ix = store.synced_index();
    assert!(ix.is_ok(), "ENOTDIR is 'gone', the walk must not stop: {:?}", ix.err());
    let ix = ix.unwrap();
    assert!(!ix.contains_key(&c), "the id under the replaced folder drops");
    assert!(id_at(&ix, "New.txt").is_some(), "a new file gets an id");
    let _ = fs::remove_dir_all(&dir);
}

/// Review r3 MUST 1, damaged record with no readable .bak: the scan reads ENOTDIR as
/// "gone", so the id is held and the record IS repaired (not "unsure" on every request).
#[cfg(unix)]
#[test]
fn a_damaged_record_with_a_folder_replaced_by_a_file_is_repaired() {
    let dir = crate::testapp::temp_folder("starsheets-notdir");
    fs::create_dir_all(dir.join("A/B")).unwrap();
    fs::write(dir.join("A/B/c.txt"), b"c").unwrap();
    fs::write(dir.join("Top.txt"), b"t").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let c = id_at(&store.synced_index().unwrap(), "A/B/c.txt").unwrap();
    fs::remove_dir_all(dir.join("A")).unwrap();
    fs::write(dir.join("A"), b"now a file").unwrap();
    fs::create_dir_all(store.missing_path().parent().unwrap()).unwrap();
    fs::write(store.missing_path(), b"{ bad").unwrap();
    fs::write(store.missing_bak_path(), b"").unwrap();
    assert!(store.held('f', &c), "gone = held");
    let now = fs::read(store.missing_path()).unwrap();
    assert_ne!(now, b"{ bad".to_vec(), "the record is repaired, not left 'unsure' forever");
    let _ = fs::remove_dir_all(&dir);
}

/// Review r3 MUST 2, the race: thread A's read fails at start (every id held, READ_FAILED
/// set); thread B's good read clears READ_FAILED before A stores its map. A's all-held map
/// must not be cached: the next lookup (file unchanged) releases Top.txt.
#[test]
fn a_start_up_all_held_map_is_never_cached_after_a_racing_good_read() {
    let (dir, store, a, _token) = held_solo();
    let top = id_at(&store.raw_index(), "Top.txt").unwrap();
    let main = store.missing_path();
    forget_missing(&main);
    snap::forget(&main);
    fail_reads_after(&main, 0);
    let root = dir.clone();
    tests::AFTER_MISSING_READ.with(|f| {
        *f.borrow_mut() = Some(Box::new(move || {
            // Thread B: the share is back; its good read of the same, unchanged file.
            stop_failing_reads();
            let b = Store { root, keep: 3, spaces: false };
            assert!(b.load_missing().1, "B's read is good");
        }))
    });
    assert!(store.held('f', &top), "A: just started, unreadable: every id held");
    assert!(!read_failed(&main), "B's good read cleared the mark before A stores its map");
    assert!(!store.held('f', &top), "A's all-held map was not cached: Top.txt is released");
    assert!(store.held('f', &a), "the real held id stays held");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 598: the first save ever of missing.json has a moment with its `.bak` there and the
/// file itself not yet. A permission check in that moment (no store lock) is not a deletion to
/// repair: the id keeps its real missing-since, the save succeeds, and the file that comes
/// back has its id again.
#[test]
fn a_look_during_the_first_save_of_the_missing_list_is_no_repair() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    let dir = crate::testapp::temp_folder("starsheets-firstsave");
    fs::create_dir_all(dir.join("Solo")).unwrap();
    fs::write(dir.join("Solo/a.txt"), b"old").unwrap();
    fs::write(dir.join("Top.txt"), b"t").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let a = id_at(&store.synced_index().unwrap(), "Solo/a.txt").unwrap();
    assert!(!store.missing_path().exists() && !store.missing_bak_path().exists(), "never saved before");
    fs::rename(dir.join("Solo/a.txt"), dir.join(".away")).unwrap();

    let (saved, after_save) = channel::<()>();
    let (looked, look) = channel::<bool>();
    let (other, id) = (Store { root: dir.clone(), keep: 3, spaces: false }, a.clone());
    BETWEEN_MISSING_WRITES.with(|f| {
        *f.borrow_mut() = Some(Box::new(move || {
            assert!(other.missing_bak_path().exists() && !other.missing_path().exists(), "the moment meant here");
            let (repairs, repairing) = channel::<()>();
            let (starts, started) = channel::<()>();
            std::thread::spawn(move || {
                // Would the look repair, its write comes after the save's.
                BEFORE_MISSING_REPAIR_SAVE.with(|f| {
                    *f.borrow_mut() = Some(Box::new(move || {
                        let _ = repairs.send(());
                        let _ = after_save.recv_timeout(Duration::from_secs(20));
                    }))
                });
                let _ = starts.send(());
                let _ = looked.send(other.held('f', &id));
            });
            started.recv_timeout(Duration::from_secs(60)).expect("the look starts");
            // A look that waits for this save never says it repairs: go on without it.
            let _ = repairing.recv_timeout(Duration::from_millis(500));
        }))
    });
    // "Seen missing in an hour": the rename back then counts as before it (see `remount_work`).
    let at = now() + 3600.0;
    CLOCK.with(|c| c.set(Some(at)));
    let walked = store.synced_index();
    CLOCK.with(|c| c.set(None));
    let _ = saved.send(());
    let held = look.recv_timeout(Duration::from_secs(60)).expect("the look ends");

    assert!(walked.is_ok(), "the save succeeds: {:?}", walked.err());
    assert!(held, "the look sees the id as held");
    let key = format!("f:{a}");
    for path in [store.missing_path(), store.missing_bak_path()] {
        assert_eq!(store.load_json(&path).get(&key), Some(&json!(at)), "the real missing-since stays in {}", path.display());
    }
    fs::rename(dir.join(".away"), dir.join("Solo/a.txt")).unwrap();
    assert_eq!(id_at(&store.synced_index().unwrap(), "Solo/a.txt"), Some(a), "back with its own id");
    let _ = fs::remove_dir_all(&dir);
}

/// A missing.json really deleted, its `.bak` there, is still repaired: held with an unknown
/// missing-since, both files written, and the file at its path gets a new id.
#[test]
fn a_deleted_missing_list_is_repaired_from_its_bak() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    fs::remove_file(store.missing_path()).unwrap();
    reaches_nothing(&store, &a, &token);
    for path in [store.missing_path(), store.missing_bak_path()] {
        assert_eq!(store.load_json(&path).get(&format!("f:{a}")), Some(&json!(MISSING_UNKNOWN)), "{}", path.display());
    }
    let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
    assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// Review r3 inventory: an error (not "not found") injected at each held-id filesystem
/// call that has a test seam never drops, re-attaches or resolves the held id.
#[test]
fn an_error_at_any_checked_call_never_drops_or_reattaches_a_held_id() {
    type Case = (&'static str, fn(&Path, &Store, &str));
    let cases: [Case; 6] = [
        ("changed_after: the file back at the held path", |dir, store, a| {
            fs::write(dir.join("Solo/a.txt"), b"new").unwrap();
            STAT_FAILS.with(|f| f.borrow_mut().push("Solo/a.txt".into()));
            let present: BTreeSet<&str> = ["Solo/a.txt", "Top.txt"].into();
            assert!(store.held_missing(&store.raw_index(), &present, 'f').is_err());
            assert!(store.held('f', a));
        }),
        ("under_empty_folder: stat of the folder above", |_, store, a| {
            STAT_FAILS.with(|f| f.borrow_mut().push("Solo".into()));
            let present: BTreeSet<&str> = ["Top.txt"].into();
            assert!(store.held_missing(&store.raw_index(), &present, 'f').is_err());
            assert!(store.held('f', a));
        }),
        ("under_empty_folder: listing the folder above", |_, store, a| {
            READ_DIR_FAILS.with(|f| f.borrow_mut().push("Solo".into()));
            let present: BTreeSet<&str> = ["Top.txt"].into();
            assert!(store.held_missing(&store.raw_index(), &present, 'f').is_err());
            assert!(store.held('f', a));
        }),
        (".bak stat with missing.json gone", |_, store, a| {
            fs::remove_file(store.missing_path()).unwrap();
            UNREACHABLE.with(|f| f.borrow_mut().push(store.missing_bak_path()));
            assert!(store.held('f', a));
            assert!(store.synced_index().is_err());
        }),
        ("damaged, no .bak: stat of an id's file", |_, store, a| {
            fs::write(store.missing_path(), b"{ bad").unwrap();
            fs::write(store.missing_bak_path(), b"").unwrap();
            let top = id_at(&store.load_index(), "Top.txt").unwrap();
            STAT_FAILS.with(|f| f.borrow_mut().push("Top.txt".into()));
            assert!(store.held('f', a) && store.held('f', &top), "unknown = held");
            assert_eq!(fs::read(store.missing_path()).unwrap(), b"{ bad", "nothing kept aside or repaired");
        }),
        ("damaged: stat of the .corrupt- name", |_, store, a| {
            fs::write(store.missing_path(), b"{ bad").unwrap();
            CLOCK.with(|c| c.set(Some(1000.0)));
            UNREACHABLE.with(|f| f.borrow_mut().push(beside(&store.missing_path(), ".corrupt-1000")));
            assert!(store.held('f', a));
            assert_eq!(fs::read(store.missing_path()).unwrap(), b"{ bad", "never renamed over an unchecked name");
            CLOCK.with(|c| c.set(None));
        }),
    ];
    for (name, case) in cases {
        let (dir, store, a, token) = held_solo();
        case(&dir, &store, &a);
        assert!(store.raw_index().contains_key(&a), "{name}: the id is not dropped");
        reaches_nothing(&store, &a, &token);
        STAT_FAILS.with(|f| f.borrow_mut().clear());
        READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        UNREACHABLE.with(|f| f.borrow_mut().clear());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// The old id reaches nothing: its public link answers "File not found", no share or open
/// finds a file for it.
fn reaches_nothing(store: &Store, a: &str, token: &str) {
    let r = crate::publiclink::serve(store, token, "download", "");
    assert_eq!(r.code, 404, "old public link");
    assert!(String::from_utf8_lossy(&r.body).contains("File not found"), "old link page");
    assert_eq!(crate::sharing::Access::path_for(store, false, None, a), None, "old id opens nothing");
    assert!(!crate::sharing::Access::new(store, false, None).file_paths.contains_key(a), "old shares name no file");
    assert!(!store.index().contains_key(a), "old id not in the map anyone reads");
}

/// Review r3 must 1: a DIFFERENT file made outside at a held path gets a new id; the held
/// id never resolves (no walk for it either), so the old link and shares reach nothing.
#[test]
fn a_different_file_made_outside_at_a_held_path_gets_a_new_id() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    fs::write(dir.join("Later.txt"), b"a walk would give this an id").unwrap();
    let before_walk = store.path_of(&a).unwrap();
    reaches_nothing(&store, &a, &token);
    let walked = id_at(&store.load_index(), "Later.txt");
    let ix = store.synced_index().unwrap();
    let new = id_at(&ix, "Solo/a.txt");
    assert_eq!(before_walk, None, "a held id never resolves, even with a file back at its path");
    assert_eq!(walked, None, "the old link and path_of ran no walk");
    assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
    assert!(!ix.contains_key(&a), "old id dropped");
    reaches_nothing(&store, &a, &token);
    assert!(store.load_json(&store.missing_path()).is_empty(), "missing-since cleared");
    let _ = fs::remove_dir_all(&dir);
}

/// Review r4 must 1: a crash (or failed id-map write) right after the reborn decision,
/// before the map without the old id is saved: the old id still resolves to nothing, and
/// the retry gives the new file a fresh id and clears the missing-since key.
#[test]
fn a_failed_map_save_after_a_reborn_decision_never_reattaches_the_old_id() {
    let (dir, store, a, token) = held_solo();
    fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
    let saved = store.load_index();
    let present: BTreeSet<&str> = saved.values().map(String::as_str).collect();
    let (_, reborn) = store.held_missing(&saved, &present, 'f').unwrap();
    assert!(reborn.contains(&a), "reborn decision made");
    // The map save never happens (crash / NAS write error): the saved map still has `a`.
    assert!(store.load_index().contains_key(&a), "saved map still names the old id");
    assert_eq!(store.path_of(&a).unwrap(), None, "old id does not resolve between decision and save");
    reaches_nothing(&store, &a, &token);
    let ix = store.synced_index().unwrap();
    let new = id_at(&ix, "Solo/a.txt");
    assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "retry: new file, new id: {new:?}");
    assert!(!ix.contains_key(&a), "retry drops the old id");
    reaches_nothing(&store, &a, &token);
    assert!(store.load_json(&store.missing_path()).is_empty(), "key cleared once the map was saved");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 177 follow-up (r5 SHOULD 3, stale-key cleanup): a file missing for more than the
/// hold (7 days) drops with its missing-since key; one missing for less keeps both; a key
/// left for an id that exists nowhere (crash after the map save, before the clear) goes too.
#[test]
fn held_ids_older_than_seven_days_drop_with_their_keys_and_younger_ones_stay() {
    let dir = crate::testapp::temp_folder("starsheets-heldage");
    for d in ["Old", "Young", "Pad"] {
        fs::create_dir_all(dir.join(d)).unwrap();
    }
    fs::write(dir.join("Old/a.txt"), b"a").unwrap();
    fs::write(dir.join("Young/b.txt"), b"b").unwrap();
    fs::write(dir.join("Pad/c.txt"), b"c").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let ix = store.synced_index().unwrap();
    let (a, b, c) = (id_at(&ix, "Old/a.txt").unwrap(), id_at(&ix, "Young/b.txt").unwrap(), id_at(&ix, "Pad/c.txt").unwrap());
    let walk_at = |ago: f64| {
        CLOCK.with(|c| c.set(Some(now() - ago)));
        let ix = store.synced_index().unwrap();
        CLOCK.with(|c| c.set(None));
        ix
    };
    let day = 24.0 * 3600.0;
    fs::remove_file(dir.join("Old/a.txt")).unwrap();
    let ix = walk_at(8.0 * day);
    assert!(ix.contains_key(&a), "held when first seen missing");
    fs::remove_file(dir.join("Young/b.txt")).unwrap();
    let ix = walk_at(6.0 * day);
    assert!(ix.contains_key(&a) && ix.contains_key(&b), "a is 2 days old, b just now: both held");
    // A key for an id that exists nowhere, as a crash between the map save and the clear leaves.
    let mut since = store.load_json(&store.missing_path());
    since.insert("f:gone0000".into(), json!(now() - 20.0 * day));
    store.save_json(&store.missing_path(), &Value::Object(since)).unwrap();
    let ix = walk_at(0.0);
    assert!(!ix.contains_key(&a), "a missing 8 days: dropped");
    assert!(ix.contains_key(&b), "b missing 6 days: still held");
    assert!(ix.contains_key(&c), "an id never missing is untouched");
    let keys = store.load_json(&store.missing_path());
    assert!(!keys.contains_key(&format!("f:{a}")), "a's key cleared with it: {keys:?}");
    assert!(!keys.contains_key("f:gone0000"), "the stale key of an id nobody has is cleared: {keys:?}");
    assert!(keys.contains_key(&format!("f:{b}")), "b's key stays: {keys:?}");
    assert_eq!(store.path_of(&b).unwrap(), None, "b stays hidden while held");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 177 follow-up (r4 SHOULD 4): a rename (through the route) onto a held id's path
/// gives that path to the renamed file and drops the held id; the old link reaches nothing.
#[test]
fn a_rename_onto_a_held_path_drops_the_held_id() {
    let (dir, store, a, token) = held_solo();
    let (code, v) = post_file(&store, "Solo", "x.txt", b"made in Starbase");
    assert!(code < 300, "{v}");
    let x = v["id"].as_str().unwrap().to_string();
    let q: HashMap<String, String> = [("name", "a.txt")].map(|(k, v)| (k.to_string(), v.to_string())).into();
    let Ok(Reply::Json(r, 200)) = store.route_said("POST", &["files".into(), x.clone(), "rename".into()], &q, None, b"") else {
        panic!("rename refused")
    };
    assert_eq!(r["name"], "a.txt", "{r}");
    let saved = store.load_index();
    assert_eq!(saved.get(&x).map(String::as_str), Some("Solo/a.txt"), "the renamed file keeps its own id");
    assert!(!saved.contains_key(&a), "the held id at that path is dropped by the rename");
    reaches_nothing(&store, &a, &token);
    let _ = fs::remove_dir_all(&dir);
}

/// Same through POST files: the upload gets a new id and the held one is dropped at once.
#[test]
fn an_upload_at_a_held_path_gets_a_new_id() {
    let (dir, store, a, token) = held_solo();
    let (code, v) = post_file(&store, "Solo", "a.txt", b"new upload");
    let new = v["id"].as_str().unwrap_or_default().to_string();
    let saved = store.load_index();
    assert!(code < 300, "{code} {v}");
    assert!(!new.is_empty() && new != a, "upload gets its own id: {v}");
    assert_eq!(saved.get(&new).map(String::as_str), Some("Solo/a.txt"));
    assert!(!saved.contains_key(&a), "held id at that path dropped by the write");
    reaches_nothing(&store, &a, &token);
    assert_eq!(id_at(&store.synced_index().unwrap(), "Solo/a.txt"), Some(new), "the next walk keeps the upload's id");
    let _ = fs::remove_dir_all(&dir);
}

/// Same through the new-folder route: a folder made at a held folder's path gets a new id;
/// the held folder id and the held ids below it are dropped.
#[test]
fn a_new_folder_at_a_held_folder_path_gets_a_new_id() {
    let dir = crate::testapp::temp_folder("starsheets-heldf");
    fs::create_dir_all(dir.join("Box/Sub")).unwrap();
    fs::write(dir.join("Box/Sub/b.txt"), b"b").unwrap();
    fs::write(dir.join("Top.txt"), b"t").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let b = id_at(&store.synced_index().unwrap(), "Box/Sub/b.txt").unwrap();
    let sub = id_at(&store.synced_folders().unwrap(), "Box/Sub").unwrap();
    fs::remove_dir_all(dir.join("Box/Sub")).unwrap();
    CLOCK.with(|c| c.set(Some(now() - 10.0)));
    let held = store.synced_index().unwrap().contains_key(&b) && store.synced_folders().unwrap().contains_key(&sub);
    CLOCK.with(|c| c.set(None));
    let hidden = !store.folder_index().contains_key(&sub);
    let (code, v) = call(&store, "POST", "folders?path=Box&name=Sub");
    let (fo, ix) = (store.load_folders(), store.load_index());
    let new = id_at(&fo, "Box/Sub");
    assert!(held && hidden, "held and hidden while Box lists empty");
    assert_eq!((code, v["path"].as_str()), (201, Some("Box/Sub")));
    assert!(new.is_some() && new.as_deref() != Some(sub.as_str()), "new folder, new id: {new:?}");
    assert!(!fo.contains_key(&sub), "held folder id dropped");
    assert!(!ix.contains_key(&b), "held file id below it dropped");
    let _ = fs::remove_dir_all(&dir);
}

/// After 7 days missing, ids under a folder that still lists empty drop as before.
#[test]
fn ids_missing_for_seven_days_under_an_empty_folder_drop() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    let away = unmount_work(&dir);
    let t0 = now();
    let at = |t: f64| {
        CLOCK.with(|c| c.set(Some(t)));
        (store.synced_index().unwrap(), store.synced_folders().unwrap())
    };
    let (ix0, _) = at(t0);
    let (ix6, fo6) = at(t0 + 6.9 * 86400.0);
    let (ix7, fo7) = at(t0 + 7.0 * 86400.0 + 1.0);
    CLOCK.with(|c| c.set(None));
    assert!(ix0.contains_key(&a), "held when first missing");
    assert!(ix6.contains_key(&a) && fo6.contains_key(&deep), "still held after 6.9 days");
    assert!(!ix7.contains_key(&a), "file id dropped after 7 days missing");
    assert!(!fo7.contains_key(&deep), "folder id dropped after 7 days missing");
    assert!(!store.load_index().contains_key(&a), "drop saved");
    remount_work(&dir, &away);
    assert_ne!(id_at(&store.synced_index().unwrap(), "Work/a.xlsx"), Some(a), "back after the hold: a new id");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&away);
}

/// An ordinary delete outside Starbase, in a folder that still lists other entries, drops
/// the id on the next walk as before (no hold).
#[test]
fn deleting_one_file_in_a_non_empty_folder_still_drops_at_once() {
    let (dir, store, _, _) = walkfail_store();
    fs::write(dir.join("Other/d.xlsx"), b"d").unwrap();
    let c = id_at(&store.synced_index().unwrap(), "Other/c.xlsx").unwrap();
    fs::remove_file(dir.join("Other/c.xlsx")).unwrap();
    let after = store.synced_index().unwrap();
    assert!(!after.contains_key(&c), "ordinary delete drops at once");
    assert!(store.load_json(&store.missing_path()).is_empty(), "no missing-since record");
    let _ = fs::remove_dir_all(&dir);
}

/// One file whose stat fails (not "not found") during a walk keeps its id. A new one that can't
/// be looked at makes the walk partial and has no id yet; other NEW files still get theirs.
#[test]
fn a_file_that_cannot_be_checked_keeps_its_id_and_new_files_still_get_ids() {
    let (dir, store, files, _) = walkfail_store();
    let c = id_at(&files, "Other/c.xlsx").unwrap();
    fs::write(dir.join("Other/new.xlsx"), b"n").unwrap();
    fs::write(dir.join("Other/unsure.xlsx"), b"u").unwrap();
    STAT_FAILS.with(|f| f.borrow_mut().extend(["Other/c.xlsx".to_string(), "Other/unsure.xlsx".to_string()]));
    let (_, _, complete) = store.walk_checked();
    let after = store.synced_index().unwrap();
    STAT_FAILS.with(|f| f.borrow_mut().clear());
    assert!(!complete, "a stat error makes the walk partial");
    assert_eq!(after.get(&c).map(String::as_str), Some("Other/c.xlsx"), "unreadable file keeps its id");
    assert!(id_at(&after, "Other/unsure.xlsx").is_none(), "no id before it could be looked at");
    assert!(id_at(&store.load_index(), "Other/new.xlsx").is_some(), "new file got an id (saved)");
    let later = store.synced_index().unwrap();
    assert_eq!(id_at(&later, "Other/c.xlsx"), Some(c), "same id once readable");
    assert!(id_at(&later, "Other/unsure.xlsx").is_some(), "an id once it can be looked at");
    let _ = fs::remove_dir_all(&dir);
}

/// The background walk: only a real "not found" counts as gone. A recheck that fails with
/// another error keeps the id even after a full walk; a partial walk drops nothing, even a
/// file that is really gone (the next full walk does that).
#[test]
fn background_walk_drops_only_on_a_real_not_found() {
    let (dir, store, files, folders) = walkfail_store();
    let a = id_at(&files, "Work/a.xlsx").unwrap();
    let c = id_at(&files, "Other/c.xlsx").unwrap();
    let deep = id_at(&folders, "Work/Deep").unwrap();
    // A walk result that misses Work/a.xlsx and Work/Deep (as if the NAS hid them) but
    // claims to be complete: the recheck errors (not "not found"), so both stay.
    let (f, d, _) = store.walk_checked();
    let f: Vec<String> = f.into_iter().filter(|p| p != "Work/a.xlsx").collect();
    let d: Vec<String> = d.into_iter().filter(|p| !p.starts_with("Work/Deep")).collect();
    STAT_FAILS.with(|s| s.borrow_mut().extend(["Work/a.xlsx".to_string(), "Work/Deep".to_string()]));
    let changed = store.rewalk_merge(&f, &d, true).unwrap();
    STAT_FAILS.with(|s| s.borrow_mut().clear());
    assert!(!changed, "nothing applied on an unsure recheck");
    assert_eq!(store.load_index().get(&a).map(String::as_str), Some("Work/a.xlsx"));
    assert_eq!(store.load_folders().get(&deep).map(String::as_str), Some("Work/Deep"));
    // A partial walk: c is really deleted, but nothing drops until a full walk (Other keeps
    // an entry: a folder left empty holds its ids for 7 days).
    fs::write(dir.join("Other/keep.xlsx"), b"k").unwrap();
    fs::remove_file(dir.join("Other/c.xlsx")).unwrap();
    READ_DIR_FAILS.with(|s| s.borrow_mut().push("Work".into()));
    let (f, d, complete) = store.walk_checked();
    assert!(!complete);
    store.rewalk_merge(&f, &d, complete).unwrap();
    READ_DIR_FAILS.with(|s| s.borrow_mut().clear());
    let saved = store.load_index();
    assert!(saved.contains_key(&a) && saved.contains_key(&c), "partial walk drops nothing");
    let (f, d, complete) = store.walk_checked();
    assert!(complete && store.rewalk_merge(&f, &d, complete).unwrap());
    assert!(!store.load_index().contains_key(&c), "full walk drops the deleted file");
    assert!(store.load_index().contains_key(&a), "and keeps the rest");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 187: files put in or taken out by hand are found by the background walk, which never
/// undoes a change made while it was walking; ids kept in memory follow a hand-restored
/// index.json.
#[test]
fn ids_in_memory_follow_outside_changes_and_racing_moves() {
    let (dir, store, id) = undo_store();
    assert_eq!(store.index().get(&id).map(String::as_str), Some("A/a.xlsx"));
    // Added by hand: no id until a walk; the background walk gives it one.
    fs::write(dir.join("B/new.xlsx"), b"n").unwrap();
    assert!(!store.index().values().any(|p| p == "B/new.xlsx"));
    let (files, folders) = store.walk();
    assert!(store.rewalk_merge(&files, &folders, true).unwrap());
    assert!(store.index().values().any(|p| p == "B/new.xlsx"), "outside-added file has an id");
    // Deleted by hand: the id is refused at once (safe_file), dropped by the next walk.
    let new_id = store.index().iter().find(|(_, p)| *p == "B/new.xlsx").unwrap().0.clone();
    fs::write(dir.join("B/keep.txt"), b"k").unwrap(); // B not left empty (that holds ids 7 days)
    fs::remove_file(dir.join("B/new.xlsx")).unwrap();
    assert_eq!(store.path_of(&new_id).unwrap(), None, "outside-deleted file is not served");
    let (files, folders) = store.walk();
    store.rewalk_merge(&files, &folders, true).unwrap();
    assert!(!store.index().contains_key(&new_id));
    // A walk that raced a move: the moved file keeps its id, the old path gets none.
    let (files, folders) = store.walk();
    assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
    assert!(!store.rewalk_merge(&files, &folders, true).unwrap(), "nothing stale applied");
    assert_eq!(store.index().get(&id).map(String::as_str), Some("B/a.xlsx"));
    assert_eq!(store.index().len(), 2, "a.xlsx and B/keep.txt");
    // index.json written by something else (a restore): the memory copy is not trusted.
    fs::write(store.index_path(), format!("{{\"{id}\": \"B/a.xlsx\", \"zz\": \"B/gone-but-restored.xlsx\"}}")).unwrap();
    assert_eq!(store.index().len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

/// Card 187 (spec A6/A7): a file copied in by hand shows, with an id, the moment its folder is
/// opened in Drive; anywhere else (thumbnails, sharing) it is known after one background walk.
#[test]
fn hand_copied_file_shows_at_once_in_an_opened_folder_and_after_one_walk_elsewhere() {
    let (dir, store, _) = undo_store();
    fs::write(dir.join("B/copied.xlsx"), b"c").unwrap();
    let (code, v) = call(&store, "GET", "files");
    assert_eq!(code, 200);
    let row = v["files"].as_array().unwrap().iter().find(|f| f["name"] == "copied.xlsx").cloned();
    let row = row.expect("hand-copied file listed when its folder is opened");
    assert_eq!(row["folder"], "B");
    let id = row["id"].as_str().unwrap().to_string();
    assert!(!id.is_empty(), "listed with an id at once");
    assert_eq!(store.index().get(&id).map(String::as_str), Some("B/copied.xlsx"), "id kept in memory");
    assert!(store.path_of(&id).unwrap().is_some(), "opens at once");
    // Nobody opens Drive: the in-memory map learns about it on the next background walk.
    fs::write(dir.join("A/elsewhere.xlsx"), b"e").unwrap();
    assert!(!store.index().values().any(|p| p == "A/elsewhere.xlsx"), "no walk per request");
    let (files, folders) = store.walk();
    assert!(store.rewalk_merge(&files, &folders, true).unwrap());
    assert!(store.index().values().any(|p| p == "A/elsewhere.xlsx"), "known after one walk");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 187: a file binned and put back keeps its id, with no walk in between.
#[test]
fn ids_survive_bin_and_restore_without_a_walk() {
    let (dir, store, id) = undo_store();
    assert_eq!(call(&store, "DELETE", &format!("files/{id}")).0, 200);
    let (_, bin) = call(&store, "GET", "bin");
    let name = bin[0]["name"].as_str().unwrap().to_string();
    assert_eq!(call(&store, "POST", &format!("bin/restore?name={name}")).0, 200);
    assert_eq!(store.index().get(&id).map(String::as_str), Some("A/a.xlsx"), "restored file has its old id");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 187: the listing takes a file's type from the snapshot, so a symlinked file pointing
/// outside the library is never in the snapshot (the walk skips links) and a linked folder is
/// refused at folder level by `safe_listed_in`.
#[test]
fn listing_refuses_symlinks_without_per_file_calls() {
    let (dir, store, _) = undo_store();
    fs::create_dir_all(dir.join("real")).unwrap();
    fs::write(dir.join("real/p.jpg"), b"p").unwrap();
    let outside = std::env::temp_dir().join(format!("sl-out-{}", std::process::id()));
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("o.jpg"), b"o").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("linkdir")).unwrap();
    std::os::unix::fs::symlink(outside.join("o.jpg"), dir.join("real/linkfile.jpg")).unwrap();
    let (files, _) = store.walk();
    assert!(files.iter().any(|f| f == "real/p.jpg"));
    assert!(!files.iter().any(|f| f.ends_with("linkfile.jpg") || f.starts_with("linkdir")), "{files:?}");
    let mut memo = std::collections::HashMap::new();
    assert!(store.safe_listed_in("real/p.jpg", &mut memo));
    assert!(!store.safe_listed_in("linkdir/o.jpg", &mut memo));
    assert!(!store.safe_listed_in("real/.hid.jpg", &mut memo));
    assert!(store.safe_file("real/linkfile.jpg").is_none(), "reads still refuse the linked file");
    // Many files of one request: one by one, and from the folder read once.
    for i in 0..40 {
        fs::write(dir.join(format!("real/n{i}.jpg")), "x").unwrap();
    }
    let mut memo = FolderLooks::default();
    for i in 0..40 {
        assert!(store.safe_file_in(&format!("real/n{i}.jpg"), &mut memo));
    }
    fs::write(dir.join("real/later.jpg"), "x").unwrap();
    let mut few = FolderLooks::default();
    for p in ["real/later.jpg", "real/linkfile.jpg", "linkdir/o.jpg", "real/.hid.jpg", "real/none.jpg", "real", "real/p.jpg"] {
        assert_eq!(store.safe_file_in(p, &mut memo), store.safe_file(p).is_some(), "{p}");
        assert_eq!(store.safe_file_in(p, &mut few), store.safe_file(p).is_some(), "{p}");
    }
    fs::remove_file(dir.join("real/p.jpg")).unwrap();
    assert!(!store.safe_file_in("real/p.jpg", &mut few), "gone since the folder was asked about");
    assert!(!store.safe_file_in("real/p.jpg", &mut FolderLooks::default()), "the next request sees it gone");
    let _ = fs::remove_dir_all(&outside);
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: the ids left at a path go only when a new folder really is made there. The place can't be
/// looked at, or the disk refuses the folder: nothing is made, and what may be only away keeps its ids.
#[test]
fn a_folder_that_could_not_be_made_takes_no_ids_away() {
    let (dir, store, files, folders) = walkfail_store();
    fs::rename(dir.join("Work/Deep"), dir.with_extension("deep")).unwrap();
    for look in [true, false] {
        let fails = if look { &STAT_FAILS } else { &MAKE_FAILS };
        fails.with(|f| f.borrow_mut().push("Work/Deep".into()));
        let (code, v) = call(&store, "POST", "folders?path=Work&name=Deep");
        fails.with(|f| f.borrow_mut().clear());
        assert!(code >= 400, "look {look}: {code} {v}");
        assert!(!dir.join("Work/Deep").exists(), "look {look}: nothing was made");
        assert_eq!((store.load_index(), store.load_folders()), (files.clone(), folders.clone()), "look {look}: every id is as it was");
    }
    let (code, v) = call(&store, "POST", "folders?path=Work&name=Deep");
    assert_eq!((code, &v["path"]), (201, &json!("Work/Deep")), "control: it works when nothing fails");
    assert_ne!(id_at(&store.load_folders(), "Work/Deep"), id_at(&folders, "Work/Deep"));
    assert_eq!(id_at(&store.load_index(), "Work/Deep/b.xlsx"), None, "the file that went with it has none");
    assert_eq!(id_at(&store.load_index(), "Work/a.xlsx"), id_at(&files, "Work/a.xlsx"));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(dir.with_extension("deep"));
}

/// Card 535: the end of a long copy runs in the background, where no request has looked at the records
/// first. When the folder ids can't be read there, that is an error, not "no id was left here".
#[test]
fn ids_that_cannot_be_read_are_not_taken_for_none() {
    let (dir, store, files, folders) = walkfail_store();
    fs::rename(dir.join("Work/Deep"), dir.with_extension("deep")).unwrap();
    let mut index = store.load_index();
    index.retain(|_, p| p != "Work/Deep/b.xlsx"); // only the folder's own id is left there
    let record = store.folders_path();
    forget_kept(&record);
    fail_read_anywhere(&record, 0);
    let left = store.forget_left(&mut index, "Work/Deep");
    assert!(end_fail_anywhere(&record), "control: the read did fail");
    assert!(left.is_err(), "refused");
    assert_eq!((store.load_index(), store.load_folders()), (files, folders), "every id is as it was");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(dir.with_extension("deep"));
}

/// Every way a folder comes to Work/Deep at once: (name, request), with what they start from made.
fn ways_to_deep(dir: &Path) -> [(&'static str, &'static str); 4] {
    for from in ["Src/Deep", "Work/Mine"] {
        fs::create_dir_all(dir.join(from)).unwrap();
        fs::write(dir.join(from).join("own.txt"), b"own").unwrap();
    }
    [
        ("new", "folders?path=Work&name=Deep"),
        ("move", "folders/move?path=Src/Deep&to=Work"),
        ("rename", "folders/rename?path=Work/Mine&name=Deep"),
        ("copy", "folders/copy?path=Src/Deep&to=Work"),
    ]
}

/// Card 535: the folder (or its storage) is there again just before another is put at its place. Nothing
/// was put there, so it keeps its ids, and everything else is as it was.
#[test]
fn a_folder_that_is_back_in_time_keeps_its_ids() {
    for way in 0..4 {
        let (dir, store, files, folders) = walkfail_store();
        let (how, url) = ways_to_deep(&dir)[way];
        let (away, there) = (dir.with_extension("deep"), dir.join("Work/Deep"));
        fs::rename(&there, &away).unwrap();
        next_meanwhile(move || fs::rename(&away, &there).unwrap());
        let (code, v) = call(&store, "POST", url);
        assert!(MEANWHILE.with(|m| m.borrow().is_none()), "{how}: control: it came back in between");
        assert!(code >= 400, "{how}: refused: {code} {v}");
        assert!(dir.join("Work/Deep/b.xlsx").exists() && !dir.join("Work/Deep/own.txt").exists(), "{how}: control: the first folder, whole");
        let (f, d) = (store.load_index(), store.load_folders());
        if how == "new" {
            // The others first read what is on the disk, which already ends the id of a folder that is away.
            assert_eq!(id_at(&d, "Work/Deep"), id_at(&folders, "Work/Deep"), "{how}: the folder's id");
        }
        assert_eq!(id_at(&f, "Work/Deep/b.xlsx"), id_at(&files, "Work/Deep/b.xlsx"), "{how}: the file's id");
        for from in ["Src/Deep", "Work/Mine"] {
            assert!(dir.join(from).join("own.txt").exists(), "{how}: {from} is where it was");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Card 535 and 547: a folder copy that failed leaves nothing, and the ids left there are as they were.
/// When half of it can't be taken away again, the earlier folder's ids stay away from it.
#[test]
fn half_a_copy_has_no_ids_of_an_earlier_folder() {
    for stays in [false, true] {
        let (dir, store, files, folders) = walkfail_store();
        let (_, url) = ways_to_deep(&dir)[3];
        fs::remove_dir_all(dir.join("Work/Deep")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(dir.join("Src/Deep/s")).unwrap(); // can't be copied
        reserve_tests::STAYS.set(stays);
        let (code, v) = call(&store, "POST", url);
        reserve_tests::STAYS.set(false);
        assert!(code >= 400, "{code} {v}");
        assert_eq!(dir.join("Work/Deep").is_dir(), stays, "half a copy is there only when it can't be removed");
        let (f, d) = (store.load_index(), store.load_folders());
        let (folder, file) = (id_at(&folders, "Work/Deep").unwrap(), id_at(&files, "Work/Deep/b.xlsx").unwrap());
        assert_eq!(!d.contains_key(&folder), stays, "the folder's id");
        assert_eq!(!f.contains_key(&file), stays, "the file's id");
        let _ = fs::remove_dir_all(&dir);
    }
}

fn log_of(store: &Store) -> String {
    fs::read_to_string(store.meta().join("log.txt")).unwrap_or_default()
}

/// Card 535: the ids given up are in the server log, with what they belonged to.
#[test]
fn ids_given_up_are_in_the_log() {
    let (dir, store, files, folders) = walkfail_store();
    let (_, url) = ways_to_deep(&dir)[0];
    assert_eq!(call(&store, "POST", "folders?path=Work&name=Fresh").0, 201);
    assert!(!log_of(&store).contains("Work/Fresh"), "control: nothing was given up there");
    fs::remove_dir_all(dir.join("Work/Deep")).unwrap();
    assert_eq!(call(&store, "POST", url).0, 201);
    let log = log_of(&store);
    let line = log.lines().find(|l| l.contains("Work/Deep")).unwrap_or_default();
    let (folder, file) = (id_at(&folders, "Work/Deep").unwrap(), id_at(&files, "Work/Deep/b.xlsx").unwrap());
    assert!(line.contains(&format!("\"{folder}\":\"Work/Deep\"")) && line.contains(&format!("\"{file}\":\"Work/Deep/b.xlsx\"")), "{log}");
    assert!(!line.contains("Work/a.xlsx"), "only those: {line}");
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: the folder can't be put there and the ids can't be written back either: the person is told
/// both, and the log says which ids.
#[test]
fn ids_that_could_not_be_given_back_are_told() {
    for way in 0..4 {
        let (dir, store, files, _) = walkfail_store();
        let (how, url) = ways_to_deep(&dir)[way];
        let (away, there) = (dir.with_extension("deep"), dir.join("Work/Deep"));
        fs::rename(&there, &away).unwrap();
        let record = store.folders_path();
        next_meanwhile(move || {
            fs::rename(&away, &there).unwrap();
            fs::remove_file(&record).unwrap();
            fs::create_dir_all(record.join("in the way")).unwrap();
        });
        let (code, v) = call(&store, "POST", url);
        let told = v.to_string();
        assert!(code >= 400 && told.contains("couldn't be put there") && told.contains("who it is shared with"), "{how}: {code} {told}");
        let log = log_of(&store);
        assert!(log.contains(&id_at(&files, "Work/Deep/b.xlsx").unwrap()) && log.contains("not given back"), "{how}: {log}");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Card 535: a folder was put there, its ids could not be saved, and it went back: nothing of it is there,
/// so the ids that were left there are given back too, and it keeps its own.
#[test]
fn a_move_that_went_back_gives_the_ids_back() {
    let (dir, store, files, _) = walkfail_store();
    let (_, url) = ways_to_deep(&dir)[1];
    store.synced_index().unwrap();
    let own = id_at(&store.load_index(), "Src/Deep/own.txt");
    assert!(own.is_some(), "control");
    fs::rename(dir.join("Work/Deep"), dir.with_extension("deep")).unwrap();
    let block = store.meta().join("folders.json.tmp");
    next_meanwhile(move || {
        fs::create_dir_all(block.join("x")).unwrap(); // the disk is full
        next_meanwhile(move || fs::remove_dir_all(&block).unwrap()); // and has room again
    });
    let (code, v) = call(&store, "POST", url);
    assert!(code >= 400, "refused: {code} {v}");
    assert!(MEANWHILE.with(|m| m.borrow().is_none()), "control: it was moved, and back");
    assert!(dir.join("Src/Deep/own.txt").exists() && !dir.join("Work/Deep").exists(), "control: it is where it was");
    let now = store.load_index();
    assert_eq!(id_at(&now, "Work/Deep/b.xlsx"), id_at(&files, "Work/Deep/b.xlsx"));
    assert_eq!(id_at(&now, "Src/Deep/own.txt"), own);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(dir.with_extension("deep"));
}

/// Card 535: the disk did it, but says it failed (a network share answering a repeated request): what is
/// there now is the new folder, so it has none of the earlier one's ids.
#[test]
fn put_there_though_the_disk_said_no_has_no_earlier_ids() {
    let mut bad = Vec::new();
    for way in 0..4 {
        let (dir, store, files, folders) = walkfail_store();
        let (how, url) = ways_to_deep(&dir)[way];
        let there = dir.join("Work/Deep");
        fs::remove_dir_all(&there).unwrap();
        let src = dir.join(if how == "rename" { "Work/Mine" } else { "Src/Deep" });
        next_meanwhile(move || if matches!(how, "move" | "rename") { fs::rename(src, there).unwrap() } else { fs::create_dir(there).unwrap() });
        let (code, v) = call(&store, "POST", url);
        assert!(dir.join("Work/Deep").is_dir() && code >= 400, "{how}: control: {code} {v}");
        let (now, before) = ((store.load_folders(), store.load_index()), (&folders, &files));
        if id_at(&now.0, "Work/Deep") == id_at(before.0, "Work/Deep") || id_at(&now.1, "Work/Deep/b.xlsx") == id_at(before.1, "Work/Deep/b.xlsx") {
            bad.push(how);
        }
        let _ = fs::remove_dir_all(&dir);
    }
    // The end of a long copy: the job itself goes on and is done.
    let (dir, store, _, folders) = walkfail_store();
    ways_to_deep(&dir);
    fs::remove_dir_all(dir.join("Work/Deep")).unwrap();
    fs::rename(dir.join("Src/Deep"), dir.join("Work/.stage")).unwrap();
    let rec = json!({
        "kind": "copy", "src": "Src/Deep", "target": "Work/Deep", "stage": "Work/.stage", "claimed": "", "claim": null,
        "who": "", "started": 0, "state": "finishing", "dir": true,
    });
    store.save_transfer("t1", &rec).unwrap();
    let (a, b) = (dir.join("Work/.stage"), dir.join("Work/Deep"));
    next_meanwhile(move || fs::rename(a, b).unwrap());
    assert!(store.transfer_step("t1").is_err(), "control: the disk said no");
    store.recover_transfer("t1", "the disk said no", false);
    let t = store.load_transfers()["t1"].clone();
    assert!(dir.join("Work/Deep/own.txt").exists() && t["result"] == "done", "control: the copy is there and done: {t}");
    if id_at(&store.load_folders(), "Work/Deep") == id_at(&folders, "Work/Deep") {
        bad.push("copy job");
    }
    let _ = fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "the earlier folder's ids are on the new one: {bad:?}");
}

/// Card 535: the disk says no and can't be looked at either: not known, so the ids are given back, and the
/// log says so.
#[test]
fn a_failed_look_after_an_error_gives_the_ids_back() {
    let (dir, store, files, _) = walkfail_store();
    let (_, url) = ways_to_deep(&dir)[1];
    fs::remove_dir_all(dir.join("Work/Deep")).unwrap();
    let (src, there) = (dir.join("Src/Deep"), dir.join("Work/Deep"));
    next_meanwhile(move || {
        fs::rename(src, there).unwrap();
        STAT_FAILS.with(|f| f.borrow_mut().push("Src/Deep".into()));
    });
    let (code, v) = call(&store, "POST", url);
    STAT_FAILS.with(|f| f.borrow_mut().clear());
    assert!(code >= 400, "{code} {v}");
    assert_eq!(id_at(&store.load_index(), "Work/Deep/b.xlsx"), id_at(&files, "Work/Deep/b.xlsx"));
    assert!(log_of(&store).contains("are given back"));
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: a file could not be put at its place after all: the ids left there are there again, and the
/// name is free.
#[test]
fn a_file_that_could_not_be_put_there_gives_the_ids_back() {
    for how in ["upload", "copy", "move", "rename"] {
        let (dir, store, files, _) = walkfail_store();
        let from = if how == "rename" { "Work/z.xlsx" } else { "Other/a.xlsx" };
        fs::write(dir.join(from), b"own").unwrap();
        let own = id_at(&store.synced_index().unwrap(), from).unwrap();
        fs::remove_file(dir.join("Work/a.xlsx")).unwrap();
        let (work, away, source) = (dir.join("Work"), dir.with_extension("work"), dir.join(from));
        let upload = how == "upload";
        // The folder goes away, or the file itself.
        next_meanwhile(move || if upload { fs::rename(&work, &away).unwrap() } else { fs::remove_file(&source).unwrap() });
        let url = match how {
            "upload" => "files?folder=Work&name=a.xlsx".to_string(),
            "rename" => format!("files/{own}/rename?name=a.xlsx"),
            _ => format!("files/{own}/{how}?folder=Work"),
        };
        let (code, v) = call(&store, "POST", &url);
        assert!(MEANWHILE.with(|m| m.borrow().is_none()), "control: {how}: {code} {v}");
        assert!(code >= 400, "{how}: refused: {code} {v}");
        let earlier = id_at(&files, "Work/a.xlsx");
        assert!(earlier.is_some() && id_at(&store.load_index(), "Work/a.xlsx") == earlier, "{how}: {:?}", store.load_index());
        assert!(!dir.join("Work/a.xlsx").exists(), "{how}: no empty file stays behind");
        let log = log_of(&store);
        assert!(log.contains("given up") && log.contains("are given back"), "{how}: {log}");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(dir.with_extension("work"));
    }
}

/// Card 535: the disk moved or copied the file but says it failed: the ids left there stay away from it.
#[test]
fn a_file_put_there_though_the_disk_said_no_has_no_earlier_id() {
    for how in ["copy", "move", "rename"] {
        let (dir, store, files, _) = walkfail_store();
        let from = if how == "rename" { "Work/z.xlsx" } else { "Other/a.xlsx" };
        fs::write(dir.join(from), b"own").unwrap();
        let own = id_at(&store.synced_index().unwrap(), from).unwrap();
        fs::remove_file(dir.join("Work/a.xlsx")).unwrap();
        let (source, there) = (dir.join(from), dir.join("Work/a.xlsx"));
        next_meanwhile(move || {
            fs::copy(&source, there).unwrap();
            fs::remove_file(&source).unwrap();
        });
        let url = if how == "rename" { format!("files/{own}/rename?name=a.xlsx") } else { format!("files/{own}/{how}?folder=Work") };
        let (code, v) = call(&store, "POST", &url);
        assert!(code >= 400, "{how}: control: {code} {v}");
        assert_eq!(fs::read(dir.join("Work/a.xlsx")).unwrap(), b"own", "control: {how}");
        let earlier = id_at(&files, "Work/a.xlsx").unwrap();
        assert!(!store.load_index().contains_key(&earlier), "{how}: {:?}", store.load_index());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Card 535: the copy a live room keeps claims its name and fills it itself.
#[test]
fn ids_left_at_a_claimed_name_go() {
    let (dir, store, files, folders) = walkfail_store();
    store.forget_at_claim("Work/a.xlsx").unwrap();
    let mut want = files.clone();
    want.retain(|_, p| p != "Work/a.xlsx");
    assert_eq!((store.load_index(), store.load_folders()), (want, folders));
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: a claimed name is free again when nothing came there, and stays when something did.
#[test]
fn a_claimed_name_is_free_again_when_nothing_came() {
    let (dir, store, _, _) = walkfail_store();
    let claim = dir.join("Work/new.xlsx");
    for came in [false, true] {
        fs::write(&claim, b"").unwrap();
        let mut index = store.load_index();
        let done: R<()> = store.at_claimed(&mut index, "Work/new.xlsx", |_, placed| {
            *placed = came;
            Err(Bad::new(500, "no".to_string()))
        });
        assert!(done.is_err());
        assert_eq!(claim.exists(), came, "came: {came}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Card 535: put back by a copy from another disk: no id of what stood there later, the recorded ones back.
#[test]
fn a_put_back_by_copy_takes_no_id_of_what_stood_there_later() {
    let (dir, store, library, original) = share_store();
    fs::create_dir_all(dir.join("ann/.bin")).unwrap();
    fs::rename(library.join("Big"), dir.join("ann/.bin/Big")).unwrap();
    fs::write(dir.join("ann/.bin/Note.txt"), b"note").unwrap();
    let note = original.replace("/Big", "/Note.txt");
    let deleted = now() as i64;
    let bins = json!({
        "ann/Big": {"original": original, "deleted": deleted, "files": {"sub/f1.txt": "own1"}, "folders": {"": "own2"}},
        "ann/Note.txt": {"original": note, "deleted": deleted, "files": {}, "folders": {}},
    });
    store.save_json(&store.bin_index_path(), &bins).unwrap();
    let mut index = store.load_index();
    for (id, at) in [("later0", format!("{original}/sub/f0.txt")), ("later1", format!("{original}/sub/f1.txt")), ("later2", note.clone())] {
        index.insert(id.into(), at);
    }
    store.save_index(&index).unwrap();
    let mut folders = store.load_folders();
    folders.insert("later3".into(), original.clone());
    folders.insert("later4".into(), format!("{original}/sub"));
    store.save_folders(&folders).unwrap();
    for name in ["Big", "Note.txt"] {
        GRANT_MOUNTS.with(|g| g.set(true));
        FORCE_CROSS.with(|c| c.set(true));
        // As every request: under the store lock. The job before it still saves its own record
        // after the Bin's, and two writers at once would share one temp file.
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (code, v) = call(&store, "POST", &format!("bin/restore?space=ann&name={name}"));
        drop(guard);
        FORCE_CROSS.with(|c| c.set(false));
        GRANT_MOUNTS.with(|g| g.set(false));
        assert_eq!((code, v["copying"].as_bool()), (200, Some(true)), "{v}");
        use super::transfer::tests::{jobs_report, progress, until_stalled};
        let job = v["job"].as_str().unwrap().to_string();
        until_stalled(
            || if store.load_json(&store.bin_index_path()).contains_key(&format!("ann/{name}")) { Err(progress(&job)) } else { Ok(()) },
            || format!("never finished: {}", jobs_report()),
        );
    }
    assert!(library.join("Big/sub/f0.txt").exists() && library.join("Note.txt").exists(), "control: both are back");
    let (index, folders) = (store.load_index(), store.load_folders());
    assert!(!index.keys().chain(folders.keys()).any(|id| id.starts_with("later")), "{index:?} {folders:?}");
    assert_eq!(index.get("own1"), Some(&format!("{original}/sub/f1.txt")));
    assert_eq!(folders.get("own2"), Some(&original));
    let _ = fs::remove_dir_all(&dir);
}
