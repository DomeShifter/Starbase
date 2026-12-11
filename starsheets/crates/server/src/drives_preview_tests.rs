//! Card 303 slice 6: `GET api/drives/<id>/move-preview`, through the real router. The words the
//! app shows before a move into a drive come from here, from the same lists the move itself ends
//! (`sharing::after_move_landed`), so what the warning says and what the move does can't drift.

use serde_json::json;

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn get(app: &Shared, ip: &str, uri: &str, who: &str) -> Got {
    send(app, ip, "GET", uri, who, &[], vec![]).await
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace('+', "%2B").replace('/', "%2F").replace(' ', "%20").replace('\n', "%0A")
}

async fn preview(app: &Shared, ip: &str, who: &str, drive: &str, from: &[&str]) -> Got {
    get(app, ip, &format!("/api/drives/{drive}/move-preview?from={}", enc(&from.join("\n"))), who).await
}

async fn upload(app: &Shared, ip: &str, who: &str, folder: &str, name: &str) -> String {
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), who, &[], b"a,1\n".to_vec()).await;
    assert_eq!(up.status, 201, "upload {name}: {}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

/// ann (Manager), bob (Editor), cy (Viewer) in drive "Team"; dan and eve are in nothing.
async fn team() -> (Shared, String, String, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let cy = account(&app, &ip, &boss, "cy").await;
    let dan = account(&app, &ip, &boss, "dan").await;
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let version = get(&app, &ip, &format!("/api/drives/{id}"), &ann).await.json["version"].clone();
    let members = json!({"members": [["ann", "manager"], ["bob", "editor"], ["cy", "viewer"]], "version": version});
    let put = send(&app, &ip, "PUT", &format!("/api/drives/{id}/members"), &ann, &[], serde_json::to_vec(&members).unwrap()).await;
    assert_eq!(put.status, 200, "members: {}", put.json);
    (app, ip, boss, ann, bob, cy, dan, id)
}

fn loses_names(r: &Got) -> Vec<String> {
    let mut v: Vec<String> = r.json["loses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            l["person"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("link:{}:{}", l["link"].as_str().unwrap(), l["path"].as_str().unwrap()))
        })
        .collect();
    v.sort();
    v
}

// The preview equals what the real move then ends: a folder with a shared subfolder that was
// never opened in the app, a shared file with a public link, a member who keeps access.
#[tokio::test]
async fn preview_is_what_the_move_then_ends() {
    let (app, ip, _boss, ann, _bob, _cy, dan, id) = team().await;
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await.status / 100, 2);
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=ann%2FBox&name=Deep", &ann, &[], vec![]).await.status / 100, 2);
    let inner = upload(&app, &ip, &ann, "ann/Box/Deep", "In.csv").await;
    let top = upload(&app, &ip, &ann, "ann/Box", "Top.csv").await;
    assert_eq!(
        post(&app, &ip, "/api/folders/sharing?path=ann%2FBox%2FDeep", &ann, json!({"people": {"dan": "view", "bob": "view"}})).await.status,
        200
    );
    let g = post(&app, &ip, &format!("/api/files/{top}/sharing"), &ann, json!({"public": {"on": true}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let token = g.json["public"]["token"].as_str().unwrap().to_string();

    let r = preview(&app, &ip, &ann, &id, &["ann/Box"]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(loses_names(&r), ["dan".to_string(), "link:public:ann/Box/Top.csv".to_string()], "{}", r.json);
    assert_eq!(r.json["count"], json!(2));
    assert_eq!(r.json["kept"], json!(["bob"]), "a member keeps access");
    let dan_row = r.json["loses"].as_array().unwrap().iter().find(|l| l["person"] == "dan").unwrap();
    assert_eq!((dan_row["path"].as_str(), dan_row["folder"].as_bool()), (Some("ann/Box/Deep"), Some(true)));
    assert_eq!(get(&app, &ip, &format!("/api/files/{inner}"), &dan).await.status, 200, "dan can read it before");
    // The preview changed nothing.
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200);

    let m = send(&app, &ip, "POST", &format!("/api/folders/move?path=ann%2FBox&to=%2B{id}"), &ann, &[], vec![]).await;
    assert_eq!(m.status, 200, "{}", m.json);
    assert_ne!(get(&app, &ip, &format!("/api/files/{inner}"), &dan).await.status, 200, "dan lost it, as the preview said");
    assert_ne!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "the link ended");
    // Nothing left to lose now.
    let again = preview(&app, &ip, &ann, &id, &[&format!("+{id}/Box")]).await;
    assert_eq!(again.json["count"], json!(0), "{}", again.json);
}

// A server folder given to ann (the sharing.rs `in_given_folder` path): a subfolder in it that
// ada shared with dan, and never opened by ann, is in the preview and ends with the move.
#[tokio::test]
async fn preview_covers_a_server_folder_given_to_you() {
    let (app, ip, boss, ann, _bob, _cy, dan, id) = team().await;
    let ada = account(&app, &ip, &boss, "ada").await;
    let root = "ada/starbase-mounts/Shared Stuff";
    let sub = format!("{root}/Pics");
    std::fs::create_dir_all(app.store.full(&sub)).unwrap();
    std::fs::write(app.store.full(&format!("{sub}/Note.txt")), b"hello").unwrap();
    crate::mounts::fake_mount(&app.store, root);
    crate::mounts::give_folder(&app.store, root, "change", "boss", Some("ada")).unwrap();
    crate::mounts::give_folder(&app.store, root, "change", "boss", Some("ann")).unwrap();
    let fid = app.store.give_id(&format!("{sub}/Note.txt"));
    // Ada opens the folder once so it has an id (a share needs one); ann never opens it.
    assert_eq!(get(&app, &ip, &format!("/api/files?folder={}", enc(&sub)), &ada).await.status, 200);
    let shared = post(&app, &ip, &format!("/api/folders/sharing?path={}", enc(&sub)), &ada, json!({"people": {"dan": "view"}})).await;
    assert_eq!(shared.status, 200, "{}", shared.json);

    let r = preview(&app, &ip, &ann, &id, &[&sub]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    // ada reaches it only through the server folder given to her (7a review): she is named too.
    assert_eq!(loses_names(&r), ["ada".to_string(), "dan".to_string()], "{}", r.json);
    let m = send(&app, &ip, "POST", &format!("/api/folders/move?path={}&to=%2B{id}", enc(&sub)), &ann, &[], vec![]).await;
    assert_eq!(m.status, 200, "the real move accepts it: {}", m.json);
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "dan lost it, as the preview said");
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &ada).await.status, 200, "ada lost it, as the preview said");
}

