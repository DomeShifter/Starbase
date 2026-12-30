//! Card 552: a walk takes what an entry is from the folder's listing. A file with an id is not
//! looked at again every 3 minutes; everything that changed by hand is noticed as before.

use super::rewalk_unlocked_tests::{id_of, leaked_lock, new_store, with_on_stat};
use super::tests::{Listing, READ_DIR_FAILS, STAT_FAILS, set_listing};
use super::*;
use std::os::unix::fs::symlink;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

/// One background walk: whether it changed anything, and how many entries it looked at itself.
fn walk_and_count(store: &Store) -> (bool, usize) {
    let looks = Arc::new(AtomicUsize::new(0));
    let n = looks.clone();
    let changed = with_on_stat(
        move || {
            n.fetch_add(1, SeqCst);
        },
        || store.rewalk_unlocked(leaked_lock()),
    );
    (changed.unwrap(), looks.load(SeqCst))
}

/// 200 files in 10 folders, all with ids.
fn filled(tag: &str) -> (PathBuf, Arc<Store>) {
    let (dir, store) = new_store(tag);
    for d in 0..10 {
        fs::create_dir_all(dir.join(format!("D{d}"))).unwrap();
        for f in 0..20 {
            fs::write(dir.join(format!("D{d}/f{f}.xlsx")), b"x").unwrap();
        }
    }
    store.synced_index().unwrap();
    store.synced_folders().unwrap();
    (dir, store)
}

/// Fails on the code before card 552: 210 looks for a walk that finds nothing new. Now the 10 folders only.
#[test]
fn a_walk_that_finds_nothing_new_looks_at_folders_only() {
    let (dir, store) = filled("552a");
    assert_eq!(walk_and_count(&store), (false, 10));
    // The counter sees looks when there are some: the new file, at the walk and before its id is saved.
    fs::write(dir.join("D3/new.xlsx"), b"n").unwrap();
    assert_eq!(walk_and_count(&store), (true, 12));
    assert_eq!(walk_and_count(&store), (false, 10));
    let _ = fs::remove_dir_all(&dir);
}

