//! Card 331 B14: the activity log is replaced whole; a failed write leaves the old log intact.

use super::activity;
use super::store::{Store, random_hex};
use std::fs;
use std::io;

fn store() -> (std::path::PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("starsheets-activity-{}", random_hex(6)));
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
