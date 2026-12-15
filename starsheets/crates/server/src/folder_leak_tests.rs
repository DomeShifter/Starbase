//! Card 356 S1b: someone with no access to a folder can't tell it exists. For each route that
//! names a folder (by path or by id), Bob gets the very same status and body for Ann's real,
//! unshared folder as for a folder that was never made; Ann (the owner) still gets her answer.

use serde_json::{Value, json};

use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// A signed-in account `name`.
async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let pw = format!("{name}{name}pass");
    let r = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": pw})).await;
    assert_eq!(r.status, 200, "add {name}: {}", r.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": pw})).await)
}

struct World {
    app: Shared,
    ip: String,
    ann: String,
    bob: String,
    /// Ann's real folder, shared with nobody: its path and its id.
    path: String,
    id: String,
}

/// Ann owns `ann/Private` (shared with nobody); Bob is another account on the same server.
async fn world() -> World {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let r = send(&app, &ip, "POST", "/api/folders?path=ann&name=Private", &ann, &[], vec![]).await;
    assert!(r.status < 300, "make the folder: {} {}", r.status, r.json);
    let path = "ann/Private".to_string();
    let id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| *p == path).map(|(id, _)| id).expect("folder id");
    World { app, ip, ann, bob, path, id }
}

impl World {
    async fn ask(&self, who: &str, method: &str, uri: &str, body: Value) -> Got {
        send(&self.app, &self.ip, method, uri, who, &[], serde_json::to_vec(&body).unwrap()).await
    }

    /// Bob's answer for Ann's real folder and for a made-up one must be byte for byte the same
    /// (status and body), and a 404.
    async fn same_for_bob(&self, method: &str, real: &str, fake: &str, body: Value) {
        let a = self.ask(&self.bob, method, real, body.clone()).await;
        let b = self.ask(&self.bob, method, fake, body).await;
        let show = |g: &Got| format!("{} {}", g.status, String::from_utf8_lossy(&g.bytes));
        assert_eq!(show(&a), show(&b), "{method} {real}: Bob can tell Ann's real folder from a made-up one");
        assert_eq!(a.status, 404, "{method} {real}: {}", show(&a));
    }
}

fn by_path(route: &str, path: &str) -> String {
    format!("/api/folders/{route}?path={}", enc(path))
}

#[tokio::test]
async fn folder_sharing_read_does_not_tell_bob_the_folder_exists() {
    let w = world().await;
    w.same_for_bob("GET", &by_path("sharing", &w.path), &by_path("sharing", "ann/Nothing"), json!(null)).await;
    let r = w.ask(&w.ann, "GET", &by_path("sharing", &w.path), json!(null)).await;
    assert_eq!(r.status, 200, "owner reads: {}", r.json);
}

#[tokio::test]
async fn folder_sharing_save_does_not_tell_bob_the_folder_exists() {
    let w = world().await;
    let body = json!({"people": {"bob": "edit"}});
    w.same_for_bob("POST", &by_path("sharing", &w.path), &by_path("sharing", "ann/Nothing"), body.clone()).await;
    let r = w.ask(&w.ann, "GET", &by_path("sharing", &w.path), json!(null)).await;
    assert!(!r.json.to_string().contains("\"bob\""), "Bob's save changed nothing: {}", r.json);
    let r = w.ask(&w.ann, "POST", &by_path("sharing", &w.path), json!({"people": {"bob": "view"}})).await;
    assert_eq!(r.status, 200, "owner shares: {}", r.json);
}

#[tokio::test]
async fn folder_star_does_not_tell_bob_the_folder_exists() {
    let w = world().await;
    w.same_for_bob("POST", &by_path("star", &w.path), &by_path("star", "ann/Nothing"), json!({"on": true})).await;
    let r = w.ask(&w.ann, "POST", &by_path("star", &w.path), json!({"on": true})).await;
    assert_eq!(r.status, 200, "owner stars: {}", r.json);
}

#[tokio::test]
async fn folder_colour_does_not_tell_bob_the_folder_exists() {
    let w = world().await;
    let body = json!({"colour": "red"});
    w.same_for_bob("POST", &by_path("colour", &w.path), &by_path("colour", "ann/Nothing"), body.clone()).await;
    let r = w.ask(&w.ann, "POST", &by_path("colour", &w.path), body).await;
    assert_eq!(r.status, 200, "owner colours: {}", r.json);
}

#[tokio::test]
async fn photos_folder_id_does_not_tell_bob_the_folder_exists() {
    let w = world().await;
    let real = format!("/api/photos?folder_id={}", w.id);
    w.same_for_bob("GET", &real, "/api/photos?folder_id=nosuchfolderid", json!(null)).await;
    let r = w.ask(&w.ann, "GET", &real, json!(null)).await;
    assert_eq!(r.status, 200, "owner lists: {}", r.json);
}

#[tokio::test]
async fn photos_switch_by_folder_id_does_not_tell_bob_the_folder_exists() {
    let w = world().await;
    let real = format!("/api/photos/enable?folder_id={}", w.id);
    w.same_for_bob("POST", &real, "/api/photos/enable?folder_id=nosuchfolderid", json!(null)).await;
    let r = w.ask(&w.ann, "POST", &real, json!(null)).await;
    assert_eq!(r.status, 200, "owner turns Photos on: {}", r.json);
}
