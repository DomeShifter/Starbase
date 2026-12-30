//! Card 702: the server stopped at each step while a copy of the list is put in place, and the
//! choice between copies.

use std::cell::Cell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, LazyLock, Mutex};

use super::*;

/// Settings folders whose list counts as a large one, and is not got ready before the lock is free.
pub(in crate::photos) static HELD: LazyLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);

/// Settings folders whose list counts as a large one, and whose start breaks.
pub(in crate::photos) static BREAKS: LazyLock<Mutex<std::collections::HashSet<PathBuf>>> = LazyLock::new(Default::default);

pub(super) fn wait_if_held(meta: &Path) {
    let breaks = BREAKS.lock().unwrap().contains(meta);
    assert!(!breaks, "this start breaks");
    let held = HELD.lock().unwrap().get(meta).cloned();
    if let Some(h) = held {
        drop(h.blocking_lock());
    }
}

thread_local! {
    static STOP: Cell<Option<Step>> = const { Cell::new(None) };
}

pub(super) fn stop_here(s: Step) {
    if STOP.get() == Some(s) {
        STOP.set(None);
        panic!("the server stops here: {s:?}");
    }
}

fn dirs(what: &str) -> (PathBuf, PathBuf) {
    let d = crate::photos::tests::tmp(what);
    let (cache, meta) = (d.join("cache"), d.join("meta"));
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::create_dir_all(meta.join("photos-cache")).unwrap();
    (cache.join("index.sqlite"), meta)
}

/// A list with `folder` switched on, last used at `mark`.
fn list(at: &Path, folder: Option<&str>, mark: i64) {
    let ix = Index::open(at).unwrap();
    if let Some(f) = folder {
        ix.enable(f, "ada").unwrap();
    }
    if mark > 0 {
        faces::set_setting(&ix, USED, &mark.to_string()).unwrap();
    }
    drop(ix);
    assert!(index_copy::check(at));
}

fn folders(at: &Path) -> Vec<String> {
    Index::open(at).unwrap().enabled().unwrap()
}

#[test]
fn the_server_stopped_at_any_step_takes_the_same_copy_at_its_next_start() {
    for stale in [false, true] {
        for s in [Step::Half, Step::Copied, Step::Aside, Step::Placed] {
            let (index, meta) = dirs("ixs-step");
            let copy = meta.join(index_copy::META_COPY);
            list(&copy, Some("ada/New"), 20);
            if stale {
                list(&index, Some("ada/Old"), 10);
            }
            let was = std::fs::read(&copy).unwrap();
            STOP.set(Some(s));
            assert!(catch_unwind(AssertUnwindSafe(|| ready(&index, &meta))).is_err(), "{s:?}: control, it stopped");
            assert!(std::fs::read(&copy).unwrap() == was, "{s:?}: the copy is as it was");
            assert!(!index.exists() || index_copy::check(&index), "{s:?}: never half a list under the real name");
            ready(&index, &meta).unwrap();
            assert_eq!(folders(&index), ["ada/New"], "{s:?}, stale {stale}");
            if stale {
                assert_eq!(folders(&side(&index, ".moved")), ["ada/Old"], "{s:?}: the old list is kept");
            }
            assert!(std::fs::read(&copy).unwrap() == was, "{s:?}");
        }
    }
}

#[test]
fn the_copy_used_last_wins_whatever_its_file_time() {
    let (index, meta) = dirs("ixs-newest");
    let copy = meta.join(index_copy::META_COPY);
    list(&copy, Some("ada/New"), 20);
    std::thread::sleep(Duration::from_millis(20));
    // Written later (a restore, a copy by hand), used earlier.
    list(&meta.join("photos-cache/index.sqlite"), Some("ada/Old"), 10);
    list(&index_copy::local_copies(&index)[0], None, 30);
    ready(&index, &meta).unwrap();
    assert_eq!(folders(&index), ["ada/New"], "not the older one, and not one nothing was chosen in");
}

