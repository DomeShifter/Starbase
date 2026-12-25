//! Card 355 S1: who gets what from the sharing routes, one test per role, through the real
//! router. The public link's address (its token), expiry, password state and View-only flag go
//! to the people who may share the item (owner and Can change, `share_rule::may_share`);
//! viewers, commenters and strangers never get them. A removed person and a turned-off link
//! stop at once; a folder has no public link.

use serde_json::{Value, json};

use super::*;
use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

/// The refusal for a public link on a folder (the words the server sends).
const NO_PUBLIC_FOR_FOLDERS: &str = "Folders have no public link.";

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// A signed-in account `name` (password = name twice).
async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let pw = format!("{name}{name}pass");
    let r = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": pw})).await;
    assert_eq!(r.status, 200, "add {name}: {}", r.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": pw})).await)
}

/// Ann's folder `ann/Team` with `Plan.csv` in it; returns the file id.
async fn ann_file(app: &Shared, ip: &str, ann: &str) -> String {
    assert!(send(app, ip, "POST", "/api/folders?path=ann&name=Team", ann, &[], vec![]).await.status < 300);
    let url = format!("/api/files?name=Plan.csv&as_is=1&folder={}", enc("ann/Team"));
    let r = send(app, ip, "POST", &url, ann, &[], b"a\n".to_vec()).await;
    r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string()
}

struct Cast {
    app: Shared,
    ip: String,
    ann: String,
    bob: String,
    cat: String,
    dan: String,
    eve: String,
    file: String,
}

/// Ann owns `ann/Team/Plan.csv`; Bob can change it, Cat can comment, Dan can view, Eve is a
/// stranger. The folder `ann/Team` is shared the same way (so folder routes answer them too).
async fn cast() -> Cast {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let cat = account(&app, &ip, &boss, "cat").await;
    let dan = account(&app, &ip, &boss, "dan").await;
    let eve = account(&app, &ip, &boss, "eve").await;
    let file = ann_file(&app, &ip, &ann).await;
    let people = json!({"people": {"bob": "edit", "cat": "comment", "dan": "view"}});
    let r = post(&app, &ip, &format!("/api/files/{file}/sharing"), &ann, people.clone()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let r = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc("ann/Team")), &ann, people).await;
    assert_eq!(r.status, 200, "{}", r.json);
    Cast { app, ip, ann, bob, cat, dan, eve, file }
}

impl Cast {
    async fn get(&self, who: &str, uri: &str) -> Got {
        send(&self.app, &self.ip, "GET", uri, who, &[], vec![]).await
    }
    async fn post(&self, who: &str, uri: &str, body: Value) -> Got {
        post(&self.app, &self.ip, uri, who, body).await
    }
    fn file_sharing(&self) -> String {
        format!("/api/files/{}/sharing", self.file)
    }
    fn folder_sharing(&self) -> String {
        format!("/api/folders/sharing?path={}", enc("ann/Team"))
    }
    /// Ann turns the public link on (with an expiry, a password and View only) and returns its token.
    async fn public_on(&self) -> String {
        let body = json!({"public": {"on": true, "expires": "2999-01-01", "no_download": true, "password": "secretpw"}});
        let r = self.post(&self.ann, &self.file_sharing(), body).await;
        assert_eq!(r.status, 200, "{}", r.json);
        let t = r.json["public"]["token"].as_str().unwrap_or_else(|| panic!("owner gets the token: {}", r.json)).to_string();
        assert!(t.len() >= 16, "a real token: {t}");
        t
    }
}

fn usernames(v: &Value) -> Vec<String> {
    let mut u: Vec<String> = v["people"].as_array().into_iter().flatten().filter_map(|p| p["username"].as_str().map(str::to_string)).collect();
    u.sort();
    u
}

