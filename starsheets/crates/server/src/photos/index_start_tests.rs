//! Card 702, part 5: Photos starts where its list (`index.sqlite`) is missing or isn't the one used
//! last: after a cache folder was added, taken away or added again, after a restore from Starbase's
//! backup, and with a copy of the data folder only. Nothing people chose may go lost while a good
//! copy of the list exists, and nothing older than a choice may bring back what was taken away.

use super::decisions_move_tests::{Lib, library, sql};
use super::http::{get, send};
use super::people_merge_tests::post;
use super::*;
use crate::photos::decisions_sync::{SyncState, Synced};
use crate::photos::index_copy::{META_COPY, local_copies};
use crate::{Shared, auth};
use std::collections::BTreeMap;

pub(super) type Ph = Arc<super::Photos>;

pub(super) fn config(cache: Option<PathBuf>) -> Config {
    Config { workers: 1, child_memory: decode::CHILD_MEMORY, rescan: None, cache, cache_cap: 1 << 30, watch: false }
}

pub(super) fn store(root: &Path) -> Store {
    Store { root: root.to_path_buf(), keep: 3, spaces: true }
}

/// Everything in `from`, with its times, as `cp -a` and a restore leave it. The servers of these
/// tests aren't stopped first: their files are as after a power cut.
pub(super) fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    // Again when a file went away under it: these servers still put their last ones in place.
    let copy = || std::process::Command::new("cp").arg("-a").arg(from.join(".")).arg(to).status().unwrap().success();
    assert!((0..20).any(|_| copy() || {
        std::thread::sleep(Duration::from_millis(100));
        false
    }));
}

/// The data folder as Starbase's own backup brings it back: without Photos' cache.
pub(super) fn as_restored(from: &Path, what: &str) -> PathBuf {
    let to = tmp(what);
    copy_tree(from, &to);
    let _ = std::fs::remove_dir_all(to.join(".starsheets/photos-cache"));
    to
}

/// Everything the real server's first minute does with the choices.
pub(super) fn first_minute(ph: &Ph) {
    let mut st = SyncState::default();
    for _ in 0..2 {
        let said = ph.decisions_sync(&mut st);
        assert!(matches!(said, Synced::Sent { .. } | Synced::Moved(_)), "{said:?}");
    }
}

/// A server in use: names, a cover, "Not duplicates", an AI tag taken off, the switches, an album
/// and a locked picture. Its list was copied as every night does it.
pub(super) async fn in_use(what: &str) -> Lib {
    let l = library(what, false).await;
    sql(
        &l.ph,
        "INSERT INTO ai_tags_removed(thumb, word) VALUES('h1', 'beach');
         INSERT OR REPLACE INTO settings(k, v) VALUES('faces', 'on'), ('ai_tags', 'on'), ('ai_tags_model', 'made-up');",
    );
    let r = post(&l.app, "/api/photos/albums", "ada", json!({"name": "Summer", "files": [id(&l.app.store, "ada/Pics/0.jpg")]})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let r = post(&l.app, "/api/photos/locked/add", "ada", json!({"files": [id(&l.app.store, "ada/Pics/2.jpg")]})).await;
    assert_eq!(r.json["changed"], 1, "{}", r.json);
    first_minute(&l.ph);
    l.ph.copy_index().unwrap();
    l
}

fn id(s: &Store, path: &str) -> String {
    s.synced_index().unwrap().into_iter().find(|(_, p)| p == path).unwrap_or_else(|| panic!("no {path}")).0
}

/// What people chose, by kind.
fn chosen(ph: &Ph) -> BTreeMap<&'static str, String> {
    let ask = |q: &str| -> String {
        ph.with_db(|ix| {
            let mut st = ix.conn().prepare(q).unwrap();
            let rows: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
            rows.join(", ")
        })
    };
    let meta = &ph.meta;
    let has = |name: &str| std::fs::read_to_string(meta.join(name)).unwrap_or_default();
    BTreeMap::from([
        ("folders Photos is on for", ask("SELECT path FROM folders ORDER BY path")),
        ("AI tags taken off", ask("SELECT thumb || ':' || word FROM ai_tags_removed ORDER BY 1")),
        ("People on or off", ask("SELECT v FROM settings WHERE k = 'faces'")),
        ("AI tags on or off", ask("SELECT v FROM settings WHERE k = 'ai_tags'")),
        ("model for AI tags", ask("SELECT v FROM settings WHERE k = 'ai_tags_model'")),
        ("people's names", ask("SELECT user || ':' || name FROM person_names ORDER BY 1")),
        ("covers", ask("SELECT k FROM settings WHERE k LIKE 'cover:%' ORDER BY 1")),
        ("faces put with a person", ask("SELECT CAST(COUNT(*) AS TEXT) FROM faces WHERE person IS NOT NULL")),
        ("Not duplicates, Keep all", ask("SELECT user || a || b FROM lookalike_dismissed ORDER BY 1")),
        ("merges to undo", ask("SELECT CAST(COUNT(*) AS TEXT) FROM merges")),
        ("choices in their own file", has("photos-decisions.jsonl").lines().count().to_string()),
        ("albums", has("albums-616461.json").contains("Summer").to_string()),
        ("Locked", has("locked.json").contains("ada").to_string()),
    ])
}

