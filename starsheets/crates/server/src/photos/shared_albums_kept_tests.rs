//! Shared albums: a sharing save is kept whole or not at all (card 550), and an account's removal
//! says it when an album's member list couldn't be saved (card 512). Through the router.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// Ann's album "Trip" with Bob a Viewer and Cat an Editor, open to anyone signed in with the link.
fn world(name: &str) -> (Shared, std::path::PathBuf) {
    let s = Store { root: tmp(name), keep: 3, spaces: true };
    for u in ["boss", "ann", "bob", "cat", "dan"] {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
        std::fs::create_dir_all(s.full(u)).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let album =
        json!({"id": "t1", "name": "Trip", "files": [], "members": [["bob", "viewer"], ["cat", "editor"]], "link": true, "added": {"f1": "bob"}});
    assert!(albums::save_for(&app, "ann", vec![album]).is_ok());
    let path = albums::path_for(&app.store, "ann");
    (app, path)
}

/// While this folder stands, `path` can't be saved (its temporary file can't be made).
fn block_saves(path: &std::path::Path) -> std::path::PathBuf {
    let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::create_dir_all(tmp.join("x")).unwrap();
    tmp
}

const URL: &str = "/api/photos/albums/ann/t1";

/// (members, link) as the file has them.
fn kept(app: &Shared) -> (Value, Value) {
    let al = albums::load_for(app, "ann").remove(0);
    (al["members"].clone(), al["link"].clone())
}

#[tokio::test]
async fn an_albums_link_and_people_are_saved_together_or_not_at_all() {
    let (app, path) = world("album-together");
    let before = kept(&app);
    let body = json!({"people": {"bob": "remove", "dan": "viewer"}, "link": false});
    let blocked = block_saves(&path);
    assert_eq!(post(&app, &format!("{URL}/members"), "ann", body.clone()).await.status, 500);
    assert_eq!(kept(&app), before, "nothing of it");
    std::fs::remove_dir_all(blocked).unwrap();
    // Only the owner changes the link: nothing of the request is kept; sent back as it is, it changes nothing.
    let r = post(&app, &format!("{URL}/members"), "cat", json!({"people": {"dan": "viewer"}, "link": false})).await;
    assert_eq!((r.status, kept(&app)), (403, before.clone()), "{}", r.json);
    let r = post(&app, &format!("{URL}/members"), "cat", json!({"people": {"bob": "viewer"}, "link": true})).await;
    assert_eq!((r.status, kept(&app)), (200, before), "{}", r.json);
    // The same request again, now that it can be saved.
    let r = post(&app, &format!("{URL}/members"), "ann", body).await;
    assert_eq!((r.status, &r.json["link"]), (200, &json!(false)), "{}", r.json);
    assert_eq!(kept(&app), (json!([["cat", "editor"], ["dan", "viewer"]]), json!(false)));
    assert_eq!(get(&app, URL, Some("bob"), &[]).await.status, 404);
}

#[tokio::test]
async fn an_account_whose_album_lists_cant_be_saved_stays_and_can_be_removed_again() {
    let (app, path) = world("album-leave");
    let remove = async || send(&app, "DELETE", "/api/users?username=bob", Some("boss"), &[], "").await;
    let has = || auth::users(&app.store).iter().any(|u| u.username == "bob");
    let blocked = block_saves(&path);
    let r = remove().await;
    assert!(r.status >= 400, "it is said: {}", r.json);
    assert!(has(), "the account stays, so that it can be removed again");
    std::fs::remove_dir_all(blocked).unwrap();
    // An album list that can't be read is not an empty one.
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, b"{\"albums\": [{\"id\"").unwrap();
    let r = remove().await;
    assert!(r.status >= 400 && has(), "unreadable: refused");
    let why = r.json["error"].as_str().unwrap();
    assert!(why.contains("ann's albums") && why.contains("still there"), "whose list it is, so that it can be mended: {why}");
    std::fs::write(&path, good).unwrap();
    let r = remove().await;
    assert_eq!((r.status, has()), (200, false), "{}", r.json);
    let al = albums::load_for(&app, "ann").remove(0);
    assert_eq!((&al["members"], &al["added"]), (&json!([["cat", "editor"]]), &json!({})));
}

/// The account is gone, but its own albums' file couldn't go: that is said.
#[tokio::test]
async fn an_account_whose_own_albums_cant_go_is_said_to_be_unfinished() {
    let (app, _) = world("album-own");
    std::fs::create_dir_all(albums::path_for(&app.store, "bob").join("x")).unwrap();
    let r = send(&app, "DELETE", "/api/users?username=bob", Some("boss"), &[], "").await;
    assert!(r.status == 400 && r.json["error"].as_str().unwrap().contains("may not all be put away"), "{}", r.json);
    assert!(!auth::users(&app.store).iter().any(|u| u.username == "bob"));
}
