//! `POST api/new` inside a shared drive (card 303): the new Doc or Sheet opens, saves, takes
//! @mentions and shows its sharing for the drive's Manager (here the server owner, who made the
//! drive) and for an Editor who is not the server owner, exactly like a file uploaded into the
//! drive; someone who is not a member gets the same answer as for a file that does not exist.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use crate::tests::{Got, cookie_of, owned, post, send};

async fn account(app: &crate::Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

fn etag(g: &Got) -> String {
    g.headers.get("etag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
}

/// boss (server owner) makes drive "Team" and is its Manager; bob is an Editor; dee is signed in
/// but not a member. (app, ip, boss, bob, dee, drive id)
async fn setup() -> (crate::Shared, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let dee = account(&app, &ip, &boss, "dee").await;
    let made = post(&app, &ip, "/api/drives", &boss, json!({"name": "Team"})).await;
    assert_eq!(made.status, 200, "create: {}", made.json);
    let id = made.json["id"].as_str().unwrap().to_string();
    let version = send(&app, &ip, "GET", &format!("/api/drives/{id}"), &boss, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": [["boss", "manager"], ["bob", "editor"]], "version": version})).unwrap();
    let r = send(&app, &ip, "PUT", &format!("/api/drives/{id}/members"), &boss, &[], body).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
    (app, ip, boss, bob, dee, id)
}

/// Tokens here start with `drive-`: the twin-request memory is keyed by account name across every
/// test server in the run, and `newfile_tests` uses `t1`… for its own `boss`.
async fn new_in(app: &crate::Shared, ip: &str, who: &str, kind: &str, drive: &str, token: &str) -> String {
    let g = send(app, ip, "POST", &format!("/api/new?kind={kind}&name=Plan%20{token}&token={token}&folder=%2B{drive}"), who, &[], vec![]).await;
    assert_eq!(g.status, 201, "new {kind}: {}", g.json);
    g.json["id"].as_str().unwrap().to_string()
}

/// Every route a person uses on a file they just made: sharing, open, save, @mention.
async fn all_work(app: &crate::Shared, ip: &str, who: &str, name: &str, file: &str) {
    let g = send(app, ip, "GET", &format!("/api/files/{file}/sharing"), who, &[], vec![]).await;
    assert_eq!(g.status, 200, "{name} GET sharing: {}", g.json);
    let open = send(app, ip, "GET", &format!("/api/files/{file}"), who, &[], vec![]).await;
    assert_eq!(open.status, 200, "{name} GET content: {}", open.json);
    let v = etag(&open);
    let g = send(app, ip, "PUT", &format!("/api/files/{file}"), who, &[("if-match", v.as_str())], open.bytes.clone()).await;
    assert_eq!(g.status, 200, "{name} PUT save: {}", g.json);
    let mention = serde_json::to_vec(&json!({"users": [if name == "bob" { "boss" } else { "bob" }]})).unwrap();
    let g = send(app, ip, "POST", &format!("/api/files/{file}/mentions"), who, &[], mention).await;
    assert_eq!(g.status, 200, "{name} POST mentions: {}", g.json);
}

#[tokio::test]
async fn a_new_sheet_and_doc_in_a_drive_work_for_its_manager_and_an_editor() {
    let (app, ip, boss, bob, _dee, drive) = setup().await;
    for (kind, maker, token) in [("sheet", &boss, "drive-t1"), ("doc", &boss, "drive-t2"), ("sheet", &bob, "drive-t3"), ("doc", &bob, "drive-t4")] {
        let file = new_in(&app, &ip, maker, kind, &drive, token).await;
        all_work(&app, &ip, &boss, "boss", &file).await;
        all_work(&app, &ip, &bob, "bob", &file).await;
    }
    // The kept views took the new ids in by the build's own rule: each equals a fresh build.
    for u in crate::auth::users(&app.store) {
        let kept = crate::sharing::Access::cached(&app.store, true, Some(&u), false);
        let fresh = crate::sharing::Access::new(&app.store, true, Some(&u));
        assert!(kept.same_files(&fresh), "{}: the kept view differs from a fresh build", u.username);
    }
    // An id the list does not hold still answers "no such file" to the owner, kept view or not
    // (a member's answer for it is pinned by the non-member test below).
    let missing = "0123456789abcdef";
    let g = send(&app, &ip, "GET", &format!("/api/files/{missing}/sharing"), &boss, &[], vec![]).await;
    assert_eq!((g.status, g.json["error"].as_str()), (404, Some("no such file")), "boss GET sharing of a missing id");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[tokio::test]
async fn a_non_member_gets_the_missing_file_answer_for_a_new_drive_file() {
    let (app, ip, boss, _bob, dee, drive) = setup().await;
    let missing = "0123456789abcdef";
    for (kind, token) in [("sheet", "drive-u1"), ("doc", "drive-u2")] {
        let file = new_in(&app, &ip, &boss, kind, &drive, token).await;
        for (m, tail) in [("GET", ""), ("GET", "/sharing"), ("PUT", ""), ("POST", "/mentions")] {
            let body = if m == "GET" { vec![] } else { b"{\"users\":[\"boss\"]}".to_vec() };
            let real = send(&app, &ip, m, &format!("/api/files/{file}{tail}"), &dee, &[], body.clone()).await;
            let none = send(&app, &ip, m, &format!("/api/files/{missing}{tail}"), &dee, &[], body).await;
            assert!(real.status == 403 || real.status == 404, "dee {m}{tail}: {} {}", real.status, real.json);
            assert_eq!(
                (real.status, &real.json, &real.bytes),
                (none.status, &none.json, &none.bytes),
                "dee {m}{tail}: byte-identical to a missing file"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}
