//! Card 257: the per-account visibility memory (vis_cache.rs) never shows a picture to someone
//! who may not see it, and every change to who may see a picture shows on the next request.

use super::given_folder::{copies_in, give, take};
use super::http::{Got, get, send};
use super::people_tests::one_picture;
use super::*;
use crate::Shared;
use crate::photos::faces;

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// How many People entries (people + unnamed groups) `who` is shown.
async fn shown(app: &Shared, who: &str) -> usize {
    let l = get(app, "/api/photos/people", Some(who), &[]).await;
    assert_eq!(l.status, 200, "{}", l.json);
    l.json["people"].as_array().map_or(0, Vec::len) + l.json["groups"].as_array().map_or(0, Vec::len)
}

fn picture_id(app: &Shared) -> String {
    app.store.index().iter().find(|(_, p)| *p == "ada/Pics/x.jpg").map(|(id, _)| id.clone()).expect("x.jpg has an id")
}

#[tokio::test]
async fn one_account_never_sees_anothers_pictures_through_the_memory_nor_through_a_share_by_name() {
    let (app, root, _) = one_picture("vis-share", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let id = picture_id(&app);
    // Ada's answer is remembered; Bob asking next is never given it.
    for _ in 0..2 {
        assert_eq!(shown(&app, "ada").await, 1);
        assert_eq!(shown(&app, "bob").await, 0);
    }
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let entry = l["groups"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(get(&app, &format!("/api/photos/people/{entry}"), Some("bob"), &[]).await.status, 404);
    // Shared with Bob by name: still not in his People (card 345 S2b, James 18 Dec: a picture
    // shared by name shows only in Shared with me), on his next request and after People's
    // own saves (naming); Ada keeps it throughout.
    let g = post(&app, &format!("/api/files/{id}/sharing"), "ada", json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 0));
    assert_eq!(post(&app, &format!("/api/photos/people/{entry}/name"), "ada", json!({"name": "Sally"})).await.status, 200);
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 0));
    // Unshared: gone for Bob at once, still Ada's.
    let g = post(&app, &format!("/api/files/{id}/sharing"), "ada", json!({"people": {"bob": "remove"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 0));
    let _ = std::fs::remove_dir_all(root);
}

/// Who may see what still shows on the very next request (the remembered answer is dropped): Bob
/// shares his OWN picture with Ada (the server's owner) by name, and it stays out of her People
/// (card 345 S2b: only in Shared with me; card 548: his pictures never were in hers). A server
/// folder with the same picture given to Ada puts the person there at once; taken back, gone at
/// once. Bob keeps his own throughout.
#[tokio::test]
async fn who_may_see_it_shows_in_people_on_the_next_request() {
    let (app, root, model) = one_picture("vis-share-own", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let y = "bob/Pics/y.jpg";
    std::fs::create_dir_all(app.store.full(y).parent().unwrap()).unwrap();
    std::fs::write(app.store.full(y), jpeg(&halves(70, 44))).unwrap();
    let _ = app.store.synced_index().unwrap();
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=bob/Pics", Some("bob"), &[], "").await.status, 200);
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    let thumb = loop {
        if let Some((th, _)) = ph.with_db(faces::thumb_paths).unwrap_or_default().into_iter().find(|(_, p)| p == y) {
            break th;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "bob's picture never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let f = faces::Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: vec![0.0, 1.0, 0.0, 0.0] };
    ph.with_db(|ix| faces::keep(ix, &thumb, &model, &[f])).unwrap();
    let id = app.store.index().iter().find(|(_, p)| *p == y).map(|(id, _)| id.clone()).expect("y.jpg has an id");
    let dir = "bob/starbase-mounts/Disk";
    let _ = copies_in(&app, dir, &[y]).await;
    // Remembered first: each has their own.
    for _ in 0..2 {
        assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 1));
    }
    let g = post(&app, &format!("/api/files/{id}/sharing"), "bob", json!({"people": {"ada": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 1), "shared with Ada by name: not in her People");
    give(&app, dir, "ada", "view").await;
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (2, 1), "given to Ada: in her People at once");
    take(&app, dir, "ada").await;
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 1), "taken back: out at once");
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_picture_moved_out_of_the_library_or_binned_leaves_people_on_the_next_request() {
    let (app, root, _) = one_picture("vis-move", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let id = picture_id(&app);
    assert_eq!(shown(&app, "ada").await, 1);
    // Moved out of the library folder (ada/Pics): not shown, though the index still has it.
    let g = send(&app, "POST", &format!("/api/files/{id}/move?folder=ada"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(shown(&app, "ada").await, 0);
    // Back in: shown again.
    let g = send(&app, "POST", &format!("/api/files/{id}/move?folder=ada/Pics"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(shown(&app, "ada").await, 1);
    // Binned: gone.
    assert_eq!(send(&app, "DELETE", &format!("/api/files/{id}"), Some("ada"), &[], "").await.status, 200);
    assert_eq!(shown(&app, "ada").await, 0);
    let _ = std::fs::remove_dir_all(root);
}

/// Card 275: the scanner (inotify settles every 2 s, on its own thread) looking at the library
/// between the move out and the move back used to drop the picture's index row, so People showed
/// nothing until the picture was read again. The row now follows the Drive's move at once.
#[tokio::test]
async fn a_picture_moved_out_and_back_in_stays_in_people_whenever_the_scanner_looks() {
    let (app, root, _) = one_picture("vis-move-scan", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let ph = service(&app.store).unwrap();
    let id = picture_id(&app);
    assert_eq!(shown(&app, "ada").await, 1);
    let g = send(&app, "POST", &format!("/api/files/{id}/move?folder=ada"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    // The scanner looks at the library now (what the 2 s inotify settle does on a slow runner).
    ph.scan(&[("ada/Pics".to_string(), true)]);
    assert_eq!(shown(&app, "ada").await, 0);
    let g = send(&app, "POST", &format!("/api/files/{id}/move?folder=ada/Pics"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(shown(&app, "ada").await, 1, "moved back in: shown on the very next request");
    // And the scanner looking again changes nothing.
    ph.scan(&[("ada/Pics".to_string(), true)]);
    assert_eq!(shown(&app, "ada").await, 1);
    // Renamed in place: still shown at once.
    let g = send(&app, "POST", &format!("/api/files/{id}/rename?name=y.jpg"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(shown(&app, "ada").await, 1, "renamed: shown on the very next request");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn only_peoples_own_saves_keep_the_visibility_memory() {
    let p = |s: &str| s.split('/').map(str::to_string).collect::<Vec<_>>();
    assert!(crate::listcache::keeps_visibility(&p("photos/people/merge")));
    assert!(crate::listcache::keeps_visibility(&p("photos/people/g4/remove")));
    for other in ["photos/faces", "photos/enable", "files/abc/sharing", "files/abc/move", "library-paths", "users", "photos"] {
        assert!(!crate::listcache::keeps_visibility(&p(other)), "{other}");
    }
}

#[tokio::test]
async fn faces_of_one_entry_are_what_reading_every_face_gives() {
    // Two alike faces grouped, one loose, one named: each entry's faces as before (same order).
    let (app, root, model) =
        one_picture("vis-faces-of", &[[1.0, 0.0, 0.0, 0.0], [0.99, 0.1, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]], true).await;
    let ph = service(&app.store).unwrap();
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let first = l["groups"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(post(&app, &format!("/api/photos/people/{first}/name"), "ada", json!({"name": "Sally"})).await.status, 200);
    let all = ph.with_db(|ix| faces::faces(ix, &model)).unwrap();
    let whos: std::collections::BTreeSet<String> = all.iter().filter_map(faces::Who::of).map(|w| w.key()).collect();
    assert!(whos.len() >= 3, "{whos:?}");
    for key in whos {
        let w = faces::Who::parse(&key).unwrap();
        let old: Vec<i64> = all.iter().filter(|f| faces::Who::of(f) == Some(w)).map(|f| f.id).collect();
        let new: Vec<i64> = ph.with_db(|ix| faces::faces_of(ix, &model, w)).unwrap().iter().map(|f| f.id).collect();
        assert_eq!(new, old, "{key}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn removing_many_reads_the_entry_once_and_matches_one_by_one() {
    let (app, root, model) = one_picture("vis-remove", &[[1.0, 0.0, 0.0, 0.0], [0.99, 0.1, 0.0, 0.0], [0.98, 0.15, 0.0, 0.0]], true).await;
    let ph = service(&app.store).unwrap();
    // Faces of one picture never group by themselves: make one person of the three.
    let first = faces::faces(&ph.db(), &model).unwrap()[0].id;
    let p = ph.with_db(|ix| faces::name(ix, faces::Who::Loose(first), "ada", "Sally")).unwrap();
    let ids: Vec<i64> = ph.with_db(|ix| faces::faces(ix, &model)).unwrap().iter().map(|f| f.id).collect();
    for id in ids {
        ph.with_db(|ix| ix.conn().execute("UPDATE faces SET person = ?2, auto = 0, grp = NULL WHERE id = ?1", [id, p])).unwrap();
    }
    let all = ph.with_db(|ix| faces::faces(ix, &model)).unwrap();
    let w = faces::Who::of(&all[0]).unwrap();
    assert!(
        all.iter().all(|f| faces::Who::of(f) == Some(w)),
        "one group of three: {:?}",
        all.iter().map(|f| (f.id, f.person, f.grp)).collect::<Vec<_>>()
    );
    // Listed twice, and one not in it: each face taken out once, in list order.
    let gone = ph.with_db(|ix| faces::remove_many(ix, w, &[all[1].id, all[1].id, 999_999, all[0].id])).unwrap();
    assert_eq!(gone, vec![all[1].id, all[0].id]);
    let left: Vec<i64> = ph.with_db(|ix| faces::faces_of(ix, &model, w)).unwrap().iter().map(|f| f.id).collect();
    assert_eq!(left, vec![all[2].id]);
    assert!(!ph.with_db(|ix| faces::remove(ix, w, all[1].id)).unwrap(), "already out");
    let _ = std::fs::remove_dir_all(root);
}

/// Card 275 name safety: the People names `who` is shown, sorted.
async fn names(app: &Shared, who: &str) -> Vec<String> {
    let l = get(app, "/api/photos/people", Some(who), &[]).await;
    assert_eq!(l.status, 200, "{}", l.json);
    let mut v: Vec<String> = l.json["people"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str().map(str::to_string)).collect();
    v.sort();
    v
}

/// The one picture's face named Sally, and the picture moved into ada/Pics/Trip.
async fn named_in_trip(name: &str) -> (Shared, std::path::PathBuf, String) {
    let (app, root, _) = one_picture(name, &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let id = picture_id(&app);
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let entry = l["groups"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(post(&app, &format!("/api/photos/people/{entry}/name"), "ada", json!({"name": "Sally"})).await.status, 200);
    assert!(send(&app, "POST", "/api/folders?path=ada%2FPics&name=Trip", Some("ada"), &[], "").await.status < 300);
    let g = send(&app, "POST", &format!("/api/files/{id}/move?folder=ada%2FPics%2FTrip"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    (app, root, id)
}

fn scan(app: &Shared) {
    service(&app.store).unwrap().scan(&[("ada/Pics".to_string(), true)]);
}

/// Every index row for x.jpg wherever it is (never two: a returning file is one picture).
fn rows_of_x(app: &Shared) -> Vec<String> {
    service(&app.store).unwrap().all_rows().into_iter().map(|r| r.path).filter(|p| p.ends_with("/x.jpg")).collect()
}

#[tokio::test]
async fn renaming_a_folder_of_named_pictures_keeps_their_names() {
    let (app, root, _) = named_in_trip("vis-name-rename").await;
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"]);
    let g = send(&app, "POST", "/api/folders/rename?path=ada%2FPics%2FTrip&name=Holiday", Some("ada"), &[], "").await;
    assert!(g.status < 300, "{}", g.json);
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"], "renamed folder: still named");
    assert_eq!(shown(&app, "ada").await, 1);
    assert_eq!(rows_of_x(&app), ["ada/Pics/Holiday/x.jpg"]);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_folder_of_named_pictures_moved_out_of_the_library_and_back_keeps_their_names() {
    let (app, root, _) = named_in_trip("vis-name-outback").await;
    let g = send(&app, "POST", "/api/folders/move?path=ada%2FPics%2FTrip&to=ada", Some("ada"), &[], "").await;
    assert!(g.status < 300, "{}", g.json);
    scan(&app);
    assert_eq!(shown(&app, "ada").await, 0, "outside the library: hidden");
    assert_eq!(rows_of_x(&app), ["ada/Trip/x.jpg"], "kept while outside");
    scan(&app);
    let g = send(&app, "POST", "/api/folders/move?path=ada%2FTrip&to=ada%2FPics", Some("ada"), &[], "").await;
    assert!(g.status < 300, "{}", g.json);
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"], "back in: still named");
    assert_eq!(shown(&app, "ada").await, 1);
    scan(&app);
    assert_eq!(rows_of_x(&app), ["ada/Pics/Trip/x.jpg"], "one picture, no duplicate");
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_named_picture_moved_between_two_library_folders_keeps_its_name() {
    let (app, root, id) = named_in_trip("vis-name-between").await;
    assert!(send(&app, "POST", "/api/folders?path=ada&name=Other", Some("ada"), &[], "").await.status < 300);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada%2FOther", Some("ada"), &[], "").await.status, 200);
    scan(&app);
    let g = send(&app, "POST", &format!("/api/files/{id}/move?folder=ada%2FOther"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    scan(&app);
    service(&app.store).unwrap().scan(&[("ada/Other".to_string(), true)]);
    assert_eq!(names(&app, "ada").await, ["Sally"], "other library folder: still named");
    assert_eq!(shown(&app, "ada").await, 1);
    assert_eq!(rows_of_x(&app), ["ada/Other/x.jpg"]);
    let _ = std::fs::remove_dir_all(root);
}

/// Card 275: ada keeps only `pick` in Photos (Settings > Folders), and bob has ada/Pics listed
/// as a Photos folder of his (as when it is shared with him).
async fn pick_only(app: &Shared, pick: &str) {
    assert_eq!(post(app, "/api/library-paths/photos-mode", "ada", json!({"mode": "only"})).await.status, 200);
    let g = post(app, "/api/library-paths/photos-only", "ada", json!({"path": pick})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let mut prefs = crate::spaces::prefs_for_display(&app.store, "bob");
    prefs.insert(
        "library_paths".into(),
        json!({"version": 2, "drive": [], "photos": [{"id": "b1", "path": "ada/Pics", "label": ""}], "face_scope": "x"}),
    );
    crate::spaces::replace_prefs(&app.store, "bob", &prefs).unwrap();
}

/// The Photos folders `who` has listed, and the folders Photos is switched on for.
async fn picks(app: &Shared, who: &str) -> (Vec<String>, Vec<String>) {
    let l = get(app, "/api/library-paths", Some(who), &[]).await.json;
    let mut listed: Vec<String> = ["photos", "photos_only"]
        .iter()
        .flat_map(|k| l[*k].as_array().cloned().unwrap_or_default())
        .filter_map(|e| e["path"].as_str().map(str::to_string))
        .collect();
    listed.sort();
    let mut on: Vec<String> = service(&app.store).unwrap().with_db(|ix| ix.enabled()).unwrap();
    on.retain(|p| p.starts_with("ada/")); // the fixture also switches on bob's own folder
    (listed, on)
}

#[tokio::test]
async fn renaming_the_photos_folder_keeps_it_in_photos_with_its_names() {
    let (app, root, _) = named_in_trip("vis-root-rename").await;
    pick_only(&app, "ada/Pics").await;
    scan(&app);
    assert_eq!((names(&app, "ada").await, shown(&app, "ada").await), (vec!["Sally".to_string()], 1), "picked");
    let g = send(&app, "POST", "/api/folders/rename?path=ada%2FPics&name=Photos", Some("ada"), &[], "").await;
    assert!(g.status < 300, "{}", g.json);
    service(&app.store).unwrap().scan(&[("ada/Photos".to_string(), true)]);
    assert_eq!(picks(&app, "ada").await, (vec!["ada/Photos".to_string()], vec!["ada/Photos".to_string()]), "the pick and the switch follow");
    // Read from bob's saved settings: his answer no longer names ada's path (card 252: it isn't
    // shared with him in this fixture, so the server shows him a blank, not "ada/Photos").
    let bob = crate::spaces::prefs_for_display(&app.store, "bob");
    assert_eq!(bob["library_paths"]["photos"][0]["path"], "ada/Photos", "bob's listing of it follows too");
    assert_eq!(names(&app, "ada").await, ["Sally"], "renamed library folder: still named");
    assert_eq!(shown(&app, "ada").await, 1);
    assert_eq!(rows_of_x(&app), ["ada/Photos/Trip/x.jpg"]);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn renaming_a_folder_above_the_photos_folder_keeps_it_in_photos_with_its_names() {
    let (app, root, _) = named_in_trip("vis-parent-rename").await;
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada%2FPics%2FTrip", Some("ada"), &[], "").await.status, 200);
    pick_only(&app, "ada/Pics/Trip").await;
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"]);
    let g = send(&app, "POST", "/api/folders/rename?path=ada%2FPics&name=Albums", Some("ada"), &[], "").await;
    assert!(g.status < 300, "{}", g.json);
    service(&app.store).unwrap().scan(&[("ada/Albums".to_string(), true)]);
    let (listed, on) = picks(&app, "ada").await;
    assert_eq!(listed, ["ada/Albums/Trip"], "the pick inside it follows");
    assert!(on.contains(&"ada/Albums/Trip".to_string()) && !on.iter().any(|f| f.starts_with("ada/Pics")), "{on:?}");
    assert_eq!(names(&app, "ada").await, ["Sally"], "parent renamed: still named");
    assert_eq!(shown(&app, "ada").await, 1);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn binning_the_photos_folder_drops_it_and_restoring_brings_it_back() {
    let (app, root, _) = named_in_trip("vis-root-bin").await;
    pick_only(&app, "ada/Pics").await;
    scan(&app);
    assert_eq!(send(&app, "DELETE", "/api/folders?path=ada%2FPics", Some("ada"), &[], "").await.status, 200);
    scan(&app);
    assert_eq!(shown(&app, "ada").await, 0, "binned: gone from Photos");
    assert_eq!(picks(&app, "ada").await.0, ["ada/Pics"], "the pick isn't moved into the Bin");
    assert_eq!(send(&app, "POST", "/api/bin/restore?space=ada&name=Pics", Some("ada"), &[], "").await.status, 200);
    scan(&app);
    let t = Instant::now();
    while shown(&app, "ada").await == 0 && t.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(shown(&app, "ada").await, 1, "restored: back in Photos");
    println!("restore names: {:?}", names(&app, "ada").await);
    let _ = std::fs::remove_dir_all(root);
}

/// Card 275/273: the scanner holds the store lock only while it applies one precomputed batch
/// of index changes, so even thousands of new or vanished pictures keep each hold short.
#[tokio::test]
async fn a_big_scan_holds_the_store_lock_only_briefly() {
    let (app, root, _) = one_picture("vis-lock-hold", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let _ = root;
    let ph = service(&app.store).unwrap();
    let dir = app.store.full("ada/Pics/Many");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..3000 {
        std::fs::write(dir.join(format!("p{i:05}.jpg")), [i as u8; 64]).unwrap();
    }
    let t = Instant::now();
    ph.scan(&[("ada/Pics".to_string(), true)]);
    let added = t.elapsed();
    std::fs::remove_dir_all(&dir).unwrap();
    ph.scan(&[("ada/Pics".to_string(), true)]);
    let us = LONGEST_SCAN_HOLD_US.load(Ordering::Acquire);
    eprintln!("LOCKHOLD275 3000 new + 3000 gone: longest hold {} ms (whole add scan {} ms)", us / 1000, added.as_millis());
    assert!(us < 2_000_000, "a batch held the store lock {us} µs");
}

/// Card 275, forced order: the scanner's walk sees the empty placeholder a Drive move claims the
/// new name with, the move then lands (file and row, under the store lock), and only then does the
/// scan apply what it saw. The moved picture keeps its read state, faces and name.
#[tokio::test]
async fn a_scan_that_saw_the_moves_placeholder_never_resets_the_moved_picture() {
    let (app, root, _) = named_in_trip("vis-placeholder").await;
    assert!(send(&app, "POST", "/api/folders?path=ada&name=Other", Some("ada"), &[], "").await.status < 300);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada%2FOther", Some("ada"), &[], "").await.status, 200);
    assert_eq!(names(&app, "ada").await, ["Sally"]);
    let (from, to) = ("ada/Pics/Trip/x.jpg", "ada/Other/x.jpg");
    std::fs::write(app.store.full(to), b"").unwrap(); // the move's claim on the name
    let store = crate::store::Store { root: app.store.root.clone(), keep: 3, spaces: true };
    let hook = move || {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::rename(store.full(from), store.full(to)).unwrap();
        file_moved(&store, from, to);
    };
    // Only this thread's scan takes the hook: when Photos' own background scanner took it, this
    // scan could apply the placeholder before the move ran and look before the move landed. In
    // the app a scan that indexes a placeholder first is fine: the move's file_moved replaces
    // that row with the moved picture's own.
    *SCAN_BEFORE_APPLY.lock().unwrap() = Some((app.store.root.clone(), std::thread::current().id(), Box::new(hook)));
    service(&app.store).unwrap().scan(&[("ada/Other".to_string(), true)]);
    assert!(SCAN_BEFORE_APPLY.lock().unwrap().is_none(), "the hook ran inside this scan");
    let row = service(&app.store).unwrap().all_rows().into_iter().find(|r| r.path == to).expect("row followed the move");
    assert_eq!(row.state, State::Ready, "the moved picture was not reset to be read again");
    assert_eq!(names(&app, "ada").await, ["Sally"], "still named right after the scan");
    assert_eq!(rows_of_x(&app), [to]);
    let _ = std::fs::remove_dir_all(root);
}

/// Card 275: a named picture moved by a transfer job (as across disks), optionally with a scan
/// while the job waits after its copy (the claim's empty file is at the new place then).
async fn moved_by_a_job(name: &str, scan_mid_job: bool) {
    use crate::store::job_test::*;
    let (app, root, id) = named_in_trip(name).await;
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"]);
    if scan_mid_job {
        pause_next(&app.store);
    }
    // Straight to the store on this thread (the HTTP route runs it on another, where the
    // test-only "across disks" switch is off).
    let job = move_as_job(&app.store, &format!("files/{id}/move?folder=ada/Pics"));
    if scan_mid_job {
        wait_job_copying(&app.store, &job);
        scan(&app);
        resume_job(&job);
    }
    assert_eq!(wait_job(&app.store, &job)["state"], "done");
    let rows = |app: &Shared| -> Vec<(String, State)> {
        service(&app.store).unwrap().all_rows().into_iter().filter(|r| r.path.ends_with("/x.jpg")).map(|r| (r.path, r.state)).collect()
    };
    assert_eq!(rows(&app), [("ada/Pics/x.jpg".to_string(), State::Ready)], "followed at once, still read");
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"], "moved by a job: still named");
    assert_eq!(shown(&app, "ada").await, 1);
    assert_eq!(rows(&app), [("ada/Pics/x.jpg".to_string(), State::Ready)], "one picture, still read");
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_named_picture_moved_by_a_transfer_job_keeps_its_name() {
    moved_by_a_job("vis-name-job", false).await;
}

#[tokio::test]
async fn a_scan_while_a_transfer_job_moves_a_named_picture_never_resets_it() {
    moved_by_a_job("vis-name-job-race", true).await;
}

/// Card 275: a transfer job killed at any point (store::job_test::MOVE_KILL_POINTS) is finished
/// or rolled back at restart; either way the picture keeps its Drive id, its one row and its
/// People name, and the redo never drops rows that had already followed.
async fn killed_job_redone(name: &str, folder: bool) {
    use crate::store::job_test::*;
    for (k, point) in MOVE_KILL_POINTS.into_iter().enumerate() {
        let (app, root, id) = named_in_trip(&format!("{name}-{k}")).await;
        assert!(send(&app, "POST", "/api/folders?path=ada%2FPics&name=Sub", Some("ada"), &[], "").await.status < 300);
        scan(&app);
        assert_eq!(names(&app, "ada").await, ["Sally"]);
        let (url, moved_to) = if folder {
            ("folders/move?path=ada/Pics/Trip&to=ada/Pics/Sub".to_string(), "ada/Pics/Sub/Trip/x.jpg")
        } else {
            (format!("files/{id}/move?folder=ada/Pics/Sub"), "ada/Pics/Sub/x.jpg")
        };
        move_killed_at(&app.store, &url, point);
        let to = if point.2 { moved_to } else { "ada/Pics/Trip/x.jpg" };
        let at = format!("killed at {point:?}");
        let rows = |app: &Shared| -> Vec<(String, State)> {
            service(&app.store).unwrap().all_rows().into_iter().filter(|r| r.path.ends_with("/x.jpg")).map(|r| (r.path, r.state)).collect()
        };
        assert!(root.join(to).is_file(), "on disk: {at}");
        assert_eq!(app.store.indexed(&id).as_deref(), Some(to), "the Drive id still resolves: {at}");
        assert_eq!(rows(&app), [(to.to_string(), State::Ready)], "the row followed: {at}");
        scan(&app);
        assert_eq!(rows(&app), [(to.to_string(), State::Ready)], "one picture, still read: {at}");
        assert_eq!(names(&app, "ada").await, ["Sally"], "still named: {at}");
        assert_eq!(shown(&app, "ada").await, 1, "{at}");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[tokio::test]
async fn a_folder_move_job_killed_at_any_point_keeps_the_names() {
    killed_job_redone("vis-name-redo-dir", true).await;
}

#[tokio::test]
async fn a_file_move_job_killed_at_any_point_keeps_the_name() {
    killed_job_redone("vis-name-redo-file", false).await;
}

/// Card 275: a many-file Move (a batch job, same disk) keeps the pictures' names.
#[tokio::test]
async fn named_pictures_moved_by_a_batch_job_keep_their_names() {
    let (app, root, id) = named_in_trip("vis-name-batch").await;
    scan(&app);
    let g = post(&app, "/api/files/batch?refused=%7B%7D", "ada", json!({"op": "move", "ids": [id], "folder": "ada/Pics"})).await;
    assert!(g.status < 300, "{}", g.json);
    let job = g.json["job"].as_str().expect("a batch job").to_string();
    let t = std::time::Instant::now();
    while get(&app, &format!("/api/files/batch/{job}"), Some("ada"), &[]).await.json["state"] == "running" {
        assert!(t.elapsed() < std::time::Duration::from_secs(120), "batch never ended");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let row = service(&app.store).unwrap().all_rows().into_iter().find(|r| r.path == "ada/Pics/x.jpg").map(|r| r.state);
    assert_eq!(row, Some(State::Ready), "followed at once, still read");
    scan(&app);
    assert_eq!(names(&app, "ada").await, ["Sally"], "moved by a batch: still named");
    assert_eq!(rows_of_x(&app), ["ada/Pics/x.jpg"]);
    let _ = std::fs::remove_dir_all(root);
}

// Card 341: adding a few new pictures to a big remembered answer must not copy the whole answer.

fn seen(n: usize) -> Option<super::albums::Seen> {
    Some((format!("id{n}"), format!("thumb{n}"), n.is_multiple_of(2)))
}

fn memo_of(n: usize) -> Vec<(String, Option<super::albums::Seen>)> {
    (0..n).map(|i| (format!("f{i}"), seen(i))).collect()
}

/// Runs `body` until no change to "who may see what" happened while it ran (other tests bump the
/// count at any time, and a put made under an older count is rightly thrown away).
///
/// Card 399: it waits for a quiet moment for up to 60 s (not 1 s: on a busy build machine the
/// other tests' shares and scans bump the count for longer than that); the checks inside `body`
/// are not loosened.
fn steady(mut body: impl FnMut(u64) -> bool) {
    let t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_secs(60) {
        let g = crate::listcache::vis_start();
        if body(g) && g == crate::listcache::vis_start() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the visibility count kept changing");
}

#[test]
fn adding_pictures_to_a_remembered_answer_keeps_it_in_place_and_keeps_the_old_ones() {
    steady(|g| {
        let key = format!("vc341-inplace-{g}-{:?}", std::thread::current().id());
        super::vis_cache::put(key.clone(), g, 0, None, memo_of(50));
        let Some(old) = super::vis_cache::get(&key, 0) else { return false };
        let (at, ptr) = (old.0, Arc::as_ptr(&old.1) as usize);
        super::vis_cache::put(key.clone(), g, 0, Some(old), vec![("new".into(), seen(999)), ("none".into(), None)]);
        let Some((at2, m)) = super::vis_cache::get(&key, 0) else { return false };
        assert_eq!(m.len(), 52, "every old picture is kept and both new ones added");
        assert_eq!(m.get("f7"), Some(&seen(7)));
        assert_eq!(m.get("new"), Some(&seen(999)));
        assert_eq!(m.get("none"), Some(&None), "a picture I may not see is remembered as None");
        assert_eq!(at2, at, "a later addition never makes the answer live longer");
        assert_eq!(Arc::as_ptr(&m) as usize, ptr, "the 50 remembered pictures were copied again");
        true
    });
}

#[test]
fn a_reader_holding_the_answer_never_sees_a_later_addition() {
    steady(|g| {
        let key = format!("vc341-snap-{g}-{:?}", std::thread::current().id());
        super::vis_cache::put(key.clone(), g, 0, None, memo_of(10));
        let Some(old) = super::vis_cache::get(&key, 0) else { return false };
        let reader = old.1.clone(); // another request still using the answer
        super::vis_cache::put(key.clone(), g, 0, Some(old), vec![("late".into(), seen(1))]);
        assert_eq!(reader.len(), 10, "the reader's snapshot is unchanged");
        assert!(!reader.contains_key("late"));
        let Some((_, now)) = super::vis_cache::get(&key, 0) else { return false };
        assert_eq!(now.len(), 11);
        assert!(now.contains_key("late"));
        true
    });
}

#[test]
fn an_answer_worked_out_under_an_older_count_is_thrown_away() {
    let key = format!("vc341-stale-{:?}", std::thread::current().id());
    let g = crate::listcache::vis_start();
    super::vis_cache::put(key.clone(), g.wrapping_sub(1), 0, None, memo_of(3));
    assert!(super::vis_cache::get(&key, 0).is_none());
}

/// 100k pictures: `cargo test --release -- --ignored vc341_timing --nocapture`
#[test]
#[ignore]
fn vc341_timing_100k() {
    let mut ms = Vec::new();
    for round in 0..12 {
        steady(|g| {
            let key = format!("vc341-time-{g}-{round}");
            super::vis_cache::put(key.clone(), g, 0, None, memo_of(100_000));
            let Some(old) = super::vis_cache::get(&key, 0) else { return false };
            let t = std::time::Instant::now();
            super::vis_cache::put(key, g, 0, Some(old), vec![("new".into(), seen(1))]);
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            true
        });
    }
    ms.sort_by(|a, b| a.total_cmp(b));
    println!("VC341 put(+1 of 100k): median {:.3} ms, q1 {:.3}, q3 {:.3}", ms[6], ms[3], ms[9]);
}

#[test]
fn an_answer_from_before_a_count_change_is_never_given_out_nor_extended_for_anyone() {
    let key = format!("vc341-bump-{:?}", std::thread::current().id());
    // Any count change after the answer was worked out (a share removed, an account changed).
    let mut done = false;
    for _ in 0..50 {
        let g = crate::listcache::vis_start();
        super::vis_cache::put(key.clone(), g, 0, None, memo_of(5));
        let Some(old) = super::vis_cache::get(&key, 0) else { continue };
        crate::listcache::changed();
        super::vis_cache::put(key.clone(), g, 0, Some(old), vec![("late".into(), seen(1))]);
        assert!(super::vis_cache::get(&key, 0).is_none(), "an answer kept under an older count is never used again");
        done = true;
        break;
    }
    assert!(done);
}

/// Card 341 (follow-up): the entry was replaced between `get` and `put`. The old answer is
/// copied (never added to in place: the entry now is someone else's), it keeps ITS start time
/// and gets the new pictures, and the replaced entry's own pictures are not mixed in.
/// Mutants: `Arc::ptr_eq` check removed (adds to the new entry, with its later start time);
/// the copy path starting a fresh clock.
#[test]
fn an_entry_replaced_between_get_and_put_is_copied_with_the_old_start_time_and_the_new_pictures() {
    steady(|g| {
        let key = format!("vc341-replaced-{g}-{:?}", std::thread::current().id());
        super::vis_cache::put(key.clone(), g, 0, None, memo_of(10));
        let Some(old) = super::vis_cache::get(&key, 0) else { return false };
        std::thread::sleep(std::time::Duration::from_millis(2)); // only so the replacement's clock is later
        // Another request replaces the entry meanwhile (a different answer, a later start time).
        super::vis_cache::put(key.clone(), g, 0, None, vec![("other".into(), seen(5))]);
        let Some((replaced_at, _)) = super::vis_cache::get(&key, 0) else { return false };
        assert!(replaced_at > old.0, "the replacement starts later");
        let first_at = old.0;
        super::vis_cache::put(key.clone(), g, 0, Some(old), vec![("new".into(), seen(99))]);
        let Some((at, m)) = super::vis_cache::get(&key, 0) else { return false };
        assert_eq!(at, first_at, "the copy keeps the old answer's start time");
        assert_eq!(m.len(), 11, "the old answer's 10 pictures plus the new one");
        assert_eq!(m.get("new"), Some(&seen(99)));
        assert_eq!(m.get("f3"), Some(&seen(3)));
        assert!(!m.contains_key("other"), "the replaced entry's pictures are not added to");
        true
    });
}

/// Card 341 (follow-up): an addition in place never revives an answer past `TTL`. Mutant: the
/// in-place addition restarts the entry's clock.
#[test]
fn an_in_place_addition_to_an_expired_answer_leaves_it_expired() {
    steady(|g| {
        let key = format!("vc341-ttl-{g}-{:?}", std::thread::current().id());
        super::vis_cache::put(key.clone(), g, 0, None, memo_of(5));
        let Some(old) = super::vis_cache::get(&key, 0) else { return false };
        // The answer is 31 s old: past the 30 s memory (`get` was just before it).
        super::vis_cache::backdate(&key, std::time::Duration::from_secs(31));
        super::vis_cache::put(key.clone(), g, 0, Some(old), vec![("late".into(), seen(1))]);
        assert!(super::vis_cache::get(&key, 0).is_none(), "an addition made an expired answer fresh again");
        true
    });
}

/// Card 345 S3 review: a file watcher report must REPLACE an account's People answer, never add
/// another one next to it (up to 64 big answers piled up when the count was part of the key).
#[tokio::test]
async fn watcher_reports_leave_one_people_answer_per_account() {
    let (app, root, _) = one_picture("vis-epoch-one", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let under = app.store.root.display().to_string();
    assert_eq!(shown(&app, "ada").await, 1);
    for _ in 0..5 {
        app.store.forget_listing("ada");
        assert_eq!(shown(&app, "ada").await, 1);
        assert_eq!(shown(&app, "bob").await, 0);
    }
    let n = super::vis_cache::entries_under(&under);
    assert!(n <= 2, "one answer per account (ada, bob), found {n}");
    let _ = std::fs::remove_dir_all(root);
}

/// Card 345 S3 review: an answer kept under an older listing count is a miss and is replaced by
/// the next put; the newer one is served; a put made under an older count never wins.
#[test]
fn an_answer_kept_under_another_listing_count_is_never_served() {
    steady(|g| {
        let key = format!("vc345-epoch-{g}-{:?}", std::thread::current().id());
        super::vis_cache::put(key.clone(), g, 7, None, memo_of(3));
        if super::vis_cache::get(&key, 7).is_none() || super::vis_cache::get(&key, 8).is_some() {
            return false;
        }
        assert!(super::vis_cache::get(&key, 6).is_none(), "an older count is a miss too");
        super::vis_cache::put(key.clone(), g, 8, None, memo_of(5));
        let Some((_, m)) = super::vis_cache::get(&key, 8) else { return false };
        assert_eq!(m.len(), 5, "replaced, not added beside");
        assert!(super::vis_cache::get(&key, 7).is_none(), "the old count is gone");
        super::vis_cache::entries_under(&key) == 1
    });
}
