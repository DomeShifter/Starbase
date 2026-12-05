//! Card 257: the per-account visibility memory (vis_cache.rs) never shows a picture to someone
//! who may not see it, and every change to who may see a picture shows on the next request.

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
async fn one_account_never_sees_anothers_pictures_through_the_memory_and_sharing_shows_at_once() {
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
    // Shared with Bob: he sees it on his very next request (his answer was remembered as "none").
    let g = post(&app, &format!("/api/files/{id}/sharing"), "ada", json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(shown(&app, "bob").await, 1);
    assert_eq!(get(&app, &format!("/api/photos/people/{entry}"), Some("bob"), &[]).await.status, 200);
    // People's own saves (naming) keep the memory: Bob still sees it, Ada too.
    assert_eq!(post(&app, &format!("/api/photos/people/{entry}/name"), "ada", json!({"name": "Sally"})).await.status, 200);
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 1));
    // Unshared: gone for Bob at once, still Ada's.
    let g = post(&app, &format!("/api/files/{id}/sharing"), "ada", json!({"people": {"bob": "remove"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!((shown(&app, "ada").await, shown(&app, "bob").await), (1, 0));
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
        ph.with_db(|ix| faces::give_back(ix, id, p)).unwrap();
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
