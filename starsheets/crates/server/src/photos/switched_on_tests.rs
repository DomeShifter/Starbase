//! A folder that Photos is switched on for shows its pictures in All photos at the next question,
//! also when All photos was asked (and its empty list kept) before; a picture uploaded into it shows
//! in every form of that question, for the one person whose library it is in.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

/// Three accounts; pictures lie in ann/Trip and bob/Own, and Photos is on nowhere.
fn new_server(what: &str) -> Shared {
    let s = Store { root: tmp(what), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for p in ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "bob/Own/his.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b"x").unwrap();
    }
    s.synced_index().unwrap();
    s.synced_folders().unwrap();
    Arc::new(crate::App::for_test(s).build())
}

fn ok(r: Got) {
    assert!(r.status < 300, "{} {}", r.status, r.json);
}

/// The names in `who`'s All photos, asked once.
async fn all(app: &Shared, who: &str) -> Vec<String> {
    let g = get(app, "/api/photos?all=1", Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let mut names: Vec<String> = g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    names.sort();
    names
}

async fn upload(app: &Shared, folder: &str, name: &str) {
    upload_as(app, Some("ann"), folder, name).await;
}

async fn upload_as(app: &Shared, who: Option<&str>, folder: &str, name: &str) {
    ok(send(app, "POST", &format!("/api/files?folder={folder}&name={name}&as_is=1&skip_dup=1"), who, &[], name).await);
}

/// What the page asks: the answer to `query`, and its stamp.
async fn question(app: &Shared, who: &str, query: &str) -> (Value, String) {
    let g = get(app, &format!("/api/photos?{query}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{query}: {}", g.json);
    let stamp = g.json["gen"].as_str().unwrap_or_else(|| panic!("no stamp: {}", g.json)).to_string();
    (g.json, stamp)
}

fn names(list: &Value) -> Vec<String> {
    let mut names: Vec<String> = list.as_array().into_iter().flatten().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    names.sort();
    names
}

async fn switch_on(app: &Shared, svc: &Arc<Photos>, who: &str, folder: &str) {
    ok(send(app, "POST", &format!("/api/photos/enable?folder={folder}"), Some(who), &[], "").await);
    testkit::settle_async(svc).await;
}

async fn scan(svc: &Arc<Photos>) {
    let s2 = svc.clone();
    tokio::task::spawn_blocking(move || s2.full_scan()).await.unwrap();
    testkit::settle_async(svc).await;
}

#[tokio::test]
async fn a_folder_switched_on_shows_in_all_photos_at_the_next_question() {
    let app = new_server("switched-on");
    for who in ["ann", "bob"] {
        assert!(all(&app, who).await.is_empty(), "Photos is on nowhere yet");
    }
    let svc = service(&app.store).unwrap();
    for round in 0..2 {
        ok(send(&app, "POST", "/api/photos/enable?folder=ann%2FTrip", Some("ann"), &[], "").await);
        testkit::settle_async(&svc).await;
        assert_eq!(all(&app, "ann").await, ["a.jpg", "b.jpg"], "switched on, round {round}");
        assert!(all(&app, "bob").await.is_empty(), "ann's folder is not bob's, and his own is off");
        let built = library::builds(&svc, "ann");
        for _ in 0..3 {
            // Switched on already: nothing changes, so nothing is read anew.
            ok(send(&app, "POST", "/api/photos/enable?folder=ann%2FTrip", Some("ann"), &[], "").await);
            testkit::settle_async(&svc).await;
            assert_eq!(all(&app, "ann").await.len(), 2);
        }
        assert_eq!(library::builds(&svc, "ann"), built, "the kept list answers ({})", library::build_why(&svc, "ann"));
        ok(send(&app, "POST", "/api/photos/disable?folder=ann%2FTrip", Some("ann"), &[], "").await);
        assert!(all(&app, "ann").await.is_empty(), "switched off: gone at the next question, round {round}");
    }
}

/// Photos > All photos (empty) > Upload, the page asking in between, and My files never opened.
#[tokio::test]
async fn the_first_pictures_uploaded_show_in_all_photos() {
    let app = new_server("first-upload");
    assert!(all(&app, "ann").await.is_empty(), "Photos is on nowhere yet");
    let svc = service(&app.store).unwrap();
    for name in ["n1.jpg", "n2.jpg", "n3.jpg"] {
        upload(&app, "", name).await;
        let _ = all(&app, "ann").await;
    }
    assert!(svc.covers_own("ann"), "uploading a picture to My files switches it on, as opening it does");
    scan(&svc).await;
    assert_eq!(all(&app, "ann").await, ["a.jpg", "b.jpg", "n1.jpg", "n2.jpg", "n3.jpg"]);
    // And later ones, into a folder that has been on for a while.
    for name in ["n4.jpg", "n5.jpg"] {
        upload(&app, "ann%2FTrip", name).await;
        scan(&svc).await;
        assert!(all(&app, "ann").await.contains(&name.to_string()), "{name} is missing ({})", library::build_why(&svc, "ann"));
    }
    assert!(all(&app, "bob").await.is_empty(), "nothing of ann's reaches bob");
}

/// The page asks for what changed since its last answer, and for the counts, the months and the ids:
/// an upload into a folder that has long been on is in all of them, and nobody's list is built anew.
#[tokio::test]
async fn an_upload_is_in_the_changes_the_counts_and_the_months() {
    let app = new_server("upload-since");
    let svc = service(&app.store).unwrap();
    switch_on(&app, &svc, "ann", "ann%2FTrip").await;
    let (_, mut stamp) = question(&app, "ann", "all=1").await;
    let built = library::builds(&svc, "ann");
    for (i, name) in ["c.jpg", "d.jpg"].into_iter().enumerate() {
        upload(&app, "ann%2FTrip", name).await;
        scan(&svc).await;
        let (v, now) = question(&app, "ann", &format!("all=1&since={stamp}")).await;
        assert_eq!(v["full"], false, "only what changed: {v}");
        assert_eq!(names(&v["changed"]), [name], "asked since {stamp}: {v}");
        assert_ne!(now, stamp);
        stamp = now;
        let n = 3 + i as u64;
        assert_eq!(question(&app, "ann", "counts=1").await.0["total"], n);
        assert_eq!(question(&app, "ann", "all=1&months=1&tz=0").await.0["total"], n);
        assert_eq!(question(&app, "ann", "all=1&ids=1").await.0["total"], n);
        assert_eq!(all(&app, "ann").await.len() as u64, n);
        let (v, _) = question(&app, "ann", &format!("all=1&since={stamp}")).await;
        assert_eq!((names(&v["changed"]).len(), v["full"].clone()), (0, json!(false)), "said once: {v}");
    }
    assert_eq!(library::builds(&svc, "ann"), built, "the kept list answers ({})", library::build_why(&svc, "ann"));
}

/// An upload that is wholly read while the list is being built (after who may see what was read,
/// before the rows are): the page has that list's stamp, and nothing else ever changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upload_while_the_list_is_built_shows_at_the_next_question() {
    for since in [true, false] {
        let app = new_server(&format!("upload-mid-build-{since}"));
        let svc = service(&app.store).unwrap();
        switch_on(&app, &svc, "ann", "ann%2FTrip").await;
        let ran = Arc::new(AtomicBool::new(false));
        let (a, sv, done, rt) = (app.clone(), svc.clone(), ran.clone(), tokio::runtime::Handle::current());
        library::at_mid_build(&app.store.root, move || {
            rt.block_on(async {
                upload(&a, "ann%2FTrip", "late.jpg").await;
                scan(&sv).await;
            });
            done.store(true, Ordering::SeqCst);
        });
        let (v, stamp) = question(&app, "ann", "all=1").await;
        assert!(ran.load(Ordering::SeqCst), "control: uploaded during the build");
        assert!(svc.db().get("ann/Trip/late.jpg").unwrap().is_some(), "control: it has its row");
        assert_eq!(names(&v["photos"]), ["a.jpg", "b.jpg"], "control: this list was made before it");
        if since {
            let (v, _) = question(&app, "ann", &format!("all=1&since={stamp}")).await;
            assert!(names(&v["changed"]).contains(&"late.jpg".to_string()), "asked since {stamp}: {v}");
        }
        assert_eq!(all(&app, "ann").await, ["a.jpg", "b.jpg", "late.jpg"]);
    }
}

/// Uploads into ann's own folder, one she shares with bob by name, and a drive both are in, while bob's
/// own folder is on too: each picture is in the library of the one person whose it is, a drive's in nobody's.
#[tokio::test]
async fn an_upload_shows_only_in_the_library_it_belongs_to() {
    let app = new_server("upload-whose");
    let s = &app.store;
    std::fs::create_dir_all(s.full("ann/Shared")).unwrap();
    std::fs::write(s.full("ann/Shared/old.jpg"), b"x").unwrap();
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        s.synced_index().unwrap();
        s.synced_folders().unwrap();
    }
    ok(send(&app, "POST", "/api/folders/sharing?path=ann%2FShared", Some("ann"), &[], r#"{"people":{"bob":"edit"}}"#).await);
    let made = send(&app, "POST", "/api/drives", Some("ann"), &[], r#"{"name":"Team"}"#).await;
    assert_eq!(made.status, 200, "{}", made.json);
    let drive = made.json["id"].as_str().unwrap().to_string();
    let svc = service(s).unwrap();
    for (who, f) in [("ann", "ann%2FTrip"), ("ann", "ann%2FShared"), ("bob", "bob%2FOwn")] {
        switch_on(&app, &svc, who, f).await;
    }
    ok(get(&app, &format!("/api/photos?folder=%2B{drive}&sub=1"), Some("ann"), &[]).await);
    testkit::settle_async(&svc).await;
    assert!(svc.covers(&format!("+{drive}")), "control: the drive's pictures are read");
    let (anns, _) = question(&app, "ann", "all=1").await;
    assert_eq!(names(&anns["photos"]), ["a.jpg", "b.jpg", "old.jpg"]);
    let (bobs, stamp) = question(&app, "bob", "all=1").await;
    assert_eq!(names(&bobs["photos"]), ["his.jpg"]);
    let built = (library::builds(&svc, "ann"), library::builds(&svc, "bob"), library::builds(&svc, "boss"));

    upload(&app, "ann%2FTrip", "own1.jpg").await;
    upload(&app, "ann%2FShared", "shared1.jpg").await;
    upload(&app, &format!("%2B{drive}"), "team1.jpg").await;
    upload_as(&app, Some("bob"), "ann%2FShared", "frombob1.jpg").await;
    scan(&svc).await;
    for p in ["ann/Trip/own1.jpg", "ann/Shared/shared1.jpg", "ann/Shared/frombob1.jpg", &format!("+{drive}/team1.jpg")] {
        assert!(svc.db().get(p).unwrap().is_some(), "control: {p} has its row");
    }
    let (v, _) = question(&app, "bob", &format!("all=1&since={stamp}")).await;
    assert_eq!((names(&v["changed"]), v["full"].clone()), (vec![], json!(false)), "bob's changes: {v}");
    assert_eq!(all(&app, "bob").await, ["his.jpg"], "bob's library is his own folder");
    assert_eq!(question(&app, "bob", "all=1&ids=1").await.0["total"], 1);
    assert!(all(&app, "boss").await.is_empty(), "owning the server makes nothing mine");
    assert_eq!(all(&app, "ann").await, ["a.jpg", "b.jpg", "frombob1.jpg", "old.jpg", "own1.jpg", "shared1.jpg"], "ann's two folders, not the drive");

    upload_as(&app, Some("bob"), "bob%2FOwn", "his2.jpg").await;
    scan(&svc).await;
    assert_eq!(all(&app, "bob").await, ["his.jpg", "his2.jpg"]);
    assert_eq!(all(&app, "ann").await.len(), 6, "bob's own picture is not ann's");
    let now = (library::builds(&svc, "ann"), library::builds(&svc, "bob"), library::builds(&svc, "boss").min(1));
    assert_eq!((now.0, now.1), (built.0, built.1), "nobody's list was built anew ({})", library::build_why(&svc, "ann"));

    // In Locked it leaves, and the edits written beside it later bring nothing back.
    let id = s.index().iter().find(|(_, p)| *p == "ann/Trip/own1.jpg").unwrap().0.clone();
    ok(send(&app, "POST", "/api/photos/locked/add", Some("ann"), &[], &json!({"files": [id]}).to_string()).await);
    let before = all(&app, "ann").await;
    assert!(!before.contains(&"own1.jpg".to_string()), "{before:?}");
    upload(&app, "ann%2FTrip", "own1.jpg.xmp").await;
    upload(&app, "ann%2FTrip", "own2.jpg").await;
    scan(&svc).await;
    let after = all(&app, "ann").await;
    assert_eq!(after.len(), before.len() + 1, "{after:?}");
    assert!(after.contains(&"own2.jpg".to_string()), "{after:?}");
}

/// A folder that can't be listed for a moment: its new picture waits, and shows once it can.
#[tokio::test]
async fn a_picture_whose_folder_cant_be_listed_shows_once_it_can() {
    let app = new_server("upload-unlisted");
    let svc = service(&app.store).unwrap();
    switch_on(&app, &svc, "ann", "ann%2FTrip").await;
    let me = auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    // On this thread: the switch that makes a listing fail is the thread's own.
    let ask = |since: Option<&str>| {
        library::answer(&app, &svc, Some(&me), Default::default(), ("taken", true), since, &Default::default()).expect("the index read").0
    };
    let library::Reply::Full { stamp, n: 2, .. } = ask(None) else { panic!("the two pictures there") };
    upload(&app, "ann%2FTrip", "c.jpg").await;
    scan(&svc).await;
    let built = library::builds(&svc, "ann");
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().push("ann/Trip".into()));
    let (one, two) = (ask(Some(&stamp)), ask(None));
    crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
    let library::Reply::Changes { stamp, changed, removed } = one else { panic!("built anew") };
    assert!(changed.is_empty() && removed.is_empty(), "control: it couldn't be looked at: {changed:?} {removed:?}");
    assert!(matches!(two, library::Reply::Full { n: 2, .. }), "the others stay");
    let library::Reply::Changes { changed, .. } = ask(Some(&stamp)) else { panic!("built anew") };
    assert_eq!(names(&json!(changed)), ["c.jpg"]);
    assert_eq!(library::builds(&svc, "ann"), built, "{}", library::build_why(&svc, "ann"));
}

/// Sign-in off: a folder switched on shows at the next question, and so do later uploads.
#[tokio::test]
async fn without_sign_in_a_folder_switched_on_and_an_upload_show_too() {
    let s = Store { root: tmp("upload-no-sign-in"), keep: 3, spaces: false };
    std::fs::create_dir_all(s.full("Trip")).unwrap();
    std::fs::write(s.full("Trip/a.jpg"), b"x").unwrap();
    s.synced_index().unwrap();
    s.synced_folders().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).auth(false).build());
    let svc = service(&app.store).unwrap();
    let list = async || names(&get(&app, "/api/photos?all=1", None, &[]).await.json["photos"]);
    assert!(list().await.is_empty(), "Photos is on nowhere yet");
    ok(send(&app, "POST", "/api/photos/enable?folder=Trip", None, &[], "").await);
    testkit::settle_async(&svc).await;
    assert_eq!(list().await, ["a.jpg"]);
    upload_as(&app, None, "Trip", "b.jpg").await;
    scan(&svc).await;
    assert_eq!(list().await, ["a.jpg", "b.jpg"]);
}

