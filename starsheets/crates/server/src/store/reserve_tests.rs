//! Card 547: a full disk, on which records can't be written ([`no_room`]). Both kinds of "full"
//! (the disk, somebody's share of it).

use super::*;
use std::cell::{Cell, RefCell};

thread_local! {
    /// The full disk's `.starsheets` and the error it gives.
    static FULL: RefCell<Option<(PathBuf, i32)>> = const { RefCell::new(None) };
    /// Files a copy may still write before the disk is full.
    static COPIES: Cell<Option<u32>> = const { Cell::new(None) };
    /// Happens once, just before the full disk refuses a write.
    static MEANWHILE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    /// The same, once the first file of a copy is written.
    static IN_COPY: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    /// What a failed copy made can't be removed ([`made`]).
    pub(super) static STAYS: Cell<bool> = const { Cell::new(false) };
}

/// [`write_synced`] on a full disk.
pub(super) fn no_room(path: &Path) -> io::Result<()> {
    FULL.with(|f| match &*f.borrow() {
        Some((meta, code)) if path.starts_with(meta) => {
            if let Some(f) = MEANWHILE.with(|m| m.borrow_mut().take()) {
                f();
            }
            Err(io::Error::from_raw_os_error(*code))
        }
        _ => Ok(()),
    })
}

/// A copied file on a full disk: called when (a part of) it is written.
pub(super) fn no_room_for_copy() -> io::Result<()> {
    if let Some(f) = IN_COPY.with(|m| m.borrow_mut().take()) {
        f();
    }
    match COPIES.get() {
        Some(0) => Err(io::Error::from_raw_os_error(libc::ENOSPC)),
        n => {
            COPIES.set(n.map(|n| n - 1));
            Ok(())
        }
    }
}

const BOTH: [i32; 2] = [libc::ENOSPC, libc::EDQUOT];

/// Two people's folders with files, every id saved.
fn lib() -> Store {
    let dir = crate::testapp::temp_folder("starsheets-fulldisk");
    fs::create_dir_all(dir.join("ann/Trip")).unwrap();
    fs::create_dir_all(dir.join("bob")).unwrap();
    for f in ["ann/Trip/1.txt", "ann/Trip/2.txt", "ann/Trip/3.txt", "ann/a.txt", "ann/b.txt", "bob/c.txt"] {
        fs::write(dir.join(f), b"some words").unwrap();
    }
    let store = Store { root: dir, keep: 3, spaces: true };
    store.synced_index().unwrap();
    store.synced_folders().unwrap();
    store
}

/// The disk is full from now on.
fn fill_up(store: &Store, code: i32) {
    FULL.with(|f| *f.borrow_mut() = Some((store.meta(), code)));
}

fn room_again() {
    FULL.with(|f| f.borrow_mut().take());
    COPIES.set(None);
}

fn done(store: Store) {
    room_again();
    let _ = fs::remove_dir_all(&store.root);
}

fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    [("space", "ann"), ("who", "ann")].iter().chain(pairs).map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
}

fn call(store: &Store, method: &str, path: &str, asked: &[(&str, &str)]) -> R<Reply> {
    let p: Vec<String> = path.split('/').map(str::to_string).collect();
    store.route_said(method, &p, &q(asked), None, b"")
}

fn id_of(store: &Store, path: &str) -> String {
    store.load_index().iter().find(|(_, p)| *p == path).map(|(id, _)| id.clone()).unwrap_or_else(|| panic!("no id for {path}"))
}

fn whole_list(store: &Store) -> Value {
    let snap = store.list_snapshot(&mut store.load_index()).unwrap_or_else(|e| panic!("the list failed: {}", e.msg));
    store.list_rows(snap).to_value()
}

/// The names in the full list, as a person's page asks for it.
fn listed(store: &Store) -> Vec<String> {
    let rows = whole_list(store);
    let mut names: Vec<String> = rows["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            assert_ne!(r["id"], json!(""), "a row without an id");
            format!("{}/{}", r["folder"].as_str().unwrap(), r["name"].as_str().unwrap())
        })
        .collect();
    names.sort();
    names
}

#[test]
fn the_list_still_comes_when_new_ids_cannot_be_saved() {
    for code in BOTH {
        let store = lib();
        let before = listed(&store);
        fs::write(store.root.join("bob/new.txt"), b"new").unwrap();
        fs::create_dir(store.root.join("bob/New folder")).unwrap();
        fs::remove_file(store.root.join("ann/b.txt")).unwrap();
        fill_up(&store, code);
        let now = listed(&store);
        assert!(store.list_snapshot_unlocked(&LOCK).is_ok(), "as the page asks for it");
        let wanted: Vec<String> = before.iter().filter(|n| *n != "ann/b.txt").cloned().collect();
        assert_eq!(now, wanted, "what has a saved id, without what is gone");
        room_again();
        assert!(listed(&store).contains(&"bob/new.txt".to_string()), "there once there is room");
        done(store);
    }
}