/// Says kept or lost for each kind, and fails when any is lost.
fn all_kept(case: &str, before: &BTreeMap<&'static str, String>, ph: &Ph) {
    // Not `first_minute`: with an empty list the choices' own file is not taken over at once.
    let mut st = SyncState::default();
    for _ in 0..2 {
        println!("TABLE | {case} | first rounds | {:?}", ph.decisions_sync(&mut st));
    }
    let now = chosen(ph);
    let mut lost = Vec::new();
    for (kind, was) in before {
        let same = now[kind] == *was;
        println!("TABLE | {case} | {kind} | {} | {was:?} -> {:?}", if same { "kept" } else { "LOST" }, now[kind]);
        if !same && *kind != "choices in their own file" {
            lost.push(*kind);
        }
    }
    assert!(lost.is_empty(), "{case}: lost {lost:?}");
}

pub(super) fn start_at(root: &Path, cache: Option<&Path>) -> Ph {
    super::Photos::start(&store(root), config(cache.map(Path::to_path_buf))).unwrap()
}

pub(super) fn enabled(ph: &Ph) -> Vec<String> {
    ph.with_db(|ix| ix.enabled()).unwrap()
}

/// A second folder switched on, and a tag taken off: something newer than the first list.
pub(super) fn goes_on(ph: &Ph) {
    std::fs::create_dir_all(ph.store.root.join("ada/Later")).unwrap();
    ph.enable("ada/Later", "ada").unwrap();
    sql(ph, "INSERT INTO ai_tags_removed(thumb, word) VALUES('h2', 'snow');");
}

#[tokio::test]
async fn a_cache_folder_added_later_keeps_everything_chosen() {
    let l = in_use("ixs-added").await;
    let before = chosen(&l.ph);
    let (data, cache) = (tmp("ixs-added-data"), tmp("ixs-added-cache"));
    copy_tree(&l.app.store.root, &data);
    let ph = start_at(&data, Some(&cache));
    all_kept("cache folder added", &before, &ph);
    assert!(cache.join("index.sqlite").is_file());
    assert!(data.join(".starsheets/photos-cache/index.sqlite").is_file(), "the old list is left where it is");
    ph.stop();
}

