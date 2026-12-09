//! Shared drives, slice 1b (card 303): the privacy sweep. A drive file named ZZDRIVESECRET, then
//! every listing/reading route, for a non-member, for the server owner who is not a member and
//! signed out: nothing may carry the secret or the drive's `+<id>`, and every "not available"
//! answer is byte-identical to a made-up id's. Through the real router (data checklist class 10).

use serde_json::json;

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

const SECRET: &str = "ZZDRIVESECRET";

async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn get(app: &Shared, ip: &str, uri: &str, who: &str) -> Got {
    send(app, ip, "GET", uri, who, &[], vec![]).await
}

/// A drive made by ann (its name carries the secret too) with one file in it.
async fn seeded() -> (Shared, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": format!("{SECRET} drive")})).await;
    assert_eq!(r.status, 200, "create: {}", r.json);
    let id = r.json["id"].as_str().unwrap().to_string();
    let up =
        send(&app, &ip, "POST", &format!("/api/files?name={SECRET}.csv&as_is=1&folder=%2B{id}"), &ann, &[], format!("{SECRET},1\n").into_bytes())
            .await;
    assert_eq!(up.status, 201, "ann uploads into her drive: {}", up.json);
    let fid = up.json["id"].as_str().unwrap().to_string();
    // The member sees it (so the routes below do carry it to someone who may see it).
    let hers = get(&app, &ip, "/api/files", &ann).await;
    assert!(String::from_utf8_lossy(&hers.bytes).contains(SECRET), "ann lists her drive file: {}", hers.json);
    (app, ip, boss, bob, id, fid)
}

fn leaks(g: &Got, id: &str) -> bool {
    let text = String::from_utf8_lossy(&g.bytes);
    text.contains(SECRET) || text.contains(&format!("+{id}")) || text.contains(&format!("%2B{id}"))
}