#[test]
fn a_list_in_use_is_left_alone() {
    // From before the mark, emptied by its people or not: no copy from before the mark replaces it.
    for (live, mark, other) in [(None, 0, 0), (Some("ada/Now"), 0, 0), (Some("ada/Now"), 20, 20), (Some("ada/Now"), 20, 10)] {
        let (index, meta) = dirs("ixs-live");
        list(&index, live, mark);
        list(&meta.join(index_copy::META_COPY), Some("ada/Old"), other);
        assert!(ready(&index, &meta).unwrap().is_none(), "{live:?} {mark} {other}");
        assert_eq!(folders(&index), live.map(String::from).into_iter().collect::<Vec<_>>());
    }
}

/// Upgraded with a list nobody has folders in any more: it counts as somebody's.
#[test]
fn an_emptied_list_from_before_the_mark_stays_empty() {
    let (index, meta) = dirs("ixs-emptied");
    list(&index, None, 0);
    list(&meta.join(index_copy::META_COPY), Some("ada/Old"), 0);
    for _ in 0..2 {
        ready(&index, &meta).unwrap();
        Index::open(&index).unwrap().mark_used(nothing_at(&index)).unwrap();
    }
    assert_eq!(folders(&index), Vec::<String>::new());
}

/// The mark goes up even when the clock was turned back.
#[test]
fn the_mark_only_goes_up() {
    let (index, _) = dirs("ixs-clock");
    let far = 9_000_000_000;
    list(&index, Some("ada/A"), far);
    let ix = Index::open(&index).unwrap();
    ix.mark_used(false).unwrap();
    assert_eq!(setting(ix.conn(), USED).unwrap(), Some((far + 1).to_string()));
}

/// No room for the newest copy: Photos says what to do about that, and doesn't take an older one
/// instead. The copy is good: nobody is told to move it.
#[test]
fn a_copy_that_cannot_be_written_is_not_replaced_by_an_older_one() {
    for old_list in [false, true] {
        let (index, meta) = dirs("ixs-room");
        list(&meta.join(index_copy::META_COPY), Some("ada/New"), 20);
        list(&meta.join("photos-cache/index.sqlite"), Some("ada/Old"), 10);
        if old_list {
            list(&index, Some("ada/Older"), 5);
        }
        let was = std::fs::read(&index).ok();
        // A folder where the new file must go: it can't be written there.
        let in_the_way = index_copy::tmp_of(&index);
        std::fs::create_dir(&in_the_way).unwrap();
        let said = ready(&index, &meta).unwrap_err();
        assert!(said.contains(index_copy::META_COPY) && said.contains("Nothing was changed"), "{said}");
        assert!(said.contains("Make room on the disk") && said.contains("start Starbase again"), "{said}");
        assert!(said.contains(&format!("write to {}", index.parent().unwrap().display())), "{said}");
        assert!(!said.contains("move"), "the copy stays where it is: {said}");
        assert!(std::fs::read(&index).ok() == was, "old list {old_list}: nothing was changed");
        // Done what it says: the newest copy is taken.
        std::fs::remove_dir(&in_the_way).unwrap();
        ready(&index, &meta).unwrap();
        assert_eq!(folders(&index), ["ada/New"], "old list {old_list}");
    }
}

#[test]
fn a_copy_from_a_newer_starbase_is_never_passed_over() {
    let (index, meta) = dirs("ixs-newer");
    list(&meta.join("photos-cache/index.sqlite"), Some("ada/Old"), 10);
    let copy = meta.join(index_copy::META_COPY);
    list(&copy, Some("ada/New"), 20);
    Connection::open(&copy).unwrap().pragma_update(None, "user_version", index::SCHEMA + 1).unwrap();
    let was = std::fs::read(&copy).unwrap();
    assert_eq!(ready(&index, &meta).unwrap_err(), index::NEWER_INDEX);
    assert!(std::fs::read(&copy).unwrap() == was && !index.exists());
}

/// A file that is there and can't be read, now or ever: a link to itself.
fn unreadable(p: &Path) {
    let _ = std::fs::remove_file(p);
    std::os::unix::fs::symlink(p.file_name().unwrap(), p).unwrap();
}