/// The server that used the added folder made choices there and copied its list at night. Then the
/// folder is taken away again: the list left in the data folder is an old one. Last, it comes back.
#[tokio::test]
async fn a_cache_folder_taken_away_and_added_again_never_brings_back_an_old_list() {
    let l = in_use("ixs-away").await;
    let (data, cache) = (tmp("ixs-away-data"), tmp("ixs-away-cache"));
    copy_tree(&l.app.store.root, &data);
    let ph = start_at(&data, Some(&cache));
    goes_on(&ph);
    first_minute(&ph);
    ph.copy_index().unwrap();
    let before = chosen(&ph);
    assert!(before["folders Photos is on for"].contains("ada/Later"), "control");
    ph.stop();

    let (away, old_cache) = (tmp("ixs-away-2"), tmp("ixs-away-2-cache"));
    copy_tree(&data, &away);
    copy_tree(&cache, &old_cache);
    let ph = start_at(&away, None);
    all_kept("cache folder taken away", &before, &ph);
    ph.disable("ada/Later").unwrap();
    ph.copy_index().unwrap();
    let before = chosen(&ph);
    ph.stop();

    let again = tmp("ixs-away-3");
    copy_tree(&away, &again);
    let ph = start_at(&again, Some(&old_cache));
    all_kept("the same cache folder added again", &before, &ph);
    assert!(!enabled(&ph).contains(&"ada/Later".to_string()), "a folder switched off since stays off");
    ph.stop();
}

#[tokio::test]
async fn a_restore_from_starbases_backup_keeps_everything_chosen() {
    let l = in_use("ixs-restore").await;
    let before = chosen(&l.ph);
    let data = as_restored(&l.app.store.root, "ixs-restore-data");
    let ph = start_at(&data, None);
    all_kept("restored from the backup", &before, &ph);
    ph.stop();
    let (data, cache) = (as_restored(&l.app.store.root, "ixs-restore-data2"), tmp("ixs-restore-cache"));
    let ph = start_at(&data, Some(&cache));
    all_kept("restored from the backup, with a cache folder", &before, &ph);
    ph.stop();
}

/// The server used a cache folder; only its data folder was copied to the new machine. An older
/// list is still in it, from before the cache folder.
#[tokio::test]
async fn a_copy_of_the_data_folder_only_keeps_everything_chosen() {
    let l = in_use("ixs-data").await;
    let (data, cache) = (tmp("ixs-data-1"), tmp("ixs-data-cache"));
    copy_tree(&l.app.store.root, &data);
    let ph = start_at(&data, Some(&cache));
    goes_on(&ph);
    first_minute(&ph);
    ph.copy_index().unwrap();
    let before = chosen(&ph);
    ph.stop();
    for (case, cache) in [("data folder only", None), ("data folder only, with a new cache folder", Some(tmp("ixs-data-cache2")))] {
        let new = tmp("ixs-data-2");
        copy_tree(&data, &new);
        let ph = start_at(&new, cache.as_deref());
        all_kept(case, &before, &ph);
        ph.stop();
    }
}

/// What the version before this one left: no mark of when a list was used, and an older schema.
#[tokio::test]
async fn a_copy_made_by_an_older_version_is_taken_and_upgraded() {
    let l = in_use("ixs-old").await;
    let before = chosen(&l.ph);
    let data = as_restored(&l.app.store.root, "ixs-old-data");
    let c = rusqlite::Connection::open(data.join(".starsheets").join(META_COPY)).unwrap();
    c.execute_batch("DELETE FROM settings WHERE k IN ('list_used', 'list_filled'); PRAGMA user_version = 17;").unwrap();
    drop(c);
    let cache = tmp("ixs-old-cache");
    let ph = start_at(&data, Some(&cache));
    all_kept("copy of an older version", &before, &ph);
    let v: i32 = ph.with_db(|ix| ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0))).unwrap();
    assert_eq!(v, index::SCHEMA);
    assert!(cache.join("index.pre-schema18.sqlite").is_file(), "upgraded the usual way, with its own copy first");
    ph.stop();
}

