//! Card 355 S2: share notices, every case through the real router (data checklist class 10), one
//! test per role: the owner (Ann), the recipients (Bob: file, Cat: folder, Dan: notebook) and a
//! stranger (Eve).

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};
use crate::{App, Shared};

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn password(name: &str) -> String {
    format!("{name}{name}pass")
}

/// A signed-in account `name` shown as `display`.
async fn account(app: &Shared, ip: &str, boss: &str, name: &str, display: &str) -> String {
    let r = post(app, ip, "/api/users", boss, json!({"username": name, "name": display, "password": password(name)})).await;
    assert_eq!(r.status, 200, "add {name}: {}", r.json);
    login(app, ip, name).await
}

async fn login(app: &Shared, ip: &str, name: &str) -> String {
    let c = cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": password(name)})).await);
    assert!(!c.is_empty(), "{name} signs in");
    // Their space is made on first use of the Drive.
    assert_eq!(send(app, ip, "GET", "/api/files", &c, &[], vec![]).await.status, 200);
    c
}

async fn notices(app: &Shared, ip: &str, who: &str) -> Vec<Value> {
    let g = send(app, ip, "GET", "/api/share-notices", who, &[], vec![]).await;
    assert_eq!(g.status, 200, "notices: {}", g.json);
    g.json["notices"].as_array().cloned().unwrap_or_else(|| panic!("a list: {}", g.json))
}

async fn clear(app: &Shared, ip: &str, who: &str, item: &str, key: &str) -> Got {
    send(app, ip, "DELETE", "/api/share-notices", who, &[], serde_json::to_vec(&json!({"item": item, "key": key})).unwrap()).await
}

struct Cast {
    app: Shared,
    ip: String,
    /// The server owner (Owner rights on every account's files).
    boss: String,
    ann: String,
    bob: String,
    cat: String,
    dan: String,
    eve: String,
    /// `ann/Team/Plan.csv`
    file: String,
    /// `ann/Team`'s folder id
    folder: String,
    notebook: String,
}

/// Ann's folder `ann/Team` with `Plan.csv` in it, and her notebook "Plans"; nothing shared yet.
async fn cast() -> Cast {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann", "Ann Lee").await;
    let bob = account(&app, &ip, &boss, "bob", "Bob").await;
    let cat = account(&app, &ip, &boss, "cat", "Cat").await;
    let dan = account(&app, &ip, &boss, "dan", "Dan").await;
    let eve = account(&app, &ip, &boss, "eve", "Eve").await;
    assert!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Team", &ann, &[], vec![]).await.status < 300);
    let url = format!("/api/files?name=Plan.csv&as_is=1&folder={}", enc("ann/Team"));
    let r = send(&app, &ip, "POST", &url, &ann, &[], b"a\n".to_vec()).await;
    let file = r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string();
    let folder = app.store.folder_index().iter().find(|(_, p)| p.as_str() == "ann/Team").map(|(id, _)| id.clone()).expect("folder id");
    let n = post(&app, &ip, "/api/notes", &ann, json!({"name": "Plans"})).await;
    let notebook = n.json["id"].as_str().unwrap_or_else(|| panic!("notebook: {}", n.json)).to_string();
    Cast { app, ip, boss, ann, bob, cat, dan, eve, file, folder, notebook }
}