/// The second copy is the first one of an earlier night: with the first one good, it isn't missed.
#[test]
fn the_older_of_two_copies_that_cannot_be_read_does_not_stop_photos() {
    for old_list in [false, true] {
        let (index, meta) = dirs("ixs-second");
        let [one, two] = index_copy::local_copies(&index);
        list(&one, Some("ada/New"), 20);
        unreadable(&two);
        if old_list {
            list(&index, Some("ada/Old"), 10);
        }
        let taken = ready(&index, &meta).unwrap_or_else(|e| panic!("old list {old_list}: {e}"));
        assert_eq!(taken.map(|t| t.0), Some(one), "old list {old_list}");
        assert_eq!(folders(&index), ["ada/New"], "old list {old_list}");
        assert!(two.symlink_metadata().is_ok(), "old list {old_list}: it is left where it is");
    }
    // The copy that is taken lies elsewhere and was used as late as the first one, or later.
    let (index, meta) = dirs("ixs-second-meta");
    let [one, two] = index_copy::local_copies(&index);
    list(&one, Some("ada/New"), 20);
    list(&meta.join(index_copy::META_COPY), Some("ada/Newest"), 30);
    unreadable(&two);
    ready(&index, &meta).unwrap();
    assert_eq!(folders(&index), ["ada/Newest"]);
}

/// Where the copy that can't be read may be the newest, Photos still stops.
#[test]
fn a_copy_that_may_be_the_newest_still_stops_photos() {
    // What is wrong with the first copy; the second one can't be read.
    for first in ["empty", "damaged", "missing", "unread", "elsewhere"] {
        let (index, meta) = dirs("ixs-second-stop");
        let [one, two] = index_copy::local_copies(&index);
        let inside = index_copy::local_copies(&meta.join("photos-cache/index.sqlite"));
        list(&meta.join(index_copy::META_COPY), Some("ada/Old"), 10);
        unreadable(&two);
        match first {
            "empty" => list(&one, None, 20),
            "damaged" => {
                list(&one, Some("ada/New"), 20);
                // Its settings read well; the damage is in a part only the check reads.
                Connection::open(&one)
                    .unwrap()
                    .execute_batch("CREATE TABLE junk(a); INSERT INTO junk VALUES(zeroblob(60000)); PRAGMA writable_schema = ON; UPDATE sqlite_master SET rootpage = 3 WHERE name = 'junk';")
                    .unwrap();
                assert!(matches!(look(&one), Found::List(_)) && !index_copy::check(&one), "control");
            }
            "unread" => unreadable(&one),
            "elsewhere" => list(&inside[0], Some("ada/New"), 20),
            _ => {}
        }
        let said = ready(&index, &meta).err().unwrap_or_else(|| panic!("{first}: an older list was taken"));
        assert!(said.contains(&two.display().to_string()), "{first}: {said}");
        assert!(!index.exists(), "{first}");
    }
}

/// What the message says happens after the named files are moved is what happens.
#[test]
fn moving_the_named_files_does_what_the_message_says() {
    // Another good copy is there; it is, and an older list is in place; there is none.
    for (other, old_list) in [(true, false), (true, true), (false, false)] {
        let (index, meta) = dirs("ixs-words");
        let [one, two] = index_copy::local_copies(&index);
        unreadable(&one);
        if other {
            list(&two, Some("ada/Good"), 10);
        }
        if old_list {
            list(&index, Some("ada/Old"), 5);
        }
        let said = ready(&index, &meta).unwrap_err();
        assert!(said.contains(&one.display().to_string()), "{said}");
        assert!(said.contains("Photos then takes another good copy if there is one"), "{said}");
        assert_eq!(said.contains("starts with an empty list"), !old_list, "{said}");
        assert_eq!(said.contains("goes on with the list that is in place"), old_list, "{said}");
        std::fs::rename(&one, meta.join("moved away")).unwrap();
        let taken = ready(&index, &meta).unwrap();
        assert_eq!(taken.is_some(), other);
        let want: &[&str] = if other { &["ada/Good"] } else { &[] };
        assert_eq!(folders(&index), want);
    }
}

/// Every file in both folders, with its bytes (none: it can't be read).
fn files(index: &Path, meta: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let all = [index.parent().unwrap(), meta].into_iter().flat_map(|d| std::fs::read_dir(d).unwrap());
    let mut v: Vec<_> = all.map(|e| e.unwrap().path()).map(|p| (p.clone(), std::fs::read(p).ok())).collect();
    v.sort();
    v
}

