//! Card 419: what a stop does with open spreadsheets. The real program with SIGTERM and a real
//! connection is tests/stop_saves.rs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use starsheets_sync::ToServer;

use super::super::COPY_FAILS;
use super::super::tests::{Tab, edit, holds, join_as, leave, next, ods_file, take_applied};
use super::*;
use crate::App;
use crate::store::Store;

const LONG: Duration = Duration::from_secs(60);

/// A server with these files, on a store lock of its own (tests hold it).
fn app(files: &[&str]) -> (Shared, Vec<String>, PathBuf) {
    let dir = crate::testapp::temp_folder("starsheets-stop");
    for f in files {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), "a,b\n1,2\n").unwrap();
    }
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let index = store.synced_index().unwrap();
    let ids = files.iter().map(|f| index.iter().find(|(_, p)| p.as_str() == *f).unwrap().0.clone()).collect();
    let lock: &'static crate::lockstat::TimedMutex = Box::leak(Box::new(crate::lockstat::TimedMutex::new()));
    let app = Arc::new(App::for_test(store).base(dir.clone()).location(String::new()).auth(false).lock(lock).build());
    (app, ids, dir)
}

fn open(app: &Shared, file: &str, name: &str) -> Tab {
    join_as(app, file, name, name, None, true)
}

/// Types into a cell and waits until the server has taken it.
fn typed(app: &Shared, file: &str, t: &mut Tab, cell: &str, text: &str) {
    edit(app, file, t, "cell.set", json!({"cell": cell, "input": text}));
    take_applied(t);
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn copies(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains("Starbase Sheets copy")).collect()
}

/// Everything still on its way to the tab; its connection must have been let go.
fn rest(t: &mut Tab) -> Vec<ToClient> {
    let mut all = Vec::new();
    loop {
        match t.rx.try_recv() {
            Ok(m) => all.push(serde_json::from_str(&m).unwrap()),
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => return all,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn told(all: &[ToClient], what: &str) -> bool {
    all.iter().any(|m| matches!(m, ToClient::Message { text } if text.contains(what)))
}

/// No version can be kept, so no save goes through (a full or failing disk).
fn break_saving(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join(".starsheets/versions"));
    std::fs::create_dir_all(dir.join(".starsheets")).unwrap();
    std::fs::write(dir.join(".starsheets/versions"), "in the way").unwrap();
}

#[test]
fn stop_saves_every_open_file_with_changes_and_only_those() {
    // More files than are saved at once, and one nobody changed.
    let names: Vec<String> = (0..AT_ONCE * 2 + 1).map(|i| format!("f{i}.csv")).collect();
    let mut all: Vec<&str> = names.iter().map(String::as_str).collect();
    all.push("quiet.csv");
    let (app, ids, dir) = app(&all);
    let before = std::fs::metadata(dir.join("quiet.csv")).unwrap().modified().unwrap();
    let mut tabs: Vec<Tab> = ids.iter().map(|id| open(&app, id, "a")).collect();
    for i in 0..names.len() {
        typed(&app, &ids[i], &mut tabs[i], "C1", &format!("typed{i}"));
    }
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { clean: 1, saved: names.len(), ..Stopped::default() });
    for (i, name) in names.iter().enumerate() {
        assert!(read(&dir, name).contains(&format!("typed{i}")), "{name}");
    }
    assert_eq!(std::fs::metadata(dir.join("quiet.csv")).unwrap().modified().unwrap(), before, "not written");
    let kept: Vec<String> = std::fs::read_dir(dir.join(".starsheets/versions").join(ids.last().unwrap()))
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    assert_eq!(kept, ["live.json"], "no new version, only the note of the revision it was opened at");
    for t in &mut tabs {
        rest(t);
    }
}

#[test]
fn stop_waits_for_a_running_save_and_saves_what_came_after_it() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "first");
    let held = app.lock.lock().unwrap();
    // The last one leaving saves at once: that save now waits for the lock.
    leave(&app, &ids[0], "a");
    let mut b = open(&app, &ids[0], "b");
    typed(&app, &ids[0], &mut b, "C2", "second");
    let stopping = {
        let app = app.clone();
        std::thread::spawn(move || app.rooms.stop(&app, LONG))
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(!stopping.is_finished(), "it waits for the save");
    drop(held);
    assert_eq!(stopping.join().unwrap(), Stopped { saved: 1, ..Stopped::default() });
    let file = read(&dir, "t.csv");
    assert!(file.contains("first") && file.contains("second"), "{file}");
}

