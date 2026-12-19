//! Card 344 S5: the counts of folders shared with me by name ([`shared_counts`]) read who may see
//! what and check each picture WITHOUT the store lock (only the ids for extra folders are given
//! under it), so a big server no longer stalls everyone's saves while one person's counts are
//! built. The kept answer ([`shared_counts_kept`]) stays under the number read BEFORE the build: a
//! share change racing the build is in the next answer, never lost.
//!
//! Each test runs on its own store and its own lock (no other test's holds are counted).

use super::*;
use crate::lockstat::TimedMutex;
use crate::photos::testkit::settle;
use crate::photos::tests::{halves, jpeg, tmp};
use crate::store::Store;

fn own_lock(s: Store) -> Shared {
    Arc::new(App::for_test(s).lock(Box::leak(Box::new(TimedMutex::new()))).build())
}

fn user(app: &App, who: &str) -> auth::User {
    auth::users(&app.store).into_iter().find(|u| u.username == who).unwrap_or_else(|| panic!("no user {who}"))
}

fn share_with_bob(s: &Store, folder: &str) {
    let id = s.synced_folders().unwrap().iter().find(|(_, f)| *f == folder).unwrap().0.clone();
    sharing::update(s, sharing::Item::Folder(&id), folder, &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
}

/// ann has Photos on for `ann/Shared` (two pictures, shared with bob by name) and `ann/Own` (one
/// picture, not shared); bob sees only `ann/Shared` as shared with him.
fn world(what: &str) -> (Shared, Arc<Photos>) {
    let s = Store { root: tmp(what), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, w) in [("ann/Shared/a.jpg", 40), ("ann/Shared/b.jpg", 30), ("ann/Own/c.jpg", 20)] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 20))).unwrap();
    }
    s.synced_index().unwrap();
    share_with_bob(&s, "ann/Shared");
    let app = own_lock(s);
    let svc = service(&app.store).unwrap();
    for f in ["ann/Own", "ann/Shared"] {
        svc.enable(f, "ann").unwrap();
    }
    settle(&svc);
    (app, svc)
}

fn counted(m: &HashMap<String, u64>) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = m.iter().map(|(k, n)| (k.clone(), *n)).collect();
    v.sort();
    v
}