/// A damaged list with a journal that holds nothing, and more broken lists than are kept.
fn damaged(index: &Path) {
    std::fs::write(index, [5u8; 3000]).unwrap();
    std::fs::write(side(index, "-journal"), [0u8; 600]).unwrap();
    for n in 1..=index_copy::KEEP_BROKEN + 1 {
        std::fs::write(side(index, &format!(".broken-{n}")), b"broken").unwrap();
    }
}

/// The newest good copy can't be written beside the damaged list: nothing is touched, and no older
/// copy is taken instead.
#[test]
fn a_repair_without_room_leaves_every_file_as_it_was() {
    let (index, meta) = dirs("ixs-repair-room");
    let copies = index_copy::copies(&index, Some(&meta));
    list(&copies[0], Some("ada/New"), 20);
    list(&copies[1], Some("ada/Old"), 10);
    damaged(&index);
    // A folder where the new file must go: it can't be written there.
    let in_the_way = index_copy::tmp_of(&index);
    std::fs::create_dir(&in_the_way).unwrap();
    let was = files(&index, &meta);
    let said = Index::open_or_rebuild(&index, &copies).err().expect("no other copy is taken").to_string();
    assert!(files(&index, &meta) == was, "every file is as it was");
    assert!(said.contains(&copies[0].display().to_string()) && said.contains("Make room on the disk"), "{said}");
    assert!(!said.contains(&copies[1].display().to_string()) && !said.contains("move"), "{said}");
    std::fs::remove_dir(&in_the_way).unwrap();
    let (ix, opened) = Index::open_or_rebuild(&index, &copies).unwrap();
    assert_eq!(ix.enabled().unwrap(), ["ada/New"]);
    assert_eq!(std::fs::read(opened.aside.unwrap()).unwrap(), [5u8; 3000], "the damaged list is kept");
}

/// A copy that can't be read and may be the newest stops the repair of a damaged list before
/// anything is touched.
#[test]
fn a_repair_that_is_refused_leaves_every_file_as_it_was() {
    // Which copy can't be read, and what is wrong with the first one.
    for (unread, first) in [(0, "unread"), (1, "damaged"), (2, "missing"), (2, "empty")] {
        let (index, meta) = dirs("ixs-repair-stop");
        let copies = index_copy::copies(&index, Some(&meta));
        for (n, c) in copies.iter().enumerate() {
            match (n, first) {
                _ if n == unread => unreadable(c),
                (0, "damaged") => std::fs::write(c, [9u8; 3000]).unwrap(),
                (0, "missing") => {}
                (0, _) => list(c, None, 30),
                _ => list(c, Some("ada/Good"), 10),
            }
        }
        damaged(&index);
        let was = files(&index, &meta);
        let said = Index::open_or_rebuild(&index, &copies).err().unwrap_or_else(|| panic!("{unread}, {first}: another copy was taken")).to_string();
        assert!(said.contains(&copies[unread].display().to_string()), "{unread}, {first}: {said}");
        assert!(files(&index, &meta) == was, "{unread}, {first}: every file is as it was");
        // Moved away, as it says: another good one is taken.
        std::fs::rename(&copies[unread], meta.join("moved away")).unwrap();
        let (ix, opened) = Index::open_or_rebuild(&index, &copies).unwrap();
        assert!(opened.restored.is_some(), "{unread}, {first}");
        assert_eq!(ix.enabled().unwrap(), ["ada/Good"], "{unread}, {first}");
    }
}

/// The other two copies are made before the first one or from it: with that one good, neither is missed.
#[test]
fn a_good_first_copy_repairs_the_list_whatever_the_others_are() {
    let (index, meta) = dirs("ixs-repair-first");
    let copies = index_copy::copies(&index, Some(&meta));
    list(&copies[0], Some("ada/New"), 20);
    unreadable(&copies[1]);
    unreadable(&copies[2]);
    std::fs::write(&index, [5u8; 3000]).unwrap();
    let (ix, _) = Index::open_or_rebuild(&index, &copies).unwrap();
    assert_eq!(ix.enabled().unwrap(), ["ada/New"]);
}

