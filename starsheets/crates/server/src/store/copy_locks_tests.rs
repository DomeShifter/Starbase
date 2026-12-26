//! Copies and locked pictures at the last moment of a job, and moves across disks.

use super::*;

/// [`fixture`] with two pictures (one with edits) in A/Big; `ids` are theirs.
fn pictures() -> (PathBuf, Store, [String; 2]) {
    let (dir, store) = fixture(5);
    fs::write(dir.join("A/Big/a.jpg"), b"picture a").unwrap();
    fs::write(dir.join("A/Big/a.jpg.xmp"), b"edits").unwrap();
    fs::write(dir.join("A/Big/b.jpg"), b"picture b").unwrap();
    let ids = ["A/Big/a.jpg", "A/Big/b.jpg"].map(|p| id_of(&store, p));
    (dir, store, ids)
}

fn lock_picture(store: &Store, id: &str) {
    store.save_json(&store.meta().join("locked.json"), &json!({"files": {id: "ann"}})).unwrap();
}

/// Everything is copied and compared, and the job waits for the store lock to give the copy its name.
fn copied_and_waiting(store: &Store, url: &str, then: impl FnOnce()) -> Value {
    let held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    FORCE_CROSS.with(|c| c.set(true));
    let v = call_body(store, "POST", url, b"").1;
    FORCE_CROSS.with(|c| c.set(false));
    let id = v["job"].as_str().unwrap_or_else(|| panic!("{v}")).to_string();
    let t = Instant::now();
    while progress(&id).is_some_and(|(phase, ..)| phase != "finishing") {
        assert!(t.elapsed() < STALL, "never copied");
        std::thread::sleep(Duration::from_millis(5));
    }
    then();
    drop(held);
    wait(store, &id)
}