impl Cast {
    async fn share_file(&self, who: &str, body: Value) -> Got {
        post(&self.app, &self.ip, &format!("/api/files/{}/sharing", self.file), who, body).await
    }
    async fn share_folder(&self, who: &str, body: Value) -> Got {
        post(&self.app, &self.ip, &format!("/api/folders/sharing?path={}", enc("ann/Team")), who, body).await
    }
    async fn share_notebook(&self, who: &str, body: Value) -> Got {
        send(&self.app, &self.ip, "PUT", &format!("/api/notes/{}/share", self.notebook), who, &[], body.to_string().into_bytes()).await
    }
    async fn notices(&self, who: &str) -> Vec<Value> {
        notices(&self.app, &self.ip, who).await
    }
    /// Ann gives Bob the file, Cat the folder and Dan the notebook (Can view).
    async fn share_all(&self) {
        assert_eq!(self.share_file(&self.ann, json!({"people": {"bob": "view"}})).await.status, 200);
        assert_eq!(self.share_folder(&self.ann, json!({"people": {"cat": "view"}})).await.status, 200);
        let r = self.share_notebook(&self.ann, json!({"people": {"dan": "view"}})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
}

fn keys(list: &[Value]) -> Vec<(String, String)> {
    list.iter().map(|n| (n["item"].as_str().unwrap_or("").to_string(), n["key"].as_str().unwrap_or("").to_string())).collect()
}

// Done when 1: each recipient sees exactly their own notice, the owner and a stranger none.
#[tokio::test]
async fn each_person_given_access_gets_one_notice_and_nobody_else_does() {
    let c = cast().await;
    c.share_all().await;
    let bob = c.notices(&c.bob).await;
    assert_eq!(keys(&bob), vec![("file".to_string(), c.file.clone())], "{bob:?}");
    assert_eq!((bob[0]["name"].as_str(), bob[0]["by"].as_str(), bob[0]["role"].as_str()), (Some("Plan.csv"), Some("Ann Lee"), Some("view")));
    let cat = c.notices(&c.cat).await;
    assert_eq!(keys(&cat), vec![("folder".to_string(), c.folder.clone())], "{cat:?}");
    assert_eq!((cat[0]["name"].as_str(), cat[0]["by"].as_str()), (Some("Team"), Some("Ann Lee")));
    let dan = c.notices(&c.dan).await;
    assert_eq!(keys(&dan), vec![("notebook".to_string(), c.notebook.clone())], "{dan:?}");
    assert_eq!((dan[0]["name"].as_str(), dan[0]["by"].as_str()), (Some("Plans"), Some("Ann Lee")));
    assert!(c.notices(&c.ann).await.is_empty(), "the owner is never told");
    assert!(c.notices(&c.eve).await.is_empty(), "a stranger is never told");
    // No path or username of the sharer goes out: only the item's name and the display name.
    let text = serde_json::to_string(&bob).unwrap();
    assert!(!text.contains("ann/") && !text.contains("\"ann\""), "{text}");
    // Signed out: sign in first.
    assert_eq!(send(&c.app, &c.ip, "GET", "/api/share-notices", "", &[], vec![]).await.status, 401);
}

// Done when 2: nothing for a removal, a role change, General access, the owner row, the caller
// themselves, or a quiet (Undo) save.
#[tokio::test]
async fn only_an_add_tells_anyone() {
    let c = cast().await;
    // Positive control: the same read sees a notice when one is written.
    assert_eq!(c.share_file(&c.ann, json!({"people": {"bob": "edit"}})).await.status, 200);
    assert_eq!(c.notices(&c.bob).await.len(), 1);
    assert_eq!(clear(&c.app, &c.ip, &c.bob, "file", &c.file).await.status, 200);
    assert!(c.notices(&c.bob).await.is_empty());
    // A role change (edit -> view) and back: nothing.
    assert_eq!(c.share_file(&c.ann, json!({"people": {"bob": "view"}})).await.status, 200);
    assert_eq!(c.share_file(&c.ann, json!({"people": {"bob": "edit"}})).await.status, 200);
    assert!(c.notices(&c.bob).await.is_empty(), "a role change tells nobody");
    // General access and the owner's own row: nothing, for anyone.
    assert_eq!(c.share_file(&c.ann, json!({"link": "view", "people": {"ann": "edit"}})).await.status, 200);
    for who in [&c.ann, &c.bob, &c.cat, &c.eve] {
        assert!(c.notices(who).await.is_empty(), "General access tells nobody");
    }
    // Bob (Can change) adds Cat: Cat is told, by Bob; Bob, the caller, is not told anything.
    assert_eq!(c.share_file(&c.bob, json!({"people": {"cat": "view"}})).await.status, 200);
    let cat = c.notices(&c.cat).await;
    assert_eq!((cat.len(), cat[0]["by"].as_str()), (1, Some("Bob")), "{cat:?}");
    assert!(c.notices(&c.bob).await.is_empty(), "the caller is never told");
    // A quiet save (the apps' Undo) adds Dan back without a notice.
    assert_eq!(c.share_file(&c.ann, json!({"people": {"dan": "view"}, "quiet": true})).await.status, 200);
    assert!(c.notices(&c.dan).await.is_empty(), "Undo tells nobody");
    let r = send(&c.app, &c.ip, "GET", &format!("/api/files/{}/sharing", c.file), &c.ann, &[], vec![]).await;
    assert!(r.json["people"].as_array().unwrap().iter().any(|p| p["username"] == "dan"), "the quiet save still saved: {}", r.json);
    // A removal: nothing new (Cat's own notice goes, see below, but nobody gets a new one).
    assert_eq!(c.share_file(&c.ann, json!({"people": {"cat": "remove"}})).await.status, 200);
    for who in [&c.ann, &c.bob, &c.cat, &c.dan] {
        assert!(c.notices(who).await.is_empty(), "a removal tells nobody");
    }
}

// Done when 3: removed (or undone) before reading -> gone; added again -> exactly one.
#[tokio::test]
async fn a_removed_person_loses_the_notice_and_a_re_add_gives_one() {
    let c = cast().await;
    c.share_all().await;
    assert_eq!(c.share_file(&c.ann, json!({"people": {"bob": "remove"}})).await.status, 200);
    assert_eq!(c.share_folder(&c.ann, json!({"people": {"cat": "remove"}, "quiet": true})).await.status, 200);
    assert_eq!(c.share_notebook(&c.ann, json!({"people": {"dan": "remove"}})).await.status, 200);
    for who in [&c.bob, &c.cat, &c.dan] {
        assert!(c.notices(who).await.is_empty(), "no notice names an item they lost");
    }
    // Added again (twice): one notice each, never a duplicate.
    c.share_all().await;
    assert_eq!(c.share_file(&c.ann, json!({"people": {"bob": "remove"}})).await.status, 200);
    assert_eq!(c.share_file(&c.ann, json!({"people": {"bob": "view"}})).await.status, 200);
    assert_eq!(keys(&c.notices(&c.bob).await), vec![("file".to_string(), c.file.clone())]);
    assert_eq!(c.notices(&c.cat).await.len(), 1);
    assert_eq!(c.notices(&c.dan).await.len(), 1);
}

// Done when 4: a rename shows the new name; binned or moved into a shared drive -> gone.
#[tokio::test]
async fn the_notice_follows_the_item_and_never_names_one_out_of_reach() {
    let c = cast().await;
    c.share_all().await;
    let r = send(&c.app, &c.ip, "POST", &format!("/api/files/{}/rename?name=Budget.csv", c.file), &c.ann, &[], vec![]).await;
    assert!(r.status < 300, "rename: {}", r.json);
    assert_eq!(c.notices(&c.bob).await[0]["name"].as_str(), Some("Budget.csv"));
    let r = send(&c.app, &c.ip, "POST", &format!("/api/folders/rename?path={}&name=Crew", enc("ann/Team")), &c.ann, &[], vec![]).await;
    assert!(r.status < 300, "folder rename: {}", r.json);
    assert_eq!(c.notices(&c.cat).await[0]["name"].as_str(), Some("Crew"));
    let r = post(&c.app, &c.ip, &format!("/api/notes/{}/rename", c.notebook), &c.ann, json!({"name": "Ideas"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(c.notices(&c.dan).await[0]["name"].as_str(), Some("Ideas"));
    // The file to the Bin: gone from Bob's list.
    assert!(send(&c.app, &c.ip, "DELETE", &format!("/api/files/{}", c.file), &c.ann, &[], vec![]).await.status < 300);
    assert!(c.notices(&c.bob).await.is_empty(), "a binned file is never named");
    // The folder into a shared drive: its shares end, so Cat's notice goes.
    let d = post(&c.app, &c.ip, "/api/drives", &c.ann, json!({"name": "Team drive"})).await;
    let drive = d.json["id"].as_str().unwrap_or_else(|| panic!("drive: {}", d.json)).to_string();
    let m = send(&c.app, &c.ip, "POST", &format!("/api/folders/move?path={}&to=%2B{drive}", enc("ann/Crew")), &c.ann, &[], vec![]).await;
    assert_eq!(m.status, 200, "folder in: {}", m.json);
    assert!(c.notices(&c.cat).await.is_empty(), "a folder moved into a drive is never named");
    // The notebook to Notes' Bin: gone from Dan's list.
    let b = send(&c.app, &c.ip, "DELETE", &format!("/api/notes/{}", c.notebook), &c.ann, &[], vec![]).await;
    assert!(b.status < 300, "notebook to the Bin: {}", b.json);
    assert!(c.notices(&c.dan).await.is_empty(), "a binned notebook is never named");
}

// Done when 5: DELETE clears only that notice, only in the caller's own list.
#[tokio::test]
async fn clearing_touches_only_my_own_named_notice() {
    let c = cast().await;
    c.share_all().await;
    // Bob also gets the folder: two notices.
    assert_eq!(c.share_folder(&c.ann, json!({"people": {"bob": "view"}})).await.status, 200);
    assert_eq!(c.notices(&c.bob).await.len(), 2);
    // Bob names Cat's folder notice: it clears only his own folder notice; Cat keeps hers.
    assert_eq!(clear(&c.app, &c.ip, &c.bob, "folder", &c.folder).await.status, 200);
    assert_eq!(keys(&c.notices(&c.bob).await), vec![("file".to_string(), c.file.clone())]);
    assert_eq!(keys(&c.notices(&c.cat).await), vec![("folder".to_string(), c.folder.clone())], "Cat's notice is hers");
    // Eve, a stranger, can name anything: nothing of anyone else's changes.
    assert_eq!(clear(&c.app, &c.ip, &c.eve, "file", &c.file).await.status, 200);
    assert_eq!(c.notices(&c.bob).await.len(), 1);
    assert!(c.notices(&c.eve).await.is_empty());
    // A bad request clears nothing.
    for body in [json!({}), json!({"item": "file"}), json!({"item": "album", "key": c.file}), json!({"key": c.file})] {
        let r = send(&c.app, &c.ip, "DELETE", "/api/share-notices", &c.bob, &[], serde_json::to_vec(&body).unwrap()).await;
        assert_eq!(r.status, 400, "{body}");
    }
    assert_eq!(c.notices(&c.bob).await.len(), 1);
    assert_eq!(clear(&c.app, &c.ip, &c.bob, "file", &c.file).await.status, 200);
    assert!(c.notices(&c.bob).await.is_empty());
    assert_eq!(send(&c.app, &c.ip, "DELETE", "/api/share-notices", "", &[], vec![]).await.status, 401);
}

// Done when 6: a notice that can't be written never fails or undoes the share.
#[tokio::test]
async fn a_notice_that_cant_be_written_leaves_the_share_saved() {
    let c = cast().await;
    // Bob's settings file can't be read (a folder in its place).
    let people = c.app.store.meta().join("people");
    std::fs::create_dir_all(people.join("bob.json")).unwrap();
    let r = c.share_file(&c.ann, json!({"people": {"bob": "view", "cat": "view"}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["people"].as_array().unwrap().iter().any(|p| p["username"] == "bob"), "{}", r.json);
    assert_eq!(c.notices(&c.cat).await.len(), 1, "the others are still told");
    assert_eq!(send(&c.app, &c.ip, "GET", &format!("/api/files/{}", c.file), &c.bob, &[], vec![]).await.status, 200, "Bob has it");
}

// Done when 2 (the caller themselves): the server owner, who has Owner rights on Ann's file,
// adds himself: he is not told; adding Bob in the same save tells Bob (positive control).
#[tokio::test]
async fn the_caller_adding_themselves_is_never_told() {
    let c = cast().await;
    let r = c.share_file(&c.boss, json!({"people": {"boss": "view", "bob": "view"}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["people"].as_array().unwrap().iter().any(|p| p["username"] == "boss"), "boss is on the share: {}", r.json);
    assert!(c.notices(&c.boss).await.is_empty(), "the caller is never told about their own add");
    let bob = c.notices(&c.bob).await;
    assert_eq!((bob.len(), bob[0]["by"].as_str()), (1, Some("Boss")), "{bob:?}");
}

// Clearing and re-adding match the item kind AND the key: a file and a folder with the same key
// are two notices, and clearing one leaves the other.
#[test]
fn a_notice_is_one_kind_and_one_key() {
    let app = crate::tests::app(true);
    told(&app.store, "bob", "file", "same", "ann", Role::View).unwrap();
    told(&app.store, "bob", "folder", "same", "ann", Role::View).unwrap();
    told(&app.store, "bob", "file", "other", "ann", Role::View).unwrap();
    let stored = |s: &Store| -> Vec<(String, String)> {
        let p = crate::spaces::prefs_for_display(s, "bob");
        p[KEY].as_array().unwrap().iter().map(|n| (n["item"].as_str().unwrap().to_string(), n["key"].as_str().unwrap().to_string())).collect()
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(stored(&app.store), vec![pair("file", "same"), pair("folder", "same"), pair("file", "other")]);
    // `super::clear`: this file's own `clear` is the HTTP helper.
    super::clear(&app.store, "bob", "file", "same").unwrap();
    assert_eq!(stored(&app.store), vec![pair("folder", "same"), pair("file", "other")]);
    told(&app.store, "bob", "folder", "same", "cat", Role::Edit).unwrap();
    assert_eq!(stored(&app.store), vec![pair("file", "other"), pair("folder", "same")], "replaced, never doubled");
}

// Done when 7: at most CAP notices, the newest kept.
#[test]
fn the_list_keeps_the_newest_fifty() {
    let app = crate::tests::app(true);
    for i in 0..60 {
        told(&app.store, "bob", "file", &format!("k{i:02}"), "ann", Role::View).unwrap();
    }
    // Adding one already there again replaces it (moves it to the end), never a duplicate.
    told(&app.store, "bob", "file", "k30", "ann", Role::View).unwrap();
    let stored = crate::spaces::prefs_for_display(&app.store, "bob");
    let got: Vec<&str> = stored[KEY].as_array().unwrap().iter().map(|n| n["key"].as_str().unwrap()).collect();
    let mut want: Vec<String> = (10..60).filter(|i| *i != 30).map(|i| format!("k{i:02}")).collect();
    want.push("k30".into());
    assert_eq!(got, want);
    assert_eq!(got.len(), CAP);
}

// The notices are in the person's file, not in memory: they survive a restart.
#[tokio::test]
async fn notices_survive_a_restart() {
    let c = cast().await;
    c.share_all().await;
    let again: Shared = Arc::new(App {
        store: crate::store::Store { root: c.app.store.root.clone(), keep: 3, spaces: true },
        base: c.app.base.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let bob = login(&again, &c.ip, "bob").await;
    assert_eq!(keys(&notices(&again, &c.ip, &bob).await), vec![("file".to_string(), c.file.clone())]);
    let eve = login(&again, &c.ip, "eve").await;
    assert!(notices(&again, &c.ip, &eve).await.is_empty());
}
