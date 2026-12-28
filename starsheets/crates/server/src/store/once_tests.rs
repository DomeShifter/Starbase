//! Card 701: the same request twice is one file, one folder (store/once.rs).

use super::*;

fn store() -> (PathBuf, Store) {
    let dir = crate::testapp::temp_folder("starsheets-once");
    let root = dir.join("a");
    fs::create_dir_all(root.join("ann/Up")).unwrap();
    fs::create_dir_all(root.join("ann/Other")).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    store.save_index(&Index::new()).unwrap();
    (dir, store)
}

fn ask(store: &Store, method: &str, parts: &[&str], pairs: &[(&str, &str)], body: &[u8]) -> (u16, Value) {
    let p: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
    let q: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    match store.route_said(method, &p, &q, None, body) {
        Ok(Reply::Json(v, code)) => (code, v),
        Ok(_) => panic!("not a JSON answer"),
        Err(b) => (b.code, json!({"error": b.msg})),
    }
}

fn file(store: &Store, who: &str, once: &str, folder: &str, name: &str, body: &[u8]) -> (u16, Value) {
    ask(store, "POST", &["files"], &[("folder", folder), ("name", name), ("as_is", "1"), ("once", once), ("who", who)], body)
}

fn folder(store: &Store, who: &str, once: &str, name: &str) -> (u16, Value) {
    ask(store, "POST", &["folders"], &[("path", "ann"), ("name", name), ("once", once), ("who", who)], b"")
}

fn start(store: &Store, once: &str, name: &str, size: usize) -> (u16, Value) {
    let (size, key) = (size.to_string(), format!("ann/Up/{name}:{size}:1"));
    let q = [("folder", "ann/Up"), ("name", name), ("size", &size), ("key", &key), ("as_is", "1"), ("once", once), ("tab", "t"), ("who", "ann")];
    ask(store, "POST", &["files", "uploads"], &q, b"")
}

fn put(store: &Store, id: &str, bytes: &[u8]) -> (u16, Value) {
    ask(store, "PUT", &["files", "uploads", id], &[("offset", "0"), ("tab", "t"), ("who", "ann")], bytes)
}

/// The names in a folder, without the hidden ones.
fn names(store: &Store, folder: &str) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(store.root.join(folder)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    all.retain(|n| !n.starts_with('.'));
    all.sort();
    all
}