/// Put in, taken out, renamed, a file that became a folder or a link, a folder that became a file:
/// the same outcome whether the listing says what an entry is or not.
#[test]
fn changes_made_by_hand_are_noticed_with_every_kind_of_listing() {
    for kind in [Listing::Real, Listing::NoTypes] {
        let (dir, store) = filled("552b");
        let before = store.load_index();
        let kept = id_of(&before, "D0/f0.xlsx").unwrap();
        fs::write(dir.join("D1/new.xlsx"), b"n").unwrap();
        fs::create_dir_all(dir.join("Fresh/Deep")).unwrap();
        fs::write(dir.join("Fresh/Deep/in.xlsx"), b"i").unwrap();
        fs::remove_file(dir.join("D2/f1.xlsx")).unwrap();
        fs::rename(dir.join("D3/f1.xlsx"), dir.join("D3/other.xlsx")).unwrap();
        fs::remove_file(dir.join("D4/f1.xlsx")).unwrap();
        fs::create_dir_all(dir.join("D4/f1.xlsx")).unwrap();
        fs::remove_file(dir.join("D5/f1.xlsx")).unwrap();
        symlink(dir.join("D0/f0.xlsx"), dir.join("D5/f1.xlsx")).unwrap();
        fs::remove_dir_all(dir.join("D6")).unwrap();
        fs::write(dir.join("D6"), b"a file now").unwrap();
        set_listing(&store.root, kind);
        assert!(walk_and_count(&store).0, "{kind:?}");
        let (files, folders) = (store.load_index(), store.load_folders());
        for there in ["D1/new.xlsx", "Fresh/Deep/in.xlsx", "D3/other.xlsx", "D6"] {
            assert!(id_of(&files, there).is_some(), "{kind:?}: {there} is noticed");
        }
        for gone in ["D2/f1.xlsx", "D3/f1.xlsx", "D4/f1.xlsx", "D5/f1.xlsx", "D6/f0.xlsx"] {
            assert!(id_of(&files, gone).is_none(), "{kind:?}: {gone} is no file any more");
        }
        for (folder, there) in [("Fresh", true), ("Fresh/Deep", true), ("D4/f1.xlsx", true), ("D6", false)] {
            assert_eq!(id_of(&folders, folder).is_some(), there, "{kind:?}: folder {folder}");
        }
        assert_eq!(id_of(&files, "D0/f0.xlsx"), Some(kept), "{kind:?}: the rest keeps its ids");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Links to a file and to a folder outside: never in a walk and never an id, also where the
/// listing doesn't say what they are or calls a link what it points to.
#[test]
fn a_link_is_never_walked_with_any_kind_of_listing() {
    for kind in [Listing::Real, Listing::NoTypes, Listing::LinksAsFiles] {
        let (dir, store) = filled("552c");
        let outside = crate::testapp::temp_folder("starsheets-552out");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.xlsx"), b"secret").unwrap();
        symlink(outside.join("secret.xlsx"), dir.join("D1/link.xlsx")).unwrap();
        symlink(&outside, dir.join("D1/linkdir")).unwrap();
        set_listing(&store.root, kind);
        let (files, folders, complete) = store.walk_checked();
        assert!(complete, "{kind:?}: a link is no trouble");
        assert!(!files.iter().chain(&folders).any(|p| p.contains("link")), "{kind:?}: a link was walked");
        assert_eq!(files.len(), 200, "{kind:?}: the plain files are all there");
        assert!(!walk_and_count(&store).0, "{kind:?}: nothing to give an id");
        assert!(!store.synced_index().unwrap().values().any(|p| p.contains("link")), "{kind:?}: a link got an id");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}

/// A link put in the place of a folder that has an id, listed as a folder: nothing in it is taken for the store's.
#[test]
fn a_link_in_the_place_of_a_known_folder_is_never_walked() {
    for kind in [Listing::Real, Listing::NoTypes, Listing::LinksAsFiles] {
        let (dir, store) = filled("552f");
        let outside = crate::testapp::temp_folder("starsheets-552out");
        fs::create_dir_all(&outside).unwrap();
        // One name the store knows there, and one it doesn't.
        fs::write(outside.join("f0.xlsx"), b"secret").unwrap();
        fs::write(outside.join("secret.xlsx"), b"secret").unwrap();
        fs::remove_dir_all(dir.join("D1")).unwrap();
        symlink(&outside, dir.join("D1")).unwrap();
        set_listing(&store.root, kind);
        let (files, folders, complete) = store.walk_checked();
        assert!(complete, "{kind:?}: a link is no trouble");
        assert!(!files.iter().chain(&folders).any(|p| p.starts_with("D1")), "{kind:?}: the link was walked");
        assert_eq!((files.len(), folders.len()), (180, 9), "{kind:?}");
        walk_and_count(&store);
        assert!(!store.load_index().values().any(|p| p.contains("secret")), "{kind:?}: a file outside got an id");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}

/// A folder whose name is no UTF-8 can't be reached by its name here: skipped, as it always was, and the walk
/// is still whole, so a file that is gone loses its id.
#[test]
fn a_folder_with_an_unreadable_name_does_not_stop_ids_from_dropping() {
    use std::os::unix::ffi::OsStrExt;
    for kind in [Listing::Real, Listing::NoTypes] {
        let (dir, store) = filled("552g");
        let odd = dir.join(std::ffi::OsStr::from_bytes(b"Caf\xe9"));
        fs::create_dir(&odd).unwrap();
        fs::write(odd.join("in.xlsx"), b"i").unwrap();
        fs::remove_file(dir.join("D2/f1.xlsx")).unwrap();
        set_listing(&store.root, kind);
        let (files, folders, complete) = store.walk_checked();
        assert!(complete, "{kind:?}: the walk is whole");
        assert_eq!((files.len(), folders.len()), (199, 10), "{kind:?}: the odd folder is left out");
        assert!(walk_and_count(&store).0, "{kind:?}");
        assert!(id_of(&store.load_index(), "D2/f1.xlsx").is_none(), "{kind:?}: the id of a file that is gone drops");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// A folder that can't be looked at is not walked, and nothing below it loses its id.
#[test]
fn a_folder_that_cannot_be_checked_keeps_its_ids() {
    let (dir, store) = filled("552h");
    let before = store.load_index();
    STAT_FAILS.with(|f| f.borrow_mut().push("D7".into()));
    let ((files, _, complete), changed) = (store.walk_checked(), walk_and_count(&store).0);
    STAT_FAILS.with(|f| f.borrow_mut().clear());
    assert!(!complete && !changed);
    assert!(!files.iter().any(|p| p.starts_with("D7/")), "walked without knowing what it is");
    assert_eq!(store.load_index(), before);
    let _ = fs::remove_dir_all(&dir);
}

/// A link put in the place of a file that has an id: the list never shows what it points to.
#[test]
fn a_link_in_the_place_of_a_known_file_is_left_out_of_the_list() {
    let (dir, store) = filled("552d");
    let snap = store.list_snapshot(&mut store.load_index()).unwrap();
    fs::remove_file(dir.join("D1/f1.xlsx")).unwrap();
    symlink(dir.join("D0/f0.xlsx"), dir.join("D1/f1.xlsx")).unwrap();
    let list = store.list_rows(snap);
    assert_eq!(list.files.len(), 199);
    assert!(!list.files.iter().any(|r| r.folder == "D1" && r.name == "f1.xlsx"));
    let _ = fs::remove_dir_all(&dir);
}

/// A folder that can't be read is not an empty one: nothing below it loses its id.
#[test]
fn an_unreadable_folder_keeps_its_ids_with_every_kind_of_listing() {
    for kind in [Listing::Real, Listing::NoTypes] {
        let (dir, store) = filled("552e");
        let before = store.load_index();
        READ_DIR_FAILS.with(|f| f.borrow_mut().push("D7".into()));
        set_listing(&store.root, kind);
        let (complete, changed) = (store.walk_checked().2, walk_and_count(&store).0);
        READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        assert!(!complete && !changed, "{kind:?}");
        assert_eq!(store.load_index(), before, "{kind:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// The figures for the pull request: `WALK_FILES` files (100,000), 12 idle walks.
#[test]
#[ignore = "a measurement"]
fn idle_walk_speed() {
    let n: usize = std::env::var("WALK_FILES").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let (dir, store) = new_store("552speed");
    for i in 0..n {
        if i % 100 == 0 {
            fs::create_dir_all(dir.join(format!("D{}", i / 100))).unwrap();
        }
        fs::write(dir.join(format!("D{}/f{i}.jpg", i / 100)), b"x").unwrap();
    }
    store.synced_index().unwrap();
    store.synced_folders().unwrap();
    for _ in 0..12 {
        let t = std::time::Instant::now();
        store.walk_checked();
        let walk = t.elapsed();
        let looks = walk_and_count(&store).1;
        println!("walk_ms={:.1} looks={looks}", walk.as_secs_f64() * 1000.0);
    }
    let _ = fs::remove_dir_all(&dir);
}