/// The picture checks behind the shared folders' counts run with the store lock FREE. The check
/// is made at the end of that work (the count's test hook); positive control: the same read sees
/// the lock when it is held, and the count really counted bob's two shared pictures.
#[test]
fn the_shared_counts_are_built_with_the_store_lock_free() {
    let (app, svc) = world("s344f-held");
    let lock = app.lock;
    {
        let _g = lock.lock().unwrap();
        assert!(lock.is_held(), "positive control: a held lock reads as held");
    }
    let held = Arc::new(Mutex::new(None));
    let h2 = held.clone();
    MID_SHARED.lock().unwrap().push((app.store.root.clone(), Box::new(move || *h2.lock().unwrap() = Some(lock.is_held()))));
    let bob = user(&app, "bob");
    let got = shared_counts(&app, &svc, Some(&bob)).unwrap();
    assert_eq!(counted(&got), vec![("ann/Shared".to_string(), 2)], "positive control: bob's shared folder was counted");
    assert_eq!(*held.lock().unwrap(), Some(false), "the shared counts' picture checks ran while the store lock was held (None = the hook never ran)");
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// A folder shared with bob while his counts are being built (after who may see what was read):
/// the answer of that build may miss it (asked before the change), but the NEXT answer has it. A
/// kept answer stored under the number read after the build would be taken as current and keep
/// missing it.
#[test]
fn a_share_given_during_the_count_is_in_the_next_answer() {
    let (app, svc) = world("s344f-race");
    let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (root, r2) = (app.store.root.clone(), ran.clone());
    MID_SHARED.lock().unwrap().push((
        app.store.root.clone(),
        Box::new(move || {
            // What the share dialog saves: ann shares `ann/Own` with bob by name.
            share_with_bob(&Store { root, keep: 3, spaces: true }, "ann/Own");
            r2.store(true, std::sync::atomic::Ordering::SeqCst);
        }),
    ));
    let bob = user(&app, "bob");
    let first = shared_counts_kept(&app, &svc, Some(&bob)).unwrap();
    assert!(ran.load(std::sync::atomic::Ordering::SeqCst), "positive control: the share landed during the count");
    assert_eq!(counted(&first), vec![("ann/Shared".to_string(), 2)], "positive control: the count read who may see what before the change");
    let next = shared_counts_kept(&app, &svc, Some(&bob)).unwrap();
    assert_eq!(
        counted(&next),
        vec![("ann/Own".to_string(), 1), ("ann/Shared".to_string(), 2)],
        "the folder shared during the count is in the next answer"
    );
    // And taken away again: the next answer drops it.
    let s = &app.store;
    let id = s.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Own").unwrap().0.clone();
    sharing::set(s, sharing::Item::Folder(&id), &sharing::Share { people: vec![], link: sharing::Role::None, ..Default::default() }).unwrap();
    assert_eq!(
        counted(&shared_counts_kept(&app, &svc, Some(&bob)).unwrap()),
        vec![("ann/Shared".to_string(), 2)],
        "a share taken away is gone from the next answer"
    );
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Built outside the lock, each person counts only what is shared with THEM by name: bob ann's
/// shared folder, ann (its owner) nothing, boss (not shared with) nothing.
#[test]
fn each_person_counts_only_what_is_shared_with_them() {
    let (app, svc) = world("s344f-who");
    for (who, want) in [("bob", vec![("ann/Shared".to_string(), 2)]), ("ann", vec![]), ("boss", vec![])] {
        let me = user(&app, who);
        assert_eq!(counted(&shared_counts(&app, &svc, Some(&me)).unwrap()), want, "{who}");
    }
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// After every finished scan Photos asks for ids in extra folders under the store lock; with no
/// such pictures (most servers) that ask copies nothing: it took ~34 ms at 100,000 files (the
/// measure below). Positive control: an ask WITH a path does build the set (the same counter
/// moves).
#[test]
fn an_empty_ask_for_extra_folder_ids_copies_nothing() {
    let (app, svc) = world("s344f-extra");
    let sets = || crate::store::EXTRA_ID_SETS.with(|n| n.get());
    let before = sets();
    app.store.give_extra_ids(&[]).unwrap();
    assert_eq!(sets(), before, "an empty ask copied the whole index and built a set of every path");
    let p = format!("ann/{}/Card/x.jpg", crate::mounts::DIRECTORY);
    app.store.give_extra_ids(std::slice::from_ref(&p)).unwrap();
    assert_eq!(sets(), before + 1, "positive control: an ask with a path builds the set (the counter works)");
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// Card 344 S5 measure (run by hand: `-- --ignored --nocapture s344f_measure`): the store-lock hold
/// of one shared-counts build for bob on a server with `SB_S5_N` files (default 100,000), 20,000 of
/// them in ann's folder shared with bob by name; and the time of `give_extra_ids` with no paths
/// (what each finished scan asks under the lock) on that index.
#[tokio::test]
#[ignore]
async fn s344f_measure() {
    let n: usize = std::env::var("SB_S5_N").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let shared = n / 5;
    let s = Store { root: tmp("s344f-measure"), keep: 3, spaces: true };
    for (u, nm) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, nm, &format!("{u}password")).unwrap();
    }
    for i in 0..n {
        let p = if i < shared { format!("ann/Shared/d{:02}/p{i}.jpg", i % 20) } else { format!("ann/Docs/d{:03}/f{i}.txt", i % 100) };
        let p = s.full(&p);
        if i < 20 || (shared..shared + 100).contains(&i) {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        std::fs::write(p, b"x").unwrap();
    }
    s.synced_index().unwrap();
    share_with_bob(&s, "ann/Shared");
    let app = own_lock(s);
    let svc = service(&app.store).unwrap();
    let bob = user(&app, "bob");
    let mut holds = Vec::new();
    for _ in 0..5 {
        let (a, sv, me) = (app.clone(), svc.clone(), bob.clone());
        let (took, acc) = crate::lockstat::scope(async move {
            crate::lockstat::spawn_blocking(move || {
                let t0 = Instant::now();
                std::hint::black_box(shared_counts(&a, &sv, Some(&me)).unwrap());
                t0.elapsed()
            })
            .await
            .unwrap()
        })
        .await;
        holds.push(acc.hold_ms());
        eprintln!(
            "S5-MEASURE shared_counts n={n} took {took:?}; store lock held {} ms in {} takes, longest at {:?}",
            acc.hold_ms(),
            acc.takes(),
            acc.longest_at()
        );
    }
    holds.sort();
    let mut extra = Vec::new();
    for _ in 0..12 {
        let t0 = Instant::now();
        app.store.give_extra_ids(&[]).unwrap();
        extra.push(t0.elapsed().as_micros());
    }
    extra.sort();
    eprintln!("S5-MEASURE n={n}: shared_counts hold ms sorted {holds:?}; give_extra_ids(empty) us sorted {extra:?} (median {})", extra[6]);
    svc.stop();
    let _ = std::fs::remove_dir_all(&app.store.root);
}