/// Two folders switched on at once are both on, in what the scans and the lists go by too.
#[tokio::test]
async fn two_folders_switched_on_at_once_are_both_on() {
    let app = new_server("switch-two");
    let svc = service(&app.store).unwrap();
    for i in 0..30 {
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|t| {
            for side in ["x", "y"] {
                let (svc, start) = (&svc, &start);
                t.spawn(move || {
                    start.wait();
                    svc.enable(&format!("ann/{side}{i}"), "ann").unwrap();
                });
            }
        });
        for side in ["x", "y"] {
            assert!(svc.covers(&format!("ann/{side}{i}")), "round {i}: ann/{side}{i} is on in the index only");
        }
    }
}

/// Runs `change` and looks, the moment the count moves, whether `folder` is already on: a list built in
/// between would be kept as current without it.
fn on_when_the_count_moves(svc: &Arc<Photos>, folder: &str, change: impl FnOnce()) -> bool {
    let root = &svc.store.root;
    let (before, ready, over) = (crate::sharing::access_gen(root), std::sync::Barrier::new(2), AtomicBool::new(false));
    std::thread::scope(|t| {
        let look = t.spawn(|| {
            ready.wait();
            loop {
                let last = over.load(Ordering::SeqCst);
                if crate::sharing::access_gen(root) != before {
                    return svc.covers(folder);
                }
                assert!(!last, "the count never moved");
            }
        });
        ready.wait();
        change();
        over.store(true, Ordering::SeqCst);
        look.join().unwrap()
    })
}

#[tokio::test]
async fn a_folder_is_on_before_the_lists_are_told_to_look_again() {
    let app = new_server("switch-order");
    let svc = service(&app.store).unwrap();
    ok(send(&app, "POST", "/api/library-paths/photos-mode", Some("ann"), &[], r#"{"mode":"only"}"#).await);
    ok(send(&app, "POST", "/api/library-paths/photos-only", Some("ann"), &[], r#"{"path":"ann/Trip"}"#).await);
    testkit::settle_async(&svc).await;
    for round in 0..30 {
        for way in ["switched on", "listed in Settings"] {
            svc.disable("ann/Trip").unwrap();
            testkit::settle_async(&svc).await;
            let on = on_when_the_count_moves(&svc, "ann/Trip", || match way {
                "switched on" => svc.enable("ann/Trip", "ann").unwrap(),
                _ => assert_eq!(svc.follow_libraries(), ["ann/Trip"]),
            });
            assert!(on, "{way}, round {round}: the count moved first");
            testkit::settle_async(&svc).await;
        }
    }
}
