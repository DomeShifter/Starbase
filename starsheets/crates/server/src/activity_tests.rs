//! Card 331 B14: the activity log is replaced whole; a failed write leaves the old log intact.
//! Card 518: so does a read that fails, and a damaged line stops nothing.

use super::activity;
use super::store::Store;
use std::fs;
use std::io;

use serde_json::json;

use crate::tests::{owned, post, send};

fn store() -> (std::path::PathBuf, Store) {
    let dir = crate::testapp::temp_folder("starsheets-activity");
    let root = dir.join("a");
    fs::create_dir_all(&root).unwrap();
    (dir, Store { root, keep: 3, spaces: true })
}

#[test]
fn a_failed_log_write_leaves_the_old_log_intact() {
    let (dir, store) = store();
    activity::note(&store, "f1", "ann", "created", "Trip");
    let before = fs::read_to_string(store.meta().join("activity").join("f1.jsonl")).unwrap();
    let fail = |_: &Store, _: &std::path::Path, _: &[u8]| -> io::Result<()> { Err(io::Error::other("disk full")) };
    activity::note_with(&store, "f1", "ann", "renamed", "Trip 2", &fail);
    let after = fs::read_to_string(store.meta().join("activity").join("f1.jsonl")).unwrap();
    assert_eq!(after, before, "a failed write must not change the log");
    // A good write after it still works, and leaves no temp files beside it.
    activity::note(&store, "f1", "ann", "renamed", "Trip 3");
    let list = activity::list(&store, "f1");
    assert_eq!(list["activity"].as_array().unwrap().len(), 2);
    let names: Vec<_> = fs::read_dir(store.meta().join("activity")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 1, "{names:?}");
    let _ = fs::remove_dir_all(dir);
}

/// The kinds in `file`'s activity, oldest first.
fn kinds(store: &Store, file: &str) -> Vec<String> {
    let all = activity::list(store, file);
    all["activity"].as_array().unwrap().iter().rev().map(|e| e["kind"].as_str().unwrap().to_string()).collect()
}

/// The storage is away for one read while a file is renamed: the rename goes on, and what the
/// activity said before is still there.
#[tokio::test]
async fn a_files_activity_stays_when_the_storage_is_away_for_a_moment() {
    let (app, ip, boss) = owned().await;
    let id = send(&app, &ip, "POST", "/api/files?name=Letter.docx", &boss, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"link": "view"})).await.status, 200);
    assert_eq!(kinds(&app.store, &id), ["created", "link"]);
    let log = app.store.meta().join("activity").join(format!("{id}.jsonl"));
    crate::store::fail_read_anywhere(&log, 0);
    let renamed = send(&app, &ip, "POST", &format!("/api/files/{id}/rename?name=Memo"), &boss, &[], vec![]).await;
    assert!(crate::store::end_fail_anywhere(&log), "the read came and failed");
    assert_eq!(renamed.status, 200, "the rename itself goes on: {:?}", renamed.json);
    assert_eq!(kinds(&app.store, &id), ["created", "link"], "the old lines stay");
    // Back again: the next thing is noted after them.
    assert_eq!(send(&app, &ip, "DELETE", &format!("/api/files/{id}"), &boss, &[], vec![]).await.status, 200);
    assert_eq!(kinds(&app.store, &id), ["created", "link", "trashed"]);
    let _ = fs::remove_dir_all(&app.store.root);
}