#[test]
fn a_save_that_failed_a_moment_ago_is_tried_again_at_the_stop() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    break_saving(&dir);
    typed(&app, &ids[0], &mut a, "C1", "kept");
    // Saved after the quiet time, which fails and is said.
    while !matches!(super::super::tests::next(&mut a), ToClient::NotSaved { .. }) {}
    std::fs::remove_file(dir.join(".starsheets/versions")).unwrap();
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { saved: 1, ..Stopped::default() });
    assert!(read(&dir, "t.csv").contains("kept"));
    assert!(copies(&dir).is_empty());
}

#[test]
fn a_file_that_cannot_be_saved_at_the_stop_is_kept_as_a_copy() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    break_saving(&dir);
    typed(&app, &ids[0], &mut a, "C1", "kept");
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { copied: 1, ..Stopped::default() });
    assert_eq!(copies(&dir).len(), 1);
    assert!(std::fs::metadata(&copies(&dir)[0]).unwrap().len() > 0);
    assert!(told(&rest(&mut a), "are kept in"));
}

/// Card 667: a .csv with a second sheet is not saved at the stop either: all sheets go into one copy.
#[test]
fn a_csv_with_two_sheets_is_kept_as_one_copy_at_the_stop() {
    let (app, ids, dir) = app(&["t.csv"]);
    let was = read(&dir, "t.csv");
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "first");
    edit(&app, &ids[0], &mut a, "home.insertSheet", json!({"name": "Two"}));
    take_applied(&mut a);
    typed(&app, &ids[0], &mut a, "A1", "second");
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { copied: 1, ..Stopped::default() });
    assert_eq!(read(&dir, "t.csv"), was);
    let copies = copies(&dir);
    assert_eq!(copies.len(), 1, "{copies:?}");
    let name = copies[0].file_name().unwrap().to_string_lossy();
    let held = super::super::tests::one_sheet::sheets(&dir, &name);
    assert!(held.len() == 2 && held[0].1.contains("first") && held[1].1 == "second", "{held:?}");
    assert!(told(&rest(&mut a), "holds one sheet"));
}

/// Nobody can tell who may still have it open: what was taken before is still said to be kept.
#[test]
fn what_became_of_the_last_changes_is_said_although_rights_cannot_be_read() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    break_saving(&dir);
    typed(&app, &ids[0], &mut a, "C1", "kept");
    let shares = app.store.meta().join("sharing.json");
    crate::store::fail_read_anywhere(&shares, usize::MAX);
    app.rooms.recheck_access();
    app.rooms.live_workbook(&ids[0]).unwrap();
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { copied: 1, ..Stopped::default() });
    crate::store::end_fail_anywhere(&shares);
    assert!(told(&rest(&mut a), "are kept in"));
}

#[test]
fn changes_that_can_go_nowhere_are_said_to_be_lost() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    break_saving(&dir);
    COPY_FAILS.lock().unwrap().push(dir.clone());
    typed(&app, &ids[0], &mut a, "C1", "gone");
    let s = app.rooms.stop(&app, LONG);
    COPY_FAILS.lock().unwrap().retain(|d| d != &dir);
    assert_eq!(s, Stopped { lost: 1, ..Stopped::default() });
    let all = rest(&mut a);
    assert!(told(&all, "couldn't be saved. Please check"), "{all:?}");
    assert!(!all.iter().any(|m| matches!(m, ToClient::Saved { .. })), "never shown as saved");
}

/// Card 640: moved away by hand, for good, with changes not saved yet: they are kept where the file was. Also
/// when the page had been told before that the file is gone.
#[test]
fn changes_to_a_file_moved_away_by_hand_are_kept_at_the_stop() {
    for (name, seen) in [("t.csv", false), ("t.csv", true), ("t.ods", false), ("t.ods", true)] {
        let (app, ids, dir) = app(&["Old/keep.csv", "New/n.csv", "t.csv"]);
        let (from, to) = (format!("Old/{name}"), format!("New/{name}"));
        std::fs::write(dir.join(&from), if name.ends_with(".ods") { ods_file() } else { b"a,b\n1,2\n".to_vec() }).unwrap();
        let id = app.store.synced_index().unwrap().into_iter().find(|(_, p)| *p == from).unwrap().0;
        assert!(!ids.contains(&id));
        let mut a = open(&app, &id, "a");
        let before = std::fs::read(dir.join(&from)).unwrap();
        typed(&app, &id, &mut a, "C1", "kept");
        std::fs::rename(dir.join(&from), dir.join(&to)).unwrap();
        while seen && !matches!(next(&mut a), ToClient::Moved { binned: true, .. }) {}
        assert_eq!(app.rooms.stop(&app, LONG), Stopped { copied: 1, ..Stopped::default() }, "{name}, seen: {seen}");
        let kept = copies(&dir.join("Old"));
        assert_eq!(kept.len(), 1, "{name}");
        assert!(holds("copy.xlsx", &std::fs::read(&kept[0]).unwrap(), "kept"), "{name}: what was typed");
        assert_eq!(std::fs::read(dir.join(&to)).unwrap(), before, "{name}: the moved file stays as it is");
        assert!(!dir.join(&from).exists(), "{name}: nothing at its old place");
        assert!(told(&rest(&mut a), "in the same folder"));
    }
}

