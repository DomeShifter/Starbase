//! Card 364 slice 3: `/api/files` on a big library. Kept answers past their few seconds go at
//! every put (not only at 256 entries); one store builds one whole-tree list at a time (the kept
//! list's turn is per person); a person's marks on rows give the very bytes they gave on values.

use super::tests::{ask, rig};
use super::*;
use crate::store;

fn unique(name: &str) -> String {
    format!("{name}-{}", store::random_hex(6))
}

#[test]
fn answers_past_their_few_seconds_go_at_every_put() {
    let (old, fresh, other) = (unique("old"), unique("fresh"), unique("other"));
    let g = start();
    {
        let mut c = CACHE.lock().unwrap();
        let long_ago = Instant::now().checked_sub(TTL + Duration::from_secs(1)).unwrap();
        c.insert(old.clone(), (g, long_ago, Bytes::from_static(b"[old]")));
        c.insert(fresh.clone(), (g, Instant::now(), Bytes::from_static(b"[fresh]")));
        assert!(c.len() < MAX_ENTRIES, "the 256-entry sweep must not be what drops it");
    }
    put(other.clone(), g, Bytes::from_static(b"[other]"));
    let c = CACHE.lock().unwrap();
    // Positive control: the same read sees an entry that is still within its few seconds.
    assert!(c.contains_key(&fresh), "an answer within its few seconds stays");
    assert!(c.contains_key(&other), "the answer just put is kept");
    assert!(!c.contains_key(&old), "an answer past its few seconds goes at the next put");
}

/// Two people ask for the whole list at once: their builds take turns (never two 100k lists at
/// once); both get a correct list.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_people_build_the_whole_tree_one_at_a_time() {
    let files: Vec<String> = (0..40).map(|i| format!("ann/F{}/f-{i}.txt", i % 4)).collect();
    let (dir, app, ann) = rig("starsheets-s364c-turns", &files.iter().map(String::as_str).collect::<Vec<_>>());
    crate::auth::add(&app.store, "bob", "Bob", "bobpassword").unwrap();
    let bob = crate::auth::new_session(&app.store, "bob").unwrap();
    TEST_BUILDS.lock().unwrap().insert(app.store.root.clone(), (0, 0, 300));
    let tasks: Vec<_> = [ann.clone(), bob.clone(), ann, bob]
        .into_iter()
        .map(|t| {
            let app = app.clone();
            tokio::spawn(async move { ask(&app, &t, "GET", "/api/files", Vec::new()).await })
        })
        .collect();
    let mut codes = Vec::new();
    for t in tasks {
        codes.push(t.await.unwrap().0);
    }
    let (running, most, _) = TEST_BUILDS.lock().unwrap().remove(&app.store.root).unwrap();
    assert_eq!(codes, [200, 200, 200, 200]);
    assert_eq!(running, 0, "every build let go of its turn");
    assert_eq!(most, 1, "one whole-tree build at a time (0 = the builds never took the turn)");
    let _ = std::fs::remove_dir_all(&dir);
}
