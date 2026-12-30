//! Card 364: Rename, Move, Copy and Delete of a folder read no tree while they hold the store lock:
//! with many files everybody else's saves waited for that. The folder's id comes from the saved
//! record; only while something is held (a storage that is away for a moment) the tree is read as
//! before. What bob sees of it, through the real routes, is in folder_no_walk_tests.rs.

use super::rewalk_unlocked_tests::{id_of, new_store};
use super::tests::{STAT_FAILS, UNREACHABLE, walks_under_lock};
use super::*;
use std::sync::Arc;

/// Box/Old (x.csv, Sub/y.csv), Box/Stays and Other, all with ids.
fn world() -> Arc<Store> {
    let (dir, store) = new_store("folderid");
    for d in ["Box/Old/Sub", "Box/Stays", "Other"] {
        fs::create_dir_all(dir.join(d)).unwrap();
    }
    fs::write(dir.join("Box/Old/x.csv"), b"x").unwrap();
    fs::write(dir.join("Box/Old/Sub/y.csv"), b"y").unwrap();
    store.synced_index().unwrap();
    store.synced_folders().unwrap();
    assert!(!store.missing_path().exists(), "as an earlier version leaves it: no list of what is away");
    store
}

/// One request under the store lock, as the server does it.
fn ask(store: &Store, method: &str, route: &[&str], q: &[(&str, &str)]) -> (u16, Value) {
    let p: Vec<String> = route.iter().map(|s| s.to_string()).collect();
    let q: HashMap<String, String> = q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match store.route_said(method, &p, &q, None, b"") {
        Ok(Reply::Json(v, code)) => (code, v),
        Ok(_) => panic!("not a list or a file"),
        Err(b) => (b.code, json!({"error": b.msg})),
    }
}

fn rename(store: &Store, path: &str, name: &str, id: &str) -> (u16, Value) {
    ask(store, "POST", &["folders", "rename"], &[("path", path), ("name", name), ("exact", "1"), ("id", id)])
}

fn id_at(store: &Store, path: &str) -> String {
    id_of(&store.raw_folders(), path).unwrap_or_else(|| panic!("no id for {path}"))
}