/// The copies are there and can't be used: Photos says so to the owner, doesn't start with an empty
/// list, and changes none of them.
#[tokio::test]
async fn copies_that_cannot_be_used_stop_photos_and_stay_as_they_are() {
    let l = in_use("ixs-bad").await;
    let data = as_restored(&l.app.store.root, "ixs-bad-data");
    let copy = data.join(".starsheets").join(META_COPY);
    // Its first bytes are still right, the rest is not.
    let mut damaged = std::fs::read(&copy).unwrap();
    damaged[100..].fill(7);
    std::fs::write(&copy, &damaged).unwrap();
    let app: Shared = Arc::new(crate::App::for_test(store(&data)).build());
    for _ in 0..2 {
        let boss = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        assert_eq!(boss.status, 503, "{}", boss.json);
        let said = boss.json["error"].as_str().unwrap_or_default().to_string();
        assert!(said.contains(META_COPY) && said.contains("start Starbase again"), "{said}");
        let ada = get(&app, "/api/photos?folder=ada/Pics", Some("ada"), &[]).await;
        assert_eq!(ada.status, 503, "{}", ada.json);
        assert!(!ada.json.to_string().contains(META_COPY), "not for others: {}", ada.json);
    }
    assert!(!data.join(".starsheets/photos-cache/index.sqlite").exists(), "no empty list is made");
    assert!(std::fs::read(&copy).unwrap() == damaged, "the copy is as it was");
    assert_eq!(get(&app, "/api/files", Some("ada"), &[]).await.status, 200, "the rest works");
}

/// A copy that can't even be looked at (here a link that leads nowhere; a disk error is the same).
#[test]
fn a_damaged_list_whose_copy_cannot_be_read_is_left_alone() {
    let d = tmp("ixs-unread");
    let (index, meta) = (d.join("index.sqlite"), d.join("meta"));
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(&index, [5u8; 3000]).unwrap();
    std::os::unix::fs::symlink(META_COPY, meta.join(META_COPY)).unwrap();
    assert!(Index::open_or_rebuild(&index, &index_copy::copies(&index, Some(&meta))).is_err(), "no new list");
    assert_eq!(std::fs::read(&index).unwrap(), [5u8; 3000], "the damaged list is where it was");
}

/// The newest copy is damaged, an older one is good: that one is taken, and the damaged one is kept
/// for somebody to look at instead of being written over by the next night's copy.
#[tokio::test]
async fn an_older_good_copy_is_taken_when_the_newest_is_damaged() {
    let l = in_use("ixs-second").await;
    let before = chosen(&l.ph);
    l.ph.copy_index().unwrap();
    let old = local_copies(&l.ph.cache_dir().join("index.sqlite"))[1].clone();
    // Nothing of it can be read, or one page is bad that only the check meets.
    // Or its header is bad where the version is: that is no newer Starbase.
    for bad in ["whole", "page", "header", "version"] {
        let data = as_restored(&l.app.store.root, &format!("ixs-second-data-{bad}"));
        let cache = tmp(&format!("ixs-second-cache-{bad}"));
        std::fs::copy(&old, local_copies(&cache.join("index.sqlite"))[1].clone()).unwrap();
        let copy = data.join(".starsheets").join(META_COPY);
        let mut damaged = std::fs::read(&copy).unwrap();
        if bad == "whole" {
            damaged = vec![9u8; 4000];
        } else if bad == "header" {
            damaged[16..100].fill(7);
        } else if bad == "version" {
            damaged[60..64].fill(7);
        } else {
            let c = rusqlite::Connection::open(&copy).unwrap();
            let n = |q: &str| c.query_row(q, [], |r| r.get::<_, i64>(0)).unwrap() as usize;
            let (size, page) = (n("PRAGMA page_size"), n("SELECT rootpage FROM sqlite_master WHERE name = 'photos_hash'"));
            damaged[(page - 1) * size..page * size].fill(9);
        }
        std::fs::write(&copy, &damaged).unwrap();
        let ph = start_at(&data, Some(&cache));
        all_kept("newest copy damaged", &before, &ph);
        ph.copy_index().unwrap();
        let kept = std::fs::read_dir(data.join(".starsheets")).unwrap().any(|e| std::fs::read(e.unwrap().path()).is_ok_and(|b| b == damaged));
        assert!(kept, "the damaged copy is still there");
        ph.stop();
    }
}