#[tokio::test]
async fn no_byte_of_a_drive_reaches_a_non_member_on_any_route() {
    let (app, ip, boss, bob, id, fid) = seeded().await;
    let lists = [
        "/api/files".to_string(),
        format!("/api/files?folder=%2B{id}"),
        format!("/api/files?q={SECRET}"),
        format!("/api/content-search?q={SECRET}"),
        "/api/recent".into(),
        "/api/folders".into(),
        "/api/folders/sharing".into(),
        "/api/folders/live".into(),
        "/api/bin".into(),
        format!("/api/bin?space=%2B{id}"),
        "/api/bin/summary".into(),
        "/api/drives".into(),
        "/api/usage".into(),
        "/api/storage".into(),
        "/api/photos".into(),
        "/api/photos/people".into(),
        "/api/photos/places".into(),
        "/api/photos/events".into(),
        format!("/api/find-path?q={SECRET}"),
    ];
    for (who, cookie) in [("bob", bob.as_str()), ("the server owner", boss.as_str()), ("signed out", "")] {
        for uri in &lists {
            let r = get(&app, &ip, uri, cookie).await;
            assert!(!leaks(&r, &id), "{who} sees the drive at {uri}: {} {}", r.status, String::from_utf8_lossy(&r.bytes));
        }
        // One item's routes: the same answer as a made-up id, byte for byte.
        let fake: String = fid.chars().rev().collect();
        let fake_drive: String = id.chars().rev().collect();
        for (real, made_up) in [
            (format!("/api/files/{fid}"), format!("/api/files/{fake}")),
            (format!("/api/files/{fid}/preview"), format!("/api/files/{fake}/preview")),
            (format!("/api/files/{fid}/thumb"), format!("/api/files/{fake}/thumb")),
            (format!("/api/files/{fid}/raw"), format!("/api/files/{fake}/raw")),
            (format!("/api/files/{fid}/history"), format!("/api/files/{fake}/history")),
            (format!("/api/files/{fid}/sharing"), format!("/api/files/{fake}/sharing")),
            (format!("/api/files/{fid}/place"), format!("/api/files/{fake}/place")),
            (format!("/api/files/{fid}/activity"), format!("/api/files/{fake}/activity")),
            (format!("/api/files/{fid}/picture"), format!("/api/files/{fake}/picture")),
            (format!("/api/zip?files={fid}"), format!("/api/zip?files={fake}")),
            (format!("/api/drives/{id}"), format!("/api/drives/{fake_drive}")),
            (format!("/api/folders/sharing?path=%2B{id}"), format!("/api/folders/sharing?path=%2B{fake_drive}")),
            (format!("/api/files?folder=%2B{id}%2Fx"), format!("/api/files?folder=%2B{fake_drive}%2Fx")),
        ] {
            let a = get(&app, &ip, &real, cookie).await;
            let b = get(&app, &ip, &made_up, cookie).await;
            assert!(!leaks(&a, &id), "{who} sees the drive at {real}: {} {}", a.status, String::from_utf8_lossy(&a.bytes));
            assert_eq!((a.status, &a.bytes), (b.status, &b.bytes), "{who}: {real} answers unlike a made-up id");
            let heads = |g: &Got| g.headers.iter().filter(|(k, _)| *k != "date").map(|(k, v)| format!("{k}: {v:?}")).collect::<Vec<_>>();
            assert_eq!(heads(&a), heads(&b), "{who}: {real} sends other headers than a made-up id");
        }
    }
    // Live rooms name nothing for the owner who is not in it (hidepath).
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    assert_eq!(crate::hidepath::shown_folder(&app.store, Some(&me), &format!("+{id}/Plans")), "", "live rooms");
    // Review 1a Low: Access::shown_folder names no drive I am not in.
    let bob_u = auth::users(&app.store).into_iter().find(|u| u.username == "bob").unwrap();
    for u in [&me, &bob_u] {
        let a = sharing::Access::new(&app.store, true, Some(u));
        assert_eq!(a.shown_folder(&format!("+{id}/Plans")), "", "shown_folder for {}", u.username);
    }
}

#[tokio::test]
async fn nothing_inside_a_drive_can_be_shared_or_linked() {
    let (app, ip, _boss, _bob, id, fid) = seeded().await;
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    for body in [json!({"people": {"bob": "view"}}), json!({"link": "view"}), json!({"public": {"on": true}})] {
        let r = post(&app, &ip, &format!("/api/files/{fid}/sharing"), &ann, body.clone()).await;
        assert_eq!(r.status, 403, "the Manager shares {body}: {}", r.json);
    }
    // A folder inside the drive goes through the same rule.
    let folder = sharing::update(&app.store, sharing::Item::Folder("x"), &format!("+{id}/Plans"), &json!({"link": "view"}), sharing::Role::Owner);
    assert_eq!(folder.map_err(|e| e.0), Err(403), "folder share in a drive");
    // An old link to a file now in a drive opens nothing.
    crate::publiclink::update(&app.store, &fid, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&app.store, &fid)["token"].as_str().map(str::to_string);
    if let Some(t) = token {
        let r = get(&app, &ip, &format!("/api/public/{t}"), "").await;
        assert_eq!(r.status, 404, "old link: {}", String::from_utf8_lossy(&r.bytes));
        assert!(!leaks(&r, &id));
    } else {
        panic!("no token in {}", crate::publiclink::describe(&app.store, &fid));
    }
}

#[tokio::test]
async fn drive_pictures_never_join_a_photos_library() {
    let (app, _ip, _boss, _bob, id, _fid) = seeded().await;
    let pic = format!("+{id}/{SECRET}.png");
    for name in ["ann", "bob", "boss"] {
        let u = auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap();
        let a = sharing::Access::new(&app.store, true, Some(&u));
        assert!(!a.photo_in_library(&app.store, &pic), "{name}'s library takes a drive picture");
    }
}