/// Every file and folder people have, with its bytes.
fn disk(store: &Store) -> Vec<String> {
    fn look(dir: &Path, root: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')) {
            let (p, name) = (e.path(), e.path().strip_prefix(root).unwrap().to_string_lossy().into_owned());
            if p.is_dir() {
                out.push(name);
                look(&p, root, out);
            } else {
                out.push(format!("{name}: {}", String::from_utf8_lossy(&fs::read(&p).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    look(&store.root, &store.root, &mut out);
    out.sort();
    out
}

/// Each action on Box/Old, and the Undo of it. The Undo names the folder by `id`.
fn act(store: &Store, how: &str) -> Value {
    let path = ("path", "Box/Old");
    let (code, v) = match how {
        "rename" => ask(store, "POST", &["folders", "rename"], &[path, ("name", "New")]),
        "move" | "copy" => ask(store, "POST", &["folders", how], &[path, ("to", "Other")]),
        _ => ask(store, "DELETE", &["folders"], &[path]),
    };
    assert_eq!(code, 200, "{how}: {v}");
    v
}

fn undo(store: &Store, how: &str, did: &Value, id: &str) -> (u16, Value) {
    let at = did["path"].as_str().unwrap_or("");
    match how {
        "rename" => rename(store, at, "Old", id),
        "move" => ask(store, "POST", &["folders", "move"], &[("path", at), ("to", "Box"), ("as", "Old"), ("id", id)]),
        "copy" => ask(store, "DELETE", &["folders"], &[("path", at)]),
        _ => ask(store, "POST", &["bin", "restore"], &[("name", did["bin"].as_str().unwrap())]),
    }
}

const ACTIONS: [&str; 4] = ["rename", "move", "copy", "delete"];

/// The point of the card. And after the Undo all is as it was: the disk, and the ids of the folder
/// and of all in it.
#[test]
fn no_folder_action_reads_the_tree_under_the_lock() {
    for how in ACTIONS {
        let store = world();
        let was = (disk(&store), store.load_folders(), store.load_index());
        {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let n = walks_under_lock(&store.root);
            store.synced_folders().unwrap();
            assert_eq!(walks_under_lock(&store.root), n + 1, "control: such a reading is counted");
        }
        let before = walks_under_lock(&store.root);
        let did = act(&store, how);
        assert_eq!(walks_under_lock(&store.root) - before, 0, "{how}");
        let id = id_of(&was.1, "Box/Old").unwrap();
        if ["rename", "move"].contains(&how) {
            assert_eq!(did["id"], json!(id), "{how}: the Undo gets the folder's id");
            let (code, v) = undo(&store, how, &did, "another");
            assert_eq!(code, 409, "{how}: another folder's id is refused: {v}");
        }
        let before = walks_under_lock(&store.root);
        let (code, v) = undo(&store, how, &did, &id);
        assert_eq!(code, 200, "Undo of {how}: {v}");
        assert_eq!(walks_under_lock(&store.root) - before, 0, "Undo of {how}");
        store.synced_index().unwrap();
        store.synced_folders().unwrap();
        assert_eq!((disk(&store), store.load_folders(), store.load_index()), was, "{how} and its Undo");
    }
}

/// Put in on the disk just before, so no id is on record: it gets one, which the answer, the record
/// and the next list agree on, and the others keep theirs.
#[test]
fn a_folder_put_in_by_hand_just_before_gets_its_id_there_and_then() {
    for how in ACTIONS {
        let store = world();
        fs::remove_dir_all(store.full("Box/Old")).unwrap();
        store.synced_index().unwrap();
        store.synced_folders().unwrap();
        fs::create_dir_all(store.full("Box/Old/Inside")).unwrap();
        fs::write(store.full("Box/Old/hand.csv"), b"by hand").unwrap();
        let (was, others) = (disk(&store), store.load_folders());
        assert!(id_of(&others, "Box/Old").is_none(), "control: no id yet");
        let before = walks_under_lock(&store.root);
        let did = act(&store, how);
        assert_eq!(walks_under_lock(&store.root) - before, 0, "{how}");
        let id = did["id"].as_str().unwrap_or("").to_string();
        if ["rename", "move"].contains(&how) {
            assert!(!id.is_empty(), "{how}: {did}");
            assert_eq!(id_at(&store, did["path"].as_str().unwrap()), id, "{how}: on record");
            assert_eq!(store.synced_folders().unwrap().get(&id).map(String::as_str), did["path"].as_str(), "{how}: the list keeps it");
        }
        let (code, v) = undo(&store, how, &did, &id);
        assert_eq!((code, disk(&store)), (200, was), "Undo of {how}: {v}");
        let now = store.synced_folders().unwrap();
        assert!(others.iter().all(|(id, p)| now.get(id) == Some(p)), "{how}: {others:?} {now:?}");
        assert_eq!(now.values().filter(|p| *p == "Box/Old").count(), 1, "{how}: one id: {now:?}");
    }
}

/// An Undo that names the folder which was there before does nothing to one put in by hand since.
#[test]
fn a_folder_put_in_by_hand_is_not_the_one_an_undo_names() {
    let store = world();
    let id = id_at(&store, "Box/Old");
    assert_eq!(rename(&store, "Box/Old", "New", &id).0, 200);
    fs::create_dir(store.full("Box/Old")).unwrap();
    let was = disk(&store);
    let (code, v) = ask(&store, "DELETE", &["folders"], &[("path", "Box/Old"), ("id", &id)]);
    assert_eq!((code, disk(&store)), (409, was), "{v}");
    assert_eq!(id_at(&store, "Box/New"), id);
}

/// Gone, or a file in its place: "no such folder", and nothing changes. Another folder of the same
/// name put there on the disk cannot be told from the first; it has the id, as after any list.
#[test]
fn a_folder_that_is_gone_or_was_replaced() {
    let store = world();
    let id = id_at(&store, "Box/Old");
    fs::remove_dir_all(store.full("Box/Old")).unwrap();
    for file in [false, true] {
        if file {
            fs::write(store.full("Box/Old"), b"a file").unwrap();
        }
        let was = disk(&store);
        for (method, route) in [("DELETE", vec!["folders"]), ("POST", vec!["folders", "rename"]), ("POST", vec!["folders", "move"])] {
            let (code, v) = ask(&store, method, &route, &[("path", "Box/Old"), ("name", "New"), ("to", "Other"), ("id", &id)]);
            assert_eq!((code, disk(&store)), (404, was.clone()), "file {file}: {route:?}: {v}");
        }
    }
    fs::remove_file(store.full("Box/Old")).unwrap();
    fs::create_dir(store.full("Box/Old")).unwrap();
    let (code, v) = rename(&store, "Box/Old", "New", &id);
    assert_eq!((code, &v["id"]), (200, &json!(id)), "{v}");
    assert_eq!(store.synced_folders().unwrap().get(&id).map(String::as_str), Some("Box/New"));
}

/// Sent twice, or pressed twice: the second finds no such folder, or changes nothing.
#[test]
fn the_same_rename_twice() {
    let store = world();
    let id = id_at(&store, "Box/Old");
    assert_eq!(rename(&store, "Box/Old", "New", &id).0, 200);
    let was = (disk(&store), store.load_folders());
    assert_eq!(rename(&store, "Box/Old", "New", &id).0, 404);
    let (code, v) = rename(&store, "Box/New", "New", &id);
    assert_eq!((code, &v["path"]), (200, &json!("Box/New")), "its own name");
    assert_eq!((disk(&store), store.load_folders()), was);
}

/// Two ids at one path (an earlier fault left one behind): the last one counts, as in the lists.
#[test]
fn of_two_ids_at_one_path_the_last_counts() {
    let store = world();
    let mut ids = store.load_folders();
    ids.retain(|_, p| p != "Box/Old");
    ids.insert("00first".into(), "Box/Old".into());
    ids.insert("zzlast".into(), "Box/Old".into());
    store.save_folders(&ids).unwrap();
    assert_eq!(rename(&store, "Box/Old", "New", "00first").0, 409);
    assert_eq!(rename(&store, "Box/Old", "New", "zzlast").0, 200);
}

/// A record that can't be read or written, or a disk that doesn't answer, is never taken for "there
/// is none": the action is refused, and neither the disk nor a record has changed.
#[test]
fn an_error_of_the_disk_refuses_the_action_and_changes_nothing() {
    for by_hand in [false, true] {
        for what in ["what is away", "the ids", "the ids can't be written", "the folder"] {
            // The folder is only looked at, and the ids only written, when it has no id yet.
            if !by_hand && ["the ids can't be written", "the folder"].contains(&what) {
                continue;
            }
            for (method, route) in [("DELETE", vec!["folders"]), ("POST", vec!["folders", "rename"]), ("POST", vec!["folders", "move"])] {
                let store = world();
                if by_hand {
                    fs::create_dir(store.full("Box/Hand")).unwrap();
                }
                let path = if by_hand { "Box/Hand" } else { "Box/Old" };
                let was = (disk(&store), fs::read(store.folders_path()).unwrap(), fs::read(store.index_path()).unwrap());
                let block = store.meta().join("folders.json.tmp/x");
                match what {
                    "what is away" => UNREACHABLE.with(|f| f.borrow_mut().extend([store.missing_path(), store.missing_bak_path()])),
                    "the ids" => {
                        forget_kept(&store.folders_path());
                        UNREACHABLE.with(|f| f.borrow_mut().push(store.folders_path()));
                    }
                    "the folder" => STAT_FAILS.with(|f| f.borrow_mut().push(path.into())),
                    _ => fs::create_dir_all(&block).unwrap(),
                }
                let q = [("path", path), ("name", "New"), ("to", "Other")];
                let (code, v) = ask(&store, method, &route, &q);
                UNREACHABLE.with(|f| f.borrow_mut().clear());
                STAT_FAILS.with(|f| f.borrow_mut().clear());
                let _ = fs::remove_dir_all(block.parent().unwrap());
                forget_kept(&store.folders_path());
                let how = format!("{what}, by hand {by_hand}: {method} {route:?}: {v}");
                assert!(code >= 500, "refused: {code}: {how}");
                let now = (disk(&store), fs::read(store.folders_path()).unwrap(), fs::read(store.index_path()).unwrap());
                assert_eq!(now, was, "{how}");
                let (code, v) = ask(&store, method, &route, &q);
                assert_eq!(code, 200, "once the disk answers again: {how}: {v}");
            }
        }
    }
}

/// Two people rename the same folder at the same moment: one of them does, the other is told, and the
/// folder has one name and its id.
#[test]
fn two_people_at_once() {
    for _ in 0..20 {
        let store = world();
        let id = id_at(&store, "Box/Old");
        let start = Arc::new(std::sync::Barrier::new(2));
        let both: Vec<_> = ["Anns", "Bobs"]
            .into_iter()
            .map(|name| {
                let (store, id, start) = (store.clone(), id.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    (name, rename(&store, "Box/Old", name, &id).0)
                })
            })
            .collect();
        let said: Vec<_> = both.into_iter().map(|t| t.join().unwrap()).collect();
        let done: Vec<_> = said.iter().filter(|(_, code)| *code == 200).collect();
        assert!(done.len() == 1 && said.iter().any(|(_, code)| *code == 404), "{said:?}");
        let at = format!("Box/{}", done[0].0);
        assert!(store.full(&at).join("Sub/y.csv").is_file());
        assert_eq!(store.synced_folders().unwrap().get(&id), Some(&at));
    }
}

/// The same for a folder put in by hand, which gets its id from the first of the two: one id, not two.
#[test]
fn two_people_at_once_on_a_folder_without_an_id() {
    for _ in 0..20 {
        let store = world();
        fs::create_dir(store.full("Box/Hand")).unwrap();
        let others = store.load_folders();
        let start = Arc::new(std::sync::Barrier::new(2));
        let both: Vec<_> = ["Anns", "Bobs"]
            .into_iter()
            .map(|name| {
                let (store, start) = (store.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    (name, ask(&store, "POST", &["folders", "rename"], &[("path", "Box/Hand"), ("name", name), ("exact", "1")]))
                })
            })
            .collect();
        let said: Vec<_> = both.into_iter().map(|t| t.join().unwrap()).collect();
        let done: Vec<_> = said.iter().filter(|(_, (code, _))| *code == 200).collect();
        assert!(done.len() == 1 && said.iter().any(|(_, (code, _))| *code == 404), "{said:?}");
        let mut want = others;
        want.insert(done[0].1.1["id"].as_str().unwrap().to_string(), format!("Box/{}", done[0].0));
        assert_eq!(store.load_folders(), want, "one id more");
        assert_eq!(store.synced_folders().unwrap(), want, "and the list agrees");
    }
}

/// Nas/Old is away (its storage lists empty) and its id is held. The first thing after a restart is
/// the action, or the list of what is away is damaged and has no second copy. Its id is only for the
/// folder that comes back, and after damage, when nobody can tell, for none.
#[test]
fn a_held_id_after_a_restart_or_with_a_damaged_record() {
    for damaged in [false, true] {
        for back in [true, false] {
            let how = format!("damaged {damaged}, back {back}");
            let store = world();
            fs::create_dir_all(store.full("Nas/Old")).unwrap();
            let id = id_of(&store.synced_folders().unwrap(), "Nas/Old").unwrap();
            let away = store.root.with_extension("away");
            fs::rename(store.full("Nas"), &away).unwrap();
            fs::create_dir(store.full("Nas")).unwrap();
            store.synced_folders().unwrap();
            assert!(store.held('d', &id), "control: {how}");
            if damaged {
                fs::write(store.missing_path(), b"{ bad").unwrap();
                fs::remove_file(store.missing_bak_path()).unwrap();
            }
            for path in [store.missing_path(), store.folders_path(), store.index_path()] {
                forget_kept(&path);
            }
            forget_missing(&store.missing_path());
            let store = Arc::new(Store { root: store.root.clone(), keep: 3, spaces: false });
            if damaged {
                assert_eq!(rename(&store, "Box/Old", "New", &id_at(&store, "Box/Old")).0, 200, "{how}: another folder");
                assert!(store.held('d', &id) && store.raw_folders().contains_key(&id), "{how}: still held");
            }
            // Clearly later than when it was seen missing.
            std::thread::sleep(std::time::Duration::from_millis(60));
            if back {
                fs::remove_dir(store.full("Nas")).unwrap();
                fs::rename(&away, store.full("Nas")).unwrap();
            } else {
                fs::create_dir(store.full("Nas/Old")).unwrap();
            }
            let (code, v) = ask(&store, "POST", &["folders", "rename"], &[("path", "Nas/Old"), ("name", "New")]);
            assert_eq!(code, 200, "{how}: {v}");
            assert_eq!(v["id"] == json!(id), back && !damaged, "{how}: {v}");
            let now = store.synced_folders().unwrap();
            assert_eq!(now.get(v["id"].as_str().unwrap()).map(String::as_str), Some("Nas/New"), "{how}");
            assert_eq!(now.contains_key(&id), back && !damaged, "{how}: {now:?}");
            let _ = fs::remove_dir_all(&away);
        }
    }
}

/// In a server folder (an extra folder of an account) no list reads the tree, so none gives an id
/// this way either: there is none, and nothing is written.
#[test]
fn an_extra_folder_gets_no_id_here() {
    let store = world();
    let path = format!("{}/Archive/Set", crate::mounts::account_mount_dir("ann"));
    fs::create_dir_all(store.full(&path)).unwrap();
    let was = fs::read(store.folders_path()).unwrap();
    assert_eq!(store.folder_id_at(&path).unwrap(), None);
    assert_eq!(fs::read(store.folders_path()).unwrap(), was);
}

/// A folder made in a server folder has an id on record, but no list can find it anew. While the record
/// can't be read, an Undo that names it is told so, and not that the folder "has been moved since":
/// that would be untrue, and the person would not try again.
#[test]
fn an_extra_folder_with_an_id_that_cannot_be_read_now() {
    // Server folders are there only with accounts.
    let store = Store { root: world().root.clone(), keep: 3, spaces: true };
    let path = format!("{}/Archive/Set", crate::mounts::account_mount_dir("ann"));
    fs::create_dir_all(store.full(&path)).unwrap();
    let mut ids = store.load_folders();
    ids.insert("extra1".into(), path.clone());
    store.save_folders(&ids).unwrap();
    let was = (disk(&store), fs::read(store.folders_path()).unwrap());
    forget_kept(&store.folders_path());
    UNREACHABLE.with(|f| f.borrow_mut().push(store.folders_path()));
    let (code, v) = rename(&store, &path, "New", "extra1");
    UNREACHABLE.with(|f| f.borrow_mut().clear());
    forget_kept(&store.folders_path());
    assert!(code >= 500, "not known, so not \"another folder\": {code}: {v}");
    assert_eq!((disk(&store), fs::read(store.folders_path()).unwrap()), was);
    let (code, v) = rename(&store, &path, "New", "extra1");
    assert_eq!((code, &v["id"]), (200, &json!("extra1")), "once it can be read: {v}");
}

/// Subfolders changed on the disk: their ids are brought in line at the next list, by their paths,
/// also when the folder they are in was renamed, or deleted and put back, in between.
#[test]
fn ids_of_subfolders_changed_outside_are_brought_in_line_at_the_next_list() {
    for how in ["nothing", "rename", "delete"] {
        for made_again in [false, true] {
            let store = world();
            let (sub, was) = (id_at(&store, "Box/Old/Sub"), id_at(&store, "Box/Old"));
            fs::remove_dir_all(store.full("Box/Old/Sub")).unwrap();
            let at = if how == "rename" { "Box/New" } else { "Box/Old" };
            if how != "nothing" {
                let did = act(&store, how);
                if how == "delete" {
                    assert_eq!(undo(&store, how, &did, &was).0, 200);
                }
            }
            if made_again {
                fs::create_dir(store.full(&format!("{at}/Sub"))).unwrap();
            }
            let now = store.synced_folders().unwrap();
            let want = made_again.then(|| format!("{at}/Sub"));
            assert_eq!(now.get(&sub), want.as_ref(), "{how}, made again {made_again}: {now:?}");
            assert_eq!(now.get(&was).map(String::as_str), Some(at), "{how}: the folder itself");
        }
    }
}