/// Its whole folder went and left the one above empty: that may be a network folder that dropped out, whose
/// ids are held for as long as it stays empty. So the copy goes above it.
#[test]
fn a_copy_at_the_stop_never_goes_into_a_folder_left_empty() {
    let (app, ids, dir) = app(&["Up/Old/t.csv", "keep.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "kept");
    std::fs::rename(dir.join("Up/Old"), dir.with_extension("away")).unwrap();
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { copied: 1, ..Stopped::default() });
    assert_eq!(copies(&dir).len(), 1);
    assert_eq!(std::fs::read_dir(dir.join("Up")).unwrap().count(), 0, "still empty");
    assert!(told(&rest(&mut a), "in a folder above it"));
    std::fs::rename(dir.with_extension("away"), dir.join("Up/Old")).unwrap();
    assert_eq!(app.store.synced_index().unwrap().get(&ids[0]).map(String::as_str), Some("Up/Old/t.csv"), "its id is back");
}

/// In the Bin: as before, no copy appears where somebody deleted the file.
#[test]
fn changes_to_a_file_in_the_bin_leave_no_copy_at_the_stop() {
    let (app, ids, dir) = app(&["t.csv", "keep.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "gone");
    {
        let _g = app.lock.lock().unwrap();
        crate::listcache::changed();
        app.store.route_said("DELETE", &["files".into(), ids[0].clone()], &Default::default(), None, b"").unwrap();
    }
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { lost: 1, ..Stopped::default() });
    assert!(copies(&dir).is_empty());
    assert!(told(&rest(&mut a), "couldn't be saved. Please check"));
}

/// Nor when it was seen in the Bin and has since been deleted for good.
#[test]
fn changes_to_a_file_deleted_for_good_leave_no_copy_at_the_stop() {
    let (app, ids, dir) = app(&["t.csv", "keep.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "gone");
    {
        let _g = app.lock.lock().unwrap();
        crate::listcache::changed();
        app.store.route_said("DELETE", &["files".into(), ids[0].clone()], &Default::default(), None, b"").unwrap();
    }
    while !matches!(next(&mut a), ToClient::Moved { binned: true, .. }) {}
    {
        let _g = app.lock.lock().unwrap();
        assert!(app.store.in_bin(&ids[0]));
        std::fs::write(dir.join(".starsheets/bin.json"), "{}").unwrap();
        assert!(!app.store.in_bin(&ids[0]), "nothing says any more that it was in the Bin");
    }
    assert_eq!(app.rooms.stop(&app, LONG), Stopped { lost: 1, ..Stopped::default() });
    assert!(copies(&dir).is_empty());
}

/// Changed in Excel in the last seconds: their version stays, ours goes into a copy, as ever.
#[test]
fn a_stop_never_writes_over_a_change_made_outside() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "ours");
    std::fs::write(dir.join("t.csv"), "theirs,and,longer\n").unwrap();
    app.rooms.stop(&app, LONG);
    assert!(read(&dir, "t.csv").contains("theirs"));
    assert_eq!(copies(&dir).len(), 1);
}

#[test]
fn nothing_is_taken_once_the_server_stops() {
    let (app, ids, dir) = app(&["t.csv", "other.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "before");
    let held = app.lock.lock().unwrap();
    let stopping = {
        let app = app.clone();
        std::thread::spawn(move || app.rooms.stop(&app, LONG))
    };
    while !app.rooms.ending.begun() {
        std::thread::sleep(Duration::from_millis(1));
    }
    edit(&app, &ids[0], &mut a, "cell.set", json!({"cell": "C2", "input": "after"}));
    assert!(app.rooms.add_sheets(&app, &ids[1], "x.csv".into(), b"1,2\n".to_vec(), String::new()).is_err(), "refused, not said to be done");
    drop(held);
    assert_eq!(stopping.join().unwrap(), Stopped { saved: 1, ..Stopped::default() });
    assert!(!rest(&mut a).iter().any(|m| matches!(m, ToClient::Applied { .. })), "no answer: the tab sends it again");
    let file = read(&dir, "t.csv");
    assert!(file.contains("before") && !file.contains("after"), "{file}");
    // Neither a tab coming back nor its goodbye opens the file again.
    leave(&app, &ids[0], "a");
    assert_eq!(app.rooms.open_count(), 1, "only the ended room is listed");
    assert_eq!(app.rooms.stop(&app, LONG), Stopped::default(), "a second stop does nothing");
}

/// Changes waiting in a room's queue when the stop comes are left unanswered, not half taken.
#[test]
fn a_queued_change_is_not_taken_by_an_ending_room() {
    let (app, ids, dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "before");
    let (tx, rx) = channel();
    assert!(app.rooms.ending.begun.set((tx, Instant::now() + LONG)).is_ok());
    let room = app.rooms.map.lock().unwrap().get(&ids[0]).unwrap().clone();
    let change = {
        a.session.execute("cell.set", json!({"cell": "C2", "input": "after"})).unwrap();
        let st = a.session.sync_log.take().unwrap().pop().unwrap();
        starsheets_sync::Change::State { patch: starsheets_sync::make_patch(&st.before, &st.after) }
    };
    let _ = room.send(RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 9, base: 1, made: Some(1), change } });
    assert!(matches!(rx.recv_timeout(LONG).unwrap().1, End::Saved));
    assert!(!rest(&mut a).iter().any(|m| matches!(m, ToClient::Applied { .. })));
    assert!(!read(&dir, "t.csv").contains("after"));
}

#[test]
fn a_hanging_disk_does_not_hold_the_stop_up() {
    let (app, ids, _dir) = app(&["t.csv"]);
    let mut a = open(&app, &ids[0], "a");
    typed(&app, &ids[0], &mut a, "C1", "x");
    let held = app.lock.lock().unwrap();
    let t = Instant::now();
    let s = app.rooms.stop(&app, Duration::from_millis(300));
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert_eq!(s.saved + s.copied + s.clean, 0, "{s:?}");
    assert_eq!(s.late + s.lost, 1, "said, not passed over: {s:?}");
    drop(held);
}

/// A room that never answers at all (stuck in the disk): the time given to `stop` ends the wait.
#[test]
fn a_room_that_never_answers_is_given_up_at_the_limit() {
    let (app, _, _dir) = app(&["t.csv"]);
    let (stuck, _never_read) = channel();
    app.rooms.map.lock().unwrap().insert("stuck".into(), stuck);
    let t = Instant::now();
    assert_eq!(app.rooms.stop(&app, Duration::from_millis(300)), Stopped { late: 1, ..Stopped::default() });
    assert!(t.elapsed() >= Duration::from_millis(300) && t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
}

/// A tab on a slow line gets 3 s for its last answers when the saving was quick, and less after a
/// slow one: the whole stop stays inside Docker's 10 s.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_tab_is_waited_for_but_never_past_the_whole_limit() {
    let (app, _, _dir) = app(&["t.csv"]);
    let slow = app.clone();
    let (ready, is_ready) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let _open = slow.rooms.ending.socket();
        let _ = ready.send(());
        tokio::time::sleep(Duration::from_secs(2)).await;
    });
    is_ready.await.unwrap();
    let (halt, _halted) = tokio::sync::oneshot::channel();
    serve_until(app.clone(), async { Ok(()) }, halt, async {}).await;
    assert_eq!(app.rooms.ending.sockets.load(Ordering::SeqCst), 0, "it got its 2 s");
    let t = Instant::now();
    assert_eq!(goodbyes_end(t, t), t + Duration::from_secs(3));
    assert_eq!(goodbyes_end(t, t + Duration::from_millis(6500)), t + Duration::from_millis(7500));
}

/// A download that never ends must not use up the time: the files are saved meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_never_ends_does_not_stop_the_saving() {
    let (app, ids, dir) = app(&["t.csv"]);
    let (app2, id) = (app.clone(), ids[0].clone());
    let _tab = tokio::task::spawn_blocking(move || {
        let mut a = open(&app2, &id, "a");
        typed(&app2, &id, &mut a, "C1", "kept");
        a
    })
    .await
    .unwrap();
    let (halt, mut halted) = tokio::sync::oneshot::channel();
    let ended = tokio::time::timeout(LONG, serve_until(app.clone(), std::future::pending(), halt, async {})).await;
    assert_eq!(ended.expect("it ends"), Stopped { saved: 1, ..Stopped::default() });
    assert!(halted.try_recv().is_ok(), "no new connections are taken");
    assert!(read(&dir, "t.csv").contains("kept"));
}
