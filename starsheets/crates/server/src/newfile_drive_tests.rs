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

/// The views each person had BEFORE the new files (kept: same build, count unchanged) take the
/// new ids in exactly as a fresh build would: for the drive's Manager (server owner), an Editor, a
/// Viewer and someone who is not a member. In a process of its own: a view built while ANY read in the
/// process failed is not kept, and other tests make reads fail on purpose.
#[tokio::test]
async fn a_kept_view_takes_in_new_drive_files_like_a_fresh_build() {
    if !crate::testapp::alone(module_path!(), "a_kept_view_takes_in_new_drive_files_like_a_fresh_build") {
        return;
    }
    use crate::sharing::{Access, access_gen};
    let (app, ip, boss, bob, _dee, drive) = setup().await;
    let _vic = account(&app, &ip, &boss, "vic").await;
    let version = send(&app, &ip, "GET", &format!("/api/drives/{drive}"), &boss, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": [["boss", "manager"], ["bob", "editor"], ["vic", "viewer"]], "version": version})).unwrap();
    let r = send(&app, &ip, "PUT", &format!("/api/drives/{drive}/members"), &boss, &[], body).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
    let users = crate::auth::users(&app.store);
    let names: Vec<&str> = users.iter().map(|u| u.username.as_str()).collect();
    for n in ["boss", "bob", "vic", "dee"] {
        assert!(names.contains(&n), "{n} is an account: {names:?}");
    }
    let root = app.store.root.clone();
    // The settings-file stamp is held here: the new files' index.json write would otherwise
    // rebuild every view at the next 1 s stat round, which a slow full-suite run reaches before
    // the check below (mounts::hold_files_stamp). This test is about the new-id path only.
    crate::mounts::hold_files_stamp(&app.store, true);
    let gen0 = access_gen(&root);
    let warm: Vec<u64> = users.iter().map(|u| Access::cached(&app.store, true, Some(u), false).build_no).collect();
    let made = [new_in(&app, &ip, &boss, "sheet", &drive, "drive-k1").await, new_in(&app, &ip, &bob, "doc", &drive, "drive-k2").await];
    assert_eq!(access_gen(&root), gen0, "the new files did not move the count, so the views are kept");
    for (u, built) in users.iter().zip(warm) {
        let name = u.username.as_str();
        let kept = Access::cached(&app.store, true, Some(u), false);
        assert_eq!(kept.build_no, built, "{name}: this is the view built before the new files");
        let fresh = Access::new(&app.store, true, Some(u));
        assert_ne!(fresh.build_no, built, "{name}: the fresh view is a new build");
        let member = name != "dee";
        for f in &made {
            assert_eq!(fresh.file_paths.contains_key(f), member, "{name}: a fresh build lists {f} only for a member");
        }
        assert!(kept.same_files(&fresh), "{name}: the kept view differs from a fresh build");
    }
    crate::mounts::hold_files_stamp(&app.store, false);
    let _ = std::fs::remove_dir_all(&app.store.root);
}