#[test]
fn a_picture_locked_just_before_the_copy_gets_its_name_is_not_in_it() {
    for renamed in [false, true] {
        let (dir, store, [a, _]) = pictures();
        let v = copied_and_waiting(&store, "folders/copy?path=A/Big&to=B", || {
            if renamed {
                let _ = call_body(&store, "POST", &format!("files/{a}/rename?name=c"), b"");
                assert!(dir.join("A/Big/c.jpg").exists(), "control: it has another name now");
            }
            lock_picture(&store, &a);
        });
        assert_eq!((v["state"].as_str(), v["files"].as_u64()), (Some("done"), Some(7)), "{renamed}: {v}");
        let copy = dir.join("B/Big");
        assert!(!copy.join("a.jpg").exists() && !copy.join("a.jpg.xmp").exists() && !copy.join("c.jpg").exists(), "renamed: {renamed}");
        assert!(copy.join("b.jpg").exists() && copy.join("Plan.xlsx").exists(), "the rest is there");
        assert!(dir.join(if renamed { "A/Big/c.jpg" } else { "A/Big/a.jpg" }).exists(), "the source is untouched");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn one_picture_locked_while_it_is_copied_is_not_copied() {
    let (dir, store, [a, _]) = pictures();
    let v = copied_and_waiting(&store, &format!("files/{a}/copy?folder=B"), || lock_picture(&store, &a));
    assert_eq!(v["state"], "failed", "{v}");
    assert_eq!(count(&dir.join("B")), 0, "nothing is left of it, nor its reserved name");
    assert!(dir.join("A/Big/a.jpg").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// What Starbase itself has set aside in a folder is no part of it.
#[test]
fn a_copy_leaves_out_what_is_on_its_way() {
    for cross in [false, true] {
        let (dir, store, _) = pictures();
        for n in [".starbase-moving-1", ".starbase-restoring-1", ".purging-1"] {
            fs::create_dir_all(dir.join("A/Big").join(n)).unwrap();
            fs::write(dir.join("A/Big").join(n).join("x.jpg"), b"x").unwrap();
        }
        if cross {
            let (_, id) = begin(&store, "folders/copy?path=A/Big&to=B");
            assert_eq!(wait(&store, &id)["state"], "done");
        } else {
            assert_eq!(call(&store, "POST", "folders/copy?path=A/Big&to=B").0, 200);
        }
        let mut names: Vec<String> =
            fs::read_dir(dir.join("B/Big")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["Plan.xlsx", "a.jpg", "a.jpg.xmp", "b.jpg", "sub"], "cross {cross}");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// A folder with pictures' names is a folder, also while the list is damaged.
#[test]
fn a_folder_named_like_a_picture_is_copied_while_the_list_is_damaged() {
    let (dir, store, _) = pictures();
    fs::create_dir_all(dir.join("A/Big/old.jpg")).unwrap();
    fs::write(dir.join("A/Big/old.jpg/x.txt"), b"x").unwrap();
    fs::write(store.meta().join("locked.json"), b"{").unwrap();
    assert_eq!(call(&store, "POST", "folders/copy?path=A/Big&to=B").0, 200);
    assert!(dir.join("B/Big/old.jpg/x.txt").exists() && !dir.join("B/Big/b.jpg").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_move_across_disks_takes_a_locked_picture_along_and_it_stays_locked() {
    for url in ["folders/move?path=A/Big&to=B".to_string(), "files/ID/move?folder=B".to_string()] {
        let (dir, store, [a, _]) = pictures();
        lock_picture(&store, &a);
        let list = fs::read(store.meta().join("locked.json")).unwrap();
        let (_, id) = begin(&store, &url.replace("ID", &a));
        let v = wait(&store, &id);
        assert_eq!((v["state"].as_str(), v.get("locked_left")), (Some("done"), None), "{url}: {v}");
        let new = if url.starts_with("folders") { "B/Big/a.jpg" } else { "B/a.jpg" };
        assert_eq!(fs::read(dir.join(new)).unwrap(), b"picture a", "{url}");
        assert_eq!(fs::read(dir.join(format!("{new}.xmp"))).unwrap(), b"edits", "{url}");
        assert_eq!(id_of(&store, new), a, "{url}: its id went along");
        assert_eq!(fs::read(store.meta().join("locked.json")).unwrap(), list, "{url}: the list is as it was");
        assert!(!dir.join("A/Big/a.jpg").exists(), "{url}");
        let _ = fs::remove_dir_all(&dir);
    }
}

/// A big move on the way when the list can't be read: every file is moved.
#[test]
fn a_move_while_the_list_is_damaged_leaves_nothing_behind() {
    let (dir, store, _) = pictures();
    fs::write(store.meta().join("locked.json"), b"{").unwrap();
    let (_, id) = begin(&store, "folders/move?path=A/Big&to=B");
    assert_eq!(wait(&store, &id)["state"], "done");
    assert!(dir.join("B/Big/a.jpg").exists() && dir.join("B/Big/b.jpg").exists() && !dir.join("A/Big").exists());
    let _ = fs::remove_dir_all(&dir);
}

/// Asked again for each file: the answer changes as soon as the list does.
#[test]
fn what_a_copy_leaves_out_is_what_is_locked_at_that_moment() {
    let (dir, store, [a, b]) = pictures();
    let locks = CopyLocks::new("A/Big", "ann");
    let asked = || ["a.jpg", "a.jpg.xmp", "b.jpg", "Plan.xlsx"].map(|n| locks.leaves(&store, &dir.join("A/Big").join(n), false));
    assert_eq!(asked(), [false; 4]);
    lock_picture(&store, &a);
    assert_eq!(asked(), [true, true, false, false]);
    lock_picture(&store, &b);
    assert_eq!(asked(), [false, false, true, false]);
    fs::write(store.meta().join("locked.json"), b"{").unwrap();
    assert_eq!(asked(), [true, true, true, false], "damaged: every picture");
    let _ = fs::remove_dir_all(&dir);
}