/// One bad byte in the middle and a last line that was cut off: the other lines are read, new ones
/// are added, and the damaged ones stay in the file as they are.
#[test]
fn a_damaged_line_stops_nothing_and_is_kept_as_it_is() {
    let (dir, store) = store();
    activity::note(&store, "f1", "ann", "created", "");
    let log = store.meta().join("activity").join("f1.jsonl");
    let mut bytes = fs::read(&log).unwrap();
    let bad: &[u8] = b"{\"at\":5,\"by\":\"ann\",\"kind\":\"mo\xffved\"}";
    let cut: &[u8] = b"{\"at\":7,\"by\":\"ann\",\"ki";
    bytes.extend_from_slice(bad);
    bytes.extend_from_slice(b"\n{\"at\":6,\"by\":\"ann\",\"kind\":\"shared\",\"detail\":\"\"}\n");
    bytes.extend_from_slice(cut);
    fs::write(&log, &bytes).unwrap();
    assert_eq!(kinds(&store, "f1"), ["created", "shared"]);
    activity::note(&store, "f1", "ann", "renamed", "Trip");
    activity::note(&store, "f1", "ann", "trashed", "");
    assert_eq!(kinds(&store, "f1"), ["created", "shared", "renamed", "trashed"]);
    let after = fs::read(&log).unwrap();
    let lines: Vec<&[u8]> = after.split(|b| *b == b'\n').collect();
    assert_eq!((lines[1], lines[3], lines.len()), (bad, cut, 7), "six lines, the damaged ones as they were");
    let _ = fs::remove_dir_all(dir);
}

/// The log is cut to its newest 300 lines, and never by more.
#[test]
fn the_activity_keeps_its_newest_300_lines() {
    let (dir, store) = store();
    let folder = store.meta().join("activity");
    fs::create_dir_all(&folder).unwrap();
    let text: String = (0..300).map(|i| format!("{}\n", json!({"at": i, "by": "ann", "kind": format!("k{i}"), "detail": ""}))).collect();
    fs::write(folder.join("f1.jsonl"), text).unwrap();
    activity::note(&store, "f1", "ann", "renamed", "");
    let all = kinds(&store, "f1");
    assert_eq!((all.len(), all[0].as_str(), all[298].as_str(), all[299].as_str()), (300, "k1", "k299", "renamed"));
    let _ = fs::remove_dir_all(dir);
}

/// People who do something to one file at the same moment: each is noted.
#[test]
fn two_at_once_are_both_noted() {
    let (dir, store) = store();
    let start = std::sync::Barrier::new(4);
    std::thread::scope(|s| {
        for who in ["ann", "bob", "cy", "dee"] {
            let (store, start) = (&store, &start);
            s.spawn(move || {
                start.wait();
                for i in 0..10 {
                    activity::note(store, "f1", who, "renamed", &i.to_string());
                }
            });
        }
    });
    assert_eq!(kinds(&store, "f1").len(), 40);
    let _ = fs::remove_dir_all(dir);
}

/// A log whose writing hangs holds up that file's next note, and no other file's.
#[test]
fn a_write_that_hangs_holds_up_its_own_file_only() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    let (dir, store) = store();
    let lock = |f: &str| activity::lock_of(&activity::path(&store, f));
    let other = (2..100).map(|i| format!("f{i}")).find(|f| lock(f) != lock("f1")).unwrap_or("f2".into());
    let ((inside, is_inside), (go, may_go)) = (channel(), channel::<()>());
    let ((said_other, other_done), (said_again, again_done)) = (channel(), channel());
    let (other_went_on, again_waited) = std::thread::scope(|s| {
        let store = &store;
        s.spawn(move || {
            let slow = move |st: &Store, p: &std::path::Path, b: &[u8]| {
                inside.send(()).unwrap();
                may_go.recv().unwrap();
                st.write_file(p, b)
            };
            activity::note_with(store, "f1", "ann", "created", "", &slow);
        });
        is_inside.recv().unwrap();
        let other = &other;
        s.spawn(move || {
            activity::note(store, other, "bob", "created", "");
            said_other.send(()).unwrap();
        });
        s.spawn(move || {
            activity::note(store, "f1", "bob", "renamed", "");
            said_again.send(()).unwrap();
        });
        let went_on = other_done.recv_timeout(Duration::from_secs(20)).is_ok();
        let waited = again_done.recv_timeout(Duration::from_millis(200)).is_err();
        go.send(()).unwrap();
        (went_on, waited)
    });
    assert!(other_went_on, "another file's note waited for it");
    assert!(again_waited, "the same file's note didn't wait");
    assert_eq!((kinds(&store, "f1"), kinds(&store, &other)), (vec!["created".into(), "renamed".into()], vec!["created".to_string()]));
    let _ = fs::remove_dir_all(dir);
}