const MUSIC: &str = "bob/starbase-mounts/Music";

/// A server folder with one file, listed before.
fn with_music() -> Store {
    let store = lib();
    fs::create_dir_all(store.root.join(MUSIC)).unwrap();
    fs::write(store.root.join(MUSIC).join("c.txt"), b"some words").unwrap();
    assert!(call(&store, "GET", "files", &[("folder", MUSIC)]).is_ok());
    store
}

/// The list of one server folder, which is made another way.
#[test]
fn one_folder_is_still_listed_when_new_ids_cannot_be_saved() {
    let store = with_music();
    fs::write(store.root.join(MUSIC).join("new.txt"), b"new").unwrap();
    fs::create_dir(store.root.join(MUSIC).join("New folder")).unwrap();
    fill_up(&store, libc::ENOSPC);
    let names = |store: &Store| -> Vec<String> {
        let Reply::Json(v, 200) = call(store, "GET", "files", &[("folder", MUSIC)]).unwrap_or_else(|e| panic!("{}", e.msg)) else {
            panic!("no list");
        };
        v["files"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(names(&store), ["c.txt"]);
    room_again();
    assert_eq!(names(&store).len(), 2, "there once there is room");
    done(store);
}

/// Both lists say that files are left out, and only then.
#[test]
fn a_list_says_when_files_are_left_out() {
    let store = with_music();
    let one_folder = |store: &Store| match call(store, "GET", "files", &[("folder", MUSIC)]) {
        Ok(Reply::Json(v, 200)) => v,
        _ => panic!("no list"),
    };
    let says = |store: &Store| (whole_list(store).get(DISK_FULL).cloned(), one_folder(store).get(DISK_FULL).cloned());
    fill_up(&store, libc::ENOSPC);
    assert_eq!(says(&store), (None, None), "full, but nothing is new");
    fs::remove_file(store.root.join("ann/b.txt")).unwrap();
    assert_eq!(says(&store), (None, None), "a file that is gone isn't left out");
    fs::write(store.root.join("bob/new.txt"), b"new").unwrap();
    assert_eq!(says(&store), (Some(json!(true)), None), "each list for itself");
    fs::write(store.root.join(MUSIC).join("new.txt"), b"new").unwrap();
    assert_eq!(says(&store), (Some(json!(true)), Some(json!(true))));
    room_again();
    assert_eq!(says(&store), (None, None), "there is room again");
    done(store);
}

/// Any other error is still an error: an id list that can't be saved is not taken lightly.
#[test]
fn the_list_still_fails_for_another_error() {
    let store = lib();
    fs::write(store.root.join("bob/new.txt"), b"new").unwrap();
    fill_up(&store, libc::EIO);
    assert!(store.list_snapshot(&mut store.load_index()).is_err());
    done(store);
}

#[test]
fn a_folder_copy_that_meets_the_full_disk_leaves_nothing_behind() {
    let store = lib();
    let before = listed(&store);
    let inside = |store: &Store| fs::read_dir(store.root.join("ann")).unwrap().count();
    let there = inside(&store);
    COPIES.set(Some(1));
    let r = call(&store, "POST", "folders/copy", &[("path", "ann/Trip"), ("to", "ann")]);
    assert!(r.is_err(), "the copy says that it failed");
    assert_eq!(inside(&store), there, "the half copy is gone");
    assert!(store.root.join("ann/Trip/3.txt").is_file(), "the folder itself is as it was");
    COPIES.set(None);
    assert_eq!(listed(&store), before);
    done(store);
}

#[test]
fn a_file_copy_that_meets_the_full_disk_leaves_nothing_behind() {
    // The disk is full while the file is written, or while its id is.
    for in_file in [true, false] {
        let store = lib();
        fs::write(store.root.join("ann/a.txt.xmp"), b"edits").unwrap();
        let id = id_of(&store, "ann/a.txt");
        if in_file {
            COPIES.set(Some(0));
        } else {
            fill_up(&store, libc::ENOSPC);
        }
        assert!(call(&store, "POST", &format!("files/{id}/copy"), &[]).is_err());
        room_again();
        let copies = fs::read_dir(store.root.join("ann")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("Copy")).count();
        assert_eq!(copies, 0, "no copy left, nor its edits (in_file {in_file})");
        assert_eq!(fs::read(store.root.join("ann/a.txt")).unwrap(), b"some words");
        assert_eq!(fs::read(store.root.join("ann/a.txt.xmp")).unwrap(), b"edits");
        done(store);
    }
}

/// Files that arrive while the copy is made stay: edits for the original, and somebody's own file
/// with the name the copy's edits would have (one there before makes the copy take another name).
#[test]
fn a_failed_copy_leaves_a_file_it_did_not_make() {
    let store = lib();
    let id = id_of(&store, "ann/a.txt");
    let theirs = store.root.join("ann/Copy of a.txt.xmp");
    fill_up(&store, libc::ENOSPC);
    let edits = store.root.join("ann/a.txt.xmp");
    let arrive = [(edits.clone(), "edits"), (theirs.clone(), "theirs")];
    MEANWHILE.with(|m| *m.borrow_mut() = Some(Box::new(move || arrive.iter().for_each(|(f, text)| fs::write(f, text).unwrap()))));
    assert!(call(&store, "POST", &format!("files/{id}/copy"), &[]).is_err());
    assert!(edits.exists(), "they did arrive in between");
    assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
    assert!(!store.root.join("ann/Copy of a.txt").exists());
    done(store);
}

/// Somebody else's file came to the copy's name, or was written into the copy, before the copy's id
/// was refused; or it was there before the copy could begin. It stays.
#[test]
fn a_failed_copy_leaves_what_came_to_its_name() {
    for how in ["written into it", "in its place", "before it"] {
        let store = lib();
        let id = id_of(&store, "ann/a.txt");
        let (at, aside) = (store.root.join("ann/Copy of a.txt"), store.root.join("bob/theirs"));
        let theirs = at.clone();
        let put = move || match how {
            "in its place" => fs::write(&aside, b"theirs").and_then(|()| fs::rename(&aside, &theirs)).unwrap(),
            _ => fs::write(&theirs, b"theirs").unwrap(),
        };
        if how == "before it" {
            tests::next_meanwhile(put);
        } else {
            fill_up(&store, libc::ENOSPC);
            MEANWHILE.with(|m| *m.borrow_mut() = Some(Box::new(put)));
        }
        assert!(call(&store, "POST", &format!("files/{id}/copy"), &[]).is_err(), "{how}");
        assert_eq!(fs::read(&at).ok().as_deref(), Some(&b"theirs"[..]), "{how}");
        assert_eq!(fs::read(store.root.join("ann/a.txt")).unwrap(), b"some words");
        done(store);
    }
}

/// The same for a folder: what somebody put into the new folder stays, also under a name the copy
/// was still to use; the rest of the copy goes.
#[test]
fn a_failed_folder_copy_leaves_what_came_into_it() {
    for same_names in [false, true] {
        let store = lib();
        let new = store.root.join("ann/Trip (2)");
        let put = new.clone();
        COPIES.set((!same_names).then_some(1));
        let names: &[&str] = if same_names { &["1.txt", "2.txt", "3.txt"] } else { &["theirs.txt"] };
        IN_COPY.with(|m| {
            *m.borrow_mut() = Some(Box::new(move || {
                for name in names.iter().map(|n| put.join(n)).filter(|f| !f.exists()) {
                    fs::write(name, b"theirs").unwrap();
                }
            }))
        });
        assert!(call(&store, "POST", "folders/copy", &[("path", "ann/Trip"), ("to", "ann")]).is_err());
        let left: Vec<Vec<u8>> = fs::read_dir(&new).unwrap().flatten().map(|e| fs::read(e.path()).unwrap()).collect();
        assert_eq!(left, vec![b"theirs".to_vec(); if same_names { 2 } else { 1 }], "same names {same_names}");
        done(store);
    }
}

/// Looking at the Bin notes what lies there without a record; that note can wait.
#[test]
fn the_bin_can_be_looked_at_on_a_full_disk() {
    let store = lib();
    fs::create_dir_all(store.root.join("ann/.bin")).unwrap();
    fs::write(store.root.join("ann/.bin/by hand.txt"), b"x").unwrap();
    fill_up(&store, libc::ENOSPC);
    let Reply::Json(rows, 200) = call(&store, "GET", "bin", &[]).unwrap_or_else(|e| panic!("{}", e.msg)) else { panic!("no Bin") };
    assert_eq!(rows.as_array().unwrap().len(), 1);
    done(store);
}