#[tokio::test]
async fn public_link_details_go_to_people_who_may_share() {
    let c = cast().await;
    c.public_on().await;
    let full = |who: &str, r: &Got| {
        assert_eq!(r.status, 200, "{who}: {}", r.json);
        let p = &r.json["public"];
        assert_eq!(
            (p["on"].as_bool(), p["expires"].as_str(), p["no_download"].as_bool(), p["has_password"].as_bool()),
            (Some(true), Some("2999-01-01"), Some(true), Some(true)),
            "{who}: {p}"
        );
        assert!(p["token"].as_str().is_some_and(|t| t.len() >= 16), "{who}: {p}");
    };
    // Owner and Can change (a sharer: `share_rule::may_share`): everything, on read and on save.
    let o = c.get(&c.ann, &c.file_sharing()).await;
    full("ann (owner)", &o);
    full("bob (Can change)", &c.get(&c.bob, &c.file_sharing()).await);
    full("bob's save reply", &c.post(&c.bob, &c.file_sharing(), json!({"people": {"eve": "view"}})).await);
    assert_eq!(c.post(&c.bob, &c.file_sharing(), json!({"people": {"eve": "remove"}})).await.status, 200);
    // Can comment, Can view: on/off only, nothing else.
    for (who, name, role) in [(&c.cat, "cat", "comment"), (&c.dan, "dan", "view")] {
        let r = c.get(who, &c.file_sharing()).await;
        assert_eq!(r.status, 200, "{name}: {}", r.json);
        assert_eq!(r.json["you"].as_str(), Some(role), "{name}: {}", r.json);
        assert_eq!(r.json["public"], json!({"on": true}), "{name} sees only that it is on: {}", r.json);
        // The rest of the reply is unchanged (Docs/Slides read `you`, Drive Details and
        // Sheets @mentions read `people`): same people as the owner sees.
        assert_eq!(usernames(&r.json), usernames(&o.json), "{name}");
    }
    // Stranger: refused, no public part at all.
    let r = c.get(&c.eve, &c.file_sharing()).await;
    assert!(matches!(r.status, 403 | 404) && r.json.get("public").is_none(), "eve: {} {}", r.status, r.json);
    // Bob turned down to Can view (file and folder): his very next read is cut.
    for uri in [c.file_sharing(), c.folder_sharing()] {
        assert_eq!(c.post(&c.ann, &uri, json!({"people": {"bob": "view"}})).await.status, 200);
    }
    assert_eq!(c.get(&c.bob, &c.file_sharing()).await.json["public"], json!({"on": true}), "bob after Can view");
    // Link off: everyone, owner included, reads on:false.
    assert_eq!(c.post(&c.ann, &c.file_sharing(), json!({"public": {"on": false}})).await.status, 200);
    for who in [&c.ann, &c.bob, &c.dan] {
        assert_eq!(c.get(who, &c.file_sharing()).await.json["public"], json!({"on": false}));
    }
}

#[tokio::test]
async fn no_public_token_reaches_a_viewer_commenter_or_stranger() {
    let c = cast().await;
    let token = c.public_on().await;
    // Positive control: the owner's and the sharer's replies carry it, so the byte search sees it.
    for who in [&c.ann, &c.bob] {
        let o = c.get(who, &c.file_sharing()).await;
        assert!(String::from_utf8_lossy(&o.bytes).contains(&token), "control: {}", o.json);
    }
    let mut seen = Vec::new();
    for (name, who) in [("cat", &c.cat), ("dan", &c.dan), ("eve", &c.eve)] {
        let replies = vec![
            c.get(who, &c.file_sharing()).await,
            c.get(who, &c.folder_sharing()).await,
            c.get(who, &format!("/api/files/{}/place", c.file)).await,
            c.get(who, "/api/files").await,
            c.get(who, &format!("/api/files?folder={}", enc("ann/Team"))).await,
            c.post(who, &c.file_sharing(), json!({"people": {}})).await,
            c.post(who, &c.folder_sharing(), json!({"people": {}})).await,
            c.post(who, &c.file_sharing(), json!({"people": {"eve": "view"}})).await,
        ];
        for r in replies {
            let mut all = String::from_utf8_lossy(&r.bytes).to_string();
            for (k, v) in &r.headers {
                all.push_str(&format!("{k}: {}\n", String::from_utf8_lossy(v.as_bytes())));
            }
            seen.push(r.status);
            assert!(!all.contains(&token), "{name} was sent the public token ({}): {all}", r.status);
        }
    }
    // The sweep reached real answers (not only refusals).
    assert!(seen.iter().filter(|s| **s == 200).count() >= 6, "{seen:?}");
}

