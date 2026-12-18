//! Card 377: `r1012_search_keeps_timeline_order` failed now and then with `NotFound` from
//! `Store::synced_index`. Every write of the id list goes through ONE temp (`index.json.tmp`) and
//! is made under the store lock (`store::LOCK`); the library's background walk writes it under that
//! lock. A test that called `synced_index` without the lock while the walk ran could have the walk
//! rename the temp away between its own write and its own rename. `synced` is the one way a test
//! with a running watcher syncs the ids: with the lock, as every server request does.

use super::*;
use std::collections::BTreeMap;

/// `Store::synced_index` the way the server calls it: under the store lock.
pub(super) fn synced(s: &Store) -> BTreeMap<String, String> {
    let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    s.synced_index().unwrap()
}

/// Two writers of one id list (the walk's stand-in and the test), each adding a file and syncing
/// 150 times: none may fail. Without the lock around `synced_index` the two share the temp file
/// and one gets `NotFound` (seen at about 1 run in 3 on a loaded box).
#[test]
fn two_syncs_of_one_id_list_never_lose_the_temp_file() {
    let root = tmp("r377-tmp-race");
    let s = Store { root: root.clone(), keep: 3, spaces: false };
    let walk = {
        let s = Store { root: root.clone(), keep: 3, spaces: false };
        std::thread::spawn(move || {
            for i in 0..150 {
                std::fs::write(s.full(&format!("walk{i}.txt")), b"w").unwrap();
                synced(&s);
            }
        })
    };
    for i in 0..150 {
        std::fs::write(s.full(&format!("test{i}.txt")), b"t").unwrap();
        synced(&s);
    }
    walk.join().unwrap();
    assert_eq!(synced(&s).len(), 300);
    let _ = std::fs::remove_dir_all(&root);
}