#[test]
fn a_file_sent_twice_with_one_token_is_one_file() {
    let (dir, s) = store();
    let first = file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one");
    assert_eq!(first.0, 201, "{first:?}");
    assert_eq!(file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one"), first, "the same answer");
    assert_eq!(names(&s, "ann/Up"), ["a.txt"]);
    // A new token means a new file; no token is as it always was.
    assert_eq!(file(&s, "ann", "tab.2", "ann/Up", "a.txt", b"one").1["name"], "a (2).txt");
    assert_eq!(file(&s, "ann", "", "ann/Up", "a.txt", b"one").1["name"], "a (3).txt");
    assert_eq!(file(&s, "ann", "", "ann/Up", "a.txt", b"one").1["name"], "a (4).txt");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_folder_asked_for_twice_with_one_token_is_one_folder() {
    let (dir, s) = store();
    let first = folder(&s, "ann", "tab.f1", "Trip");
    assert_eq!((first.0, &first.1["path"]), (201, &json!("ann/Trip")), "{first:?}");
    assert_eq!(folder(&s, "ann", "tab.f1", "Trip"), first);
    assert_eq!(names(&s, "ann"), ["Other", "Trip", "Up"]);
    assert_eq!(folder(&s, "ann", "tab.f2", "Trip").1["path"], "ann/Trip (2)");
    let _ = fs::remove_dir_all(dir);
}

/// A token two requests share by accident never gives one the other's answer: a file that got a
/// folder's would be called saved and its bytes let go.
#[test]
fn one_token_for_two_different_things_makes_both() {
    let (dir, s) = store();
    assert_eq!(folder(&s, "ann", "tab.1", "a.txt").0, 201);
    let up = file(&s, "ann", "tab.1", "ann", "a.txt", b"");
    assert!(up.0 == 201 && up.1["id"].is_string() && up.1["version"].is_string(), "a file's own answer: {up:?}");
    let ids: Vec<Value> = [("ann/Up", "a.txt", "one"), ("ann/Up", "b.txt", "one"), ("ann/Other", "a.txt", "one"), ("ann/Up", "a.txt", "more")]
        .iter()
        .map(|(f, n, b)| file(&s, "ann", "tab.1", f, n, b.as_bytes()).1["id"].clone())
        .collect();
    assert!(ids.iter().all(Value::is_string), "{ids:?}");
    assert_eq!(names(&s, "ann/Up"), ["a (2).txt", "a.txt", "b.txt"], "another folder, name or size is another file");
    assert_eq!(names(&s, "ann/Other"), ["a.txt"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn another_persons_token_gives_nothing_away() {
    let (dir, s) = store();
    let ann = file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one");
    let bob = file(&s, "bob", "tab.1", "ann/Up", "a.txt", b"one");
    assert_eq!(bob.0, 201);
    assert_ne!(bob.1["id"], ann.1["id"]);
    // Nor another store's (the same names in another place).
    let (dir2, other) = store();
    assert_ne!(file(&other, "ann", "tab.1", "ann/Up", "a.txt", b"one").1["id"], ann.1["id"]);
    let _ = (fs::remove_dir_all(dir), fs::remove_dir_all(dir2));
}

#[test]
fn a_refusal_is_not_kept() {
    let (dir, s) = store();
    assert_eq!(file(&s, "ann", "tab.1", "ann/New", "a.txt", b"one").0, 404, "no such folder yet");
    fs::create_dir(s.root.join("ann/New")).unwrap();
    assert_eq!(file(&s, "ann", "tab.1", "ann/New", "a.txt", b"one").0, 201, "the same request can still succeed");
    let long = "x".repeat(101);
    assert_eq!(file(&s, "ann", &long, "ann/New", "b.txt", b"one").0, 400);
    let _ = fs::remove_dir_all(dir);
}

/// The last piece arrived, its answer did not: asking again finds the file, and sends nothing.
#[test]
fn a_finished_upload_answers_a_repeated_start_with_its_file() {
    let (dir, s) = store();
    let up = start(&s, "tab.1", "film.mkv", 4);
    let done = put(&s, up.1["upload"].as_str().unwrap(), b"film");
    assert_eq!(done.0, 201, "{done:?}");
    let again = start(&s, "tab.1", "film.mkv", 4);
    assert_eq!((again.0, &again.1["id"]), (201, &done.1["id"]), "{again:?}");
    assert_eq!(names(&s, "ann/Up"), ["film.mkv"]);
    assert!(s.uploads_left("ann").unwrap().is_none(), "no new upload was begun");
    // The same file sent again on purpose (its key is the same, its token is not) is a new one.
    let anew = start(&s, "tab.2", "film.mkv", 4);
    assert!(anew.0 == 200 && anew.1["id"].is_null() && anew.1["offset"] == 0, "{anew:?}");
    // And an older page, which knows no tokens, starts one as before.
    assert!(start(&s, "", "film.mkv", 4).1["id"].is_null());
    let _ = fs::remove_dir_all(dir);
}

/// A page that was opened again goes on with a new token: that one finds the file.
#[test]
fn a_resumed_upload_is_found_under_the_token_that_finished_it() {
    let (dir, s) = store();
    start(&s, "old.1", "film.mkv", 4);
    let up = start(&s, "new.1", "film.mkv", 4);
    let done = put(&s, up.1["upload"].as_str().unwrap(), b"film");
    assert_eq!(done.0, 201);
    assert_eq!(start(&s, "new.1", "film.mkv", 4).1["id"], done.1["id"]);
    assert!(start(&s, "old.1", "film.mkv", 4).1["id"].is_null(), "that request did not finish it");
    let _ = fs::remove_dir_all(dir);
}

/// Card 701, find 4: a deep folder with long names makes a long key.
#[test]
fn a_long_path_uploads_and_goes_on() {
    let (dir, s) = store();
    let deep = format!("ann/Up/{}/{}/{}/{}", "д".repeat(100), "е".repeat(100), "ж".repeat(100), "з".repeat(100));
    fs::create_dir_all(s.root.join(&deep)).unwrap();
    let key = format!("{deep}/film.mkv:4:1");
    assert!(key.len() > 800);
    let q = [("folder", deep.as_str()), ("name", "film.mkv"), ("size", "4"), ("key", &key), ("as_is", "1"), ("tab", "t"), ("who", "ann")];
    let (code, up) = ask(&s, "POST", &["files", "uploads"], &q, b"");
    assert_eq!(code, 200, "{up}");
    let id = up["upload"].as_str().unwrap();
    assert_eq!(put(&s, id, b"fi").1["offset"], 2);
    let again = ask(&s, "POST", &["files", "uploads"], &q, b"");
    assert_eq!((again.0, &again.1["upload"], &again.1["offset"]), (200, &json!(id), &json!(2)), "{again:?}");
    let _ = fs::remove_dir_all(dir);
}

/// What an answer names is gone by now (deleted meanwhile): giving that answer again would call a file
/// saved that isn't there. It is stored anew.
#[test]
fn an_answer_whose_file_or_folder_is_gone_is_not_given_again() {
    let (dir, s) = store();
    let first = file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one");
    let id = first.1["id"].as_str().unwrap();
    // Moved it is still there.
    let moved = ask(&s, "POST", &["files", id, "move"], &[("folder", "ann/Other"), ("who", "ann")], b"");
    assert_eq!((moved.0, names(&s, "ann/Other")), (200, vec!["a.txt".to_string()]), "{moved:?}");
    assert_eq!(file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one"), first);
    assert!(names(&s, "ann/Up").is_empty());
    let gone = ask(&s, "DELETE", &["files", id], &[("who", "ann")], b"");
    assert_eq!(gone.0, 200, "{gone:?}");
    let anew = file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one");
    assert!(anew.0 == 201 && anew.1["id"] != first.1["id"], "{anew:?}");
    assert_eq!(names(&s, "ann/Up"), ["a.txt"]);
    assert_eq!(file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one"), anew, "the new one counts from now on");

    folder(&s, "ann", "tab.2", "Trip");
    fs::remove_dir(s.root.join("ann/Trip")).unwrap();
    assert_eq!(folder(&s, "ann", "tab.2", "Trip").0, 201);
    assert_eq!(names(&s, "ann"), ["Other", "Trip", "Up"]);

    let up = start(&s, "tab.3", "film.mkv", 4);
    let done = put(&s, up.1["upload"].as_str().unwrap(), b"film");
    ask(&s, "DELETE", &["files", done.1["id"].as_str().unwrap()], &[("who", "ann")], b"");
    let again = start(&s, "tab.3", "film.mkv", 4);
    assert!(again.0 == 200 && again.1["id"].is_null() && again.1["offset"] == 0, "{again:?}");
    let _ = fs::remove_dir_all(dir);
}

/// A folder that is empty all at once may be a network folder that dropped out: its files keep their ids,
/// and are not made a second time.
#[test]
fn a_file_in_a_folder_that_dropped_out_is_not_gone() {
    let (dir, s) = store();
    file(&s, "ann", "", "ann/Other", "x.txt", b"x");
    let first = file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one");
    fs::remove_file(s.root.join("ann/Up/a.txt")).unwrap();
    failed_reads::lock_taken(); // as in the server: every request that writes has the store lock
    let again = file(&s, "ann", "tab.1", "ann/Up", "a.txt", b"one");
    failed_reads::lock_released();
    assert_eq!(again, first);
    let _ = fs::remove_dir_all(dir);
}

/// The same for a folder made right in it: made anew, it would be on the server's own disk, under the
/// network folder when that comes back.
#[test]
fn a_folder_in_a_folder_that_dropped_out_is_not_made_anew() {
    let (dir, s) = store();
    let trip = || ask(&s, "POST", &["folders"], &[("path", "ann/Up"), ("name", "Trip"), ("once", "tab.1"), ("who", "ann")], b"");
    let first = trip();
    assert_eq!(first.0, 201, "{first:?}");
    fs::remove_dir(s.root.join("ann/Up/Trip")).unwrap();
    assert_eq!(trip(), first);
    assert!(names(&s, "ann/Up").is_empty(), "nothing is made in the empty folder");
    // Something else is there: the folder itself is gone.
    fs::write(s.root.join("ann/Up/x.txt"), b"x").unwrap();
    assert_eq!(trip().0, 201);
    assert_eq!(names(&s, "ann/Up"), ["Trip", "x.txt"]);
    let _ = fs::remove_dir_all(dir);
}

/// "I already have it" is no answer either once that copy is gone.
#[test]
fn a_copy_that_is_gone_is_no_copy() {
    let (dir, s) = store();
    let old = file(&s, "ann", "", "ann/Up", "a.txt", b"one");
    let q = [("folder", "ann/Up"), ("name", "a.txt"), ("as_is", "1"), ("skip_dup", "1"), ("once", "tab.1"), ("who", "ann")];
    assert_eq!(ask(&s, "POST", &["files"], &q, b"one").1["duplicate"], true);
    ask(&s, "DELETE", &["files", old.1["id"].as_str().unwrap()], &[("who", "ann")], b"");
    assert_eq!(ask(&s, "POST", &["files"], &q, b"one").0, 201);
    assert_eq!(names(&s, "ann/Up"), ["a.txt"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn only_the_newest_answers_are_kept() {
    let (dir, s) = store();
    let first = folder(&s, "ann", "t.0", "First");
    for n in 1..once::KEEP {
        let asked = once::Asked { token: format!("t.{n}"), route: "folders", folder: "ann".into(), name: "x".into(), size: 0 };
        s.keep_answer("ann", asked, &ok(json!({})));
    }
    assert_eq!(folder(&s, "ann", "t.0", "First"), first, "the oldest of {} is still there", once::KEEP);
    let asked = once::Asked { token: "t.last".into(), route: "folders", folder: "ann".into(), name: "x".into(), size: 0 };
    s.keep_answer("ann", asked, &ok(json!({})));
    assert_eq!(folder(&s, "ann", "t.0", "First").1["path"], "ann/First (2)", "one more, and it is forgotten");
    let _ = fs::remove_dir_all(dir);
}