#[tokio::test]
async fn a_stranger_cannot_read_or_change_the_list() {
    let c = cast().await;
    for uri in [c.file_sharing(), c.folder_sharing()] {
        let r = c.get(&c.eve, &uri).await;
        assert!(matches!(r.status, 403 | 404), "{uri}: {} {}", r.status, r.json);
        assert!(r.json.get("people").is_none(), "{uri}: {}", r.json);
        let r = c.post(&c.eve, &uri, json!({"people": {"eve": "edit"}})).await;
        assert!(matches!(r.status, 403 | 404), "{uri}: {} {}", r.status, r.json);
    }
    // Viewer and commenter can't change it; the record is as it was.
    for who in [&c.cat, &c.dan] {
        for body in [json!({"people": {"eve": "view"}}), json!({"people": {"bob": "remove"}}), json!({"link": "view"})] {
            let r = c.post(who, &c.file_sharing(), body.clone()).await;
            assert_eq!(r.status, 403, "{body}: {}", r.json);
        }
    }
    let o = c.get(&c.ann, &c.file_sharing()).await.json;
    assert_eq!((usernames(&o), o["link"].as_str()), (vec!["ann".to_string(), "bob".into(), "cat".into(), "dan".into()], Some("none")));
    // Can change: may add up to Can change, never more (Bob can't make anyone owner-only things).
    assert_eq!(c.post(&c.bob, &c.file_sharing(), json!({"people": {"eve": "edit"}})).await.status, 200);
    let r = c.post(&c.bob, &c.file_sharing(), json!({"public": {"on": true}})).await;
    assert_eq!(r.status, 403, "public link is the owner's: {}", r.json);
}

#[tokio::test]
async fn a_removed_person_loses_access_at_once() {
    let c = cast().await;
    let content = format!("/api/files/{}", c.file);
    let place = format!("/api/files/{}/place", c.file);
    // Positive control: Dan's reads work while he is on the list (and they warm every cache).
    for uri in [&content, &c.file_sharing(), &place] {
        assert_eq!(c.get(&c.dan, uri).await.status, 200, "{uri}");
    }
    // Ann removes Dan from the file AND the folder; his very next request is refused.
    for uri in [c.file_sharing(), c.folder_sharing()] {
        let r = c.post(&c.ann, &uri, json!({"people": {"dan": "remove"}})).await;
        assert_eq!(r.status, 200, "{}", r.json);
    }
    for uri in [&content, &c.file_sharing(), &place, &c.folder_sharing()] {
        let r = c.get(&c.dan, uri).await;
        assert!(matches!(r.status, 403 | 404), "{uri} after removal: {} {}", r.status, r.json);
        assert!(!String::from_utf8_lossy(&r.bytes).contains("bob"), "{uri}: no names after removal");
    }
    // Bob (not removed) still reads it: the refusal is about Dan, not a broken file.
    assert_eq!(c.get(&c.bob, &content).await.status, 200);
}