/// The first copy is damaged: the one in the settings folder is newer than the second.
#[test]
fn a_damaged_list_is_repaired_from_the_newest_good_copy() {
    let (index, meta) = dirs("ixs-repair-newest");
    let copies = index_copy::copies(&index, Some(&meta));
    std::fs::write(&copies[0], [9u8; 3000]).unwrap();
    list(&copies[2], Some("ada/New"), 20);
    std::thread::sleep(Duration::from_millis(20));
    list(&copies[1], Some("ada/Old"), 10);
    std::fs::write(&index, [5u8; 3000]).unwrap();
    let (ix, opened) = Index::open_or_rebuild(&index, &copies).unwrap();
    assert_eq!(opened.restored.map(|r| r.0).as_ref(), Some(&copies[2]));
    assert_eq!(ix.enabled().unwrap(), ["ada/New"]);
}

/// Lists from before the mark: the first copy is the newer one, also when copying the folder gave
/// the second a later file time.
#[test]
fn a_repair_takes_the_first_of_two_copies_without_a_mark() {
    let (index, meta) = dirs("ixs-repair-equal");
    let copies = index_copy::copies(&index, Some(&meta));
    list(&copies[0], Some("ada/New"), 0);
    list(&copies[1], Some("ada/Old"), 0);
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    File::options().write(true).open(&copies[0]).unwrap().set_modified(hour_ago).unwrap();
    std::fs::write(&index, [5u8; 3000]).unwrap();
    let (ix, opened) = Index::open_or_rebuild(&index, &copies).unwrap();
    assert_eq!(opened.restored.map(|r| r.0).as_ref(), Some(&copies[0]));
    assert_eq!(ix.enabled().unwrap(), ["ada/New"]);
}

/// The newer copy opens, but its full check can't be done, and it isn't damaged: Photos doesn't go
/// on with the older list.
#[test]
fn a_newer_copy_that_cannot_be_checked_stops_photos() {
    let (index, meta) = dirs("ixs-unchecked");
    let [one, _] = index_copy::local_copies(&index);
    list(&index, Some("ada/Old"), 5);
    list(&one, Some("ada/New"), 10);
    // An order of letters SQLite doesn't know: only the full check needs it.
    let c = open(&one).unwrap();
    c.execute_batch(
        "CREATE TABLE t(v TEXT); CREATE INDEX t_v ON t(v COLLATE NOCASE); INSERT INTO t VALUES('a');
         PRAGMA writable_schema = ON; UPDATE sqlite_master SET sql = replace(sql, 'NOCASE', 'UNKNOWN') WHERE name = 't_v';",
    )
    .unwrap();
    drop(c);
    assert!(matches!(look(&one), Found::List(_)), "control: it opens");
    assert!(matches!(index_copy::checked(&one), Err((_, false))), "control: not damaged, not checked: {:?}", index_copy::checked(&one));
    let was = files(&index, &meta);
    let said = ready(&index, &meta).expect_err("the older list isn't used");
    assert!(said.contains(&one.display().to_string()) && said.contains("goes on with the list that is in place"), "{said}");
    assert!(files(&index, &meta) == was, "every file is as it was");
    std::fs::rename(&one, meta.join("moved away")).unwrap();
    assert!(ready(&index, &meta).unwrap().is_none());
    assert_eq!(folders(&index), ["ada/Old"]);
}

/// Photos on for a folder only because it was shared: nobody chose anything in that list.
#[test]
fn a_switch_made_by_a_share_is_nobodys_choice() {
    let (index, meta) = dirs("ixs-share");
    let ix = Index::open(&index).unwrap();
    ix.enable("ada/Shared", index::SHARE_ON).unwrap();
    ix.mark_used(true).unwrap();
    assert!(!ix.may_replace_copies().unwrap(), "it never replaces a good copy");
    drop(ix);
    list(&meta.join(index_copy::META_COPY), Some("ada/Chosen"), 10);
    ready(&index, &meta).unwrap().expect("the copy with choices is taken");
    assert_eq!(folders(&index), ["ada/Chosen"]);
    // Somebody switches the shared folder on: now it counts, also after it is off again.
    let (index, _) = dirs("ixs-share-real");
    let ix = Index::open(&index).unwrap();
    ix.enable("ada/Shared", index::SHARE_ON).unwrap();
    ix.enable("ada/Shared", "ada").unwrap();
    assert!(ix.may_replace_copies().unwrap());
    ix.disable("ada/Shared").unwrap();
    assert!(ix.may_replace_copies().unwrap());
}