/// Photos runs with a list nothing was ever switched on in, and the owner puts the good copy back
/// from a backup meanwhile: the empty list never goes over it. Somebody who switched everything off
/// has an empty list too, and that one is the good one.
#[tokio::test]
async fn an_empty_list_never_replaces_a_good_copy_but_switching_all_off_counts() {
    let l = in_use("ixs-empty").await;
    let good = l.app.store.meta().join(META_COPY);
    let data = tmp("ixs-empty-data");
    auth::add(&store(&data), "ada", "Ada", "adapassword").unwrap();
    let ph = start_at(&data, None);
    assert!(enabled(&ph).is_empty(), "control: a new start");
    let copy = data.join(".starsheets").join(META_COPY);
    std::fs::copy(&good, &copy).unwrap();
    let was = std::fs::read(&copy).unwrap();
    let _ = ph.copy_index();
    assert!(std::fs::read(&copy).unwrap() == was, "the good copy is as it was");
    ph.stop();

    let off = as_restored(&l.app.store.root, "ixs-empty-off");
    let ph = start_at(&off, None);
    for f in enabled(&ph) {
        ph.disable(&f).unwrap();
    }
    sql(&ph, "DELETE FROM people; DELETE FROM person_names; DELETE FROM ai_tags_removed; DELETE FROM merges; DELETE FROM faces;");
    ph.copy_index().unwrap();
    ph.stop();
    let (new, cache) = (tmp("ixs-empty-off2"), tmp("ixs-empty-off2-cache"));
    copy_tree(&off, &new);
    // An older list with folders on lies beside the new place: it isn't the last one used.
    std::fs::copy(&good, local_copies(&cache.join("index.sqlite"))[0].clone()).unwrap();
    let ph = start_at(&new, Some(&cache));
    assert_eq!(enabled(&ph), Vec::<String>::new(), "what was switched off stays off");
    ph.stop();
}

/// The copy knows pictures that were deleted, locked or no longer shared since: from the first
/// answer on, the files and rights of today decide.
#[tokio::test]
async fn what_the_copy_has_too_much_is_shown_to_nobody() {
    let l = in_use("ixs-privacy").await;
    let s = &l.app.store;
    let (gone, locked, plain) = (id(s, "ada/Pics/0.jpg"), id(s, "ada/Pics/2.jpg"), id(s, "ada/Pics/1.jpg"));
    let folder = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ada/Pics").unwrap().0;
    let share = |people: Vec<(String, crate::sharing::Role)>| {
        crate::sharing::set(s, crate::sharing::Item::Folder(&folder), &crate::sharing::Share { people, ..Default::default() }).unwrap();
    };
    share(vec![("bob".into(), crate::sharing::Role::View)]);
    l.ph.copy_index().unwrap();
    let bob = get(&l.app, &format!("/api/photos/thumb/{plain}/256"), Some("bob"), &[]).await;
    assert_eq!(bob.status, 200, "control: shared with Bob when the copy was made");
    share(Vec::new());
    let data = as_restored(&s.root, "ixs-privacy-data");
    std::fs::remove_file(data.join("ada/Pics/0.jpg")).unwrap();
    let app: Shared = Arc::new(crate::App::for_test(store(&data)).build());
    let see = async |who: &str, id: &str| get(&app, &format!("/api/photos/thumb/{id}/256"), Some(who), &[]).await.status;
    let ph = service(&app.store).unwrap();
    assert!(enabled(&ph).contains(&"ada/Pics".to_string()), "control: the copy was taken");
    assert_ne!(see("ada", &gone).await, 200, "a deleted picture");
    assert_ne!(see("ada", &locked).await, 200, "a locked picture, for its owner without Locked open");
    for p in [&gone, &locked, &plain] {
        assert_ne!(see("bob", p).await, 200, "Bob, nothing shared with him any more");
    }
    for who in ["ada", "bob"] {
        let all = get(&app, "/api/photos?all=1", Some(who), &[]).await.json.to_string();
        assert!(!all.contains(&locked) && !all.contains(&gone), "{who}: {all}");
        assert_eq!(all.contains(&plain), who == "ada", "{who}: {all}");
    }
    assert!(send(&app, "GET", "/api/photos/people", Some("ada"), &[], "").await.status == 200);
}