#[tokio::test]
async fn a_turned_off_link_stops_at_once() {
    let c = cast().await;
    let token = c.public_on().await;
    // Remove the password so the page answers 200 signed out (control: the link works).
    let r = c.post(&c.ann, &c.file_sharing(), json!({"public": {"on": true, "password": ""}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let page = format!("/api/public/{token}");
    assert_eq!(c.get("", &page).await.status, 200, "link on: the page opens");
    assert_eq!(c.post(&c.ann, &c.file_sharing(), json!({"public": {"on": false}})).await.status, 200);
    for uri in [page.clone(), format!("{page}/view"), format!("{page}/download")] {
        let r = c.get("", &uri).await;
        assert_eq!(r.status / 100, 4, "{uri} after off: {}", r.status);
    }
    // Turned on again: a NEW address; the old one stays dead.
    let again = c.post(&c.ann, &c.file_sharing(), json!({"public": {"on": true}})).await;
    let t2 = again.json["public"]["token"].as_str().unwrap().to_string();
    assert_ne!(t2, token);
    assert_ne!(c.get("", &page).await.status, 200, "old address stays off");
}

#[tokio::test]
async fn a_folder_has_no_public_link() {
    let c = cast().await;
    let before = c.get(&c.ann, &c.folder_sharing()).await.json;
    // Owner: refused with a reason, and nothing at all is saved (not even the person sent with it).
    let r = c.post(&c.ann, &c.folder_sharing(), json!({"people": {"eve": "view"}, "public": {"on": true}})).await;
    assert_eq!((r.status, r.json["error"].as_str()), (400, Some(NO_PUBLIC_FOR_FOLDERS)), "{}", r.json);
    let after = c.get(&c.ann, &c.folder_sharing()).await.json;
    assert_eq!(usernames(&after), usernames(&before), "eve not added: {after}");
    assert_eq!(after["public"], json!({"on": false}));
    let links = std::fs::read_to_string(c.app.store.meta().join("publiclinks.json")).unwrap_or_default();
    let ann_user = auth::users(&c.app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let folder_id = Access::new(&c.app.store, true, Some(&ann_user)).folder_ids.get("ann/Team").cloned().unwrap_or_default();
    assert!(!folder_id.is_empty());
    assert!(!links.contains(&folder_id), "no public link for the folder: {links}");
    // Positive control: the same add without `public` works, and off is fine.
    let r = c.post(&c.ann, &c.folder_sharing(), json!({"people": {"eve": "view"}, "public": {"on": false}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(usernames(&r.json).contains(&"eve".to_string()));
    // A sharer asking: refused as before (owner-only).
    let r = c.post(&c.bob, &c.folder_sharing(), json!({"public": {"on": true}})).await;
    assert_eq!(r.status, 403, "{}", r.json);
}

/// Card 471: "everyone" means whoever is on the list when the request arrives, also somebody the
/// page didn't know of; other people's shares and the folder's own list stay as they are.
#[tokio::test]
async fn stop_sharing_with_everyone_means_everyone_on_the_list_now() {
    let c = cast().await;
    // The page knew Bob, Cat and Dan; Eve was added since.
    assert_eq!(c.post(&c.bob, &c.file_sharing(), json!({"people": {"eve": "view"}})).await.status, 200);
    let body = json!({"people": {"bob": "remove", "cat": "remove", "dan": "remove"}, "everyone": "remove", "link": "none", "public": {"on": false}});
    let r = c.post(&c.ann, &c.file_sharing(), body).await;
    assert_eq!((r.status, usernames(&r.json)), (200, vec!["ann".to_string()]), "{}", r.json);
    assert!(matches!(c.get(&c.eve, &c.file_sharing()).await.status, 403 | 404), "eve");
    let log = c.get(&c.ann, &format!("/api/files/{}/activity", c.file)).await;
    let log = log.json["activity"].as_array().unwrap().clone();
    assert!(log.iter().any(|e| e["kind"] == "unshared" && e["detail"] == "everyone"), "{log:?}");
    // The folder has its own list: Bob still has it through there, and nobody was dropped from it.
    assert_eq!(usernames(&c.get(&c.ann, &c.folder_sharing()).await.json), ["ann", "bob", "cat", "dan"]);
    // A folder the same way, by somebody who may share it but doesn't own it.
    let r = c.post(&c.bob, &c.folder_sharing(), json!({"everyone": "remove", "link": "none"})).await;
    assert_eq!((r.status, usernames(&r.json)), (200, vec!["ann".to_string()]), "{}", r.json);
}

/// Card 471: any other word for everyone is refused and changes nothing.
#[tokio::test]
async fn everyone_can_only_be_removed() {
    let c = cast().await;
    for bad in [json!("edit"), json!(true), json!({"role": "remove"})] {
        let r = c.post(&c.ann, &c.file_sharing(), json!({"people": {"bob": "remove"}, "everyone": bad})).await;
        assert_eq!(r.status, 400, "{bad}: {}", r.json);
    }
    let r = c.post(&c.dan, &c.file_sharing(), json!({"everyone": "remove"})).await;
    assert_eq!(r.status, 403, "Can view may not: {}", r.json);
    assert_eq!(usernames(&c.get(&c.ann, &c.file_sharing()).await.json), ["ann", "bob", "cat", "dan"]);
}
