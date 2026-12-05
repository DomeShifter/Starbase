//! Card 265 (James, 5 Dec): where another account shared a file or folder with the server's
//! owner, the owner gets exactly that share's role, like anyone: view-only stays view-only (no
//! Bin, Move, Rename, edit or re-share). Where nothing is shared with them, today's full rights
//! stay ("Everyone's files" lists and opens it). Their own files and running the server
//! (accounts) are unchanged. Through the real router.

use serde_json::{Value, json};

use super::*;
use crate::tests::{cookie_of, owned, post, send};

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[tokio::test]
async fn the_server_owner_gets_the_shares_role_for_what_is_shared_with_them() {
    let (app, ip, boss) = owned().await;
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    let mut ids = Vec::new();
    for (folder, file) in [("Team", "Plan.csv"), ("Edit", "Doc.csv"), ("Mine", "Secret.csv")] {
        assert!(send(&app, &ip, "POST", &format!("/api/folders?path=ann&name={folder}"), &ann, &[], vec![]).await.status < 300);
        let url = format!("/api/files?name={file}&as_is=1&folder={}", enc(&format!("ann/{folder}")));
        let r = send(&app, &ip, "POST", &url, &ann, &[], b"a\n".to_vec()).await;
        ids.push(r.json["id"].as_str().unwrap_or_else(|| panic!("upload {file}: {}", r.json)).to_string());
    }
    let (plan, doc, secret) = (ids[0].clone(), ids[1].clone(), ids[2].clone());
    for (folder, role) in [("ann/Team", "view"), ("ann/Edit", "edit")] {
        let g = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(folder)), &ann, json!({"people": {me.clone(): role}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
    }
    let view_only = |r: crate::tests::Got, what: &str| {
        assert_eq!((r.status, r.json["error"].as_str()), (403, Some("You can only view that.")), "{what}: {}", r.json);
    };

    // View-only: open yes; Bin, edit, rename, move, folder rename/Bin, re-share no.
    assert_eq!(send(&app, &ip, "GET", &format!("/api/files/{plan}"), &boss, &[], vec![]).await.status, 200, "open");
    view_only(send(&app, &ip, "DELETE", &format!("/api/files/{plan}"), &boss, &[], vec![]).await, "Bin");
    view_only(send(&app, &ip, "PUT", &format!("/api/files/{plan}"), &boss, &[("if-match", "*")], b"b\n".to_vec()).await, "edit");
    view_only(send(&app, &ip, "POST", &format!("/api/files/{plan}/rename?name=X.csv"), &boss, &[], vec![]).await, "rename");
    view_only(send(&app, &ip, "POST", &format!("/api/folders/rename?path={}&name=X", enc("ann/Team")), &boss, &[], vec![]).await, "folder rename");
    view_only(send(&app, &ip, "DELETE", &format!("/api/folders?path={}", enc("ann/Team")), &boss, &[], vec![]).await, "folder Bin");
    let r = send(&app, &ip, "POST", &format!("/api/files/{plan}/move?folder={}", enc(&me)), &boss, &[], vec![]).await;
    assert_eq!(r.status, 403, "move out: {}", r.json);
    let r = post(&app, &ip, &format!("/api/files/{plan}/sharing"), &boss, json!({"people": {"ann": "view"}, "link": "edit"})).await;
    assert_eq!(r.status / 100, 4, "re-share: {}", r.json);
    // Many at once (Bin and Move): the view-only file fails alone with the usual message.
    for body in [json!({"op": "bin", "ids": [plan.clone()]}), json!({"op": "move", "items": [{"id": plan.clone(), "folder": me.clone()}]})] {
        let started = post(&app, &ip, "/api/files/batch", &boss, body.clone()).await;
        assert_eq!(started.status, 202, "{}", started.json);
        let job = started.json["job"].as_str().unwrap().to_string();
        let mut status = Value::Null;
        for _ in 0..300 {
            status = send(&app, &ip, "GET", &format!("/api/files/batch/{job}"), &boss, &[], vec![]).await.json;
            if status["state"] != json!("running") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(status["failed"][0]["id"], json!(plan), "{body}: {status}");
        assert!(status.to_string().contains("You can only view that."), "{body}: {status}");
    }
    assert_eq!(app.store.path_of(&plan).unwrap().as_deref(), Some("ann/Team/Plan.csv"), "ann's file untouched");

    // Shared to edit: edit works. Not shared with them: as today, opens and can be managed.
    assert!(send(&app, &ip, "PUT", &format!("/api/files/{doc}"), &boss, &[("if-match", "*")], b"b\n".to_vec()).await.status < 300, "edit share");
    let r = send(&app, &ip, "GET", &format!("/api/files/{secret}"), &boss, &[], vec![]).await;
    assert_eq!(r.status, 200, "not shared opens: {}", r.json);
    let r = send(&app, &ip, "PUT", &format!("/api/files/{secret}"), &boss, &[("if-match", "*")], b"c\n".to_vec()).await;
    assert!(r.status < 300, "not shared stays editable: {}", r.json);
    let r = send(&app, &ip, "POST", &format!("/api/files/{secret}/rename?name=Kept.csv"), &boss, &[], vec![]).await;
    assert!(r.status < 300, "not shared stays manageable: {}", r.json);
    let user = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    let a = Access::new(&app.store, true, Some(&user));
    assert_eq!((a.file_role(&plan), a.file_role(&doc), a.file_role(&secret)), (Role::View, Role::Edit, Role::Owner));
    // "Everyone's files" still lists it all for the server owner.
    assert!(a.file_listed(&plan) && a.file_listed(&secret) && a.folder_listed("ann/Mine"));
    for folder in ["", me.as_str(), "ann", "ann/Mine"] {
        assert_eq!(a.folder_role(folder), Role::Owner, "{folder}");
    }
    assert_eq!((a.folder_role("ann/Team"), a.folder_role("ann/Edit")), (Role::View, Role::Edit));
    assert!(a.admin(), "still the server's owner");

    // Their own files are unchanged; running the server (accounts) still works.
    let r = send(&app, &ip, "POST", "/api/files?name=Own.txt&as_is=1", &boss, &[], b"o".to_vec()).await;
    let own = r.json["id"].as_str().unwrap().to_string();
    assert!(send(&app, &ip, "PUT", &format!("/api/files/{own}"), &boss, &[("if-match", "*")], b"p".to_vec()).await.status < 300);
    assert!(send(&app, &ip, "DELETE", &format!("/api/files/{own}"), &boss, &[], vec![]).await.status < 300);
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "dan", "name": "dan", "password": "danpassword"})).await.status, 200);
    assert_eq!(send(&app, &ip, "GET", "/api/users", &boss, &[], vec![]).await.status, 200);
    // Everyone else: the same as before (ann still owns all of hers).
    let ann_user = auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    assert_eq!(Access::new(&app.store, true, Some(&ann_user)).file_role(&secret), Role::Owner);
}