// Who may ask: a non-member of the drive, a Viewer, a member asking about someone else's file,
// the signed-out. Nothing in a refusal names a person, a path or a drive.
#[tokio::test]
async fn preview_refuses_without_leaking_names() {
    let (app, ip, boss, ann, bob, cy, dan, id) = team().await;
    let secret = upload(&app, &ip, &bob, "bob", "Secret-plan.csv").await;
    assert_eq!(post(&app, &ip, &format!("/api/files/{secret}/sharing"), &bob, json!({"people": {"dan": "edit"}})).await.status, 200);
    let mine = upload(&app, &ip, &ann, "ann", "Mine.csv").await;
    assert_eq!(post(&app, &ip, &format!("/api/files/{mine}/sharing"), &ann, json!({"people": {"dan": "edit"}})).await.status, 200);
    let nobody = String::new();
    let cases: Vec<(&str, &String, &str)> = vec![
        ("a non-member", &dan, "ann/Mine.csv"),
        ("a Viewer of the drive", &cy, "cy/Anything.csv"),
        ("ann asking about bob's file", &ann, "bob/Secret-plan.csv"),
        ("the server owner asking about bob's file", &boss, "bob/Secret-plan.csv"),
        ("signed out", &nobody, "ann/Mine.csv"),
    ];
    for (who, c, from) in cases {
        let r = preview(&app, &ip, c, &id, &[from]).await;
        assert!(matches!(r.status, 401 | 403 | 404), "{who}: {} {}", r.status, r.json);
        let body = String::from_utf8_lossy(&r.bytes).to_string();
        for leak in ["dan", "Secret", "Mine", "ann/", "loses", "Team"] {
            assert!(!body.contains(leak), "{who}: the refusal leaks {leak:?}: {body}");
        }
    }
    // A drive that doesn't exist reads like one that isn't yours.
    let none = preview(&app, &ip, &ann, "zzzzzz", &["ann/Mine.csv"]).await;
    assert_eq!(none.status, preview(&app, &ip, &dan, &id, &["ann/Mine.csv"]).await.status);
    // The honest case still works for the owner of the file.
    assert_eq!(preview(&app, &ip, &ann, &id, &["ann/Mine.csv"]).await.status, 200);
}

// Card 303 S6 round 3: a member's search lists a drive file with the drive path ("+<id>") as its
// folder, so the app can tell a drive item from its path alone. The app's kittests (SEARCH_REPLY in
// app/src/home/drive_move_tests.rs) are seeded with a copy of this reply.
#[tokio::test]
async fn a_search_lists_a_drive_file_with_the_drive_path_as_its_folder() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    upload(&app, &ip, &ann, &format!("+{id}"), "team-two.txt").await;
    upload(&app, &ip, &ann, "ann", "quote-shared.txt").await;
    let r = get(&app, &ip, "/api/files?q=te", &ann).await;
    let rows = r.json["files"].as_array().unwrap();
    let folder_of = |name: &str| rows.iter().find(|f| f["name"] == name).map(|f| f["folder"].as_str().unwrap().to_string());
    assert_eq!(folder_of("team-two.txt"), Some(format!("+{id}")), "{}", r.json);
    assert_eq!(folder_of("quote-shared.txt"), Some("ann".to_string()), "{}", r.json);
}
