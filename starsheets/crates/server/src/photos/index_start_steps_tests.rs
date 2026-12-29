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

/// No room for the newest copy: Photos says so, and doesn't take an older one instead.
#[test]
fn a_copy_that_cannot_be_written_is_not_replaced_by_an_older_one() {
    let (index, meta) = dirs("ixs-room");
    list(&meta.join(index_copy::META_COPY), Some("ada/New"), 20);
    list(&meta.join("photos-cache/index.sqlite"), Some("ada/Old"), 10);
    // A folder where the new file must go: it can't be written there.
    std::fs::create_dir(index_copy::tmp_of(&index)).unwrap();
    let said = ready(&index, &meta).unwrap_err();
    assert!(said.contains(index_copy::META_COPY) && said.contains("Nothing was changed"), "{said}");
    assert!(!index.exists());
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