/// "Delete all face data… Everyone" came after the copy: faces and names don't come back with it,
/// and People stays off.
#[tokio::test]
async fn face_data_deleted_since_the_copy_does_not_come_back() {
    let l = in_use("ixs-faces").await;
    let r = post(&l.app, "/api/photos/faces/delete", "boss", json!({"everyone": true})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    first_minute(&l.ph);
    let data = as_restored(&l.app.store.root, "ixs-faces-data");
    let ph = start_at(&data, None);
    let n = |q: &str| ph.with_db(|ix| ix.conn().query_row(q, [], |r| r.get::<_, i64>(0))).unwrap();
    assert!(!enabled(&ph).is_empty(), "control: the copy was taken");
    assert_eq!(n("SELECT COUNT(*) FROM faces"), 0, "no faces, from the first moment");
    assert_eq!(n("SELECT COUNT(*) FROM person_names"), 0);
    assert_eq!(n("SELECT COUNT(*) FROM settings WHERE k = 'faces' AND v = 'on'"), 0, "People stays off");
    first_minute(&ph);
    assert_eq!(n("SELECT COUNT(*) FROM person_names"), 0);
    ph.stop();
}

/// A journal without its list (`index.sqlite-wal` alone) belongs to a list that is gone: it is never
/// mixed into the copy.
#[tokio::test]
async fn a_journal_left_alone_is_not_mixed_into_the_copy() {
    let l = in_use("ixs-wal").await;
    let before = chosen(&l.ph);
    let (data, cache) = (as_restored(&l.app.store.root, "ixs-wal-data"), tmp("ixs-wal-cache"));
    // A real journal of a real list: its rows would show.
    let other = tmp("ixs-wal-other").join("index.sqlite");
    let c = rusqlite::Connection::open(&other).unwrap();
    c.execute_batch("PRAGMA locking_mode = EXCLUSIVE; PRAGMA journal_mode = WAL; CREATE TABLE stranger(a); INSERT INTO stranger VALUES(1);").unwrap();
    std::fs::copy(other.with_file_name("index.sqlite-wal"), cache.join("index.sqlite-wal")).unwrap();
    drop(c);
    let ph = start_at(&data, Some(&cache));
    all_kept("a journal without its list", &before, &ph);
    let n: i64 = ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'stranger'", [], |r| r.get(0))).unwrap();
    assert_eq!(n, 0);
    ph.stop();
}

#[test]
fn with_nothing_to_take_photos_starts_new_as_before() {
    let (data, cache) = (tmp("ixs-new"), tmp("ixs-new-cache"));
    // A start that was cut off left a file with nothing in it.
    std::fs::write(cache.join("index.sqlite"), b"").unwrap();
    let ph = start_at(&data, Some(&cache));
    assert!(enabled(&ph).is_empty() && ph.repair_note().is_none());
    ph.stop();
}

/// A list of several GB takes minutes: the server starts meanwhile, Photos tells everybody what it
/// is doing, and it works when the list is there.
#[tokio::test]
async fn a_large_list_is_got_ready_while_the_server_answers() {
    let l = in_use("ixs-large").await;
    let data = as_restored(&l.app.store.root, "ixs-large-data");
    let hold = Arc::new(tokio::sync::Mutex::new(()));
    index_start::tests::HELD.lock().unwrap().insert(store(&data).meta(), hold.clone());
    let held = hold.lock().await;
    let app: Shared = Arc::new(crate::App::for_test(store(&data)).build());
    assert!(service(&app.store).is_none(), "the start doesn't wait for it");
    for who in ["ada", "boss"] {
        let r = get(&app, "/api/photos?folder=ada/Pics", Some(who), &[]).await;
        assert_eq!(r.status, 503, "{}", r.json);
        assert!(r.json["error"].as_str().unwrap().contains("getting its list of pictures ready"), "{who}: {}", r.json);
    }
    assert_eq!(get(&app, "/api/files", Some("ada"), &[]).await.status, 200, "the rest works");
    drop(held);
    let ph = loop {
        match service(&app.store) {
            Some(p) => break p,
            None => tokio::time::sleep(Duration::from_millis(10)).await,
        }
    };
    assert!(enabled(&ph).contains(&"ada/Pics".to_string()));
    assert_eq!(get(&app, "/api/photos?folder=ada/Pics", Some("ada"), &[]).await.status, 200);
}

/// An empty new server started twice counts no more than one started once: the good copy that is
/// put back is taken, and the next copy still has the folders.
#[tokio::test]
async fn an_empty_list_started_twice_still_gives_way() {
    let l = in_use("ixs-twice").await;
    for starts in [1, 2] {
        let (data, mut cache) = (tmp("ixs-twice-data"), tmp("ixs-twice-cache"));
        for _ in 0..starts {
            // A copy each time: the process ended and let its list go.
            start_at(&data, Some(&cache)).stop();
            let next = tmp("ixs-twice-next");
            copy_tree(&cache, &next);
            cache = next;
        }
        let back = as_restored(&l.app.store.root, "ixs-twice-back");
        let ph = start_at(&back, Some(&cache));
        assert!(enabled(&ph).contains(&"ada/Pics".to_string()), "after {starts}: {:?}", enabled(&ph));
        ph.copy_index().unwrap();
        ph.stop();
        let c = rusqlite::Connection::open(back.join(".starsheets").join(META_COPY)).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM folders", [], |r| r.get(0)).unwrap();
        assert!(n >= 2, "after {starts}: the next copy has {n} folders");
    }
}

/// The newer copy can't be put in place: Photos doesn't go on with the older list (its next copy
/// would go over the newer one), and no copy gets another name.
#[tokio::test]
async fn a_newer_copy_that_cannot_be_put_in_place_stops_photos() {
    let l = in_use("ixs-noroom").await;
    let (data, cache) = (tmp("ixs-noroom-data"), tmp("ixs-noroom-cache"));
    copy_tree(&l.app.store.root, &data);
    let ph = start_at(&data, Some(&cache));
    goes_on(&ph);
    ph.copy_index().unwrap();
    ph.stop();
    let away = tmp("ixs-noroom-away");
    copy_tree(&data, &away);
    let inside = away.join(".starsheets/photos-cache");
    std::fs::create_dir_all(inside.join("index.sqlite.moved/x")).unwrap();
    let copy = away.join(".starsheets").join(META_COPY);
    let was = (std::fs::read(&copy).unwrap(), std::fs::read(inside.join("index.sqlite")).unwrap());
    let e = super::Photos::start(&store(&away), config(None)).err().expect("not with the older list");
    assert!(e.contains(META_COPY) && e.contains("Nothing was changed"), "{e}");
    assert!((std::fs::read(&copy).unwrap(), std::fs::read(inside.join("index.sqlite")).unwrap()) == was, "both are as they were");
}

/// A copy that can't be read just now (a disk that answers badly; here a link that leads nowhere)
/// may be a good one: it keeps its name, whether a list is in place or an older copy is there.
#[tokio::test]
async fn a_passing_read_error_never_sets_a_copy_aside() {
    let l = in_use("ixs-passing").await;
    for live in [true, false] {
        let data = tmp("ixs-passing-data");
        copy_tree(&l.app.store.root, &data);
        let (cache, copy) = (data.join(".starsheets/photos-cache"), data.join(".starsheets").join(META_COPY));
        std::fs::remove_file(&copy).unwrap();
        std::os::unix::fs::symlink(META_COPY, &copy).unwrap();
        if !live {
            std::fs::remove_file(cache.join("index.sqlite")).unwrap();
        }
        let got = super::Photos::start(&store(&data), config(None));
        assert!(copy.symlink_metadata().is_ok(), "live {live}: it has its name");
        match got {
            Ok(ph) => {
                assert!(live, "an older copy would be used, and then written over the one that can't be read");
                ph.stop();
            }
            Err(e) => assert!(!live && e.contains(META_COPY), "live {live}: {e}"),
        }
    }
}
